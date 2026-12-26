use ab_glyph::{Font, ScaleFont};
use crate::toolbar::ToolbarState;
use crate::toolbar::{self, ToolbarAction};
use super::drawing::draw_rect;
use super::text::{draw_text, fit_text, text_width};

#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_arrows_overlay(
    buffer: &mut [u32],
    width: u32,
    height: u32,
    scale_factor: f64,
    offset_x: i64,
    offset_y: i64,
    scale: f64,
    dst_w: u32,
    dst_h: u32,
    arrows: &[crate::crop::Arrow],
    selected: Option<usize>,
) {
    if width == 0 || height == 0 || !scale.is_finite() || scale <= 0.0 {
        return;
    }
    let clip_x0 = offset_x.max(0);
    let clip_y0 = offset_y.max(0);
    let clip_x1 = (offset_x + dst_w as i64).min(width as i64);
    let clip_y1 = (offset_y + dst_h as i64).min(height as i64);
    let color = crate::crop::ARROW_COLOR;

    for arrow in arrows {
        let screen_arrow = crate::crop::Arrow {
            start: (
                offset_x as f64 + arrow.start.0 * scale,
                offset_y as f64 + arrow.start.1 * scale,
            ),
            end: (
                offset_x as f64 + arrow.end.0 * scale,
                offset_y as f64 + arrow.end.1 * scale,
            ),
            head_length: arrow.head_length * scale,
            head_angle: arrow.head_angle,
        };
        let thickness = (crate::crop::arrow_thickness(arrow) * scale).max(1.0);
        crate::crop::rasterize_arrow(&screen_arrow, thickness, width, height, |x, y, cov| {
            if cov <= 0.0 || x < clip_x0 || x >= clip_x1 || y < clip_y0 || y >= clip_y1 {
                return;
            }
            let index = (y as u32 * width + x as u32) as usize;
            let old = buffer[index];
            let old_r = ((old >> 16) & 0xff) as f32;
            let old_g = ((old >> 8) & 0xff) as f32;
            let old_b = (old & 0xff) as f32;
            let inv = 1.0 - cov;
            let r = (color[0] as f32 * cov + old_r * inv)
                .round()
                .clamp(0.0, 255.0) as u32;
            let g = (color[1] as f32 * cov + old_g * inv)
                .round()
                .clamp(0.0, 255.0) as u32;
            let b = (color[2] as f32 * cov + old_b * inv)
                .round()
                .clamp(0.0, 255.0) as u32;
            buffer[index] = (r << 16) | (g << 8) | b;
        });
    }

    let Some(arrow) = selected.and_then(|index| arrows.get(index)) else {
        return;
    };
    let handle = (8.0 * scale_factor).round().clamp(6.0, 16.0) as i64;
    let half = handle / 2;
    let points = [
        (
            offset_x + (arrow.start.0 * scale).round() as i64,
            offset_y + (arrow.start.1 * scale).round() as i64,
        ),
        (
            offset_x + (arrow.end.0 * scale).round() as i64,
            offset_y + (arrow.end.1 * scale).round() as i64,
        ),
    ];
    for (hx, hy) in points {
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

#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_rects_overlay(
    buffer: &mut [u32],
    width: u32,
    height: u32,
    scale_factor: f64,
    offset_x: i64,
    offset_y: i64,
    scale: f64,
    dst_w: u32,
    dst_h: u32,
    rects: &[crate::crop::Rect],
    selected: Option<usize>,
) {
    if width == 0 || height == 0 || !scale.is_finite() || scale <= 0.0 {
        return;
    }
    let clip_x0 = offset_x.max(0);
    let clip_y0 = offset_y.max(0);
    let clip_x1 = (offset_x + dst_w as i64).min(width as i64);
    let clip_y1 = (offset_y + dst_h as i64).min(height as i64);
    let color = crate::crop::RECT_COLOR;

    for rect in rects {
        let screen_rect = crate::crop::Rect {
            x: offset_x as f64 + rect.x * scale,
            y: offset_y as f64 + rect.y * scale,
            width: rect.width * scale,
            height: rect.height * scale,
            thickness: rect.thickness * scale,
        };
        let thickness = (crate::crop::rect_thickness(rect) * scale).max(1.0);
        crate::crop::rasterize_rect(&screen_rect, thickness, width, height, |x, y, cov| {
            if cov <= 0.0 || x < clip_x0 || x >= clip_x1 || y < clip_y0 || y >= clip_y1 {
                return;
            }
            let index = (y as u32 * width + x as u32) as usize;
            blend_overlay_shape_pixel(buffer, index, color, cov);
        });
    }

    let Some(rect) = selected.and_then(|index| rects.get(index)) else {
        return;
    };
    let handle = (8.0 * scale_factor).round().clamp(6.0, 16.0) as i64;
    let half = handle / 2;
    let left = offset_x + (rect.x * scale).round() as i64;
    let right = offset_x + ((rect.x + rect.width) * scale).round() as i64;
    let top = offset_y + (rect.y * scale).round() as i64;
    let bottom = offset_y + ((rect.y + rect.height) * scale).round() as i64;
    let center_x = (left + right) / 2;
    let center_y = (top + bottom) / 2;
    let handles = [
        (left, top),
        (right, top),
        (left, bottom),
        (right, bottom),
        (center_x, top),
        (center_x, bottom),
        (left, center_y),
        (right, center_y),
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

pub(crate) fn blend_overlay_shape_pixel(
    buffer: &mut [u32],
    index: usize,
    color: [u8; 3],
    cov: f32,
) {
    let cov = cov.clamp(0.0, 1.0);
    if cov <= 0.0 {
        return;
    }
    let old = buffer[index];
    let old_r = ((old >> 16) & 0xff) as f32;
    let old_g = ((old >> 8) & 0xff) as f32;
    let old_b = (old & 0xff) as f32;
    let inv = 1.0 - cov;
    let r = (color[0] as f32 * cov + old_r * inv)
        .round()
        .clamp(0.0, 255.0) as u32;
    let g = (color[1] as f32 * cov + old_g * inv)
        .round()
        .clamp(0.0, 255.0) as u32;
    let b = (color[2] as f32 * cov + old_b * inv)
        .round()
        .clamp(0.0, 255.0) as u32;
    buffer[index] = (r << 16) | (g << 8) | b;
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_crop_overlay(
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

pub(crate) fn dim_pixels(pixels: &mut [u32]) {
    for pixel in pixels {
        let r = (((*pixel >> 16) & 0xff) * 45) / 100;
        let g = (((*pixel >> 8) & 0xff) * 45) / 100;
        let b = ((*pixel & 0xff) * 45) / 100;
        *pixel = (r << 16) | (g << 8) | b;
    }
}

pub(crate) fn draw_info_overlay(
    buffer: &mut [u32],
    width: u32,
    height: u32,
    scale_factor: f64,
    info_lines: &[String],
) {
    if info_lines.is_empty() || width < 100 || height < 100 {
        return;
    }
    let Some(font) = super::INFO_FONT.as_ref() else {
        return;
    };

    let ui_scale = scale_factor.clamp(1.0, 2.0);
    let font_size = (13.0 * ui_scale) as f32;
    let scale = ab_glyph::PxScale::from(font_size);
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

pub(crate) fn draw_toolbar(
    buffer: &mut [u32],
    width: u32,
    height: u32,
    scale_factor: f64,
    state: ToolbarState,
) {
    let Some(layout) = toolbar::layout(width, height, scale_factor) else {
        return;
    };
    let Some(font) = super::INFO_FONT.as_ref() else {
        return;
    };

    let ui_scale = scale_factor.clamp(1.0, 2.0);
    let scale = ab_glyph::PxScale::from((10.0 * ui_scale) as f32);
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
        let (label, paused) = if button.action == ToolbarAction::Slideshow {
            if state.slideshow_active {
                ("Stop", true)
            } else {
                ("Show", false)
            }
        } else {
            (button.label, false)
        };

        super::toolbar::draw_toolbar_icon(
            buffer,
            width,
            height,
            button.action,
            paused,
            x,
            y,
            button_width,
            ui_scale,
            icon_color,
        );

        let label_width = text_width(&scaled, label);
        let text_x = x as f32 + (button_width as f32 - label_width) / 2.0;
        let baseline = y as f32 + (22.0 * ui_scale) as f32 + scaled.ascent();
        draw_text(
            buffer,
            width,
            height,
            text_x.round() as i64,
            baseline.round() as i64,
            label,
            font,
            scale,
        );
    }

    if state.arrow_active {
        draw_sub_toolbar(buffer, width, height, scale_factor, state);
    }
}

pub(crate) fn draw_sub_toolbar(
    buffer: &mut [u32],
    width: u32,
    height: u32,
    scale_factor: f64,
    state: ToolbarState,
) {
    let Some(layout) = toolbar::sub_layout(width, height, scale_factor) else {
        return;
    };
    let Some(font) = super::INFO_FONT.as_ref() else {
        return;
    };

    let ui_scale = scale_factor.clamp(1.0, 2.0);
    let scale = ab_glyph::PxScale::from((10.0 * ui_scale) as f32);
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
        let active = state.is_draw_tool_active(button.tool);
        let hovered = state.sub_hovered == Some(button.tool);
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

        super::toolbar::draw_sub_toolbar_icon(
            buffer,
            width,
            height,
            button.tool,
            x,
            y,
            button_width,
            ui_scale,
            0xe8e8e8,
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

pub(crate) fn draw_update_button(
    buffer: &mut [u32],
    width: u32,
    height: u32,
    scale_factor: f64,
    hovered: bool,
) {
    const ICON_SIZE: f32 = 16.0;

    let Some((x, y, button_width, button_height)) =
        crate::updater::update_button_rect(width, height, scale_factor)
    else {
        return;
    };
    let background = if hovered { 0x5aa0f2 } else { 0x4a90e2 };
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

    let scale = scale_factor.clamp(1.0, 2.0) as f32;
    let origin_x = x as f32 + (button_width as f32 - ICON_SIZE * scale) / 2.0;
    let origin_y = y as f32 + (button_height as f32 - ICON_SIZE * scale) / 2.0;
    let shapes = [
        super::toolbar::icon_path(&[(8.0, 2.5), (8.0, 10.0)], false),
        super::toolbar::icon_path(&[(5.0, 7.2), (8.0, 10.2), (11.0, 7.2)], false),
        super::toolbar::icon_path(
            &[(3.0, 11.5), (3.0, 13.5), (13.0, 13.5), (13.0, 11.5)],
            false,
        ),
    ];
    super::toolbar::draw_icon_shapes(
        buffer, width, height, &shapes, origin_x, origin_y, scale, 0xffffff,
    );
}

pub(crate) fn draw_toast(
    buffer: &mut [u32],
    width: u32,
    height: u32,
    scale_factor: f64,
    text: Option<&str>,
    above_toolbar: bool,
    sub_toolbar_visible: bool,
) -> Option<(i64, i64, u32, u32)> {
    let text = text?;
    if text.is_empty() || width == 0 || height == 0 {
        return None;
    }
    let font = super::INFO_FONT.as_ref()?;

    let ui_scale = scale_factor.clamp(1.0, 2.0);
    let scale = ab_glyph::PxScale::from((13.0 * ui_scale) as f32);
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
        let mut top = toolbar_y;
        if sub_toolbar_visible
            && let Some(sub_layout) = toolbar::sub_layout(width, height, scale_factor)
        {
            top = top.min(sub_layout.panel.1);
        }
        panel_y = panel_y.min(top - gap - panel_height as i64);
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
