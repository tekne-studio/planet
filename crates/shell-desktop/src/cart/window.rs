//! A cartridge in a window, over softbuffer: the keyboard is its buttons,
//! the updates by the emulator's clock, the screen scaled by whole pixels.
//! No sound yet: the runner lets the oldest tones go.
//!
//! The keys are a cabinet's, the console's own (`client::Pad::keyed`);
//! the key that leaves a game, by the core's bindings, closes the window.
//! With Command or Control held a key is not the game's, as in the world:
//! the system's chords stay the system's.

use std::num::NonZeroU32;
use std::rc::Rc;
use std::time::{Duration, Instant};

use arcade::{HEIGHT, TICKS, WIDTH};
use arcade_host::Emulator;
use client::{Key, Pad, keys};

use crate::window::held;
use softbuffer::{Context, Surface};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, KeyEvent, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{ModifiersState, PhysicalKey};
use winit::window::{Window, WindowId};

const BORDER: u32 = 0x0010_1014;
/// The cart's name on the emulator's shelf: the window's only one.
const CART: u32 = 1;

pub fn run(
    mut emulator: Emulator,
    file: &[u8],
    seed: u32,
    title: String,
    scale: u32,
) -> Result<(), String> {
    let began = Instant::now();
    emulator
        .open(CART, file, seed, 0.0, false)
        .map_err(|e| e.to_string())?;
    let rgba = emulator
        .rgba(CART)
        .map_err(|e| e.to_string())?
        .ok_or("the cart is not on the shelf")?;
    let event_loop = EventLoop::new().map_err(|e| e.to_string())?;
    let mut app = App {
        emulator,
        began,
        title,
        scale,
        stage: None,
        keys: Keys::default(),
        next: Instant::now(),
        rgba,
        failure: None,
    };
    event_loop.run_app(&mut app).map_err(|e| e.to_string())?;
    app.failure.map_or(Ok(()), Err)
}

struct App {
    emulator: Emulator,
    /// The emulator's clock starts here.
    began: Instant,
    title: String,
    scale: u32,
    stage: Option<Stage>,
    keys: Keys,
    /// When the next frame is due.
    next: Instant,
    rgba: Vec<u8>,
    failure: Option<String>,
}

struct Stage {
    window: Rc<Window>,
    surface: Surface<Rc<Window>, Rc<Window>>,
    size: [u32; 2],
}

impl App {
    /// The updates due by the emulator's clock, then the screen drawn.
    fn frame(&mut self) -> Result<(), String> {
        let now = Instant::now();
        self.next = now + Duration::from_secs(1) / TICKS;
        let emulator = &mut self.emulator;
        let broken = |e: arcade_host::Broken| e.to_string();
        emulator
            .press(CART, self.keys.pad().buttons())
            .map_err(broken)?;
        let ms = now.duration_since(self.began).as_secs_f64() * 1000.0;
        if emulator.tick(ms).map_err(broken)?.contains(&CART) {
            // An update ran: a tap reached it.
            self.keys.tapped = Pad::NONE;
            if let Some(rgba) = emulator.rgba(CART).map_err(broken)? {
                self.rgba = rgba;
            }
        }
        let Some(stage) = &mut self.stage else {
            return Ok(());
        };
        let size = stage.window.inner_size();
        let (Some(w), Some(h)) = (NonZeroU32::new(size.width), NonZeroU32::new(size.height)) else {
            return Ok(());
        };
        if stage.size != [size.width, size.height] {
            stage.surface.resize(w, h).map_err(|e| e.to_string())?;
            stage.size = [size.width, size.height];
        }
        let mut buffer = stage.surface.buffer_mut().map_err(|e| e.to_string())?;
        draw(&mut buffer, stage.size, &self.rgba);
        buffer.present().map_err(|e| e.to_string())
    }
}

/// The keyboard as the cartridge's buttons.
#[derive(Default)]
struct Keys {
    /// The keys held, by the names the web gives them.
    held: Vec<String>,
    /// What the keys that went down since the last update press: a tap
    /// between two updates still reaches the game.
    tapped: Pad,
    /// What winit says is held of the modifiers.
    modifiers: ModifiersState,
}

