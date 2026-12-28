//! The windowed explorer.

use std::sync::Arc;
use std::time::Instant;

use client::{Chord, Client, Command, Event, Field, Input, Key, Tap, WHEEL_PT_A_LINE, keys};

use crate::assets;
use render::{Gpu, Renderer, View, surface_configuration, wgpu};
use winit::application::ApplicationHandler;
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::event::{
    DeviceEvent, DeviceId, ElementState, MouseButton, MouseScrollDelta, WindowEvent,
};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{KeyCode, ModifiersState, PhysicalKey};
use winit::window::{CursorGrabMode, Window, WindowId};
use worldgen::{Recipe, format_seed};

pub fn run(
    recipe: Recipe,
    field: Option<Field>,
    avatar: Option<String>,
    at: Option<String>,
) -> Result<(), String> {
    let mut client = match field {
        Some(field) => Client::with_field(recipe, field),
        None => Client::new(recipe),
    }
    .map_err(|e| e.to_string())?;
    client.lend_timer(crate::flora::now_ms);
    for plugin in plugins_client::all() {
        client.plug(plugin);
    }
    if let Some(place) = &at {
        client.go_to(place).map_err(|e| format!("--at {e}"))?;
    }
    let since_epoch = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    client.add_entropy(since_epoch.map_or(0, |elapsed| elapsed.as_nanos() as u64));
    assets::wear(&mut client, avatar.as_deref());
    let event_loop = EventLoop::new().map_err(|e| e.to_string())?;
    let mut app = App {
        client,
        input: Input::default(),
        modifiers: ModifiersState::empty(),
        stage: None,
        failure: None,
    };
    event_loop.run_app(&mut app).map_err(|e| e.to_string())?;
    app.failure.map_or(Ok(()), Err)
}

struct App {
    client: Client,
    input: Input,
    /// Held modifiers, for the keys that take one: undo and redo.
    modifiers: ModifiersState,
    /// Exists between `resumed` and exit.
    stage: Option<Stage>,
    failure: Option<String>,
}

/// The window and everything that draws into it.
struct Stage {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    gpu: Gpu,
    renderer: Renderer,
    panel: ui_native::Panel,
    /// The pictures that move, playing into the renderer.
    playing: crate::moving::Playing,
    /// The cabinets' games, run on a thread into the renderer.
    carts: crate::carts::Carts,
    last_frame: Instant,
    /// The pointer is captured and steers the camera.
    looking: bool,
    /// Where the pointer was when the right button went down, while it is
    /// down: let go there, it was a tap.
    right_down: Option<Option<[f32; 2]>>,
    /// The left button gone down on the view while the controls are lent,
    /// while it is down: let go still, it clicks; moved, it drags.
    left_down: Option<Tap>,
}

impl Stage {
    fn new(event_loop: &ActiveEventLoop) -> Result<Stage, String> {
        let attributes = Window::default_attributes()
            .with_title("planet")
            .with_inner_size(PhysicalSize::new(1280, 720));
        let window = Arc::new(
            event_loop
                .create_window(attributes)
                .map_err(|e| e.to_string())?,
        );
        let instance = wgpu::Instance::default();
        let surface = instance
            .create_surface(window.clone())
            .map_err(|e| e.to_string())?;
        let gpu = pollster::block_on(Gpu::new(&instance, Some(&surface)))?;

        let size = window.inner_size();
        let config = surface_configuration(&surface, &gpu.adapter, size.width, size.height);
        surface.configure(&gpu.device, &config);
        let renderer = Renderer::new(&gpu, config.format);
        let panel = ui_native::Panel::new(&gpu.device, config.format, &window);
        Ok(Stage {
            window,
            surface,
            config,
            gpu,
            renderer,
            panel,
            playing: crate::moving::Playing::default(),
            carts: crate::carts::Carts::default(),
            last_frame: Instant::now(),
            looking: false,
            right_down: None,
            left_down: None,
        })
    }

    fn resize(&mut self, size: PhysicalSize<u32>) {
        self.config.width = size.width.max(1);
        self.config.height = size.height.max(1);
        self.surface.configure(&self.gpu.device, &self.config);
    }

