use std::time::Instant;

use image::RgbaImage;

use crate::debug_log;
use crate::scale::fit_scale;
use super::crossfade::{Crossfade, TransitionEffect};

/// Background Chrome paints behind a loaded image; transparent pixels show this.
pub(crate) const IMAGE_BACKGROUND: u32 = 0xe6e6e6;

pub(crate) fn backdrop_pixel(x: i64, y: i64, cell_size: u32, show_checkerboard: bool) -> u32 {
    if !show_checkerboard {
        return IMAGE_BACKGROUND;
    }
    let cell = cell_size.max(1) as i64;
    let cx = x.div_euclid(cell);
    let cy = y.div_euclid(cell);
    if (cx + cy).rem_euclid(2) == 0 {
        0xffffff
    } else {
        0xcccccc
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_checkerboard(
    buffer: &mut [u32],
    width: u32,
    height: u32,
    x: i64,
    y: i64,
    rect_width: u32,
    rect_height: u32,
    cell_size: u32,
) {
    if rect_width == 0 || rect_height == 0 {
        return;
    }
    let x0 = x.clamp(0, width as i64) as u32;
    let y0 = y.clamp(0, height as i64) as u32;
    let x1 = (x + rect_width as i64).clamp(0, width as i64) as u32;
    let y1 = (y + rect_height as i64).clamp(0, height as i64) as u32;
    if x0 >= x1 || y0 >= y1 {
        return;
    }

    for py in y0..y1 {
        let row_start = (py * width) as usize;
        let local_y = py as i64 - y;
        for px in x0..x1 {
            let local_x = px as i64 - x;
            buffer[row_start + px as usize] = backdrop_pixel(local_x, local_y, cell_size, true);
        }
    }
}

pub(crate) fn draw_rect(
    buffer: &mut [u32],
    width: u32,
    height: u32,
    x: i64,
    y: i64,
    rect_width: u32,
    rect_height: u32,
    color: u32,
) {
    if rect_width == 0 || rect_height == 0 {
        return;
    }
    let x0 = x.clamp(0, width as i64) as u32;
    let y0 = y.clamp(0, height as i64) as u32;
    let x1 = (x + rect_width as i64).clamp(0, width as i64) as u32;
    let y1 = (y + rect_height as i64).clamp(0, height as i64) as u32;
    if x0 >= x1 || y0 >= y1 {
        return;
    }

    for py in y0..y1 {
        let start = (py * width + x0) as usize;
        let end = (py * width + x1) as usize;
        buffer[start..end].fill(color);
    }
}

pub(crate) fn blend_over(dest: u32, rgba: &[u8]) -> u32 {
    let alpha = rgba[3] as u32;
    if alpha == 0 {
        return dest;
    }
    let r = rgba[0] as u32;
    let g = rgba[1] as u32;
    let b = rgba[2] as u32;
    if alpha == 255 {
        return (r << 16) | (g << 8) | b;
    }

    let inv = 255 - alpha;
    let old_r = (dest >> 16) & 0xff;
    let old_g = (dest >> 8) & 0xff;
    let old_b = dest & 0xff;
    let out_r = (r * alpha + old_r * inv + 127) / 255;
    let out_g = (g * alpha + old_g * inv + 127) / 255;
    let out_b = (b * alpha + old_b * inv + 127) / 255;
    (out_r << 16) | (out_g << 8) | out_b
}

/// `image::resize` assumes premultiplied alpha, while decoded RGBA is straight.
pub(crate) fn resize_rgba(
    image: &RgbaImage,
    width: u32,
    height: u32,
    filter: image::imageops::FilterType,
) -> RgbaImage {
    if image.width() == width && image.height() == height {
        return image.clone();
    }
    if image.pixels().all(|pixel| pixel.0[3] == 255) {
        return image::imageops::resize(image, width, height, filter);
    }

    let mut premultiplied = image.clone();
    for pixel in premultiplied.pixels_mut() {
        let alpha = pixel.0[3] as u32;
        if alpha == 0 {
            pixel.0[..3].fill(0);
        } else if alpha != 255 {
            for channel in &mut pixel.0[..3] {
                *channel = ((*channel as u32 * alpha + 127) / 255) as u8;
            }
        }
    }

    let mut resized = image::imageops::resize(&premultiplied, width, height, filter);
    for pixel in resized.pixels_mut() {
        let alpha = pixel.0[3] as u32;
        if alpha == 0 {
            pixel.0[..3].fill(0);
        } else if alpha != 255 {
            for channel in &mut pixel.0[..3] {
                *channel = ((*channel as u32 * 255 + alpha / 2) / alpha).min(255) as u8;
            }
        }
    }
    resized
}

pub(crate) fn draw_rgba(
    buffer: &mut [u32],
    width: u32,
    height: u32,
    image: &RgbaImage,
    x: i64,
    y: i64,
) {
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
            let pixel = &raw[src..src + 4];
            if pixel[3] == 0 {
                continue;
            }

            let index = (dy as u32 * width + dx as u32) as usize;
            buffer[index] = blend_over(buffer[index], pixel);
        }
    }
}