impl Keys {
    /// `code` going down or up. A key let go is let go whatever is held
    /// with it, so one let go under Control holds no button on.
    fn key(&mut self, code: String, down: bool) {
        let pad = Pad::keyed(&code);
        if !down {
            self.held.retain(|held| *held != code);
        } else if pad != Pad::NONE && !held(self.modifiers).chord().command {
            if !self.held.contains(&code) {
                self.held.push(code);
            }
            self.tapped = self.tapped | pad;
        }
    }

    /// What the keys press: those held, and those tapped since the last
    /// update.
    fn pad(&self) -> Pad {
        let held = self.held.iter().map(|code| Pad::keyed(code));
        held.fold(self.tapped, |pad, held| pad | held)
    }
}

/// The screen, as large as whole pixels fit, centred on a border.
fn draw(buffer: &mut [u32], [width, height]: [u32; 2], rgba: &[u8]) {
    let (w, h) = (WIDTH, HEIGHT);
    let scale = (width / w).min(height / h).max(1);
    let (x0, y0) = (
        width.saturating_sub(w * scale) / 2,
        height.saturating_sub(h * scale) / 2,
    );
    buffer.fill(BORDER);
    for y in 0..(h * scale).min(height) {
        let row = (y / scale * w) as usize;
        let out = ((y0 + y) * width + x0) as usize;
        for x in 0..(w * scale).min(width - x0) {
            let at = (row + (x / scale) as usize) * 4;
            let [r, g, b] = [rgba[at], rgba[at + 1], rgba[at + 2]].map(u32::from);
            buffer[out + x as usize] = r << 16 | g << 8 | b;
        }
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.stage.is_some() {
            return;
        }
        let side = |scale: u32| LogicalSize::new(WIDTH * scale, HEIGHT * scale);
        let attributes = Window::default_attributes()
            .with_title(&self.title)
            .with_inner_size(side(self.scale))
            .with_min_inner_size(side(1));
        let made = event_loop
            .create_window(attributes)
            .map_err(|e| e.to_string())
            .and_then(|window| {
                let window = Rc::new(window);
                let context = Context::new(window.clone()).map_err(|e| e.to_string())?;
                let surface = Surface::new(&context, window.clone()).map_err(|e| e.to_string())?;
                Ok(Stage {
                    window,
                    surface,
                    size: [0, 0],
                })
            });
        match made {
            Ok(stage) => {
                self.next = Instant::now();
                stage.window.request_redraw();
                self.stage = Some(stage);
            }
            Err(message) => {
                self.failure = Some(message);
                event_loop.exit();
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Focused(false) => self.keys = Keys::default(),
            WindowEvent::ModifiersChanged(modifiers) => self.keys.modifiers = modifiers.state(),
            WindowEvent::KeyboardInput {
                event:
                    KeyEvent {
                        physical_key: PhysicalKey::Code(key),
                        state,
                        repeat: false,
                        ..
                    },
                ..
            } => {
                // winit names its key codes as the web does: `KeyB`, `Enter`.
                let code = format!("{key:?}");
                if keys::binding(&code) == Some(Key::Leave) {
                    event_loop.exit();
                } else {
                    self.keys.key(code, state == ElementState::Pressed);
                }
            }
            WindowEvent::RedrawRequested => {
                if let Err(message) = self.frame() {
                    self.failure = Some(message);
                    event_loop.exit();
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if let Some(stage) = &self.stage {
            if Instant::now() >= self.next {
                stage.window.request_redraw();
            }
        }
        event_loop.set_control_flow(ControlFlow::WaitUntil(self.next));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_with_command_or_control_held_is_not_the_games() {
        let start = Pad::START.keys().next().expect("a key starts");
        for modifiers in [ModifiersState::SUPER, ModifiersState::CONTROL] {
            let mut keys = Keys {
                modifiers,
                ..Keys::default()
            };
            keys.key(start.to_owned(), true);
            assert_eq!(keys.pad(), Pad::NONE, "{modifiers:?}");
        }
        let mut keys = Keys::default();
        keys.key(start.to_owned(), true);
        assert_eq!(keys.pad(), Pad::START);
        // Let go under Control, it holds no button on.
        keys.modifiers = ModifiersState::CONTROL;
        keys.key(start.to_owned(), false);
        keys.tapped = Pad::NONE;
        assert_eq!(keys.pad(), Pad::NONE);
    }
}
