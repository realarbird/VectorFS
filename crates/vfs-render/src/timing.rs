//! GPU time per pass. While timing is on, every pass the renderer records writes a timestamp where
//! it begins and where it ends, and the frame resolves them into one of a few readback buffers,
//! mapped once the frame is submitted. The bench waits for each frame's; the window takes whichever
//! frames have finished, without waiting. Off (the default, and always on an adapter without
//! timestamp queries), every pass is recorded exactly as without it.

use std::sync::{Arc, Mutex};

use crate::gpu::Gpu;

/// Passes one frame can time. The renderer records about thirty; any past this go untimed.
const SPANS: u32 = 64;
/// Frames whose timestamps can be on their way back at once. A frame finding none free goes
/// untimed.
const READBACKS: usize = 3;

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
    readbacks: [Readback; READBACKS],
    /// The readback this frame copied into, until it is mapped.
    copied: Option<usize>,
    /// Frames resolved so far, to tell the newest finished frame.
    frame: u64,
    /// Nanoseconds per timestamp tick.
    period_ns: f64,
}

struct Readback {
    buffer: wgpu::Buffer,
    /// The spans copied into it, and the frame they came from.
    names: Vec<&'static str>,
    frame: u64,
    state: Arc<Mutex<State>>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum State {
    Free,
    /// Copied into this frame; mapped once the frame is submitted.
    Copied,
    Mapping,
    Mapped,
    /// The map failed; the buffer is unmapped already.
    Failed,
}

fn lock(state: &Mutex<State>) -> std::sync::MutexGuard<'_, State> {
    state.lock().unwrap_or_else(|p| p.into_inner())
}

impl Timer {
    /// Turns timing on or off; returns whether it is on, which it can't be without timestamp
    /// queries on the device.
    pub(crate) fn set(&mut self, gpu: &Gpu, on: bool) -> bool {
        self.names.clear();
        if !on || !gpu.device.features().contains(wgpu::Features::TIMESTAMP_QUERY) {
            // Dropping a buffer mid-map cancels the map.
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
            let readback = || Readback {
                buffer: buffer(
                    "pass times readback",
                    wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                ),
                names: Vec::new(),
                frame: 0,
                state: Arc::new(Mutex::new(State::Free)),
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
                readbacks: std::array::from_fn(|_| readback()),
                copied: None,
                frame: 0,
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

    /// Records the copy of this frame's timestamps into a free readback, if one is.
    pub(crate) fn resolve(&mut self, encoder: &mut wgpu::CommandEncoder) {
        let Some(queries) = &mut self.queries else { return };
        queries.copied = None;
        if self.names.is_empty() {
            return;
        }
        let Some(index) = queries.readbacks.iter().position(|r| *lock(&r.state) == State::Free) else {
            return;
        };
        let count = self.names.len() as u32 * 2;
        encoder.resolve_query_set(&queries.set, 0..count, &queries.resolve, 0);
        let readback = &mut queries.readbacks[index];
        let size = u64::from(count * wgpu::QUERY_SIZE);
        encoder.copy_buffer_to_buffer(&queries.resolve, 0, &readback.buffer, 0, size);
        queries.frame += 1;
        readback.names.clone_from(&self.names);
        readback.frame = queries.frame;
        *lock(&readback.state) = State::Copied;
        queries.copied = Some(index);
    }

    /// Asks for this frame's readback to be mapped; call once the frame is submitted.
    pub(crate) fn submitted(&mut self) {
        let Some(queries) = &mut self.queries else { return };
        let Some(index) = queries.copied.take() else { return };
        let readback = &queries.readbacks[index];
        let size = u64::from(readback.names.len() as u32 * 2 * wgpu::QUERY_SIZE);
        *lock(&readback.state) = State::Mapping;
        let state = Arc::clone(&readback.state);
        readback.buffer.slice(..size).map_async(wgpu::MapMode::Read, move |result| {
            *lock(&state) = if result.is_ok() { State::Mapped } else { State::Failed };
        });
    }

    /// The times of the newest frame mapped since the last call, freeing every finished readback;
    /// `None` if none has finished.
    fn collect(&mut self) -> Option<Vec<(&'static str, f64)>> {
        let queries = self.queries.as_mut()?;
        let mut newest: Option<(u64, Vec<(&'static str, f64)>)> = None;
        for readback in &mut queries.readbacks {
            let state = *lock(&readback.state);
            match state {
                State::Mapped => {
                    let size = u64::from(readback.names.len() as u32 * 2 * wgpu::QUERY_SIZE);
                    let ticks: Option<Vec<u64>> =
                        readback.buffer.slice(..size).get_mapped_range().ok().map(|range| {
                            range.as_chunks::<8>().0.iter().map(|word| u64::from_le_bytes(*word)).collect()
                        });
                    readback.buffer.unmap();
                    *lock(&readback.state) = State::Free;
                    if let Some(ticks) = ticks
                        && newest.as_ref().is_none_or(|(frame, _)| readback.frame > *frame)
                    {
                        newest =
                            Some((readback.frame, sum_by_name(&readback.names, &ticks, queries.period_ns)));
                    }
                }
                State::Failed => *lock(&readback.state) = State::Free,
                State::Free | State::Copied | State::Mapping => {}
            }
        }
        newest.map(|(_, times)| times)
    }

    /// The last frame's GPU milliseconds per name, spans of one name added together, in the order
    /// each name first ran; empty if it went untimed, and `None` while timing is off. Waits for
    /// the frame to finish.
    pub(crate) fn read(&mut self, gpu: &Gpu) -> Option<Vec<(&'static str, f64)>> {
        self.queries.as_ref()?;
        let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
        Some(self.collect().unwrap_or_default())
    }

    /// The newest finished frame's times since the last call, without waiting; `None` while
    /// timing is off or until another frame finishes.
    pub(crate) fn poll(&mut self, gpu: &Gpu) -> Option<Vec<(&'static str, f64)>> {
        self.queries.as_ref()?;
        let _ = gpu.device.poll(wgpu::PollType::Poll);
        self.collect()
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
