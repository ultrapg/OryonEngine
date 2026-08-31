mod audio;
mod camera;
mod engine;
mod font;
mod hud;
mod texture;

use engine::State;
use winit::{
    application::ApplicationHandler,
    event::*,
    event_loop::{ActiveEventLoop, EventLoop},
    window::{Window, WindowId, CursorGrabMode},
    keyboard::{KeyCode, PhysicalKey},
};
use std::sync::Arc;

struct App<'a> {
    state: Option<State<'a>>,
    window: Option<Arc<Window>>,
    cursor_locked: bool,
    last_frame_instant: std::time::Instant,
}

impl<'a> App<'a> {
    fn new() -> Self {
        Self {
            state: None,
            window: None,
            cursor_locked: false,
            last_frame_instant: std::time::Instant::now(),
        }
    }

    fn set_cursor_lock(&mut self, lock: bool) {
        if let Some(window) = &self.window {
            if lock {
                let _ = window.set_cursor_grab(CursorGrabMode::Locked)
                    .or_else(|_| window.set_cursor_grab(CursorGrabMode::Confined));
                window.set_cursor_visible(false);
                self.cursor_locked = true;
            } else {
                let _ = window.set_cursor_grab(CursorGrabMode::None);
                window.set_cursor_visible(true);
                self.cursor_locked = false;
            }
        }
    }
}