    fn set_looking(&mut self, looking: bool) {
        if looking {
            // Locked where the platform has it (macOS, Wayland), confined elsewhere.
            let grabbed = self
                .window
                .set_cursor_grab(CursorGrabMode::Locked)
                .or_else(|_| self.window.set_cursor_grab(CursorGrabMode::Confined));
            if grabbed.is_err() {
                return;
            }
        } else {
            let _ = self.window.set_cursor_grab(CursorGrabMode::None);
        }
        self.window.set_cursor_visible(!looking);
        self.looking = looking;
        if looking {
            self.panel.pointer_gone();
        }
    }

    /// The view's size in points, as the window's scale factor makes its
    /// pixels: what a tap's slop and a wheel's lines are counted in, as
    /// a browser counts them.
    fn points(&self) -> [f64; 2] {
        let size = self
            .window
            .inner_size()
            .to_logical::<f64>(self.window.scale_factor());
        [size.width.max(1.0), size.height.max(1.0)]
    }

    /// Lets a captured pointer go where it aimed, the middle of the view,
    /// so a click before the mouse moves lands where the eye was. Where the
    /// platform cannot put it there, it is nowhere until it moves.
    fn let_go(&mut self, input: &mut Input) {
        self.set_looking(false);
        let middle = PhysicalPosition::new(
            f64::from(self.config.width) / 2.0,
            f64::from(self.config.height) / 2.0,
        );
        if self.window.set_cursor_position(middle).is_ok() {
            input.pointer = Some([0.5, 0.5]);
        }
    }

