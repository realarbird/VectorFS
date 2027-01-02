//! The airport's mesh, built off the render thread (docs/design/m8-airport-build.md).
//!
//! [`Rebuilds::step`] runs in the pass's `prepare`, once a frame. When the controller's
//! generation moves, it hands the inputs to a worker thread and goes on drawing what it drew.
//! When the worker's mesh for the current generation comes back, it's uploaded. A newer request
//! replaces one still waiting, so the worker builds only the newest, and a result for an older
//! generation is dropped. That's the window's way (`set_build_in_background`). Otherwise, as the
//! headless tools and tests have it, the mesh is built inline, as it always was, so their shots
//! depend on no thread's timing.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};

use vfs_core::types::TerrainSampler;
use vfs_world::airports::Airport;

use crate::AirportController;
use crate::geometry::{Geometry, TaxiwayPlan};

/// What a mesh is built from: copied out of the controller, so its lock isn't held while the
/// terrain is sampled.
pub(crate) struct Inputs {
    pub(crate) airport: Airport,
    pub(crate) approach: Option<String>,
    pub(crate) surface: Arc<dyn TerrainSampler>,
    pub(crate) taxiways: Arc<TaxiwayPlan>,
}

impl Inputs {
    /// The mesh, on whichever thread calls it.
    pub(crate) fn build(&self) -> Geometry {
        Geometry::build_with(&self.airport, self.approach.as_deref(), self.surface.as_ref(), &self.taxiways)
    }
}

/// A build's outcome: its mesh, or what its panic said.
pub(crate) enum Built {
    Mesh(Geometry),
    Failed(String),
}

/// What `prepare` does with the mesh this frame.
pub(crate) enum Step {
    /// Go on drawing what's drawn.
    Keep,
    /// Draw nothing: there's no airport, or no surface to lay it on.
    Clear,
    /// Upload this mesh, the current generation's, in place of what's drawn.
    /// When `immediate` is `false`, `AirportPass` uploads it in parts and calls
    /// `AirportController::mark_shown(generation)` once the final chunk lands.
    Upload { generation: u64, mesh: Box<Geometry>, immediate: bool },
}

/// The pass's side of the rebuilds: what it last asked for, and the worker, started the first
/// time a mesh is built off the render thread.
#[derive(Default)]
pub(crate) struct Rebuilds {
    builder: Option<Builder>,
    /// The generation last asked for (built inline, sent to the worker, or cleared).
    requested: Option<u64>,
    /// A failed build has been logged.
    logged: bool,
}

impl Rebuilds {
    /// The generation last asked for (built inline, sent to the worker, or cleared).
    pub(crate) fn requested(&self) -> Option<u64> {
        self.requested
    }

    /// Once a frame: the controller's generation, asked for once, and the mesh to draw.
    pub(crate) fn step(&mut self, controller: &AirportController) -> Step {
        let (generation, wait, inputs) = {
            let state = controller.lock();
            let inputs = (self.requested != Some(state.generation)).then(|| state.inputs());
            (state.generation, !state.build_in_background, inputs)
        };
        if let Some(inputs) = inputs {
            self.requested = Some(generation);
            match inputs {
                None => {
                    controller.mark_shown(generation);
                    return Step::Clear;
                }
                Some(inputs) if wait => {
                    controller.mark_shown(generation);
                    return Step::Upload { generation, mesh: Box::new(inputs.build()), immediate: true };
                }
                Some(inputs) => self.builder.get_or_insert_with(Builder::new).request(generation, inputs),
            }
        }
        let Some((built, mesh)) = self.builder.as_ref().and_then(Builder::newest) else {
            return Step::Keep;
        };
        if built != generation {
            return Step::Keep;
        }
        match mesh {
            Built::Mesh(mesh) => Step::Upload { generation, mesh: Box::new(mesh), immediate: false },
            Built::Failed(reason) => {
                if !std::mem::replace(&mut self.logged, true) {
                    log::warn!("the airport's mesh couldn't be built: {reason}; the last one stays");
                }
                Step::Keep
            }
        }
    }

    /// The worker's own state, for the tests.
    #[cfg(test)]
    pub(crate) fn builder(&self) -> Option<&Builder> {
        self.builder.as_ref()
    }
}

/// The request slot the worker takes from: the newest request replaces any still waiting.
#[derive(Default)]
struct Slot {
    request: Option<(u64, Inputs)>,
    stop: bool,
}

