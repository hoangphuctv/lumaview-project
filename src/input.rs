use winit::{
    event::{ElementState, KeyEvent},
    event_loop::ActiveEventLoop,
    keyboard::{KeyCode, PhysicalKey},
};

use crate::{App, debug_log};

#[allow(clippy::too_many_arguments)]
pub(crate) fn rendered_pixel_at_cursor(
    cursor_x: f64,
    cursor_y: f64,
    window_width: u32,
    window_height: u32,
    scale_factor: f64,
    pan_x: f64,
    pan_y: f64,
    rendered_width: u32,
    rendered_height: u32,
    pixels: &[u8],
) -> Option<[u8; 3]> {
    if rendered_width == 0 || rendered_height == 0 || scale_factor <= 0.0 {
        return None;
    }

    let offset_x =
        ((window_width as f64 - rendered_width as f64) / 2.0 + pan_x * scale_factor).round();
    let offset_y =
        ((window_height as f64 - rendered_height as f64) / 2.0 + pan_y * scale_factor).round();
    let x = (cursor_x * scale_factor - offset_x) as i64;
    let y = (cursor_y * scale_factor - offset_y) as i64;
    if x < 0 || y < 0 || x >= rendered_width as i64 || y >= rendered_height as i64 {
        return None;
    }
    let index = (y as usize * rendered_width as usize + x as usize) * 4;
    let pixel = pixels.get(index..index + 4)?;
    Some([pixel[0], pixel[1], pixel[2]])
}

impl App {
    pub(crate) fn toggle_picker(&mut self) {
        self.picker_active = !self.picker_active;
        self.picker_color = None;
        if self.picker_active {
            self.update_picker_sample();
            if self.picker_color.is_none() {
                self.status_notice = Some("Picker: move cursor over image".to_string());
            }
        } else {
            self.status_notice = None;
        }
        self.update_window_title();
        if let Some(window) = self.window {
            window.request_redraw();
        }
    }

    pub(crate) fn update_picker_sample(&mut self) {
        let Some(window) = self.window else { return };
        let Some(rendered) = self.render_scaled.as_ref() else {
            return;
        };
        let size = window.inner_size();
        let color = rendered_pixel_at_cursor(
            self.cursor_x,
            self.cursor_y,
            size.width,
            size.height,
            window.scale_factor(),
            self.pan_x,
            self.pan_y,
            rendered.width(),
            rendered.height(),
            rendered.as_raw(),
        );
        if color == self.picker_color {
            return;
        }
        self.picker_color = color;
        self.status_notice = Some(color.map_or_else(
            || "Picker: move cursor over image".to_string(),
            |color| {
                format!(
                    "Picker: #{:02X}{:02X}{:02X} RGB({}, {}, {})",
                    color[0], color[1], color[2], color[0], color[1], color[2]
                )
            },
        ));
        self.update_window_title();
    }

    pub(crate) fn copy_picker_color(&mut self) {
        let Some(color) = self.picker_color else {
            self.status_notice = Some("Picker: move cursor over image first".to_string());
            self.update_window_title();
            return;
        };
        let text = format!("#{:02X}{:02X}{:02X}", color[0], color[1], color[2]);
        match arboard::Clipboard::new().and_then(|mut clipboard| clipboard.set_text(text.clone())) {
            Ok(()) => self.status_notice = Some(format!("Copied {text}")),
            Err(error) => {
                self.status_notice = Some("Picker: clipboard unavailable".to_string());
                if self.verbose {
                    debug_log(format!("[DEBUG] color clipboard copy failed: {error}"));
                }
            }
        }
        self.update_window_title();
    }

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
                if self.picker_active
                    && (self.modifiers.state().control_key()
                        || self.modifiers.state().super_key())
                    && self.modifiers.state().shift_key() =>
            {
                self.copy_picker_color();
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
            KeyCode::KeyP => self.toggle_picker(),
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

#[cfg(test)]
mod tests {
    use super::rendered_pixel_at_cursor;

    #[test]
    fn maps_cursor_to_rendered_pixel_with_pan() {
        let pixels = [10, 20, 30, 255, 40, 50, 60, 255];
        assert_eq!(
            rendered_pixel_at_cursor(10.0, 11.0, 20, 20, 1.0, 1.0, 1.0, 2, 1, &pixels),
            Some([10, 20, 30])
        );
        assert_eq!(
            rendered_pixel_at_cursor(11.0, 11.0, 20, 20, 1.0, 1.0, 1.0, 2, 1, &pixels),
            Some([40, 50, 60])
        );
    }

    #[test]
    fn rejects_cursor_outside_image() {
        assert_eq!(
            rendered_pixel_at_cursor(0.0, 0.0, 20, 20, 1.0, 0.0, 0.0, 2, 2, &[0; 16]),
            None
        );
    }
}
