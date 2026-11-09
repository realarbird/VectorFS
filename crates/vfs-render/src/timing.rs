//! GPU time per pass, for the bench. While timing is on, every pass the renderer records writes a
//! timestamp where it begins and where it ends, and the frame resolves them into a buffer read back
//! afterwards. Off (the default, and always on an adapter without timestamp queries), every pass is
//! recorded exactly as without it.

use std::sync::{Arc, Mutex};

use crate::gpu::Gpu;

/// Passes one frame can time. The renderer records about thirty; any past this go untimed.
const SPANS: u32 = 64;

/// The timestamps of one frame's passes, each named for what it draws.
#[derive(Default)]
pub(crate) struct Timer {
    queries: Option<Queries>,
    /// The name of each span recorded this frame, in order.
    names: Vec<&'static str>,
}

struct Queries {
    set: wgpu::QuerySet,
    resolve: wgpu::Buffer,
    readback: wgpu::Buffer,
    /// Nanoseconds per timestamp tick.
    period_ns: f64,
}

impl Timer {
    /// Turns timing on or off; returns whether it is on, which it can't be without timestamp
    /// queries on the device.
    pub(crate) fn set(&mut self, gpu: &Gpu, on: bool) -> bool {
        // Spans recorded before this belong to frames whose timestamps may not be in the buffer.
        self.names.clear();
        if !on || !gpu.device.features().contains(wgpu::Features::TIMESTAMP_QUERY) {
            self.queries = None;
            return false;
        }
        if self.queries.is_none() {
            let size = u64::from(SPANS * 2 * wgpu::QUERY_SIZE);
            let buffer = |label, usage| {
                gpu.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some(label),
                    size,
                    usage,
                    mapped_at_creation: false,
                })
            };
            self.queries = Some(Queries {
                set: gpu.device.create_query_set(&wgpu::QuerySetDescriptor {
                    label: Some("pass times"),
                    ty: wgpu::QueryType::Timestamp,
                    count: SPANS * 2,
                }),
                resolve: buffer(
                    "pass times",
                    wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
                ),
                readback: buffer(
                    "pass times readback",
                    wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                ),
                period_ns: f64::from(gpu.queue.get_timestamp_period()),
            });
        }
        true
    }

    pub(crate) fn begin_frame(&mut self) {
        self.names.clear();
    }

    /// The query pair for the next span, if timing is on and the frame has room.
    fn span(&mut self, name: &'static str) -> Option<(&wgpu::QuerySet, u32)> {
        let queries = self.queries.as_ref()?;
        let index = u32::try_from(self.names.len()).ok().filter(|&index| index < SPANS)?;
        self.names.push(name);
        Some((&queries.set, index * 2))
    }

    /// Timestamp writes for a render pass that draws `name`.
    pub(crate) fn render(&mut self, name: &'static str) -> Option<wgpu::RenderPassTimestampWrites<'_>> {
        self.span(name).map(|(query_set, first)| wgpu::RenderPassTimestampWrites {
            query_set,
            beginning_of_pass_write_index: Some(first),
            end_of_pass_write_index: Some(first + 1),
        })
    }

    /// Timestamp writes for a compute pass that computes `name`.
    pub(crate) fn compute(&mut self, name: &'static str) -> Option<wgpu::ComputePassTimestampWrites<'_>> {
        self.span(name).map(|(query_set, first)| wgpu::ComputePassTimestampWrites {
            query_set,
            beginning_of_pass_write_index: Some(first),
            end_of_pass_write_index: Some(first + 1),
        })
    }

    /// Records the copy of this frame's timestamps to where [`read`](Self::read) finds them.
    pub(crate) fn resolve(&self, encoder: &mut wgpu::CommandEncoder) {
        let Some(queries) = &self.queries else { return };
        if self.names.is_empty() {
            return;
        }
        let count = self.names.len() as u32 * 2;
        encoder.resolve_query_set(&queries.set, 0..count, &queries.resolve, 0);
        let size = u64::from(count * wgpu::QUERY_SIZE);
        encoder.copy_buffer_to_buffer(&queries.resolve, 0, &queries.readback, 0, size);
    }

    /// The last frame's GPU milliseconds per name, spans of one name added together, in the order
    /// each name first ran; `None` while timing is off. Waits for the frame to finish.
    pub(crate) fn read(&self, gpu: &Gpu) -> Option<Vec<(&'static str, f64)>> {
        let queries = self.queries.as_ref()?;
        if self.names.is_empty() {
            return Some(Vec::new());
        }
        let size = u64::from(self.names.len() as u32 * 2 * wgpu::QUERY_SIZE);
        let slice = queries.readback.slice(..size);
        // `None` while the map is pending, then whether it succeeded.
        let mapped = Arc::new(Mutex::new(None));
        let done = Arc::clone(&mapped);
        slice.map_async(wgpu::MapMode::Read, move |result| {
            *done.lock().unwrap_or_else(|p| p.into_inner()) = Some(result.is_ok());
        });
        let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
        let state = *mapped.lock().unwrap_or_else(|p| p.into_inner());
        let ticks: Option<Vec<u64>> = (state == Some(true))
            .then(|| slice.get_mapped_range().ok())
            .flatten()
            .map(|range| range.as_chunks::<8>().0.iter().map(|word| u64::from_le_bytes(*word)).collect());
        // Unmapping also cancels a map still pending; after a failed map there is nothing to undo,
        // and unmapping would be an error. The next frame copies into this buffer.
        if state != Some(false) {
            queries.readback.unmap();
        }
        Some(sum_by_name(&self.names, &ticks?, queries.period_ns))
    }
}

/// Milliseconds per name from `ticks` (a begin and an end per span), in first-seen order. A span
/// whose end reads before its begin, which some drivers report for an empty pass, counts as zero.
fn sum_by_name(names: &[&'static str], ticks: &[u64], period_ns: f64) -> Vec<(&'static str, f64)> {
    let mut out: Vec<(&'static str, f64)> = Vec::new();
    for (name, [begin, end]) in names.iter().zip(ticks.as_chunks::<2>().0) {
        let ms = end.saturating_sub(*begin) as f64 * period_ns / 1.0e6;
        match out.iter_mut().find(|(seen, _)| seen == name) {
            Some((_, total)) => *total += ms,
            None => out.push((name, ms)),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spans_of_one_name_add_up_in_first_seen_order() {
        let names = ["sky", "bloom", "tonemap", "bloom"];
        // Ticks of 2 ns: 10, 4, 6 and 2 ticks; the second bloom pass is 2 ticks.
        let ticks = [100, 110, 200, 204, 300, 306, 400, 402];
        let times = sum_by_name(&names, &ticks, 2.0);
        let expected = [("sky", 20.0e-6), ("bloom", 12.0e-6), ("tonemap", 12.0e-6)];
        assert_eq!(times.len(), expected.len());
        for ((name, ms), (want_name, want_ms)) in times.iter().zip(expected) {
            assert_eq!(*name, want_name);
            assert!((ms - want_ms).abs() < 1e-15, "{name}: {ms} vs {want_ms}");
        }
    }

    #[test]
    fn an_end_before_its_begin_counts_as_nothing() {
        let times = sum_by_name(&["empty"], &[50, 40], 1.0);
        assert_eq!(times, [("empty", 0.0)]);
    }
}