#[derive(Default)]
struct Shared {
    slot: Mutex<Slot>,
    wake: Condvar,
    /// The generations the worker has started to build, in order, and finished building.
    #[cfg(test)]
    started: Mutex<Vec<u64>>,
    #[cfg(test)]
    finished: Mutex<Vec<u64>>,
    /// The worker has returned.
    #[cfg(test)]
    ended: std::sync::atomic::AtomicBool,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// One worker thread and its two ends: the request slot and the results.
pub(crate) struct Builder {
    shared: Arc<Shared>,
    results: Receiver<(u64, Built)>,
}

impl Builder {
    pub(crate) fn new() -> Self {
        let shared = Arc::new(Shared::default());
        let (send, results) = channel();
        let worker = Arc::clone(&shared);
        std::thread::Builder::new()
            .name("airport build".into())
            .spawn(move || work(&worker, &send))
            .expect("the airport build thread starts");
        Self { shared, results }
    }

    /// Builds `inputs` as `generation`'s mesh next, in place of any request still waiting.
    pub(crate) fn request(&self, generation: u64, inputs: Inputs) {
        lock(&self.shared.slot).request = Some((generation, inputs));
        self.shared.wake.notify_one();
    }

    /// The newest result that has come back since the last call, without waiting. Older ones
    /// are dropped.
    pub(crate) fn newest(&self) -> Option<(u64, Built)> {
        let mut newest = None;
        loop {
            match self.results.try_recv() {
                Ok(result) => newest = Some(result),
                Err(TryRecvError::Empty | TryRecvError::Disconnected) => return newest,
            }
        }
    }

    #[cfg(test)]
    pub(crate) fn started(&self) -> Vec<u64> {
        lock(&self.shared.started).clone()
    }

    #[cfg(test)]
    pub(crate) fn finished(&self) -> Vec<u64> {
        lock(&self.shared.finished).clone()
    }

    #[cfg(test)]
    pub(crate) fn ended(&self) -> Arc<dyn Fn() -> bool + Send + Sync> {
        let shared = Arc::clone(&self.shared);
        Arc::new(move || shared.ended.load(std::sync::atomic::Ordering::SeqCst))
    }
}

/// The worker isn't joined: a build in progress finishes on its own and goes nowhere.
impl Drop for Builder {
    fn drop(&mut self) {
        let mut slot = lock(&self.shared.slot);
        slot.stop = true;
        slot.request = None;
        drop(slot);
        self.shared.wake.notify_one();
    }
}

fn work(shared: &Shared, results: &Sender<(u64, Built)>) {
    loop {
        let (generation, inputs) = {
            let mut slot = lock(&shared.slot);
            loop {
                if slot.stop {
                    #[cfg(test)]
                    shared.ended.store(true, std::sync::atomic::Ordering::SeqCst);
                    return;
                }
                if let Some(request) = slot.request.take() {
                    break request;
                }
                slot = shared.wake.wait(slot).unwrap_or_else(|poisoned| poisoned.into_inner());
            }
        };
        #[cfg(test)]
        lock(&shared.started).push(generation);
        let built = catch_unwind(AssertUnwindSafe(|| inputs.build()))
            .map_or_else(|panic| Built::Failed(panic_message(panic.as_ref())), Built::Mesh);
        // The inputs go before the result is sent, so a surface isn't kept alive by a build
        // nobody waits for.
        drop(inputs);
        #[cfg(test)]
        lock(&shared.finished).push(generation);
        if results.send((generation, built)).is_err() {
            #[cfg(test)]
            shared.ended.store(true, std::sync::atomic::Ordering::SeqCst);
            return;
        }
    }
}

fn panic_message(payload: &(dyn std::any::Any + Send)) -> String {
    if let Some(text) = payload.downcast_ref::<&str>() {
        (*text).to_owned()
    } else if let Some(text) = payload.downcast_ref::<String>() {
        text.clone()
    } else {
        "a panic with no message".to_owned()
    }
}

#[cfg(test)]
mod tests {
    //! Gates 1 to 6 and 8 of docs/design/m8-airport-build.md, without a GPU: [`Rebuilds::step`]
    //! is what `prepare` does before it uploads.
    use super::*;
    use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
    use std::time::{Duration, Instant};
    use vfs_core::types::{TerrainQuality, TerrainSample, TerrainSurface};
    use vfs_world::airports::find_airport;

    /// Flat ground 1,950 m up. While `hold` is set, each sample sleeps 2 ms first, so a build
    /// takes as long as the test holds it. Each surface holds its own content under any box,
    /// so setting a new one always moves the generation.
    #[derive(Debug)]
    struct Ground {
        hold: Arc<AtomicBool>,
        calls: AtomicUsize,
        content: u64,
        panics: bool,
    }

    static CONTENT: AtomicU64 = AtomicU64::new(1);

