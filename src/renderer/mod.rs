use ab_glyph::FontRef;
use once_cell::sync::Lazy;
use softbuffer::Surface;
use std::num::NonZeroU32;
use std::time::Instant;
use winit::window::Window;

use crate::scale::fit_scale;
use crate::toolbar::ToolbarState;
use crate::{App, debug_log};

mod crossfade;
mod drawing;
mod overlays;
mod text;
mod toolbar;

#[allow(unused_imports)]
pub(crate) use crossfade::{CROSSFADE_DURATION, SLIDE_DURATION, Crossfade, TransitionEffect};
#[cfg(test)]
pub(crate) use drawing::backdrop_pixel;
pub(crate) use drawing::{
    blend_over, draw_checkerboard, draw_crossfade_frame, draw_rect, draw_rgba, resize_rgba,
    IMAGE_BACKGROUND,
};
pub(crate) use overlays::{
    draw_arrows_overlay, draw_crop_overlay, draw_info_overlay, draw_rects_overlay, draw_toast,
    draw_toolbar, draw_update_button,
};

static INFO_FONT: Lazy<Option<FontRef<'static>>> = Lazy::new(|| {
    FontRef::try_from_slice(include_bytes!("../../assets/fonts/BeVietnamPro-Regular.ttf")).ok()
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
            sub_hovered: self.sub_toolbar_hover,
            crop_active: self.crop_active,
            arrow_active: self.arrow_active,
            draw_tool: self.draw_tool,
            picker_active: self.picker_active,
            info_active: self.show_info,
            slideshow_active: self.slideshow_active,
        };
        let toolbar_visible = self.toolbar_visible;
        let toast_text = self.active_toast().map(str::to_owned);
        let Some(surface) = self.surface.as_mut() else {
            return;
        };
        if self.render_rgba.is_none()
            || self.render_rgba_rotation != self.rotation
            || self.render_rgba_flip_h != self.flip_h
            || self.render_rgba_flip_v != self.flip_v
        {
            let Some(image) = self.image.as_ref() else {
                return;
            };

            let rgba = crate::view::apply_view_transform_rgba(
                image,
                self.rotation,
                self.flip_h,
                self.flip_v,
            );

            self.render_rgba = Some(rgba);
            self.render_rgba_rotation = self.rotation;
            self.render_rgba_flip_h = self.flip_h;
            self.render_rgba_flip_v = self.flip_v;
            self.render_scaled = None;
            self.render_scaled_size = None;
            self.render_scaled_filter = None;

            if self.verbose {
                debug_log("[DEBUG] render cache: rebuilt".to_string());
            }
        }

        let Some(rgba) = self.render_rgba.as_ref() else {
            return;
        };

        if self
            .crossfade
            .as_ref()
            .is_some_and(|crossfade| crossfade.is_finished(Instant::now()))
        {
            self.crossfade = None;
        }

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
            self.crossfade.as_mut(),
            show_info,
            info_lines,
            self.crop_active,
            self.crop_rect,
            &self.arrows,
            self.selected_arrow,
            &self.rects,
            self.selected_rect,
            toolbar_state,
            toolbar_visible,
            self.update_info.is_some(),
            self.update_hover,
            toast_text.as_deref(),
            self.show_checkerboard,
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
        match (self.flip_h, self.flip_v) {
            (true, true) => lines.push("Flip: H + V".to_string()),
            (true, false) => lines.push("Flip: Horizontal".to_string()),
            (false, true) => lines.push("Flip: Vertical".to_string()),
            (false, false) => {}
        }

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

        if self.update_info.is_some() {
            draw_update_button(
                &mut buffer,
                size.width,
                size.height,
                scale,
                self.update_hover,
            );
        }

        draw_toast(
            &mut buffer,
            size.width,
            size.height,
            scale,
            toast_text.as_deref(),
            false,
            false,
        );

        buffer.present().expect("failed to present framebuffer");

        if needs_redraw {
            window.request_redraw();
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn render_image(
    window: &Window,
    surface: &mut Surface<&Window, &Window>,
    image: &image::RgbaImage,
    zoom: f64,
    fit_to_window: bool,
    pan_x: f64,
    pan_y: f64,
    zoom_animating: bool,
    is_gif: bool,
    surface_size: &mut Option<(u32, u32)>,
    render_scaled: &mut Option<image::RgbaImage>,
    render_scaled_size: &mut Option<(u32, u32)>,
    render_scaled_filter: &mut Option<image::imageops::FilterType>,
    mut crossfade: Option<&mut Crossfade>,
    show_info: bool,
    info_lines: Vec<String>,
    crop_active: bool,
    crop_rect: Option<(u32, u32, u32, u32)>,
    arrows: &[crate::crop::Arrow],
    selected_arrow: Option<usize>,
    rects: &[crate::crop::Rect],
    selected_rect: Option<usize>,
    toolbar_state: ToolbarState,
    toolbar_visible: bool,
    update_available: bool,
    update_hovered: bool,
    toast_text: Option<&str>,
    show_checkerboard: bool,
    verbose: bool,
) {
    use std::num::NonZeroU32;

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

    let now = Instant::now();
    let crossfade_progress = crossfade
        .as_deref()
        .filter(|_| !zoom_animating)
        .map(|crossfade| crossfade.eased_progress(now))
        .filter(|progress| *progress < 1.0);

    if verbose {
        debug_log(format!(
            "[DEBUG] render: {}x{} -> {}x{}, dpi={:.2}, zoom={:.2}, filter={:?}, offset=({}, {}), crossfade={}",
            src_w, src_h, dst_w, dst_h, scale_factor, zoom, filter, offset_x, offset_y,
            crossfade_progress.is_some()
        ));
    }

    let resize_start = Instant::now();
    let copy_start = Instant::now();

    if let (Some(progress), Some(crossfade)) = (crossfade_progress, crossfade.as_deref_mut()) {
        draw_crossfade_frame(
            &mut buffer,
            size.width,
            size.height,
            scale_factor,
            image,
            dst_w,
            dst_h,
            offset_x,
            offset_y,
            filter,
            crossfade,
            progress,
            render_scaled,
            render_scaled_size,
            render_scaled_filter,
            show_checkerboard,
            verbose,
        );
    } else {
        // Transparent pixels composite over the checkerboard (when enabled) or
        // the same light backdrop Chrome uses, instead of leaking hidden RGB.
        if show_checkerboard {
            let cell_size = (12.0 * scale_factor).round().max(4.0) as u32;
            draw_checkerboard(
                &mut buffer,
                size.width,
                size.height,
                offset_x,
                offset_y,
                dst_w,
                dst_h,
                cell_size,
            );
        } else {
            draw_rect(
                &mut buffer,
                size.width,
                size.height,
                offset_x,
                offset_y,
                dst_w,
                dst_h,
                IMAGE_BACKGROUND,
            );
        }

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
                    buffer[index] = blend_over(buffer[index], pixel);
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
                *render_scaled = Some(resize_rgba(image, dst_w, dst_h, filter));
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
                        *pixel = blend_over(*pixel, rgba);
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
    }

    if !arrows.is_empty() {
        draw_arrows_overlay(
            &mut buffer,
            size.width,
            size.height,
            scale_factor,
            offset_x,
            offset_y,
            scale,
            dst_w,
            dst_h,
            arrows,
            selected_arrow,
        );
    }

    if !rects.is_empty() {
        draw_rects_overlay(
            &mut buffer,
            size.width,
            size.height,
            scale_factor,
            offset_x,
            offset_y,
            scale,
            dst_w,
            dst_h,
            rects,
            selected_rect,
        );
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

    if toolbar_visible {
        draw_toolbar(
            &mut buffer,
            size.width,
            size.height,
            scale_factor,
            toolbar_state,
        );
    }
    if update_available {
        draw_update_button(
            &mut buffer,
            size.width,
            size.height,
            scale_factor,
            update_hovered,
        );
    }
    draw_toast(
        &mut buffer,
        size.width,
        size.height,
        scale_factor,
        toast_text,
        true,
        toolbar_state.arrow_active,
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

mod tests;