impl<'a> ApplicationHandler for App<'a> {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        event_loop.set_control_flow(winit::event_loop::ControlFlow::Poll);
        if self.window.is_none() {
            let window_attributes = Window::default_attributes()
                .with_title("OryonEngine - Real-Time PBR GPU Raytracer")
                .with_inner_size(winit::dpi::PhysicalSize::new(1280, 720))
                .with_visible(true);
            
            let window = Arc::new(event_loop.create_window(window_attributes).unwrap());
            self.window = Some(window.clone());

            let state = pollster::block_on(State::new(window.clone()));
            self.state = Some(state);

            self.set_cursor_lock(false);
            window.request_redraw();
        }
    }

    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        if let Some(window) = &self.window {
            window.request_redraw();
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        window_id: WindowId,
        event: WindowEvent,
    ) {
        let state = if let Some(state) = &mut self.state {
            if state.window().id() == window_id {
                state
            } else {
                return;
            }
        } else {
            return;
        };

        match event {
            WindowEvent::CloseRequested => {
                event_loop.exit();
            }
            WindowEvent::Resized(physical_size) => {
                state.resize(physical_size);
            }
            WindowEvent::CursorMoved { position, .. } => {
                state.cursor_pos = (position.x as f32, position.y as f32);
            }
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Left, .. } => {
                match &state.loading_stage {
                    hud::LoadingStage::Loading { .. } => {}
                    hud::LoadingStage::Error(_) => {}
                    hud::LoadingStage::Ready => {
                        if state.menu_state == hud::MenuState::InGame {
                            self.set_cursor_lock(true);
                        } else {
                            let action = state.handle_menu_click();
                            match action {
                                hud::MenuAction::Resume => {
                                    state.menu_state = hud::MenuState::InGame;
                                    self.set_cursor_lock(true);
                                }
                                hud::MenuAction::OpenSettings => {
                                    state.menu_state = hud::MenuState::SettingsMenu;
                                }
                                hud::MenuAction::BackToMainMenu => {
                                    state.menu_state = hud::MenuState::MainMenu;
                                }
                                hud::MenuAction::ToggleFpsHud => {
                                    state.settings.show_fps_hud = !state.settings.show_fps_hud;
                                }
                                hud::MenuAction::ToggleVsync => {
                                    state.settings.vsync = !state.settings.vsync;
                                    state.apply_vsync();
                                }
                                hud::MenuAction::CycleFpsCap => {
                                    state.settings.fps_cap = state.settings.fps_cap.next();
                                }
                                hud::MenuAction::ToggleShadows => {
                                    state.settings.shadows = !state.settings.shadows;
                                }
                                hud::MenuAction::CycleAudioVolume => {
                                    state.settings.audio_volume = state.settings.audio_volume.next();
                                }
                                hud::MenuAction::CycleTextureResolution => {
                                    state.settings.texture_res = state.settings.texture_res.next();
                                }
                                hud::MenuAction::CycleTextureFilter => {
                                    state.settings.texture_filter = state.settings.texture_filter.next();
                                    state.apply_texture_filter();
                                }
                                hud::MenuAction::CycleAntiAliasing => {
                                    state.settings.anti_aliasing = state.settings.anti_aliasing.next();
                                }
                                hud::MenuAction::CyclePomMode => {
                                    state.settings.pom_mode = state.settings.pom_mode.next();
                                }
                                hud::MenuAction::CycleReflections => {
                                    state.settings.reflections_mode = state.settings.reflections_mode.next();
                                }
                                hud::MenuAction::Quit => {
                                    event_loop.exit();
                                }
                                hud::MenuAction::None => {}
                            }
                        }
                    }
                }
            }
            WindowEvent::Focused(focused) => {
                if !focused {
                    if state.menu_state == hud::MenuState::InGame {
                        state.menu_state = hud::MenuState::MainMenu;
                    }
                    self.set_cursor_lock(false);
                }
            }
            WindowEvent::KeyboardInput {
                event: winit::event::KeyEvent {
                    physical_key,
                    state: element_state,
                    ..
                },
                ..
            } => {
                if matches!(&state.loading_stage, hud::LoadingStage::Error(_)) {
                    if (physical_key == PhysicalKey::Code(KeyCode::Escape) || physical_key == PhysicalKey::Code(KeyCode::KeyQ))
                        && element_state == ElementState::Pressed
                    {
                        event_loop.exit();
                    }
                    return;
                }

                if physical_key == PhysicalKey::Code(KeyCode::Escape) && element_state == ElementState::Pressed {
                    match state.menu_state {
                        hud::MenuState::InGame => {
                            state.menu_state = hud::MenuState::MainMenu;
                            self.set_cursor_lock(false);
                        }
                        hud::MenuState::MainMenu => {
                            state.menu_state = hud::MenuState::InGame;
                            self.set_cursor_lock(true);
                        }
                        hud::MenuState::SettingsMenu => {
                            state.menu_state = hud::MenuState::MainMenu;
                        }
                    }
                } else if state.menu_state == hud::MenuState::InGame {
                    state.camera_controller.process_keyboard(physical_key, element_state);
                }
            }
            WindowEvent::RedrawRequested => {
                // Frame limiter / FPS Cap
                if let Some(target_fps) = state.settings.fps_cap.as_u32() {
                    let target_frame_time = std::time::Duration::from_secs_f64(1.0 / target_fps as f64);
                    let elapsed = self.last_frame_instant.elapsed();
                    if elapsed < target_frame_time {
                        std::thread::sleep(target_frame_time - elapsed);
                    }
                }
                self.last_frame_instant = std::time::Instant::now();

                state.update();
                if state.render() {
                    state.resize(state.size);
                }
                state.window().request_redraw();
            }
            _ => {}
        }
    }

    fn device_event(
        &mut self,
        _event_loop: &ActiveEventLoop,
        _device_id: DeviceId,
        event: DeviceEvent,
    ) {
        if let Some(state) = &mut self.state {
            if self.cursor_locked && state.menu_state == hud::MenuState::InGame {
                if let DeviceEvent::MouseMotion { delta } = event {
                    state.camera_controller.process_mouse(delta.0, delta.1);
                }
            }
        }
    }
}

fn main() {
    env_logger::init();
    let event_loop = EventLoop::new().unwrap();
    let mut app = App::new();
    event_loop.run_app(&mut app).unwrap();
}
