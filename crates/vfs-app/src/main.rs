//! VectorFS desktop shell: owns the window, the event loop and the render device.
//! `--smoke` renders one frame offscreen and exits, for CI machines without a display.

use std::sync::Arc;

use anyhow::Result;
use vfs_render::{Gpu, Presenter};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::{Window, WindowId};

fn main() -> Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    if std::env::args().any(|arg| arg == "--smoke") {
        println!("Smoke frame rendered on {}", vfs_render::smoke_test()?);
        return Ok(());
    }
    let event_loop = EventLoop::new()?;
    event_loop.set_control_flow(ControlFlow::Poll);
    let mut shell = Shell::default();
    event_loop.run_app(&mut shell)?;
    shell.error.map_or(Ok(()), Err)
}

#[derive(Default)]
struct Shell {
    window: Option<Arc<Window>>,
    gpu: Option<Gpu>,
    presenter: Option<Presenter>,
    error: Option<anyhow::Error>,
}

impl Shell {
    fn open(&mut self, event_loop: &ActiveEventLoop) -> Result<()> {
        let attributes = Window::default_attributes()
            .with_title("VectorFS")
            .with_inner_size(LogicalSize::new(1440.0, 900.0));
        let window = Arc::new(event_loop.create_window(attributes)?);
        let size = window.inner_size();
        let (gpu, presenter) = Gpu::for_window(window.clone(), size.width, size.height)?;
        window.request_redraw();
        self.window = Some(window);
        self.gpu = Some(gpu);
        self.presenter = Some(presenter);
        Ok(())
    }

    fn fail(&mut self, event_loop: &ActiveEventLoop, error: anyhow::Error) {
        log::error!("{error:#}");
        self.error = Some(error);
        event_loop.exit();
    }
}

impl ApplicationHandler for Shell {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_none()
            && let Err(error) = self.open(event_loop)
        {
            self.fail(event_loop, error);
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        let (Some(window), Some(gpu), Some(presenter)) = (&self.window, &self.gpu, &mut self.presenter)
        else {
            return;
        };
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => presenter.resize(gpu, size.width, size.height),
            WindowEvent::RedrawRequested => {
                if let Err(error) = presenter.render(gpu) {
                    self.fail(event_loop, error);
                    return;
                }
                window.request_redraw();
            }
            _ => {}
        }
    }
}