    fn draw(&mut self, client: &mut Client, input: &mut Input) {
        let now = Instant::now();
        let dt = now.duration_since(self.last_frame).as_secs_f64();
        self.last_frame = now;

        client.set_view([self.config.width, self.config.height]);
        assets::serve(client);
        self.playing.tick(client, &self.renderer);
        self.carts.tick(client, &self.renderer);
        let frame = client.update(dt, input);
        // A tool aims with a free pointer, and the controls lent take the
        // eye: either lets a captured pointer go.
        if (client.pointing() || client.controls_lent()) && self.looking {
            self.let_go(input);
        }
        self.renderer.apply(client.drain_terrain_changes());
        self.renderer.apply_volumes(client.drain_volume_changes());
        self.renderer.apply_skinned(client.drain_skinned_changes());
        self.renderer.apply_pictures(client.drain_picture_changes());
        self.renderer.apply_models(client.drain_model_changes());
        for event in client.drain_events() {
            self.panel.event(&event);
            match event {
                // The title bar is the native HUD until there is a native UI.
                Event::Stats {
                    fps,
                    altitude_m,
                    ref place,
                    ..
                } => {
                    let seed = format_seed(client.recipe().seed);
                    self.window.set_title(&format!(
                        "planet {seed} | {place} | {altitude_m:.0} m | {fps:.0} fps"
                    ));
                }
                Event::AvatarChanged {
                    path: Some(path),
                    worn: true,
                } => log::info!("avatar: {path}"),
                Event::AvatarChanged { .. } => {}
                // One thing open at a time: a plugin taking the pointer
                // closes the settings.
                Event::PointerChanged { plugin: Some(_) } => self.panel.close(),
                Event::PointerChanged { plugin: None } => {}
                Event::ControlsChanged { .. } => {}
                // No words of a plugin here: the prompt by its keys, in the log.
                Event::Prompt {
                    prompt: Some(prompt),
                } => log::info!(
                    "prompt: {} [E] {} {}",
                    prompt.thing,
                    prompt.tap.unwrap_or_default(),
                    prompt.hold.map_or("", |hold| hold.verb)
                ),
                Event::Prompt { prompt: None }
                | Event::PromptAt { .. }
                | Event::Ring { .. }
                | Event::Acted { .. }
                | Event::Offers { .. }
                | Event::Animals { .. }
                | Event::Screen { .. } => {}
                // Markers are drawn by a front end over the picture; the
                // desktop has none yet, and an agent reads them by `markers`.
                Event::MarkersChanged { .. } | Event::MarkersAt { .. } | Event::Markers { .. } => {}
                // A game waiting for its player is marked by a front end over
                // the picture; the desktop holds it, unmarked.
                Event::Waiting { .. } => {}
                // The desktop has no socket: the link stays offline, nobody
                // else is ever here, and the day is the client's own.
                Event::RecipeChanged { .. }
                | Event::Day { .. }
                | Event::Ready { .. }
                | Event::ModeChanged { .. }
                | Event::EffectsChanged { .. }
                | Event::Session { .. }
                | Event::Peers { .. }
                | Event::Statement { .. }
                | Event::Plugin(_)
                | Event::Anchors { .. }
                | Event::Labels { .. }
                | Event::Palette { .. }
                | Event::Home { .. }
                | Event::Choices { .. }
                | Event::Pet { .. }
                | Event::Whistled { .. }
                | Event::AloneWalked { .. }
                | Event::AlonePanned { .. }
                | Event::Settled => {}
                Event::Rejected { message } => log::warn!("command rejected: {message}"),
            }
        }

        use wgpu::CurrentSurfaceTexture::{
            Lost, Occluded, Outdated, Suboptimal, Success, Timeout, Validation,
        };
        let texture = match self.surface.get_current_texture() {
            Success(texture) | Suboptimal(texture) => texture,
            Outdated | Lost => {
                self.surface.configure(&self.gpu.device, &self.config);
                return;
            }
            Timeout | Occluded | Validation => return,
        };
        let target = texture
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let size = [self.config.width, self.config.height];
        self.renderer.render(
            &frame,
            &[View {
                camera: frame.camera,
                target: &target,
                size,
            }],
        );
        // The panel goes over the finished picture, in a submission of its own.
        let mut encoder = self
            .gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("panel"),
            });
        let commands = self.panel.frame(
            &self.window,
            &self.gpu.device,
            &self.gpu.queue,
            &mut encoder,
            &target,
            size,
        );
        self.gpu.queue.submit([encoder.finish()]);
        for command in commands {
            client.command(command);
        }
        self.gpu.queue.present(texture);
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.stage.is_some() {
            return;
        }
        match Stage::new(event_loop) {
            Ok(stage) => {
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
        let Some(stage) = &mut self.stage else { return };
        // The panel first, while the pointer is free: a click on a slider is
        // not a click on the world. Captured, the pointer is the camera's, but
        // the panel still hears buttons let go: the click that captured it was
        // pressed in the panel's sight, and a press it never sees released
        // reads as a drag from outside, which makes it refuse every click.
        // A release reaches the world too, wherever it lands: a stroke
        // dragged onto the panel ends when the button does.
        let released = matches!(
            event,
            WindowEvent::MouseInput {
                state: ElementState::Released,
                ..
            }
        );
        if !released && !stage.looking && stage.panel.window_event(&stage.window, &event) {
            return;
        }
        if released {
            stage.panel.window_event(&stage.window, &event);
        }
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => stage.resize(size),
            // Without the keys, the person is away from the world until
            // they come back.
            WindowEvent::Focused(false) => {
                self.input.release_all();
                stage.left_down = None;
                stage.set_looking(false);
                self.client.away(true);
            }
            WindowEvent::Focused(true) => self.client.away(false),
            // While a plugin has the pointer, the left button is its tool's
            // and the right one looks while it is held. Otherwise a click on
            // what is offered under the pointer clicks it, and anywhere else
            // captures the pointer, the camera's until Escape; captured, a
            // click goes through the middle of the view. While the controls
            // are lent, the button let go where it went down clicks, for
            // their holder, and one that moves drags.
            WindowEvent::MouseInput { state, button, .. } => {
                let down = state == ElementState::Pressed;
                if down {
                    self.input.pointer_down();
                }
                // The right button let go where it went down was a tap: what
                // is under the pointer is picked to be looked at again.
                if button == MouseButton::Right {
                    match down {
                        true => stage.right_down = Some(self.input.pointer),
                        false => {
                            if stage.right_down.take() == Some(self.input.pointer) {
                                self.input.inspect();
                            }
                        }
                    }
                }
                match (self.client.pointing(), button) {
                    (true, MouseButton::Left) => self.input.key(Key::Use, down),
                    (true, MouseButton::Right) => stage.set_looking(down),
                    // Captured, the pointer is nowhere on the view: a click
                    // goes through its middle, to what the eye is on there,
                    // never to what is only near.
                    (false, MouseButton::Left) if down => {
                        let lent = self.client.controls_lent();
                        match (stage.looking, self.input.pointer) {
                            (true, _) => self.input.click([0.5, 0.5]),
                            // Where the platform could not place it, it went
                            // down where it first moves, and let go still, it
                            // clicks where the eye aimed.
                            (false, at) if lent => {
                                let [wide, tall] = stage.points();
                                let from =
                                    at.map(|[x, y]| [f64::from(x) * wide, f64::from(y) * tall]);
                                self.input.pointer = Some(at.unwrap_or([0.5, 0.5]));
                                stage.left_down = Some(Tap::new(from));
                            }
                            (false, Some(at)) if self.client.pointed() => self.input.click(at),
                            (false, _) => {
                                stage.set_looking(true);
                                self.input.pointer = None;
                            }
                        }
                    }
                    (false, MouseButton::Left) => {
                        let tap = stage.left_down.take();
                        if tap.is_some_and(|tap| !tap.dragging()) && self.client.controls_lent() {
                            self.input.click(self.input.pointer.unwrap_or([0.5, 0.5]));
                        }
                    }
                    _ => {}
                }
            }
            WindowEvent::CursorMoved { position, .. } if !stage.looking => {
                let [wide, tall] = stage.points();
                let at = position.to_logical::<f64>(stage.window.scale_factor());
                self.input.pointer = Some([(at.x / wide) as f32, (at.y / tall) as f32]);
                if let Some(tap) = stage.left_down.as_mut() {
                    let [x, y] = tap.to([at.x, at.y]);
                    self.input.drag[0] += (x / wide) as f32;
                    self.input.drag[1] += (y / tall) as f32;
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                self.input.zoom += match delta {
                    MouseScrollDelta::LineDelta(_, lines) => lines,
                    MouseScrollDelta::PixelDelta(pixels) => {
                        let points = pixels.to_logical::<f64>(stage.window.scale_factor());
                        (points.y / WHEEL_PT_A_LINE) as f32
                    }
                };
            }
            // What the system says is held stands, though a key-up it kept
            // for itself never came.
            WindowEvent::ModifiersChanged(modifiers) => {
                self.modifiers = modifiers.state();
                keys::settle(&mut self.input, held(self.modifiers));
            }
            WindowEvent::KeyboardInput { event, .. } => {
                let PhysicalKey::Code(code) = event.physical_key else {
                    return;
                };
                let down = event.state == ElementState::Pressed;
                if code == KeyCode::Escape && down && stage.looking {
                    // A captured pointer goes back first.
                    stage.let_go(&mut self.input);
                    return;
                }
                let chord = held(self.modifiers).chord();
                // winit names its key codes as the web does: `KeyB`, `AltLeft`.
                let name = format!("{code:?}");
                let asked = self.client.asks(&name, chord);
                let lent = self.client.controls_lent();
                let taken = keys::press(
                    &mut self.input,
                    &name,
                    chord,
                    (down, event.repeat),
                    asked,
                    lent,
                );
                // This shell's own key: it has no page to choose an avatar in.
                // One a game or a plugin has is theirs, and never comes here.
                if code == KeyCode::KeyV
                    && down
                    && !event.repeat
                    && !taken
                    && chord == Chord::default()
                {
                    self.client.command(Command::NextAvatar);
                }
            }
            WindowEvent::RedrawRequested => {
                stage.draw(&mut self.client, &mut self.input);
                stage.window.request_redraw();
            }
            _ => {}
        }
    }

    fn device_event(&mut self, _: &ActiveEventLoop, _: DeviceId, event: DeviceEvent) {
        let looking = self.stage.as_ref().is_some_and(|stage| stage.looking);
        if let (true, DeviceEvent::MouseMotion { delta }) = (looking, event) {
            self.input.look[0] += delta.0 as f32;
            self.input.look[1] += delta.1 as f32;
        }
    }
}

/// What winit says is held of the modifiers.
pub(crate) fn held(modifiers: ModifiersState) -> keys::Held {
    keys::Held {
        shift: modifiers.shift_key(),
        control: modifiers.control_key(),
        alt: modifiers.alt_key(),
        meta: modifiers.super_key(),
    }
}