fn clipped_rect(
    offset_x: i64,
    offset_y: i64,
    rect_width: u32,
    rect_height: u32,
    width: u32,
    height: u32,
) -> (i64, i64, i64, i64) {
    let x0 = offset_x.clamp(0, width as i64);
    let y0 = offset_y.clamp(0, height as i64);
    let x1 = (offset_x + rect_width as i64).clamp(0, width as i64);
    let y1 = (offset_y + rect_height as i64).clamp(0, height as i64);
    (x0, y0, x1, y1)
}

/// Blends two fully composited frames using a 0..=256 fixed-point weight.
pub(crate) fn blend_frames(from: u32, to: u32, weight: u32) -> u32 {
    if weight == 0 {
        return from;
    }
    if weight >= 256 {
        return to;
    }
    let inverse = 256 - weight;
    let r = ((((from >> 16) & 0xff) * inverse + ((to >> 16) & 0xff) * weight + 128) >> 8) & 0xff;
    let g = ((((from >> 8) & 0xff) * inverse + ((to >> 8) & 0xff) * weight + 128) >> 8) & 0xff;
    let b = (((from & 0xff) * inverse + (to & 0xff) * weight + 128) >> 8) & 0xff;
    (r << 16) | (g << 8) | b
}

pub(crate) fn blend_pixel(buffer: &mut [u32], index: usize, color: u32, coverage: f32) {
    let coverage = coverage.clamp(0.0, 1.0);
    let destination = buffer[index];
    let mix = |shift: u32| {
        let source = ((color >> shift) & 0xff) as f32;
        let dest = ((destination >> shift) & 0xff) as f32;
        (source * coverage + dest * (1.0 - coverage))
            .round()
            .clamp(0.0, 255.0) as u32
    };
    buffer[index] = (mix(16) << 16) | (mix(8) << 8) | mix(0);
}

