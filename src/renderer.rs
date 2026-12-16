use ab_glyph::{Font, FontRef, PxScale, ScaleFont, point};
use image::RgbaImage;
use once_cell::sync::Lazy;
use softbuffer::Surface;
use std::num::NonZeroU32;
use std::time::Instant;
use winit::window::Window;

use crate::scale::fit_scale;
use crate::toolbar::{self, ToolbarState};
use crate::{App, debug_log};

static INFO_FONT: Lazy<Option<FontRef<'static>>> = Lazy::new(|| {
    FontRef::try_from_slice(include_bytes!("../assets/fonts/BeVietnamPro-Regular.ttf")).ok()
});

impl App {
    pub(crate) fn render(&mut self) {
        if self.verbose {
            debug_log("[DEBUG] render: begin".to_string());
        }

        if self.gallery_mode {
            self.render_gallery();
            return;
        }

        self.update_gif();

        let Some(window) = self.window else {
            return;
        };
        let show_info = self.show_info;
        let info_lines = if show_info {
            self.build_info_lines()
        } else {
            Vec::new()
        };
        let toolbar_state = ToolbarState {
            hovered: self.toolbar_hover,
            crop_active: self.crop_active,
            picker_active: self.picker_active,
            info_active: self.show_info,
        };
        let toast_text = self.active_toast().map(str::to_owned);
        let Some(surface) = self.surface.as_mut() else {
            return;
        };
        if self.render_rgba.is_none() || self.render_rgba_rotation != self.rotation {
            let Some(image) = self.image.as_ref() else {
                return;
            };

            let rgba = match self.rotation {
                90 => image.rotate90().to_rgba8(),
                180 => image.rotate180().to_rgba8(),
                270 => image.rotate270().to_rgba8(),
                _ => image.to_rgba8(),
            };

            self.render_rgba = Some(rgba);
            self.render_rgba_rotation = self.rotation;

            if self.verbose {
                debug_log("[DEBUG] render cache: rebuilt".to_string());
            }
        }

        let Some(rgba) = self.render_rgba.as_ref() else {
            return;
        };

        render_image(
            window,
            surface,
            rgba,
            self.zoom,
            self.fit_to_window,
            self.pan_x,
            self.pan_y,
            (self.zoom - self.target_zoom).abs() > 0.001,
            self.gif_frames.len() > 1,
            &mut self.surface_size,
            &mut self.render_scaled,
            &mut self.render_scaled_size,
            &mut self.render_scaled_filter,
            show_info,
            info_lines,
            self.crop_active,
            self.crop_rect,
            toolbar_state,
            toast_text.as_deref(),
            self.verbose,
        );

        if self.picker_active {
            self.update_picker_sample();
        }
    }

    fn build_info_lines(&self) -> Vec<String> {
        let Some(path) = self.images.get(self.image_index) else {
            return Vec::new();
        };

        let mut lines = Vec::new();
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("Unknown");
        let format = path
            .extension()
            .and_then(|ext| ext.to_str())
            .unwrap_or("?")
            .to_uppercase();
        let size = std::fs::metadata(path)
            .map(|metadata| {
                let bytes = metadata.len();
                if bytes < 1024 {
                    format!("{} B", bytes)
                } else if bytes < 1024 * 1024 {
                    format!("{:.1} KB", bytes as f64 / 1024.0)
                } else {
                    format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
                }
            })
            .unwrap_or_else(|_| "?".to_string());

        lines.push(format!("File: {name}"));
        lines.push(format!("Path: {}", path.display()));

        if let Some(image) = self.image.as_ref() {
            lines.push(format!(
                "Dimensions: {} x {}",
                image.width(),
                image.height()
            ));
        }

        lines.push(format!("Format: {format}"));
        lines.push(format!("Size: {size}"));
        lines.push(format!(
            "Position: {} / {}",
            self.image_index + 1,
            self.images.len()
        ));
        lines.push(format!("Zoom: {:.0}%", self.zoom_percent()));
        lines.push(format!("Rotation: {} deg", self.rotation));

        if self.gif_frames.len() > 1 {
            lines.push(format!("GIF frames: {}", self.gif_frames.len()));
            if let Some(delay) = self.gif_delays.get(self.gif_frame_index) {
                lines.push(format!("Frame delay: {} ms", delay.as_millis()));
            }
        }

        lines
    }

