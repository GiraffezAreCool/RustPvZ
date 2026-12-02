/*
Hello it is GiraffezAreCool. This is my attempt to make PvZ in rust and Vulkan
This is mt first time using rust and vulkan so please help
Why am i doing this you may ask? cause i'd be fun idk.

NO GEN AI well i think i cant check all the code snippits i use for ai.

uhhh yea


i should really orginise my code in proper files
*/

mod renderer;
use renderer::Engine;
use winit;
use winit::application::ApplicationHandler;

struct App {
    engine: Option<Engine>,
    instant: std::time::Instant,
    camera: renderer::Camera,
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &winit::event_loop::ActiveEventLoop) {
        self.engine = Some(Engine::new(event_loop).unwrap())
    }

    fn window_event(
        &mut self,
        event_loop: &winit::event_loop::ActiveEventLoop,
        window_id: winit::window::WindowId,
        event: winit::event::WindowEvent,
    ) {
        //println!("{:?}", event);
        if let Some(engine) = self.engine.as_mut() {
            engine.window_event(event_loop, window_id, event, self.instant, &mut self.camera);
        }
    }

    fn about_to_wait(&mut self, event_loop: &winit::event_loop::ActiveEventLoop) {
        if let Some(engine) = self.engine.as_mut() {
            engine.request_redraw();
        }
    }
}

fn main() {
    let camera = renderer::Camera::new(-1.0, 1.0, -1.0, 1.0, 100.0, 0.1).unwrap();

    let mut app = App {
        engine: None,
        instant: std::time::Instant::now(),
        camera,
    };

    let event_loop = winit::event_loop::EventLoop::new().unwrap();
    event_loop.run_app(&mut app).unwrap();
}