/// Draws the previous and current images as two complete frames (each over the
/// dark canvas with its own fit transform) blended by `progress`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_crossfade_frame(
    buffer: &mut [u32],
    width: u32,
    height: u32,
    scale_factor: f64,
    current: &RgbaImage,
    current_dst_w: u32,
    current_dst_h: u32,
    current_offset_x: i64,
    current_offset_y: i64,
    current_filter: image::imageops::FilterType,
    crossfade: &mut Crossfade,
    progress: f64,
    render_scaled: &mut Option<RgbaImage>,
    render_scaled_size: &mut Option<(u32, u32)>,
    render_scaled_filter: &mut Option<image::imageops::FilterType>,
    show_checkerboard: bool,
    verbose: bool,
) {
    let resize_start = Instant::now();
    let current_cache_key = (current_dst_w, current_dst_h);
    let current_cache_valid = *render_scaled_size == Some(current_cache_key)
        && *render_scaled_filter == Some(current_filter)
        && render_scaled.is_some();
    if !current_cache_valid {
        *render_scaled = Some(resize_rgba(current, current_dst_w, current_dst_h, current_filter));
        *render_scaled_size = Some(current_cache_key);
        *render_scaled_filter = Some(current_filter);
    }
    let resize_time = resize_start.elapsed();

    let prev_w = crossfade.prev_rgba.width();
    let prev_h = crossfade.prev_rgba.height();
    let prev_scale = if prev_w == 0 || prev_h == 0 {
        0.0
    } else if crossfade.fit_to_window {
        fit_scale(prev_w, prev_h, width, height)
    } else {
        crossfade.zoom
    };
    let prev_dst_w = (prev_w as f64 * prev_scale).round() as u32;
    let prev_dst_h = (prev_h as f64 * prev_scale).round() as u32;
    let prev_filter = if crossfade.is_gif {
        image::imageops::FilterType::Nearest
    } else if prev_scale < 1.0 {
        image::imageops::FilterType::Lanczos3
    } else {
        image::imageops::FilterType::CatmullRom
    };

    if prev_dst_w > 0 && prev_dst_h > 0 {
        let prev_cache_key = (prev_dst_w, prev_dst_h);
        let prev_cache_valid = crossfade.prev_scaled_size == Some(prev_cache_key)
            && crossfade.prev_scaled_filter == Some(prev_filter)
            && crossfade.prev_scaled.is_some();
        if !prev_cache_valid {
            crossfade.prev_scaled = Some(resize_rgba(
                &crossfade.prev_rgba,
                prev_dst_w,
                prev_dst_h,
                prev_filter,
            ));
            crossfade.prev_scaled_size = Some(prev_cache_key);
            crossfade.prev_scaled_filter = Some(prev_filter);
        }
    }

    let mut prev_offset_x =
        ((width as f64 - prev_dst_w as f64) / 2.0 + crossfade.pan_x * scale_factor).round() as i64;
    let prev_offset_y =
        ((height as f64 - prev_dst_h as f64) / 2.0 + crossfade.pan_y * scale_factor).round() as i64;
    let mut current_offset_x = current_offset_x;
    let is_slide = crossfade.effect != TransitionEffect::Fade;
    if is_slide {
        let progress = progress.clamp(0.0, 1.0);
        let shift = (progress * width as f64).round() as i64;
        let direction = match crossfade.effect {
            TransitionEffect::SlideLeft => -1,
            TransitionEffect::SlideRight => 1,
            TransitionEffect::Fade => 0,
        };
        prev_offset_x += direction * shift;
        current_offset_x += direction * (shift - width as i64);
    }

    let prev_clip = clipped_rect(
        prev_offset_x,
        prev_offset_y,
        prev_dst_w,
        prev_dst_h,
        width,
        height,
    );
    let current_clip = clipped_rect(
        current_offset_x,
        current_offset_y,
        current_dst_w,
        current_dst_h,
        width,
        height,
    );
    let prev_active = prev_dst_w > 0
        && prev_dst_h > 0
        && prev_clip.0 < prev_clip.2
        && prev_clip.1 < prev_clip.3;
    let current_active = current_clip.0 < current_clip.2 && current_clip.1 < current_clip.3;

    if !prev_active && !current_active {
        return;
    }

    let mut union_x0 = width as i64;
    let mut union_y0 = height as i64;
    let mut union_x1 = 0i64;
    let mut union_y1 = 0i64;
    if prev_active {
        union_x0 = union_x0.min(prev_clip.0);
        union_y0 = union_y0.min(prev_clip.1);
        union_x1 = union_x1.max(prev_clip.2);
        union_y1 = union_y1.max(prev_clip.3);
    }
    if current_active {
        union_x0 = union_x0.min(current_clip.0);
        union_y0 = union_y0.min(current_clip.1);
        union_x1 = union_x1.max(current_clip.2);
        union_y1 = union_y1.max(current_clip.3);
    }
    if union_x0 >= union_x1 || union_y0 >= union_y1 {
        return;
    }

    let new_layer = render_scaled.as_ref().unwrap();
    let new_raw = new_layer.as_raw();
    let new_layer_width = new_layer.width() as usize;
    let prev_layer = crossfade.prev_scaled.as_ref();
    let prev_raw: &[u8] = prev_layer.map_or(&[], |layer| layer.as_raw().as_slice());
    let prev_layer_width = prev_layer.map(RgbaImage::width).unwrap_or(0) as usize;

    let weight = (progress.clamp(0.0, 1.0) * 256.0).round().clamp(0.0, 256.0) as u32;
    let canvas = 0x202020u32;
    let cell_size = (12.0 * scale_factor).round().max(4.0) as u32;

    for py in union_y0..union_y1 {
        let prev_row = if prev_active && py >= prev_clip.1 && py < prev_clip.3 {
            Some((py - prev_offset_y) as usize * prev_layer_width)
        } else {
            None
        };
        let current_row = if current_active && py >= current_clip.1 && py < current_clip.3 {
            Some((py - current_offset_y) as usize * new_layer_width)
        } else {
            None
        };
        let dest_row = py as usize * width as usize;

        match (prev_row, current_row) {
            (None, None) => {}
            (Some(prev_row), None) => {
                for px in prev_clip.0..prev_clip.2 {
                    let sx = (px - prev_offset_x) as usize;
                    let index = (prev_row + sx) * 4;
                    let bg = backdrop_pixel(
                        px - prev_offset_x,
                        py - prev_offset_y,
                        cell_size,
                        show_checkerboard,
                    );
                    let from = blend_over(bg, &prev_raw[index..index + 4]);
                    buffer[dest_row + px as usize] = if is_slide {
                        from
                    } else {
                        blend_frames(from, canvas, weight)
                    };
                }
            }
            (None, Some(current_row)) => {
                for px in current_clip.0..current_clip.2 {
                    let sx = (px - current_offset_x) as usize;
                    let index = (current_row + sx) * 4;
                    let bg = backdrop_pixel(
                        px - current_offset_x,
                        py - current_offset_y,
                        cell_size,
                        show_checkerboard,
                    );
                    let to = blend_over(bg, &new_raw[index..index + 4]);
                    buffer[dest_row + px as usize] = if is_slide {
                        to
                    } else {
                        blend_frames(canvas, to, weight)
                    };
                }
            }
            (Some(prev_row), Some(current_row)) => {
                for px in union_x0..union_x1 {
                    let in_prev = px >= prev_clip.0 && px < prev_clip.2;
                    let in_current = px >= current_clip.0 && px < current_clip.2;
                    let from = if in_prev {
                        let sx = (px - prev_offset_x) as usize;
                        let index = (prev_row + sx) * 4;
                        let bg = backdrop_pixel(
                            px - prev_offset_x,
                            py - prev_offset_y,
                            cell_size,
                            show_checkerboard,
                        );
                        blend_over(bg, &prev_raw[index..index + 4])
                    } else {
                        canvas
                    };
                    let to = if in_current {
                        let sx = (px - current_offset_x) as usize;
                        let index = (current_row + sx) * 4;
                        let bg = backdrop_pixel(
                            px - current_offset_x,
                            py - current_offset_y,
                            cell_size,
                            show_checkerboard,
                        );
                        blend_over(bg, &new_raw[index..index + 4])
                    } else {
                        canvas
                    };
                    buffer[dest_row + px as usize] = if is_slide {
                        if in_current { to } else { from }
                    } else {
                        blend_frames(from, to, weight)
                    };
                }
            }
        }
    }

    if verbose {
        debug_log(format!(
            "[DEBUG] render: transition {:?} t={:.2}, prev={}x{}, current_cache={}, resize={}ms",
            crossfade.effect,
            progress,
            prev_dst_w,
            prev_dst_h,
            if current_cache_valid {
                "hit"
            } else {
                "rebuilt"
            },
            resize_time.as_millis()
        ));
    }
}
