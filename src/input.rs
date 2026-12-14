use winit::{
    event::{ElementState, KeyEvent},
    event_loop::ActiveEventLoop,
    keyboard::{KeyCode, PhysicalKey},
};

use crate::{App, debug_log};

impl App {
    pub(crate) fn toggle_fullscreen(&mut self) {
        let Some(window) = self.window else {
            return;
        };

        self.fullscreen = !self.fullscreen;
        window.set_fullscreen(if self.fullscreen {
            Some(winit::window::Fullscreen::Borderless(None))
        } else {
            None
        });

        if self.verbose {
            debug_log(format!("[DEBUG] fullscreen: {}", self.fullscreen));
        }

        window.request_redraw();
    }

    pub(crate) fn handle_key(&mut self, event_loop: &ActiveEventLoop, event: &KeyEvent) {
        if event.state != ElementState::Pressed || event.repeat {
            return;
        }

        let PhysicalKey::Code(code) = event.physical_key else {
            return;
        };

        if self.verbose {
            debug_log(format!(
                "[DEBUG] key pressed: {code:?}, ctrl={}, super={}, shift={}, alt={}",
                self.modifiers.state().control_key(),
                self.modifiers.state().super_key(),
                self.modifiers.state().shift_key(),
                self.modifiers.state().alt_key(),
            ));
        }

        if code == KeyCode::KeyU && self.update_info.is_some() {
            self.apply_update(event_loop);
            return;
        }

        if self.gallery_mode {
            match code {
                KeyCode::Backquote => self.toggle_gallery(),
                KeyCode::Escape => self.toggle_gallery(),
                KeyCode::Enter => self.open_gallery_index(self.image_index),
                KeyCode::ArrowRight | KeyCode::ArrowDown | KeyCode::PageDown => {
                    self.next_image();
                }
                KeyCode::ArrowLeft | KeyCode::ArrowUp | KeyCode::PageUp => {
                    self.prev_image();
                }
                KeyCode::Home => {
                    if !self.images.is_empty() {
                        self.select_gallery_index(0);
                    }
                }
                KeyCode::End if !self.images.is_empty() => {
                    self.select_gallery_index(self.images.len() - 1);
                }
                _ => {}
            }
            return;
        }

        match code {
            KeyCode::Backquote => self.toggle_gallery(),
            KeyCode::Escape => {
                if self.fullscreen {
                    self.toggle_fullscreen();
                } else {
                    self.save_config();
                    event_loop.exit();
                }
            }
            KeyCode::Space => self.toggle_fullscreen(),
            KeyCode::Digit0 | KeyCode::Numpad0 => {
                self.reset_view();
            }
            KeyCode::Equal | KeyCode::NumpadAdd => {
                self.zoom_by(1.25);
            }
            KeyCode::Minus | KeyCode::NumpadSubtract => {
                self.zoom_by(0.8);
            }
            KeyCode::KeyC
                if self.modifiers.state().control_key() || self.modifiers.state().super_key() =>
            {
                self.copy_image_to_clipboard();
            }
            KeyCode::KeyV
                if self.modifiers.state().control_key() || self.modifiers.state().super_key() =>
            {
                self.paste_image_from_clipboard();
            }
            KeyCode::KeyR => {
                self.rotate(90);
            }
            KeyCode::KeyL => {
                self.rotate(-90);
            }
            KeyCode::KeyS => {
                self.save_image();
            }
            KeyCode::KeyE => {
                self.save_clean_copy();
            }
            KeyCode::KeyI => {
                self.show_info = !self.show_info;
                if let Some(window) = self.window {
                    window.request_redraw();
                }
            }
            KeyCode::ArrowRight | KeyCode::ArrowDown | KeyCode::PageDown => {
                self.next_image();
            }
            KeyCode::ArrowLeft | KeyCode::ArrowUp | KeyCode::PageUp => {
                self.prev_image();
            }
            KeyCode::Home => {
                if !self.images.is_empty() {
                    self.image_index = 0;
                    let path = self.images[0].clone();
                    self.load_image(path.to_string_lossy().as_ref());

                    if let Some(window) = self.window {
                        window.request_redraw();
                    }
                }
            }
            KeyCode::End if !self.images.is_empty() => {
                self.image_index = self.images.len() - 1;
                let path = self.images[self.image_index].clone();
                self.load_image(path.to_string_lossy().as_ref());

                if let Some(window) = self.window {
                    window.request_redraw();
                }
            }
            _ => {}
        }
    }
}
