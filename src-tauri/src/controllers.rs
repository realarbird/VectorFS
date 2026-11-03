//! Polls gilrs on a dedicated thread and emits pads in Web Gamepad API layout.

use gilrs::{Axis, Button, Gamepad, GamepadId, Gilrs};
use serde::Serialize;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;
use tauri::{AppHandle, Emitter};

const EVENT: &str = "vectorfs://controller";
const POLL_INTERVAL: Duration = Duration::from_millis(8);

/// Index order matches the standard Gamepad mapping read by InputManager.
const BUTTONS: [Button; 17] = [
    Button::South,
    Button::East,
    Button::West,
    Button::North,
    Button::LeftTrigger,
    Button::RightTrigger,
    Button::LeftTrigger2,
    Button::RightTrigger2,
    Button::Select,
    Button::Start,
    Button::LeftThumb,
    Button::RightThumb,
    Button::DPadUp,
    Button::DPadDown,
    Button::DPadLeft,
    Button::DPadRight,
    Button::Mode,
];

#[derive(Clone, PartialEq, Serialize)]
struct ButtonValue {
    value: f32,
}

#[derive(Clone, PartialEq, Serialize)]
struct Pad {
    id: String,
    axes: Vec<f32>,
    buttons: Vec<ButtonValue>,
    connected: bool,
}

struct Worker {
    stop: Arc<AtomicBool>,
    resync: Arc<AtomicBool>,
    thread: JoinHandle<()>,
}

#[derive(Default)]
pub struct Controllers {
    worker: Mutex<Option<Worker>>,
}

fn read_pad(id: GamepadId, gamepad: &Gamepad<'_>) -> Pad {
    let button = |button: Button| ButtonValue {
        value: gamepad.button_data(button).map_or(0.0, |data| data.value()),
    };
    Pad {
        id: format!("{} ({id})", gamepad.name()),
        // gilrs reports up as positive; the Gamepad API reports it as negative.
        axes: vec![
            gamepad.value(Axis::LeftStickX),
            -gamepad.value(Axis::LeftStickY),
            gamepad.value(Axis::RightStickX),
            -gamepad.value(Axis::RightStickY),
            gamepad.value(Axis::LeftZ),
            gamepad.value(Axis::RightZ),
        ],
        buttons: BUTTONS.iter().copied().map(button).collect(),
        connected: true,
    }
}

fn poll(app: AppHandle, mut gilrs: Gilrs, stop: Arc<AtomicBool>, resync: Arc<AtomicBool>) {
    let mut previous: HashMap<GamepadId, Pad> = HashMap::new();
    while !stop.load(Ordering::Relaxed) {
        while gilrs.next_event().is_some() {}
        let mut current = HashMap::new();
        for (id, gamepad) in gilrs.gamepads() {
            current.insert(id, read_pad(id, &gamepad));
        }
        let disconnected: Vec<Pad> = previous
            .iter()
            .filter(|(id, _)| !current.contains_key(*id))
            .map(|(_, pad)| Pad {
                connected: false,
                ..pad.clone()
            })
            .collect();
        // A disconnect clears the single pad InputManager holds, so remaining pads are re-sent after it.
        let resend = resync.swap(false, Ordering::Relaxed) || !disconnected.is_empty();
        for pad in disconnected {
            let _ = app.emit(EVENT, pad);
        }
        for (id, pad) in &current {
            if resend || previous.get(id) != Some(pad) {
                let _ = app.emit(EVENT, pad);
            }
        }
        previous = current;
        std::thread::sleep(POLL_INTERVAL);
    }
}

/// Idempotent; a reloaded page calling it again receives the current state of every pad.
#[tauri::command]
pub fn start_controllers(
    app: AppHandle,
    controllers: tauri::State<'_, Controllers>,
) -> Result<(), String> {
    let mut slot = controllers
        .worker
        .lock()
        .map_err(|_| "Controller state unavailable".to_string())?;
    if let Some(worker) = slot.as_ref() {
        if !worker.thread.is_finished() {
            worker.resync.store(true, Ordering::Relaxed);
            return Ok(());
        }
    }
    let stop = Arc::new(AtomicBool::new(false));
    let resync = Arc::new(AtomicBool::new(false));
    let (ready_sender, ready) = mpsc::channel();
    let thread = {
        let (stop, resync) = (stop.clone(), resync.clone());
        // Gilrs is not Send, so it has to be created on the polling thread.
        std::thread::Builder::new()
            .name("vectorfs-controllers".to_string())
            .spawn(move || match Gilrs::new() {
                Ok(gilrs) => {
                    let _ = ready_sender.send(Ok(()));
                    poll(app, gilrs, stop, resync);
                }
                Err(error) => {
                    let _ = ready_sender.send(Err(error.to_string()));
                }
            })
            .map_err(|error| error.to_string())?
    };
    ready
        .recv()
        .map_err(|_| "Controller thread stopped during start".to_string())??;
    *slot = Some(Worker {
        stop,
        resync,
        thread,
    });
    Ok(())
}

#[tauri::command]
pub fn stop_controllers(controllers: tauri::State<'_, Controllers>) -> Result<(), String> {
    let worker = controllers
        .worker
        .lock()
        .map_err(|_| "Controller state unavailable".to_string())?
        .take();
    if let Some(worker) = worker {
        worker.stop.store(true, Ordering::Relaxed);
        worker
            .thread
            .join()
            .map_err(|_| "Controller thread panicked".to_string())?;
    }
    Ok(())
}
