//! Shader hot reload, for working on shaders in a running build.
//!
//! Every WGSL file is embedded at build time, and pipelines are built from that text. A [`Hot`]
//! pipeline also remembers where its files are in the source tree. Nothing reads them unless
//! someone calls [`Hot::refresh`] (vfs-app does through `Renderer::reload` every quarter second
//! under `--hot-shaders`): then a pipeline whose files changed since the last refresh is rebuilt
//! from them. A rebuild that fails validation keeps the pipeline it had and reports why, so a typo
//! mid-edit never takes the frame down. Without refreshes, nothing differs from a build without
//! hot reload.

use std::fmt::Write as _;
use std::ops::Deref;
use std::sync::Arc;
use std::time::SystemTime;

use crate::gpu::Gpu;

/// A WGSL file: its text as embedded at build time, and its path in the source tree. Make one with
/// [`shader!`](crate::shader).
#[derive(Clone, Copy, Debug)]
pub struct Shader {
    pub text: &'static str,
    pub path: &'static str,
}

/// A [`Shader`] for a WGSL file named relative to the calling crate's `src` directory, from a
/// module file in that directory (`lib.rs`, `pass.rs`, ...).
#[macro_export]
macro_rules! shader {
    ($file:literal) => {
        $crate::Shader {
            text: include_str!($file),
            path: concat!(env!("CARGO_MANIFEST_DIR"), "/src/", $file),
        }
    };
}

/// One piece of a pipeline's WGSL: a file, or text made at run time, such as constants written in
/// from Rust ahead of a file.
#[derive(Clone, Debug)]
pub enum Source {
    File(Shader),
    Text(String),
}

impl From<Shader> for Source {
    fn from(shader: Shader) -> Self {
        Self::File(shader)
    }
}

impl From<String> for Source {
    fn from(text: String) -> Self {
        Self::Text(text)
    }
}

/// The WGSL `sources` make, as embedded at build time.
pub fn embedded(sources: &[Source]) -> String {
    sources
        .iter()
        .map(|source| match source {
            Source::File(shader) => shader.text,
            Source::Text(text) => text.as_str(),
        })
        .collect()
}

type Build<P> = Arc<dyn Fn(&Gpu, &str) -> P + Send + Sync>;

/// What a round of refreshes did: the pipelines rebuilt, and those that kept their last build, with
/// why.
#[derive(Debug, Default)]
pub struct Reloads {
    pub rebuilt: Vec<&'static str>,
    pub failed: Vec<(&'static str, String)>,
}

/// A pipeline, or a set of pipelines built from one module, that [`refresh`](Self::refresh)
/// rebuilds when its WGSL files change. It dereferences to what `build` made. A clone has the same
/// pipelines, and refreshes by itself.
#[derive(Clone)]
pub struct Hot<P> {
    label: &'static str,
    sources: Vec<Source>,
    /// Each source's modification time and length when last read, `None` until the first refresh.
    stamps: Option<Vec<Option<(SystemTime, u64)>>>,
    build: Build<P>,
    pipeline: P,
}

impl<P> Hot<P> {
    /// Builds from the embedded text of `sources`, joined in order. `build` makes the pipelines from
    /// WGSL text; it runs again on each rebuild, so it owns what it needs (layouts are cheap clones).
    pub fn new(
        gpu: &Gpu,
        label: &'static str,
        sources: Vec<Source>,
        build: impl Fn(&Gpu, &str) -> P + Send + Sync + 'static,
    ) -> Self {
        let pipeline = build(gpu, &embedded(&sources));
        Self { label, sources, stamps: None, build: Arc::new(build), pipeline }
    }

    /// Rebuilds from the source tree if a file changed since the last refresh; the first refresh
    /// rebuilds only where the tree differs from what was embedded. Returns whether it rebuilt, and
    /// notes it in `reloads`. A file that can't be read, or a rebuild that fails validation, leaves
    /// the pipeline as it was and is noted once, until a file changes again.
    pub fn refresh(&mut self, gpu: &Gpu, reloads: &mut Reloads) -> bool {
        let stamps: Vec<_> = self.sources.iter().map(modified).collect();
        let first = self.stamps.is_none();
        if self.stamps.as_ref() == Some(&stamps) {
            return false;
        }
        self.stamps = Some(stamps);
        let source = match read(&self.sources) {
            Ok(source) => source,
            Err(error) => {
                reloads.failed.push((self.label, error));
                return false;
            }
        };
        if first && source == embedded(&self.sources) {
            return false;
        }
        match checked(gpu, &self.build, &source) {
            Ok(pipeline) => {
                self.pipeline = pipeline;
                reloads.rebuilt.push(self.label);
                true
            }
            Err(error) => {
                reloads.failed.push((self.label, format!("{error}\n{}", self.lines())));
                false
            }
        }
    }

    /// Which lines of the joined WGSL each file holds, since errors number lines in the join.
    fn lines(&self) -> String {
        let mut out = String::from("lines:");
        let mut first = 1;
        for source in &self.sources {
            let text = match source {
                Source::File(shader) => std::fs::read_to_string(shader.path).unwrap_or_default(),
                Source::Text(text) => text.clone(),
            };
            let name = match source {
                Source::File(shader) => shader.path.rsplit(['/', '\\']).next().unwrap_or(shader.path),
                Source::Text(_) => "(generated)",
            };
            // A file without a final newline shares its last line with the next.
            let span = text.lines().count();
            if span > 0 {
                let _ = write!(out, " {first}-{} {name};", first + span - 1);
            }
            first += text.matches('\n').count();
        }
        out
    }
}

impl<P> Deref for Hot<P> {
    type Target = P;
    fn deref(&self) -> &P {
        &self.pipeline
    }
}

/// When a file was last written, and its length, which catches an edit inside a coarse file
/// system's timestamp resolution unless it keeps the length.
fn modified(source: &Source) -> Option<(SystemTime, u64)> {
    match source {
        Source::File(shader) => {
            let meta = std::fs::metadata(shader.path).ok()?;
            Some((meta.modified().ok()?, meta.len()))
        }
        Source::Text(_) => None,
    }
}

fn read(sources: &[Source]) -> Result<String, String> {
    let mut out = String::new();
    for source in sources {
        match source {
            Source::File(shader) => {
                let text = std::fs::read_to_string(shader.path)
                    .map_err(|error| format!("can't read {}: {error}", shader.path))?;
                out.push_str(&text);
            }
            Source::Text(text) => out.push_str(text),
        }
    }
    Ok(out)
}

/// Builds inside error scopes, so a bad shader is an `Err` instead of the device's uncaptured-error
/// handler. Scopes pop innermost first.
fn checked<P>(gpu: &Gpu, build: &Build<P>, source: &str) -> Result<P, String> {
    let internal = gpu.device.push_error_scope(wgpu::ErrorFilter::Internal);
    let validation = gpu.device.push_error_scope(wgpu::ErrorFilter::Validation);
    let pipeline = build(gpu, source);
    let validation = pollster::block_on(validation.pop());
    let internal = pollster::block_on(internal.pop());
    match validation.or(internal) {
        Some(error) => Err(error.to_string()),
        None => Ok(pipeline),
    }
}