    fn render_gallery(&mut self) {
        let Some(window) = self.window else {
            return;
        };

        let size = window.inner_size();
        if size.width == 0 || size.height == 0 || self.images.is_empty() {
            return;
        }

        let scale = window.scale_factor();
        let columns = self.gallery_columns();
        let cell_width = (210.0 * scale) as u32;
        let cell_height = (170.0 * scale) as u32;
        let gap = (12.0 * scale) as u32;
        let margin = (16.0 * scale) as u32;
        let row_height = cell_height + gap;

        let first_row = (self.gallery_scroll / row_height as f64).floor() as usize;
        let last_row =
            ((self.gallery_scroll + size.height as f64) / row_height as f64).ceil() as usize;
        let first = (first_row * columns).min(self.images.len());
        let last = ((last_row + 1) * columns).min(self.images.len());

        let thumbnail_width = cell_width.saturating_sub(20 * scale as u32).max(1);
        let thumbnail_height = (cell_height as f64 * 0.72) as u32;
        let needs_redraw =
            self.ensure_gallery_thumbnails(first, last, thumbnail_width, thumbnail_height.max(1));
        let toast_text = self.active_toast().map(str::to_owned);

        let Some(surface) = self.surface.as_mut() else {
            return;
        };

        let current_size = (size.width, size.height);
        if self.surface_size != Some(current_size) {
            surface
                .resize(
                    NonZeroU32::new(size.width).unwrap(),
                    NonZeroU32::new(size.height).unwrap(),
                )
                .expect("failed to resize surface");
            self.surface_size = Some(current_size);
        }

        let mut buffer = surface.buffer_mut().expect("failed to get framebuffer");
        buffer.fill(0x181818);

        let scroll = self.gallery_scroll;
        for index in first..last {
            let row = index / columns;
            let column = index % columns;
            let x = margin + column as u32 * (cell_width + gap);
            let y = (margin as f64 + row as f64 * row_height as f64 - scroll).round() as i64;

            if y >= size.height as i64 || y + cell_height as i64 <= 0 {
                continue;
            }

            let selected = index == self.image_index;
            let border = if selected { 0x4a90e2 } else { 0x303030 };
            draw_rect(
                &mut buffer,
                size.width,
                size.height,
                x as i64,
                y,
                cell_width,
                cell_height,
                border,
            );

            let inner_x = x as i64 + (6.0 * scale) as i64;
            let inner_y = y + (6.0 * scale) as i64;
            let inner_width = cell_width.saturating_sub((12.0 * scale) as u32);
            let inner_height = (cell_height as f64 * 0.72) as u32;

            draw_rect(
                &mut buffer,
                size.width,
                size.height,
                inner_x,
                inner_y,
                inner_width,
                inner_height,
                0x101010,
            );

            if let Some(image) = self.gallery_thumbnails.get(&self.images[index]) {
                let image_width = image.width();
                let image_height = image.height();
                let image_x = inner_x + ((inner_width.saturating_sub(image_width)) / 2) as i64;
                let image_y = inner_y + ((inner_height.saturating_sub(image_height)) / 2) as i64;

                draw_rgba(
                    &mut buffer,
                    size.width,
                    size.height,
                    image,
                    image_x,
                    image_y,
                );
            }
        }

        draw_toast(
            &mut buffer,
            size.width,
            size.height,
            scale,
            toast_text.as_deref(),
            false,
        );

        buffer.present().expect("failed to present framebuffer");

        if needs_redraw {
            window.request_redraw();
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_rect(
    buffer: &mut [u32],
    width: u32,
    height: u32,
    x: i64,
    y: i64,
    rect_width: u32,
    rect_height: u32,
    color: u32,
) {
    let x0 = x.max(0) as u32;
    let y0 = y.max(0) as u32;
    let x1 = (x + rect_width as i64).min(width as i64).max(0) as u32;
    let y1 = (y + rect_height as i64).min(height as i64).max(0) as u32;

    for py in y0..y1 {
        let start = (py * width + x0) as usize;
        let end = (py * width + x1) as usize;
        buffer[start..end].fill(color);
    }
}

fn draw_rgba(buffer: &mut [u32], width: u32, height: u32, image: &RgbaImage, x: i64, y: i64) {
    let image_width = image.width();
    let image_height = image.height();
    let raw = image.as_raw();

    for sy in 0..image_height {
        let dy = y + sy as i64;
        if dy < 0 || dy >= height as i64 {
            continue;
        }

        for sx in 0..image_width {
            let dx = x + sx as i64;
            if dx < 0 || dx >= width as i64 {
                continue;
            }

            let src = ((sy * image_width + sx) * 4) as usize;
            let alpha = raw[src + 3] as u32;
            if alpha == 0 {
                continue;
            }

            let r = raw[src] as u32;
            let g = raw[src + 1] as u32;
            let b = raw[src + 2] as u32;

            let index = (dy as u32 * width + dx as u32) as usize;
            if alpha == 255 {
                buffer[index] = (r << 16) | (g << 8) | b;
            } else {
                let old = buffer[index];
                let old_r = (old >> 16) & 0xff;
                let old_g = (old >> 8) & 0xff;
                let old_b = old & 0xff;
                let inv = 255 - alpha;

                let out_r = (r * alpha + old_r * inv) / 255;
                let out_g = (g * alpha + old_g * inv) / 255;
                let out_b = (b * alpha + old_b * inv) / 255;
                buffer[index] = (out_r << 16) | (out_g << 8) | out_b;
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn render_image(
    window: &Window,
    surface: &mut Surface<&Window, &Window>,
    image: &RgbaImage,
    zoom: f64,
    fit_to_window: bool,
    pan_x: f64,
    pan_y: f64,
    zoom_animating: bool,
    is_gif: bool,
    surface_size: &mut Option<(u32, u32)>,
    render_scaled: &mut Option<RgbaImage>,
    render_scaled_size: &mut Option<(u32, u32)>,
    render_scaled_filter: &mut Option<image::imageops::FilterType>,
    show_info: bool,
    info_lines: Vec<String>,
    crop_active: bool,
    crop_rect: Option<(u32, u32, u32, u32)>,
    toolbar_state: ToolbarState,
    toast_text: Option<&str>,
    verbose: bool,
) {
    let render_start = Instant::now();
    let size = window.inner_size();
    let scale_factor = window.scale_factor();
    if size.width == 0 || size.height == 0 {
        return;
    }

    let current_size = (size.width, size.height);
    if *surface_size != Some(current_size) {
        surface
            .resize(
                NonZeroU32::new(size.width).unwrap(),
                NonZeroU32::new(size.height).unwrap(),
            )
            .expect("failed to resize surface");
        *surface_size = Some(current_size);

        if verbose {
            debug_log(format!(
                "[DEBUG] surface resized: {}x{}",
                size.width, size.height
            ));
        }
    }

    let mut buffer = surface.buffer_mut().expect("failed to get framebuffer");

    for pixel in buffer.iter_mut() {
        *pixel = 0x202020;
    }

    let rgba = image;
    let src_w = rgba.width();
    let src_h = rgba.height();

    // In fit mode, show images at native size (1 image pixel = 1 screen
    // pixel) when they fit and downscale large images only when necessary:
    // never upscale automatically. Outside fit mode, `zoom` is an explicit
    // scale relative to the image's native resolution.
    let scale = if fit_to_window {
        fit_scale(src_w, src_h, size.width, size.height)
    } else {
        zoom
    };

    let dst_w = (src_w as f64 * scale).round() as u32;
    let dst_h = (src_h as f64 * scale).round() as u32;
    if dst_w == 0 || dst_h == 0 {
        return;
    }

    let filter = if is_gif {
        image::imageops::FilterType::Nearest
    } else if scale < 1.0 {
        image::imageops::FilterType::Lanczos3
    } else {
        image::imageops::FilterType::CatmullRom
    };

    let offset_x = ((size.width as f64 - dst_w as f64) / 2.0 + pan_x * scale_factor).round() as i64;
    let offset_y =
        ((size.height as f64 - dst_h as f64) / 2.0 + pan_y * scale_factor).round() as i64;

    if verbose {
        debug_log(format!(
            "[DEBUG] render: {}x{} -> {}x{}, dpi={:.2}, zoom={:.2}, filter={:?}, offset=({}, {})",
            src_w, src_h, dst_w, dst_h, scale_factor, zoom, filter, offset_x, offset_y
        ));
    }

    let resize_start = Instant::now();
    let copy_start = Instant::now();

    if zoom_animating {
        // During smooth zoom, avoid allocating/resizing the entire image.
        // Sample only the pixels visible in the framebuffer.
        let raw = image.as_raw();

        let start_x = (-offset_x).max(0) as u32;
        let start_y = (-offset_y).max(0) as u32;
        let end_x = dst_w.min((size.width as i64 - offset_x).max(0) as u32);
        let end_y = dst_h.min((size.height as i64 - offset_y).max(0) as u32);

        for y in start_y..end_y {
            let dest_y = offset_y + y as i64;
            let src_y = ((y as f64) / scale).floor() as u32;
            if src_y >= src_h {
                continue;
            }

            for x in start_x..end_x {
                let dest_x = offset_x + x as i64;
                let src_x = ((x as f64) / scale).floor() as u32;
                if src_x >= src_w {
                    continue;
                }

                let src_index = ((src_y * src_w + src_x) * 4) as usize;
                let pixel = &raw[src_index..src_index + 4];

                let index = (dest_y as u32 * size.width + dest_x as u32) as usize;
                buffer[index] =
                    ((pixel[0] as u32) << 16) | ((pixel[1] as u32) << 8) | pixel[2] as u32;
            }
        }

        let resize_time = resize_start.elapsed();
        let copy_time = copy_start.elapsed();

        if verbose {
            debug_log(format!(
                "[DEBUG] render: direct zoom sampling, resize={}ms, copy={}ms",
                resize_time.as_millis(),
                copy_time.as_millis()
            ));
        }
    } else {
        let cache_key = (dst_w, dst_h);
        let cache_valid = *render_scaled_size == Some(cache_key)
            && *render_scaled_filter == Some(filter)
            && render_scaled.is_some();

        if !cache_valid {
            *render_scaled = if dst_w == src_w && dst_h == src_h {
                Some(image.clone())
            } else {
                Some(image::imageops::resize(image, dst_w, dst_h, filter))
            };
            *render_scaled_size = Some(cache_key);
            *render_scaled_filter = Some(filter);
        }

        let resize_time = resize_start.elapsed();
        let resized = render_scaled.as_ref().unwrap();
        let resized_width = resized.width() as usize;
        let resized_raw = resized.as_raw();

        let x_start = (-offset_x).max(0).min(dst_w as i64) as u32;
        let x_end = dst_w.min((size.width as i64 - offset_x).max(0) as u32);

        if x_start < x_end {
            let dest_x_start = offset_x + x_start as i64;
            let copy_width = (x_end - x_start) as usize;

            for y in 0..dst_h {
                let dest_y = offset_y + y as i64;
                if dest_y < 0 || dest_y >= size.height as i64 {
                    continue;
                }

                let row_start = (y as usize * resized_width + x_start as usize) * 4;
                let row_end = row_start + copy_width * 4;
                let dest_start = (dest_y as u32 * size.width + dest_x_start as u32) as usize;
                let dest_end = dest_start + copy_width;

                for (pixel, rgba) in buffer[dest_start..dest_end]
                    .iter_mut()
                    .zip(resized_raw[row_start..row_end].as_chunks::<4>().0)
                {
                    *pixel = ((rgba[0] as u32) << 16) | ((rgba[1] as u32) << 8) | rgba[2] as u32;
                }
            }
        }

        let copy_time = copy_start.elapsed();

        if verbose {
            debug_log(format!(
                "[DEBUG] render: resize {} (cached={}), resize={}ms, copy={}ms",
                if cache_valid {
                    "cache hit"
                } else {
                    "cache rebuilt"
                },
                cache_valid,
                resize_time.as_millis(),
                copy_time.as_millis()
            ));
        }
    }

    if crop_active && let Some((x, y, w, h)) = crop_rect {
        let cx = offset_x + (x as f64 * scale).round() as i64;
        let cy = offset_y + (y as f64 * scale).round() as i64;
        let cw = (w as f64 * scale).round() as i64;
        let ch = (h as f64 * scale).round() as i64;
        draw_crop_overlay(
            &mut buffer,
            size.width,
            size.height,
            scale_factor,
            cx,
            cy,
            cw,
            ch,
        );
    }

    if show_info {
        draw_info_overlay(
            &mut buffer,
            size.width,
            size.height,
            scale_factor,
            &info_lines,
        );
    }

    draw_toolbar(
        &mut buffer,
        size.width,
        size.height,
        scale_factor,
        toolbar_state,
    );
    draw_toast(
        &mut buffer,
        size.width,
        size.height,
        scale_factor,
        toast_text,
        true,
    );

    let present_start = Instant::now();
    buffer.present().expect("failed to present framebuffer");
    let present_time = present_start.elapsed();

    if verbose {
        debug_log(format!(
            "[DEBUG] render_time: {}ms, present={}ms",
            render_start.elapsed().as_millis(),
            present_time.as_millis()
        ));
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_crop_overlay(
    buffer: &mut [u32],
    width: u32,
    height: u32,
    scale_factor: f64,
    x: i64,
    y: i64,
    w: i64,
    h: i64,
) {
    if w <= 0 || h <= 0 {
        return;
    }

    let x0 = x.max(0).min(width as i64);
    let x1 = (x + w).max(0).min(width as i64);
    let y0 = y.max(0).min(height as i64);
    let y1 = (y + h).max(0).min(height as i64);

    // Keep the crop area untouched, darken everything outside it.
    for py in 0..height as i64 {
        let row_start = (py as u32 * width) as usize;
        let row = &mut buffer[row_start..row_start + width as usize];
        if py >= y0 && py < y1 && x0 < x1 {
            dim_pixels(&mut row[..x0 as usize]);
            dim_pixels(&mut row[x1 as usize..]);
        } else {
            dim_pixels(row);
        }
    }

    let border = (2.0 * scale_factor).round().max(2.0) as i64;
    let border_rects = [
        (x, y, w, border),
        (x, y + h - border, w, border),
        (x, y, border, h),
        (x + w - border, y, border, h),
    ];
    for (rx, ry, rw, rh) in border_rects {
        if rw > 0 && rh > 0 {
            draw_rect(
                buffer, width, height, rx, ry, rw as u32, rh as u32, 0xf0f0f0,
            );
        }
    }

    let handle = (8.0 * scale_factor).round().clamp(6.0, 16.0) as i64;
    let half = handle / 2;
    let handles = [
        (x, y),
        (x + w, y),
        (x, y + h),
        (x + w, y + h),
        (x + w / 2, y),
        (x + w / 2, y + h),
        (x, y + h / 2),
        (x + w, y + h / 2),
    ];
    for (hx, hy) in handles {
        draw_rect(
            buffer,
            width,
            height,
            hx - half,
            hy - half,
            handle as u32,
            handle as u32,
            0x4a90e2,
        );
    }
}

fn dim_pixels(pixels: &mut [u32]) {
    for pixel in pixels {
        let r = (((*pixel >> 16) & 0xff) * 45) / 100;
        let g = (((*pixel >> 8) & 0xff) * 45) / 100;
        let b = ((*pixel & 0xff) * 45) / 100;
        *pixel = (r << 16) | (g << 8) | b;
    }
}

fn draw_info_overlay(
    buffer: &mut [u32],
    width: u32,
    height: u32,
    scale_factor: f64,
    info_lines: &[String],
) {
    if info_lines.is_empty() || width < 100 || height < 100 {
        return;
    }
    let Some(font) = INFO_FONT.as_ref() else {
        return;
    };

    let ui_scale = scale_factor.clamp(1.0, 2.0);
    let font_size = (13.0 * ui_scale) as f32;
    let scale = PxScale::from(font_size);
    let scaled = font.as_scaled(scale);
    let padding = (14.0 * ui_scale).round() as u32;
    let line_height = scaled.height().ceil() as u32 + (3.0 * ui_scale).round() as u32;
    let accent_height = (2.0 * ui_scale).round().max(2.0) as u32;
    let max_text_width = width.saturating_sub(32 + 2 * padding) as f32;

    let lines: Vec<String> = info_lines
        .iter()
        .map(|line| fit_text(&scaled, line, max_text_width))
        .collect();
    let text_width = lines
        .iter()
        .map(|line| text_width(&scaled, line))
        .fold(0.0_f32, f32::max);

    let panel_width = ((text_width.ceil() as u32) + padding * 2).min(width.saturating_sub(32));
    let panel_height =
        ((lines.len() as u32 * line_height) + padding * 2).min(height.saturating_sub(32));

    let panel_x = ((width - panel_width) / 2) as i64;
    let panel_y = ((height - panel_height) / 2) as i64;

    draw_rect(
        buffer,
        width,
        height,
        panel_x,
        panel_y,
        panel_width,
        panel_height,
        0x181818,
    );
    draw_rect(
        buffer,
        width,
        height,
        panel_x,
        panel_y,
        panel_width,
        accent_height,
        0x4a90e2,
    );

    let text_x = panel_x + padding as i64;
    let mut baseline = panel_y + padding as i64 + scaled.ascent().ceil() as i64;

    let panel_bottom = panel_y + panel_height as i64;
    for line in &lines {
        if baseline >= panel_bottom {
            break;
        }
        draw_text(buffer, width, height, text_x, baseline, line, font, scale);
        baseline += line_height as i64;
    }
}

fn draw_toolbar(
    buffer: &mut [u32],
    width: u32,
    height: u32,
    scale_factor: f64,
    state: ToolbarState,
) {
    let Some(layout) = toolbar::layout(width, height, scale_factor) else {
        return;
    };
    let Some(font) = INFO_FONT.as_ref() else {
        return;
    };

    let ui_scale = scale_factor.clamp(1.0, 2.0);
    let scale = PxScale::from((10.0 * ui_scale) as f32);
    let scaled = font.as_scaled(scale);
    let (panel_x, panel_y, panel_width, panel_height) = layout.panel;

    draw_rect(
        buffer,
        width,
        height,
        panel_x,
        panel_y,
        panel_width,
        panel_height,
        0x181818,
    );

    for button in layout.buttons {
        let (x, y, button_width, button_height) = button.rect;
        let active = state.is_active(button.action);
        let hovered = state.hovered == Some(button.action);
        let background = if active {
            0x4a90e2
        } else if hovered {
            0x3c3c3c
        } else {
            0x242424
        };

        draw_rect(
            buffer,
            width,
            height,
            x,
            y,
            button_width,
            button_height,
            background,
        );

        let icon_color = 0xe8e8e8;
        draw_toolbar_icon(
            buffer,
            width,
            height,
            button.action,
            x,
            y,
            button_width,
            ui_scale,
            icon_color,
        );

        let label_width = text_width(&scaled, button.label);
        let text_x = x as f32 + (button_width as f32 - label_width) / 2.0;
        let baseline = y as f32 + (22.0 * ui_scale) as f32 + scaled.ascent();
        draw_text(
            buffer,
            width,
            height,
            text_x.round() as i64,
            baseline.round() as i64,
            button.label,
            font,
            scale,
        );
    }
}

fn draw_toolbar_icon(
    buffer: &mut [u32],
    width: u32,
    height: u32,
    action: crate::toolbar::ToolbarAction,
    button_x: i64,
    button_y: i64,
    button_width: u32,
    scale: f64,
    color: u32,
) {
    use crate::toolbar::ToolbarAction;

    let origin_x = button_x + (button_width as f64 - 16.0 * scale).round() as i64 / 2;
    let origin_y = button_y + (2.0 * scale).round() as i64;
    let thickness = scale.ceil() as u32;
    let path = |points: &[(i32, i32)], closed: bool, buffer: &mut [u32]| {
        for pair in points.windows(2) {
            draw_icon_line(
                buffer, width, height, origin_x, origin_y, pair[0].0, pair[0].1, pair[1].0,
                pair[1].1, scale, thickness, color,
            );
        }
        if closed && let (Some(first), Some(last)) = (points.first(), points.last()) {
            draw_icon_line(
                buffer, width, height, origin_x, origin_y, last.0, last.1, first.0, first.1, scale,
                thickness, color,
            );
        }
    };

    match action {
        ToolbarAction::Prev => path(&[(11, 3), (5, 9), (11, 15)], false, buffer),
        ToolbarAction::Next => path(&[(5, 3), (11, 9), (5, 15)], false, buffer),
        ToolbarAction::ZoomOut | ToolbarAction::ZoomIn => {
            path(
                &[
                    (10, 3),
                    (12, 4),
                    (13, 6),
                    (13, 9),
                    (11, 11),
                    (8, 11),
                    (6, 9),
                    (6, 6),
                    (8, 4),
                ],
                true,
                buffer,
            );
            draw_icon_line(
                buffer, width, height, origin_x, origin_y, 11, 11, 15, 15, scale, thickness, color,
            );
            draw_icon_line(
                buffer, width, height, origin_x, origin_y, 8, 7, 11, 7, scale, thickness, color,
            );
            if action == ToolbarAction::ZoomIn {
                draw_icon_line(
                    buffer, width, height, origin_x, origin_y, 9, 6, 9, 9, scale, thickness, color,
                );
            }
        }
        ToolbarAction::Fit => {
            path(&[(6, 3), (3, 3), (3, 6)], false, buffer);
            path(&[(10, 3), (13, 3), (13, 6)], false, buffer);
            path(&[(3, 10), (3, 13), (6, 13)], false, buffer);
            path(&[(13, 10), (13, 13), (10, 13)], false, buffer);
        }
        ToolbarAction::RotateLeft => {
            path(
                &[
                    (11, 4),
                    (8, 3),
                    (5, 4),
                    (3, 7),
                    (3, 10),
                    (5, 13),
                    (8, 14),
                    (11, 13),
                ],
                false,
                buffer,
            );
            path(&[(11, 4), (11, 8), (7, 7)], false, buffer);
        }
        ToolbarAction::RotateRight => {
            path(
                &[
                    (5, 4),
                    (8, 3),
                    (11, 4),
                    (13, 7),
                    (13, 10),
                    (11, 13),
                    (8, 14),
                    (5, 13),
                ],
                false,
                buffer,
            );
            path(&[(5, 4), (5, 8), (9, 7)], false, buffer);
        }
        ToolbarAction::Crop => {
            path(&[(6, 3), (3, 3), (3, 6)], false, buffer);
            path(&[(10, 3), (13, 3), (13, 6)], false, buffer);
            path(&[(3, 10), (3, 13), (6, 13)], false, buffer);
            path(&[(13, 10), (13, 13), (10, 13)], false, buffer);
        }
        ToolbarAction::Picker => {
            path(&[(4, 12), (11, 5), (13, 7), (6, 14), (4, 14)], true, buffer);
            draw_icon_line(
                buffer, width, height, origin_x, origin_y, 10, 6, 12, 8, scale, thickness, color,
            );
            draw_icon_line(
                buffer, width, height, origin_x, origin_y, 3, 15, 7, 11, scale, thickness, color,
            );
        }
        ToolbarAction::Info => {
            path(
                &[
                    (8, 2),
                    (11, 3),
                    (13, 5),
                    (14, 8),
                    (13, 11),
                    (11, 13),
                    (8, 14),
                    (5, 13),
                    (3, 11),
                    (2, 8),
                    (3, 5),
                    (5, 3),
                ],
                true,
                buffer,
            );
            draw_icon_line(
                buffer, width, height, origin_x, origin_y, 8, 7, 8, 11, scale, thickness, color,
            );
            draw_rect(
                buffer,
                width,
                height,
                origin_x + (7.0 * scale) as i64,
                origin_y + (4.0 * scale) as i64,
                thickness,
                thickness,
                color,
            );
        }
        ToolbarAction::Gallery => {
            for row in 0..3 {
                for column in 0..3 {
                    draw_rect(
                        buffer,
                        width,
                        height,
                        origin_x + ((3 + column * 5) as f64 * scale).round() as i64,
                        origin_y + ((3 + row * 5) as f64 * scale).round() as i64,
                        thickness * 2,
                        thickness * 2,
                        color,
                    );
                }
            }
        }
        ToolbarAction::Delete => {
            path(&[(4, 5), (12, 5), (11, 13), (5, 13)], true, buffer);
            draw_icon_line(
                buffer, width, height, origin_x, origin_y, 3, 4, 13, 4, scale, thickness, color,
            );
            draw_icon_line(
                buffer, width, height, origin_x, origin_y, 6, 2, 10, 2, scale, thickness, color,
            );
            draw_icon_line(
                buffer, width, height, origin_x, origin_y, 7, 7, 7, 11, scale, thickness, color,
            );
            draw_icon_line(
                buffer, width, height, origin_x, origin_y, 9, 7, 9, 11, scale, thickness, color,
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_icon_line(
    buffer: &mut [u32],
    width: u32,
    height: u32,
    origin_x: i64,
    origin_y: i64,
    x0: i32,
    y0: i32,
    x1: i32,
    y1: i32,
    scale: f64,
    thickness: u32,
    color: u32,
) {
    let mut x0 = origin_x + (x0 as f64 * scale).round() as i64;
    let mut y0 = origin_y + (y0 as f64 * scale).round() as i64;
    let x1 = origin_x + (x1 as f64 * scale).round() as i64;
    let y1 = origin_y + (y1 as f64 * scale).round() as i64;
    let dx = (x1 - x0).abs();
    let sx = if x0 < x1 { 1 } else { -1 };
    let dy = -(y1 - y0).abs();
    let sy = if y0 < y1 { 1 } else { -1 };
    let mut error = dx + dy;

    loop {
        draw_rect(buffer, width, height, x0, y0, thickness, thickness, color);
        if x0 == x1 && y0 == y1 {
            break;
        }
        let doubled_error = 2 * error;
        if doubled_error >= dy {
            error += dy;
            x0 += sx;
        }
        if doubled_error <= dx {
            error += dx;
            y0 += sy;
        }
    }
}

/// Draws a transient bottom-center toast, positioned above the toolbar when
/// one is visible. Returns the drawn panel rectangle.
fn draw_toast(
    buffer: &mut [u32],
    width: u32,
    height: u32,
    scale_factor: f64,
    text: Option<&str>,
    above_toolbar: bool,
) -> Option<(i64, i64, u32, u32)> {
    let text = text?;
    if text.is_empty() || width == 0 || height == 0 {
        return None;
    }
    let font = INFO_FONT.as_ref()?;

    let ui_scale = scale_factor.clamp(1.0, 2.0);
    let scale = PxScale::from((13.0 * ui_scale) as f32);
    let scaled = font.as_scaled(scale);
    let padding_x = (16.0 * ui_scale).round() as u32;
    let padding_y = (9.0 * ui_scale).round() as u32;
    let accent_width = (3.0 * ui_scale).round().max(2.0) as u32;
    let margin = (16.0 * ui_scale).round() as i64;
    let gap = (8.0 * ui_scale).round() as i64;
    let max_text_width = width as i64
        - margin * 2
        - (padding_x * 2 + accent_width) as i64
        - (4.0 * ui_scale).round() as i64;

    let line = fit_text(&scaled, text, max_text_width.max(16) as f32);
    let text_px_width = text_width(&scaled, &line).ceil() as u32;
    let panel_width = (text_px_width + padding_x * 2 + accent_width).min(width);
    let panel_height = (scaled.height().ceil() as u32 + padding_y * 2).min(height);
    let panel_x = (width as i64 - panel_width as i64) / 2;
    let mut panel_y = height as i64 - margin - panel_height as i64;

    if above_toolbar && let Some(toolbar_layout) = toolbar::layout(width, height, scale_factor) {
        let (_, toolbar_y, _, _) = toolbar_layout.panel;
        panel_y = panel_y.min(toolbar_y - gap - panel_height as i64);
    }
    let panel_y = panel_y.max(0);

    draw_rect(
        buffer,
        width,
        height,
        panel_x,
        panel_y,
        panel_width,
        panel_height,
        0x181818,
    );
    draw_rect(
        buffer,
        width,
        height,
        panel_x,
        panel_y,
        accent_width,
        panel_height,
        0x4a90e2,
    );

    let text_x = panel_x + accent_width as i64 + padding_x as i64;
    let baseline = panel_y as f32 + (panel_height as f32 - scaled.height()) / 2.0 + scaled.ascent();
    draw_text(
        buffer,
        width,
        height,
        text_x,
        baseline.round() as i64,
        &line,
        font,
        scale,
    );

    Some((panel_x, panel_y, panel_width, panel_height))
}

fn text_width<F: Font>(scaled: &impl ScaleFont<F>, text: &str) -> f32 {
    text.chars()
        .map(|ch| scaled.h_advance(scaled.glyph_id(ch)))
        .sum()
}

fn fit_text<F: Font>(scaled: &impl ScaleFont<F>, text: &str, max_width: f32) -> String {
    if text_width(scaled, text) <= max_width {
        return text.to_string();
    }

    let ellipsis_width = scaled.h_advance(scaled.glyph_id('…'));
    let mut width = 0.0;
    let mut fitted = String::new();

    for ch in text.chars() {
        let advance = scaled.h_advance(scaled.glyph_id(ch));
        if width + advance + ellipsis_width > max_width {
            break;
        }
        width += advance;
        fitted.push(ch);
    }

    fitted.push('…');
    fitted
}

#[allow(clippy::too_many_arguments)]
fn draw_text(
    buffer: &mut [u32],
    width: u32,
    height: u32,
    x: i64,
    baseline: i64,
    text: &str,
    font: &FontRef,
    scale: PxScale,
) {
    let scaled = font.as_scaled(scale);
    let mut cursor_x = x as f32;

    for ch in text.chars() {
        let glyph_id = scaled.glyph_id(ch);
        let glyph = glyph_id.with_scale_and_position(scale, point(cursor_x, baseline as f32));

        if let Some(outlined) = font.outline_glyph(glyph) {
            let bounds = outlined.px_bounds();
            outlined.draw(|glyph_x, glyph_y, coverage| {
                let px = bounds.min.x as i64 + glyph_x as i64;
                let py = bounds.min.y as i64 + glyph_y as i64;
                if px < 0 || px >= width as i64 || py < 0 || py >= height as i64 {
                    return;
                }

                let index = (py as u32 * width + px as u32) as usize;
                let old = buffer[index];
                let inverse = 1.0 - coverage;
                let r = (((old >> 16) & 0xff) as f32 * inverse + 0xe8 as f32 * coverage) as u32;
                let g = (((old >> 8) & 0xff) as f32 * inverse + 0xe8 as f32 * coverage) as u32;
                let b = ((old & 0xff) as f32 * inverse + 0xe8 as f32 * coverage) as u32;
                buffer[index] = (r.min(255) << 16) | (g.min(255) << 8) | b.min(255);
            });
        }

        cursor_x += scaled.h_advance(glyph_id);
    }
}

#[cfg(test)]
mod tests {
    use super::draw_info_overlay;

    #[test]
    fn info_overlay_draws_panel_and_text() {
        let mut buffer = vec![0u32; 400 * 300];
        draw_info_overlay(
            &mut buffer,
            400,
            300,
            1.0,
            &["File: photo.jpg".to_string(), "Zoom: 100%".to_string()],
        );

        assert!(
            buffer.iter().any(|&pixel| pixel >> 16 & 0xff > 0x80
                && pixel >> 8 & 0xff > 0x80
                && pixel & 0xff > 0x80),
            "text pixels"
        );
        assert!(buffer.contains(&0x4a90e2), "accent bar");
        assert!(buffer.contains(&0x181818), "panel");
    }

    #[test]
    fn info_overlay_handles_empty_lines() {
        let mut buffer = vec![0u32; 400 * 300];
        draw_info_overlay(&mut buffer, 400, 300, 1.0, &[]);
        assert!(buffer.iter().all(|&pixel| pixel == 0));
    }

    #[test]
    fn crop_overlay_keeps_inside_and_dims_outside() {
        use super::draw_crop_overlay;

        let (width, height) = (400u32, 300u32);
        let mut buffer = vec![0xffffffu32; (width * height) as usize];
        draw_crop_overlay(&mut buffer, width, height, 1.0, 50, 40, 100, 80);

        let at = |x: u32, y: u32| buffer[(y * width + x) as usize];
        assert_eq!(at(100, 80), 0xffffff, "crop area stays untouched");
        assert_eq!(at(10, 10), 0x727272, "outside is dimmed");
        assert_eq!(at(70, 40), 0xf0f0f0, "border");
        assert_eq!(at(50, 40), 0x4a90e2, "corner handle");
        assert_eq!(at(150, 120), 0x4a90e2, "opposite corner handle");
    }

    #[test]
    fn toolbar_draws_panel_buttons_and_hover_state() {
        use super::draw_toolbar;
        use crate::toolbar::{ToolbarAction, ToolbarState};

        let (width, height) = (800u32, 600u32);
        let mut buffer = vec![0x202020u32; (width * height) as usize];
        draw_toolbar(
            &mut buffer,
            width,
            height,
            1.0,
            ToolbarState {
                hovered: Some(ToolbarAction::Delete),
                crop_active: true,
                picker_active: false,
                info_active: false,
            },
        );

        assert!(buffer.contains(&0x181818), "toolbar panel");
        assert!(buffer.contains(&0x4a90e2), "active crop button");
        assert!(buffer.contains(&0x3c3c3c), "hovered button");
        let layout = crate::toolbar::layout(width, height, 1.0).unwrap();
        for button in layout.buttons {
            let (x, y, button_width, _) = button.rect;
            let icon_area = (((y as u32) * width + x as u32) as usize)
                ..(((y as u32 + 20) * width + x as u32 + button_width) as usize);
            assert!(
                icon_area
                    .step_by(1)
                    .any(|index| buffer.get(index) == Some(&0xe8e8e8)),
                "icon for {:?}",
                button.action
            );
        }
        assert!(
            buffer.iter().any(|&pixel| pixel >> 16 & 0xff > 0x80
                && pixel >> 8 & 0xff > 0x80
                && pixel & 0xff > 0x80),
            "button labels"
        );
    }

    #[test]
    fn toast_draws_panel_text_above_toolbar() {
        use super::draw_toast;

        let (width, height) = (800u32, 600u32);
        let mut buffer = vec![0x202020u32; (width * height) as usize];
        let panel = draw_toast(
            &mut buffer,
            width,
            height,
            1.0,
            Some("Copied #112233"),
            true,
        )
        .expect("toast drawn");
        let toolbar = crate::toolbar::layout(width, height, 1.0).unwrap();
        assert!(
            panel.1 + panel.3 as i64 <= toolbar.panel.1,
            "sits above toolbar"
        );
        assert!(buffer.contains(&0x181818), "toast panel");
        assert!(buffer.contains(&0x4a90e2), "toast accent");
        assert!(
            buffer.iter().any(|&pixel| pixel >> 16 & 0xff > 0x80
                && pixel >> 8 & 0xff > 0x80
                && pixel & 0xff > 0x80),
            "toast text"
        );
    }

    #[test]
    fn toast_ignores_empty_text() {
        use super::draw_toast;

        let mut buffer = vec![0x202020u32; 100 * 100];
        assert!(draw_toast(&mut buffer, 100, 100, 1.0, None, false).is_none());
        assert!(draw_toast(&mut buffer, 100, 100, 1.0, Some(""), false).is_none());
        assert!(buffer.iter().all(|&pixel| pixel == 0x202020));
    }

    #[test]
    fn crop_overlay_ignores_empty_rect() {
        use super::draw_crop_overlay;

        let mut buffer = vec![0xffffffu32; 100 * 100];
        draw_crop_overlay(&mut buffer, 100, 100, 1.0, 10, 10, 0, 0);
        assert!(buffer.iter().all(|&pixel| pixel == 0xffffff));
    }
}