    fn ground(hold: &Arc<AtomicBool>) -> Arc<Ground> {
        Arc::new(Ground {
            hold: Arc::clone(hold),
            calls: AtomicUsize::new(0),
            content: CONTENT.fetch_add(1, Ordering::SeqCst),
            panics: false,
        })
    }

    impl TerrainSampler for Ground {
        fn sample(&self, _lat: f64, _lon: f64) -> TerrainSample {
            assert!(!self.panics, "this ground panics");
            if self.hold.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(2));
            }
            self.calls.fetch_add(1, Ordering::SeqCst);
            TerrainSample {
                height_ellipsoid: 1_950.0,
                height_msl: 1_950.0,
                normal: [0.0, 0.0, 1.0],
                friction: 0.42,
                surface: TerrainSurface::Grass,
                quality: TerrainQuality::Dem,
                tile_key: String::new(),
                patch_hash: String::new(),
            }
        }
        fn geoid(&self, _lat: f64, _lon: f64) -> f64 {
            0.0
        }
        fn ready(&self, _lat: f64, _lon: f64) -> bool {
            true
        }
        fn content_over(&self, _bounds: [f64; 4]) -> Option<u64> {
            Some(self.content)
        }
    }

    /// KJAC, approaching 19, built on the worker.
    fn kjac(hold: &Arc<AtomicBool>) -> (AirportController, Rebuilds) {
        let controller = AirportController::default();
        controller.set_build_in_background(true);
        controller.set_airport(Some(find_airport("KJAC").unwrap()), Some("19".into()));
        controller.set_surface(ground(hold));
        (controller, Rebuilds::default())
    }

    fn generation(controller: &AirportController) -> u64 {
        controller.lock().generation
    }

    fn shown(controller: &AirportController) -> Option<u64> {
        controller.lock().shown
    }

    /// Steps until a mesh is uploaded, at most `limit`, counting what else came back.
    fn until_upload(controller: &AirportController, rebuilds: &mut Rebuilds, limit: Duration) -> Geometry {
        let started = Instant::now();
        loop {
            match rebuilds.step(controller) {
                Step::Upload { generation, mesh, immediate } => {
                    if !immediate {
                        controller.mark_shown(generation);
                    }
                    return *mesh;
                }
                Step::Clear => panic!("cleared while waiting for a mesh"),
                Step::Keep => {}
            }
            assert!(started.elapsed() < limit, "no mesh after {limit:?}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// A mesh as bytes: the vertices and indices as laid out for the GPU, and the anchor, the
    /// lights and the floods by their `Debug` text, which writes every float so it reads back
    /// to the same bits.
    fn bytes(mesh: &Geometry) -> (Vec<u8>, Vec<u8>, String) {
        (
            bytemuck::cast_slice(&mesh.vertices).to_vec(),
            bytemuck::cast_slice(&mesh.indices).to_vec(),
            format!("{:?} {:?} {:?}", mesh.anchor.to_array().map(f64::to_bits), mesh.lights, mesh.floods),
        )
    }

    /// Gate 1: the worker builds the same mesh as the render thread, for KJAC's bake and for
    /// KJAC's layout generated from the fixture tiles.
    #[test]
    fn gate_1_the_worker_builds_the_same_mesh() {
        let hold = Arc::new(AtomicBool::new(false));
        let airport = find_airport("KJAC").unwrap();
        let layout = vfs_world::pavement::PavementLayout::for_airport(&airport).unwrap().unwrap();
        for (what, plan) in [
            ("the bake", None),
            ("a generated layout", Some(TaxiwayPlan::generated(&airport, &layout, true))),
        ] {
            let (controller, mut rebuilds) = kjac(&hold);
            if let Some(plan) = plan {
                controller.set_taxiways("KJAC", plan);
            }
            let inline = controller.lock().inputs().unwrap().build();
            assert!(!inline.indices.is_empty() && !inline.lights.is_empty(), "{what}: an empty mesh");
            let worker = until_upload(&controller, &mut rebuilds, Duration::from_secs(60));
            assert!(bytes(&worker) == bytes(&inline), "{what}: the worker's mesh differs");
            println!(
                "gate 1, {what}: {} vertices, {} indices, {} lights, {} floods, the same",
                inline.vertices.len(),
                inline.indices.len(),
                inline.lights.len(),
                inline.floods.len()
            );
        }
    }

    /// Gate 2: while a build takes over a second, each step returns in under 5 ms.
    #[test]
    fn gate_2_a_step_never_waits_for_a_build() {
        let hold = Arc::new(AtomicBool::new(true));
        let (controller, mut rebuilds) = kjac(&hold);
        let asked = Instant::now();
        let (mut steps, mut slowest) = (0, Duration::ZERO);
        while asked.elapsed() < Duration::from_millis(1_200) {
            let started = Instant::now();
            let step = rebuilds.step(&controller);
            slowest = slowest.max(started.elapsed());
            steps += 1;
            assert!(matches!(step, Step::Keep), "the held build came back");
            std::thread::sleep(Duration::from_millis(10));
        }
        hold.store(false, Ordering::SeqCst);
        until_upload(&controller, &mut rebuilds, Duration::from_secs(60));
        let took = asked.elapsed();
        println!("gate 2: {steps} steps during a {took:?} build, the slowest {slowest:?}");
        assert!(took > Duration::from_secs(1), "the build took {took:?}");
        assert!(slowest < Duration::from_millis(5), "a step took {slowest:?}");
    }

    /// Steps until the worker has started `count` builds.
    fn until_started(rebuilds: &mut Rebuilds, controller: &AirportController, count: usize) {
        let started = Instant::now();
        while rebuilds.builder().map_or(0, |b| b.started().len()) < count {
            assert!(matches!(rebuilds.step(controller), Step::Keep));
            assert!(started.elapsed() < Duration::from_secs(10), "the worker didn't start");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// Gate 3: with generation 1's build running, 2 and then 3 are asked for. 3 is built and 2
    /// never is; 1's result is dropped, and only 3's is uploaded.
    #[test]
    fn gate_3_the_newest_request_wins() {
        let hold = Arc::new(AtomicBool::new(true));
        let (controller, mut rebuilds) = kjac(&hold);
        let first = generation(&controller);
        until_started(&mut rebuilds, &controller, 1);
        controller.set_surface(ground(&hold));
        let second = generation(&controller);
        assert!(matches!(rebuilds.step(&controller), Step::Keep));
        controller.set_surface(ground(&hold));
        let third = generation(&controller);
        assert!(matches!(rebuilds.step(&controller), Step::Keep));
        assert!(first < second && second < third);
        hold.store(false, Ordering::SeqCst);
        let mut uploads = 0;
        let started = Instant::now();
        while rebuilds.builder().unwrap().started().len() < 2 || shown(&controller) != Some(third) {
            match rebuilds.step(&controller) {
                Step::Upload { generation, .. } => {
                    controller.mark_shown(generation);
                    uploads += 1;
                }
                Step::Clear => panic!("cleared"),
                Step::Keep => {}
            }
            assert!(started.elapsed() < Duration::from_secs(60), "3 never arrived");
            std::thread::sleep(Duration::from_millis(5));
        }
        // Anything still to come back is looked at too.
        std::thread::sleep(Duration::from_millis(200));
        if matches!(rebuilds.step(&controller), Step::Upload { .. }) {
            uploads += 1;
        }
        let built = rebuilds.builder().unwrap().started();
        println!("gate 3: asked for {first}, {second}, {third}; built {built:?}; {uploads} upload");
        assert_eq!(built, [first, third]);
        assert_eq!(uploads, 1);
        assert_eq!(shown(&controller), Some(third));
    }

    /// Gate 4: while a new mesh builds, the last one stays drawn and `built()` is false; once
    /// it's uploaded, `built()` is true.
    #[test]
    fn gate_4_the_drawn_mesh_stays_until_its_replacement() {
        let hold = Arc::new(AtomicBool::new(false));
        let (controller, mut rebuilds) = kjac(&hold);
        let first = generation(&controller);
        assert!(!controller.built());
        until_upload(&controller, &mut rebuilds, Duration::from_secs(60));
        assert!(controller.built() && shown(&controller) == Some(first));
        hold.store(true, Ordering::SeqCst);
        controller.set_surface(ground(&hold));
        let asked = Instant::now();
        while asked.elapsed() < Duration::from_millis(300) {
            assert!(matches!(rebuilds.step(&controller), Step::Keep), "the drawn mesh changed");
            assert!(!controller.built());
            assert_eq!(shown(&controller), Some(first), "the drawn mesh isn't the last one");
            std::thread::sleep(Duration::from_millis(10));
        }
        hold.store(false, Ordering::SeqCst);
        until_upload(&controller, &mut rebuilds, Duration::from_secs(60));
        assert!(controller.built() && shown(&controller) == Some(generation(&controller)));
    }

    /// Gate 5: with a build in flight, the airport going clears the mesh at the next step, and
    /// the build's result isn't uploaded when it comes back.
    #[test]
    fn gate_5_when_the_airport_goes_its_build_is_dropped() {
        let hold = Arc::new(AtomicBool::new(true));
        let (controller, mut rebuilds) = kjac(&hold);
        let first = generation(&controller);
        until_started(&mut rebuilds, &controller, 1);
        controller.set_airport(None, None);
        assert!(matches!(rebuilds.step(&controller), Step::Clear), "not cleared at once");
        assert!(controller.built(), "drawing nothing is what's asked for");
        hold.store(false, Ordering::SeqCst);
        let started = Instant::now();
        while rebuilds.builder().unwrap().finished() != [first] {
            assert!(matches!(rebuilds.step(&controller), Step::Keep), "the old airport came back");
            assert!(started.elapsed() < Duration::from_secs(60), "the build never finished");
            std::thread::sleep(Duration::from_millis(5));
        }
        // The result is sent just after; give it time to arrive, then look twice more.
        std::thread::sleep(Duration::from_millis(200));
        for _ in 0..2 {
            assert!(matches!(rebuilds.step(&controller), Step::Keep), "the old airport came back");
        }
        assert!(controller.built());
    }

    /// Gate 6: dropping the builder while a build runs returns at once, and the worker ends
    /// soon after its build does.
    #[test]
    fn gate_6_dropping_the_builder_doesnt_wait() {
        let hold = Arc::new(AtomicBool::new(true));
        let controller = AirportController::default();
        controller.set_airport(Some(find_airport("KJAC").unwrap()), Some("19".into()));
        controller.set_surface(ground(&hold));
        let builder = Builder::new();
        builder.request(1, controller.lock().inputs().unwrap());
        let started = Instant::now();
        while builder.started().is_empty() {
            assert!(started.elapsed() < Duration::from_secs(10));
            std::thread::sleep(Duration::from_millis(2));
        }
        let ended = builder.ended();
        let dropping = Instant::now();
        drop(builder);
        let dropped = dropping.elapsed();
        assert!(dropped < Duration::from_millis(50), "the drop took {dropped:?}");
        assert!(!ended(), "the build was cut short");
        hold.store(false, Ordering::SeqCst);
        let released = Instant::now();
        while !ended() {
            assert!(released.elapsed() < Duration::from_secs(60), "the worker never ended");
            std::thread::sleep(Duration::from_millis(5));
        }
        println!("gate 6: dropped in {dropped:?}; the worker ended {:?} after release", released.elapsed());
    }

    /// Gate 8: by default a step builds the mesh before it returns, as `prepare` always did, and
    /// starts no worker; the same generation isn't built twice.
    #[test]
    fn gate_8_by_default_the_mesh_is_built_before_the_frame() {
        let hold = Arc::new(AtomicBool::new(false));
        let controller = AirportController::default();
        controller.set_airport(Some(find_airport("KJAC").unwrap()), Some("19".into()));
        let surface = ground(&hold);
        controller.set_surface(surface.clone());
        let mut rebuilds = Rebuilds::default();
        let Step::Upload { mesh, immediate, .. } = rebuilds.step(&controller) else {
            panic!("not built at once")
        };
        assert!(immediate, "sync build was marked deferred");
        assert!(!mesh.indices.is_empty());
        let calls = surface.calls.load(Ordering::SeqCst);
        assert!(calls > 0);
        assert!(rebuilds.builder().is_none(), "a worker started");
        assert!(controller.built());
        assert!(matches!(rebuilds.step(&controller), Step::Keep));
        assert_eq!(surface.calls.load(Ordering::SeqCst), calls, "built twice");
        println!("gate 8: one build, {calls} samples, no worker");
    }

    /// A build that panics leaves the last mesh drawn, and the next generation builds again.
    #[test]
    fn a_build_that_panics_keeps_the_last_mesh() {
        let hold = Arc::new(AtomicBool::new(false));
        let (controller, mut rebuilds) = kjac(&hold);
        until_upload(&controller, &mut rebuilds, Duration::from_secs(60));
        let drawn = shown(&controller);
        controller.set_surface(Arc::new(Ground {
            hold: Arc::clone(&hold),
            calls: AtomicUsize::new(0),
            content: CONTENT.fetch_add(1, Ordering::SeqCst),
            panics: true,
        }));
        let started = Instant::now();
        while started.elapsed() < Duration::from_millis(500) {
            assert!(matches!(rebuilds.step(&controller), Step::Keep));
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(rebuilds.logged, "the failure wasn't logged");
        assert_eq!(shown(&controller), drawn);
        controller.set_surface(ground(&hold));
        until_upload(&controller, &mut rebuilds, Duration::from_secs(60));
        assert!(controller.built());
    }
}
