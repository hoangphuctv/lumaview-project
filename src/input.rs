use winit::{
    event::{ElementState, KeyEvent},
    event_loop::ActiveEventLoop,
    keyboard::{KeyCode, PhysicalKey},
};

use crate::crop::{
    Arrow, ArrowDrag, ArrowDragMode, ArrowHandle, ArrowHit, CropDrag, CropDragMode, CropHandle,
    CropHit, CropRatio, Rect, RectDrag, RectDragMode, RectHandle, RectHit, arrow_hit_at,
    centered_crop, clamp_arrow, clamp_rect, constrain_arrow_move, constrain_rect_move,
    crop_from_drag, hit_test, moved_arrow, moved_crop, moved_rect, rect_hit_at, resized_arrow,
    resized_crop, resized_rect,
};
use crate::toolbar::DrawTool;
use crate::{App, debug_log};
use winit::window::CursorIcon;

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

fn arrow_cursor_icon(hit: Option<(usize, ArrowHit)>) -> Option<CursorIcon> {
    match hit? {
        (_, ArrowHit::Drag) => Some(CursorIcon::Move),
        (_, ArrowHit::Start | ArrowHit::End) => Some(CursorIcon::Pointer),
        (_, ArrowHit::None) => None,
    }
}

fn rect_cursor_icon(hit: Option<(usize, RectHit)>) -> Option<CursorIcon> {
    match hit? {
        (_, RectHit::Move) => Some(CursorIcon::Move),
        (_, RectHit::Resize(handle)) => Some(match handle {
            RectHandle::TopLeft | RectHandle::BottomRight => CursorIcon::NwseResize,
            RectHandle::TopRight | RectHandle::BottomLeft => CursorIcon::NeswResize,
            RectHandle::Top | RectHandle::Bottom => CursorIcon::NsResize,
            RectHandle::Left | RectHandle::Right => CursorIcon::EwResize,
        }),
        (_, RectHit::None) => None,
    }
}

impl App {
    pub(crate) fn toolbar_action_at(
        &self,
        logical_x: f64,
        logical_y: f64,
    ) -> Option<crate::toolbar::ToolbarAction> {
        if self.gallery_mode {
            return None;
        }
        let window = self.window?;
        let size = window.inner_size();
        let scale_factor = window.scale_factor();
        let layout = crate::toolbar::layout(size.width, size.height, scale_factor)?;
        layout.hit_test(logical_x * scale_factor, logical_y * scale_factor)
    }

    pub(crate) fn sub_toolbar_action_at(&self, logical_x: f64, logical_y: f64) -> Option<DrawTool> {
        if self.gallery_mode || !self.arrow_active {
            return None;
        }
        let window = self.window?;
        let size = window.inner_size();
        let scale_factor = window.scale_factor();
        let layout = crate::toolbar::sub_layout(size.width, size.height, scale_factor)?;
        layout.hit_test(logical_x * scale_factor, logical_y * scale_factor)
    }

    pub(crate) fn update_toolbar_hover(&mut self) {
        let hovered = self.toolbar_action_at(self.cursor_x, self.cursor_y);
        let sub_hovered = self.sub_toolbar_action_at(self.cursor_x, self.cursor_y);
        if hovered == self.toolbar_hover && sub_hovered == self.sub_toolbar_hover {
            return;
        }
        self.toolbar_hover = hovered;
        self.sub_toolbar_hover = sub_hovered;
        if let Some(window) = self.window {
            window.request_redraw();
        }
    }

    pub(crate) fn update_icon_at(&self, logical_x: f64, logical_y: f64) -> bool {
        if self.update_info.is_none() {
            return false;
        }
        let Some(window) = self.window else {
            return false;
        };
        let size = window.inner_size();
        let scale_factor = window.scale_factor();
        crate::updater::update_button_hit_test(
            size.width,
            size.height,
            scale_factor,
            logical_x * scale_factor,
            logical_y * scale_factor,
        )
    }

    pub(crate) fn update_update_hover(&mut self) {
        let hovered = self.update_icon_at(self.cursor_x, self.cursor_y);
        if hovered == self.update_hover {
            return;
        }
        self.update_hover = hovered;
        if let Some(window) = self.window {
            if !self.crop_active && !self.arrow_active && !self.picker_active {
                window.set_cursor(if hovered {
                    CursorIcon::Pointer
                } else {
                    CursorIcon::Default
                });
            }
        }
    }

    fn draw_tool_toast_text(&self) -> String {
        match self.draw_tool {
            DrawTool::Arrow => {
                "Arrow: kéo để vẽ mũi tên, kéo để chỉnh, Delete xóa, Enter lưu, Esc hủy"
                    .to_string()
            }
            DrawTool::Rectangle => {
                "Rect: kéo để vẽ hình chữ nhật, kéo cạnh/góc để chỉnh, Delete xóa, Enter lưu, Esc hủy"
                    .to_string()
            }
        }
    }

    pub(crate) fn select_draw_tool(&mut self, tool: DrawTool) {
        if !self.arrow_active || self.draw_tool == tool {
            return;
        }
        self.draw_tool = tool;
        self.arrow_drag = None;
        self.rect_drag = None;
        self.selected_arrow = None;
        self.selected_rect = None;
        self.show_toast(self.draw_tool_toast_text());
        self.update_window_title();
        if let Some(window) = self.window {
            window.set_cursor(CursorIcon::Crosshair);
            window.request_redraw();
        }
    }

    pub(crate) fn trigger_toolbar_action(&mut self, action: crate::toolbar::ToolbarAction) {
        use crate::toolbar::ToolbarAction;

        match action {
            ToolbarAction::Prev => self.prev_image(),
            ToolbarAction::Next => self.next_image(),
            ToolbarAction::ZoomOut | ToolbarAction::ZoomIn => {
                let factor = if action == ToolbarAction::ZoomIn {
                    1.25
                } else {
                    0.8
                };
                // Anchor with the button click at the window center instead of
                // the toolbar position at the bottom edge.
                if let Some(window) = self.window {
                    let scale_factor = window.scale_factor();
                    let size = window.inner_size();
                    let center_x = size.width as f64 / scale_factor / 2.0;
                    let center_y = size.height as f64 / scale_factor / 2.0;
                    let (saved_x, saved_y) = (self.cursor_x, self.cursor_y);
                    self.cursor_x = center_x;
                    self.cursor_y = center_y;
                    self.zoom_by(factor);
                    self.cursor_x = saved_x;
                    self.cursor_y = saved_y;
                } else {
                    self.zoom_by(factor);
                }
            }
            ToolbarAction::Fit => self.reset_view(),
            ToolbarAction::RotateLeft => {
                if !self.crop_active && !self.arrow_active {
                    self.rotate(-90);
                }
            }
            ToolbarAction::RotateRight => {
                if !self.crop_active && !self.arrow_active {
                    self.rotate(90);
                }
            }
            ToolbarAction::Crop => self.toggle_crop(),
            ToolbarAction::Arrow => self.toggle_arrow(),
            ToolbarAction::Picker => self.toggle_picker(),
            ToolbarAction::Info => {
                self.show_info = !self.show_info;
                self.update_window_title();
                if let Some(window) = self.window {
                    window.request_redraw();
                }
            }
            ToolbarAction::Gallery => self.toggle_gallery(),
            ToolbarAction::Delete => {
                if !self.crop_active && !self.arrow_active {
                    self.delete_current_image();
                }
            }
            ToolbarAction::Slideshow => {
                if !self.crop_active && !self.arrow_active {
                    self.toggle_slideshow();
                }
            }
        }
    }

    fn crop_dimensions(&self) -> Option<(u32, u32)> {
        let image = self.image.as_ref()?;
        if matches!(self.rotation.rem_euclid(360), 90 | 270) {
            Some((image.height(), image.width()))
        } else {
            Some((image.width(), image.height()))
        }
    }

    fn crop_toast_text(&self, detail: Option<&str>) -> String {
        let keys = "1/2/3 chọn tỷ lệ, F tự do, Enter lưu, Esc hủy";
        match detail {
            Some(detail) => format!("Crop {}: {} - {keys}", self.crop_ratio.label(), detail),
            None => format!(
                "Crop {}: kéo chọn hoặc kéo cạnh/góc, {keys}",
                self.crop_ratio.label()
            ),
        }
    }

    pub(crate) fn toggle_crop(&mut self) {
        if !self.crop_active && self.image.is_none() {
            return;
        }
        self.crop_active = !self.crop_active;
        self.crop_drag = None;
        if self.crop_active {
            self.cancel_arrow_state();
            self.picker_active = false;
            self.crop_rect = self
                .crop_dimensions()
                .map(|(width, height)| centered_crop(width, height, self.crop_ratio));
            let toast = self.crop_toast_text(None);
            self.show_toast(toast);
        } else {
            self.crop_ratio = CropRatio::Free;
            self.crop_rect = None;
            self.clear_toast();
        }
        self.update_window_title();
        if let Some(window) = self.window {
            window.set_cursor(if self.crop_active {
                CursorIcon::Crosshair
            } else {
                CursorIcon::Default
            });
            window.request_redraw();
        }
    }

    pub(crate) fn choose_crop_ratio(&mut self, ratio: CropRatio) {
        if self.arrow_active {
            return;
        }
        if !self.crop_active {
            if self.image.is_none() {
                return;
            }
            // Picking a ratio from the normal view starts crop mode with it.
            self.crop_ratio = ratio;
            self.toggle_crop();
            return;
        }
        self.set_crop_ratio(ratio);
    }

    pub(crate) fn set_crop_ratio(&mut self, ratio: CropRatio) {
        if !self.crop_active {
            return;
        }
        self.crop_ratio = ratio;
        self.crop_drag = None;
        self.crop_rect = self
            .crop_dimensions()
            .map(|(width, height)| centered_crop(width, height, ratio));
        let toast = self.crop_toast_text(None);
        self.show_toast(toast);
        self.update_window_title();
        if let Some(window) = self.window {
            window.request_redraw();
        }
    }

    pub(crate) fn toggle_picker(&mut self) {
        self.picker_active = !self.picker_active;
        self.picker_color = None;
        if self.picker_active {
            if self.crop_active {
                self.toggle_crop();
            }
            self.cancel_arrow_state();
            self.update_picker_sample();
            if self.picker_color.is_none() {
                self.show_toast("Picker: move cursor over image".to_string());
            }
        } else {
            self.clear_toast();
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
        self.show_toast(color.map_or_else(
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

    fn crop_image_point(&self, x: f64, y: f64) -> Option<(f64, f64)> {
        let window = self.window?;
        let image = self.image.as_ref()?;
        let scale = self.render_scale(self.zoom)?;
        let (w, h) = if self.rotation.rem_euclid(360) == 90 || self.rotation.rem_euclid(360) == 270
        {
            (image.height(), image.width())
        } else {
            (image.width(), image.height())
        };
        let size = window.inner_size();
        let ox =
            size.width as f64 / window.scale_factor() / 2.0 - w as f64 * scale / 2.0 + self.pan_x;
        let oy =
            size.height as f64 / window.scale_factor() / 2.0 - h as f64 * scale / 2.0 + self.pan_y;
        Some(((x - ox) / scale, (y - oy) / scale))
    }

    fn crop_hit(&self) -> Option<CropHit> {
        let scale = self.render_scale(self.zoom)?;
        let point = self.crop_image_point(self.cursor_x, self.cursor_y)?;
        let rect = self.crop_rect?;
        hit_test(rect, point, 8.0 / scale.max(0.001))
    }

    pub(crate) fn start_crop_drag(&mut self) {
        let Some(point) = self.crop_image_point(self.cursor_x, self.cursor_y) else {
            return;
        };
        let Some((bounds_w, bounds_h)) = self.crop_dimensions() else {
            return;
        };
        let rect = self.crop_rect.unwrap_or((0, 0, 0, 0));
        let mode = match self.crop_hit() {
            Some(CropHit::Resize(handle)) => CropDragMode::Resize(handle),
            Some(CropHit::Move) => CropDragMode::Move,
            None => CropDragMode::New,
        };

        if mode == CropDragMode::New {
            let x = point.0.clamp(0.0, bounds_w.saturating_sub(1) as f64) as u32;
            let y = point.1.clamp(0.0, bounds_h.saturating_sub(1) as f64) as u32;
            self.crop_rect = Some((x, y, 1, 1));
        }

        self.crop_drag = Some(CropDrag {
            mode,
            start_image: point,
            start_rect: rect,
        });
        let toast = self.crop_toast_text(Some("kéo chọn vùng"));
        self.show_toast(toast);

        if let Some(window) = self.window {
            window.request_redraw();
        }
    }

    pub(crate) fn update_crop_drag(&mut self) {
        if !self.crop_active {
            return;
        }
        let Some(drag) = self.crop_drag else {
            return;
        };
        let Some((bounds_w, bounds_h)) = self.crop_dimensions() else {
            return;
        };
        let Some(point) = self.crop_image_point(self.cursor_x, self.cursor_y) else {
            return;
        };

        let bounds = (bounds_w, bounds_h);
        let rect = match drag.mode {
            CropDragMode::New => {
                crop_from_drag(drag.start_image, point, bounds_w, bounds_h, self.crop_ratio)
            }
            CropDragMode::Move => moved_crop(
                drag.start_rect,
                point.0 - drag.start_image.0,
                point.1 - drag.start_image.1,
                bounds,
            ),
            CropDragMode::Resize(handle) => {
                resized_crop(drag.start_rect, handle, point, bounds, self.crop_ratio)
            }
        };

        self.crop_rect = Some(rect);
    }

    pub(crate) fn finish_crop_drag(&mut self) {
        self.update_crop_drag();
        self.crop_drag = None;

        if let Some((_, _, width, height)) = self.crop_rect {
            let detail = format!("{width} x {height}");
            let toast = self.crop_toast_text(Some(&detail));
            self.show_toast(toast);
        }
        self.update_window_title();

        if let Some(window) = self.window {
            window.set_cursor(CursorIcon::Crosshair);
            window.request_redraw();
        }
    }

    pub(crate) fn update_crop_cursor_icon(&self) {
        let Some(window) = self.window else {
            return;
        };
        let icon = match self.crop_hit() {
            Some(CropHit::Resize(handle)) => match handle {
                CropHandle::TopLeft | CropHandle::BottomRight => CursorIcon::NwseResize,
                CropHandle::TopRight | CropHandle::BottomLeft => CursorIcon::NeswResize,
                CropHandle::Top | CropHandle::Bottom => CursorIcon::NsResize,
                CropHandle::Left | CropHandle::Right => CursorIcon::EwResize,
            },
            Some(CropHit::Move) => CursorIcon::Move,
            None => CursorIcon::Crosshair,
        };
        window.set_cursor(icon);
    }

    pub(crate) fn cancel_arrow_state(&mut self) {
        self.arrow_active = false;
        self.arrow_drag = None;
        self.rect_drag = None;
        self.arrows.clear();
        self.rects.clear();
        self.selected_arrow = None;
        self.selected_rect = None;
        self.sub_toolbar_hover = None;
    }

    pub(crate) fn toggle_arrow(&mut self) {
        if !self.arrow_active && self.image.is_none() {
            return;
        }
        self.arrow_active = !self.arrow_active;
        self.arrow_drag = None;
        self.rect_drag = None;
        if self.arrow_active {
            if self.crop_active {
                self.toggle_crop();
            }
            self.picker_active = false;
            self.picker_color = None;
            self.dragging = false;
            self.arrows.clear();
            self.rects.clear();
            self.selected_arrow = None;
            self.selected_rect = None;
            self.sub_toolbar_hover = None;
            self.show_toast(self.draw_tool_toast_text());
        } else {
            self.arrows.clear();
            self.rects.clear();
            self.selected_arrow = None;
            self.selected_rect = None;
            self.sub_toolbar_hover = None;
            self.clear_toast();
        }
        self.update_window_title();
        if let Some(window) = self.window {
            window.set_cursor(if self.arrow_active {
                CursorIcon::Crosshair
            } else {
                CursorIcon::Default
            });
            window.request_redraw();
        }
    }

    fn arrow_hit(&self) -> Option<(usize, ArrowHit)> {
        let scale = self.render_scale(self.zoom)?;
        let point = self.crop_image_point(self.cursor_x, self.cursor_y)?;
        let tolerance = 8.0 / scale.max(0.001);
        arrow_hit_at(&self.arrows, point, tolerance)
    }

    fn rect_hit(&self) -> Option<(usize, RectHit)> {
        let scale = self.render_scale(self.zoom)?;
        let point = self.crop_image_point(self.cursor_x, self.cursor_y)?;
        let tolerance = 8.0 / scale.max(0.001);
        rect_hit_at(&self.rects, point, tolerance)
    }

    fn clamped_image_point(&self, point: (f64, f64)) -> Option<(f64, f64)> {
        let (bounds_w, bounds_h) = self.crop_dimensions()?;
        Some((
            point.0.clamp(0.0, bounds_w.saturating_sub(1) as f64),
            point.1.clamp(0.0, bounds_h.saturating_sub(1) as f64),
        ))
    }

    fn begin_arrow_drag_from_hit(&mut self, index: usize, hit: ArrowHit, point: (f64, f64)) {
        let mode = match hit {
            ArrowHit::Drag => ArrowDragMode::Move,
            ArrowHit::Start => ArrowDragMode::Resize(ArrowHandle::Start),
            ArrowHit::End => ArrowDragMode::Resize(ArrowHandle::End),
            ArrowHit::None => return,
        };
        self.selected_arrow = Some(index);
        self.selected_rect = None;
        self.rect_drag = None;
        self.arrow_drag = Some(ArrowDrag {
            mode,
            index,
            start_image: point,
            start_arrow: self.arrows[index],
        });
    }

    fn begin_rect_drag_from_hit(&mut self, index: usize, hit: RectHit, point: (f64, f64)) {
        let mode = match hit {
            RectHit::Move => RectDragMode::Move,
            RectHit::Resize(handle) => RectDragMode::Resize(handle),
            RectHit::None => return,
        };
        self.selected_rect = Some(index);
        self.selected_arrow = None;
        self.arrow_drag = None;
        self.rect_drag = Some(RectDrag {
            mode,
            index,
            start_image: point,
            start_rect: self.rects[index],
        });
    }

    pub(crate) fn start_arrow_drag(&mut self) {
        let Some(point) = self.crop_image_point(self.cursor_x, self.cursor_y) else {
            return;
        };
        let Some(clamped) = self.clamped_image_point(point) else {
            return;
        };
        let Some((bounds_w, bounds_h)) = self.crop_dimensions() else {
            return;
        };

        let arrow_hit = self.arrow_hit();
        let rect_hit = self.rect_hit();
        let prefer_rect = self.draw_tool == DrawTool::Rectangle;

        let mut handled = false;
        if prefer_rect {
            if let Some((index, hit)) = rect_hit {
                self.begin_rect_drag_from_hit(index, hit, point);
                handled = true;
            } else if let Some((index, hit)) = arrow_hit {
                self.begin_arrow_drag_from_hit(index, hit, point);
                handled = true;
            }
        } else if let Some((index, hit)) = arrow_hit {
            self.begin_arrow_drag_from_hit(index, hit, point);
            handled = true;
        } else if let Some((index, hit)) = rect_hit {
            self.begin_rect_drag_from_hit(index, hit, point);
            handled = true;
        }

        if !handled {
            match self.draw_tool {
                DrawTool::Arrow => {
                    let arrow = Arrow::new(clamped, clamped, bounds_w, bounds_h);
                    self.arrows.push(arrow);
                    let index = self.arrows.len() - 1;
                    self.selected_arrow = Some(index);
                    self.selected_rect = None;
                    self.rect_drag = None;
                    self.arrow_drag = Some(ArrowDrag {
                        mode: ArrowDragMode::New,
                        index,
                        start_image: clamped,
                        start_arrow: arrow,
                    });
                }
                DrawTool::Rectangle => {
                    let rect = Rect::new(clamped, clamped, bounds_w, bounds_h);
                    self.rects.push(rect);
                    let index = self.rects.len() - 1;
                    self.selected_rect = Some(index);
                    self.selected_arrow = None;
                    self.arrow_drag = None;
                    self.rect_drag = Some(RectDrag {
                        mode: RectDragMode::New,
                        index,
                        start_image: clamped,
                        start_rect: rect,
                    });
                }
            }
        }

        if let Some(window) = self.window {
            window.request_redraw();
        }
    }

    pub(crate) fn update_arrow_drag(&mut self) {
        if !self.arrow_active {
            return;
        }
        if self.rect_drag.is_some() {
            self.update_rect_drag();
            return;
        }
        let Some(drag) = self.arrow_drag else {
            return;
        };
        let Some(raw_point) = self.crop_image_point(self.cursor_x, self.cursor_y) else {
            return;
        };
        let Some(point) = self.clamped_image_point(raw_point) else {
            return;
        };
        let Some((bounds_w, bounds_h)) = self.crop_dimensions() else {
            return;
        };

        let updated = match drag.mode {
            ArrowDragMode::New => resized_arrow(&drag.start_arrow, ArrowHandle::End, point),
            ArrowDragMode::Resize(handle) => resized_arrow(&drag.start_arrow, handle, point),
            ArrowDragMode::Move => {
                let (dx, dy) = constrain_arrow_move(
                    &drag.start_arrow,
                    raw_point.0 - drag.start_image.0,
                    raw_point.1 - drag.start_image.1,
                    bounds_w,
                    bounds_h,
                );
                moved_arrow(&drag.start_arrow, dx, dy)
            }
        };
        if let Some(arrow) = self.arrows.get_mut(drag.index) {
            *arrow = clamp_arrow(&updated, bounds_w, bounds_h);
        }
    }

    fn update_rect_drag(&mut self) {
        if !self.arrow_active {
            return;
        }
        let Some(drag) = self.rect_drag else {
            return;
        };
        let Some(raw_point) = self.crop_image_point(self.cursor_x, self.cursor_y) else {
            return;
        };
        let Some(point) = self.clamped_image_point(raw_point) else {
            return;
        };
        let Some((bounds_w, bounds_h)) = self.crop_dimensions() else {
            return;
        };

        let updated = match drag.mode {
            RectDragMode::New => Rect::new(drag.start_image, point, bounds_w, bounds_h),
            RectDragMode::Resize(handle) => {
                resized_rect(&drag.start_rect, handle, point, bounds_w, bounds_h)
            }
            RectDragMode::Move => {
                let (dx, dy) = constrain_rect_move(
                    &drag.start_rect,
                    raw_point.0 - drag.start_image.0,
                    raw_point.1 - drag.start_image.1,
                    bounds_w,
                    bounds_h,
                );
                moved_rect(&drag.start_rect, dx, dy)
            }
        };
        if let Some(rect) = self.rects.get_mut(drag.index) {
            *rect = clamp_rect(&updated, bounds_w, bounds_h);
        }
    }

    pub(crate) fn finish_arrow_drag(&mut self) {
        self.update_arrow_drag();
        if let Some(drag) = self.rect_drag.take() {
            if let Some(rect) = self.rects.get(drag.index) {
                let scale = self.render_scale(self.zoom).unwrap_or(1.0).max(0.001);
                let min_size = 4.0 / scale;
                if drag.mode == RectDragMode::New
                    && (rect.width < min_size || rect.height < min_size)
                {
                    self.rects.remove(drag.index);
                    self.selected_rect = None;
                } else {
                    self.selected_rect = Some(drag.index);
                }
            } else {
                self.selected_rect = None;
            }
            if let Some(window) = self.window {
                window.request_redraw();
            }
            self.update_arrow_cursor_icon();
            return;
        }
        let Some(drag) = self.arrow_drag.take() else {
            return;
        };
        if let Some(arrow) = self.arrows.get(drag.index) {
            let scale = self.render_scale(self.zoom).unwrap_or(1.0).max(0.001);
            let min_length = 4.0 / scale;
            if drag.mode == ArrowDragMode::New && arrow.length() < min_length {
                self.arrows.remove(drag.index);
                self.selected_arrow = None;
            } else {
                self.selected_arrow = Some(drag.index);
            }
        } else {
            self.selected_arrow = None;
        }

        if let Some(window) = self.window {
            window.request_redraw();
        }
        self.update_arrow_cursor_icon();
    }

    pub(crate) fn update_arrow_cursor_icon(&self) {
        let Some(window) = self.window else {
            return;
        };
        if self
            .toolbar_action_at(self.cursor_x, self.cursor_y)
            .is_some()
            || self
                .sub_toolbar_action_at(self.cursor_x, self.cursor_y)
                .is_some()
        {
            window.set_cursor(CursorIcon::Pointer);
            return;
        }
        let arrow_hit = self.arrow_hit();
        let rect_hit = self.rect_hit();
        let icon = match self.draw_tool {
            DrawTool::Arrow => arrow_cursor_icon(arrow_hit)
                .or_else(|| rect_cursor_icon(rect_hit))
                .unwrap_or(CursorIcon::Crosshair),
            DrawTool::Rectangle => rect_cursor_icon(rect_hit)
                .or_else(|| arrow_cursor_icon(arrow_hit))
                .unwrap_or(CursorIcon::Crosshair),
        };
        window.set_cursor(icon);
    }

    pub(crate) fn delete_selected_arrow(&mut self) {
        if self.selected_arrow.is_none() && self.selected_rect.is_none() {
            let toast = match self.draw_tool {
                DrawTool::Arrow => "Arrow: chưa chọn mũi tên nào".to_string(),
                DrawTool::Rectangle => "Rect: chưa chọn hình chữ nhật nào".to_string(),
            };
            self.show_toast(toast);
            self.update_window_title();
            return;
        }
        if let Some(index) = self.selected_arrow.take()
            && index < self.arrows.len()
        {
            self.arrows.remove(index);
        }
        if let Some(index) = self.selected_rect.take()
            && index < self.rects.len()
        {
            self.rects.remove(index);
        }
        self.arrow_drag = None;
        self.rect_drag = None;
        if let Some(window) = self.window {
            window.request_redraw();
        }
    }

    pub(crate) fn undo_arrow(&mut self) {
        self.arrow_drag = None;
        self.rect_drag = None;
        let removed = match self.draw_tool {
            DrawTool::Arrow => {
                if self.arrows.pop().is_some() {
                    true
                } else {
                    self.rects.pop().is_some()
                }
            }
            DrawTool::Rectangle => {
                if self.rects.pop().is_some() {
                    true
                } else {
                    self.arrows.pop().is_some()
                }
            }
        };
        if removed {
            self.selected_arrow = None;
            self.selected_rect = None;
            if let Some(window) = self.window {
                window.request_redraw();
            }
        }
    }

    pub(crate) fn copy_picker_color(&mut self) {
        let Some(color) = self.picker_color else {
            self.show_toast("Picker: move cursor over image first".to_string());
            self.update_window_title();
            return;
        };
        let text = format!("#{:02X}{:02X}{:02X}", color[0], color[1], color[2]);
        match arboard::Clipboard::new().and_then(|mut clipboard| clipboard.set_text(text.clone())) {
            Ok(()) => self.show_toast(format!("Copied {text}")),
            Err(error) => {
                self.show_toast("Picker: clipboard unavailable".to_string());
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

        if code == KeyCode::KeyU {
            if self.update_info.is_some() {
                self.apply_update(event_loop);
            }
            return;
        }

        if code == KeyCode::KeyZ
            && (self.modifiers.state().control_key() || self.modifiers.state().super_key())
        {
            if self.arrow_active {
                self.undo_arrow();
            } else {
                self.undo_triage();
            }
            return;
        }

        if self.gallery_mode {
            match code {
                KeyCode::Backquote => self.toggle_gallery(),
                KeyCode::Escape => self.toggle_gallery(),
                KeyCode::Enter => self.open_gallery_index(self.image_index),
                KeyCode::Delete | KeyCode::Backspace => self.delete_current_image(),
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
                if self.crop_active {
                    self.toggle_crop();
                    return;
                }
                if self.arrow_active {
                    self.toggle_arrow();
                    return;
                }
                if self.fullscreen {
                    self.toggle_fullscreen();
                } else {
                    self.save_config();
                    event_loop.exit();
                }
            }
            KeyCode::Space => self.toggle_fullscreen(),
            KeyCode::Digit0 | KeyCode::Numpad0
                if self.modifiers.state().control_key() || self.modifiers.state().super_key() =>
            {
                if !self.crop_active && !self.arrow_active {
                    self.toggle_actual_size();
                }
            }
            KeyCode::Digit0 | KeyCode::Numpad0 => {
                self.reset_view();
            }
            KeyCode::KeyZ
                if !self.modifiers.state().control_key()
                    && !self.modifiers.state().super_key() =>
            {
                if !self.crop_active && !self.arrow_active {
                    self.toggle_actual_size();
                }
            }
            KeyCode::KeyG => {
                if self.crop_active || self.arrow_active {
                    return;
                }
                self.show_checkerboard = !self.show_checkerboard;
                self.show_toast(if self.show_checkerboard {
                    "Checkerboard: ON".to_string()
                } else {
                    "Checkerboard: OFF".to_string()
                });
                if let Some(window) = self.window {
                    window.request_redraw();
                }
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
            KeyCode::KeyC => {
                if !self.arrow_active {
                    self.toggle_crop();
                }
            }
            KeyCode::KeyA => self.toggle_arrow(),
            KeyCode::Digit1 => self.choose_crop_ratio(CropRatio::Square),
            KeyCode::Digit2 => self.choose_crop_ratio(CropRatio::FourThree),
            KeyCode::Digit3 => self.choose_crop_ratio(CropRatio::SixteenNine),
            KeyCode::KeyF => self.choose_crop_ratio(CropRatio::Free),
            KeyCode::Enter if self.arrow_active => self.save_arrow_image(),
            KeyCode::Enter if self.crop_active => self.save_crop(),
            KeyCode::KeyV
                if self.modifiers.state().control_key() || self.modifiers.state().super_key() =>
            {
                self.paste_image_from_clipboard();
            }
            KeyCode::KeyH => {
                if self.crop_active || self.arrow_active {
                    return;
                }
                self.flip_horizontal();
            }
            KeyCode::KeyV => {
                if self.crop_active || self.arrow_active {
                    return;
                }
                self.flip_vertical();
            }
            KeyCode::F5 => {
                if !self.crop_active && !self.arrow_active {
                    self.reload_current_image();
                }
            }
            KeyCode::KeyR
                if self.modifiers.state().control_key() || self.modifiers.state().super_key() =>
            {
                if !self.crop_active && !self.arrow_active {
                    self.reload_current_image();
                }
            }
            KeyCode::KeyR => {
                if self.crop_active || self.arrow_active {
                    return;
                }
                self.rotate(90);
            }
            KeyCode::KeyO => {
                if self.crop_active || self.arrow_active {
                    return;
                }
                self.reveal_current_image();
            }
            KeyCode::KeyL => {
                if self.crop_active || self.arrow_active {
                    return;
                }
                self.rotate(-90);
            }
            KeyCode::KeyS => {
                if self.crop_active || self.arrow_active {
                    return;
                }
                self.save_image();
            }
            KeyCode::KeyE => {
                if self.arrow_active {
                    return;
                }
                self.save_clean_copy();
            }
            KeyCode::KeyI => {
                self.show_info = !self.show_info;
                self.update_window_title();
                if let Some(window) = self.window {
                    window.request_redraw();
                }
            }
            KeyCode::KeyP => {
                if !self.arrow_active {
                    self.toggle_picker();
                }
            }
            KeyCode::KeyT
                if self.modifiers.state().control_key() || self.modifiers.state().super_key() =>
            {
                self.toggle_always_on_top();
            }
            KeyCode::KeyT => {
                self.toolbar_visible = !self.toolbar_visible;
                if let Some(window) = self.window {
                    window.request_redraw();
                }
            }
            KeyCode::KeyB => {
                if !self.crop_active && !self.arrow_active && !self.picker_active {
                    self.toggle_slideshow();
                }
            }
            KeyCode::Delete | KeyCode::Backspace => {
                if self.arrow_active {
                    self.delete_selected_arrow();
                    return;
                }
                if self.crop_active {
                    return;
                }
                self.delete_current_image();
            }
            KeyCode::ArrowRight | KeyCode::ArrowDown | KeyCode::PageDown => {
                if self.crop_active || self.arrow_active {
                    return;
                }
                self.pause_slideshow();
                self.next_image();
            }
            KeyCode::ArrowLeft | KeyCode::ArrowUp | KeyCode::PageUp => {
                if self.crop_active || self.arrow_active {
                    return;
                }
                self.pause_slideshow();
                self.prev_image();
            }
            KeyCode::Home => {
                if self.crop_active || self.arrow_active {
                    return;
                }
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
                if self.crop_active || self.arrow_active {
                    return;
                }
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

    #[test]
    fn crop_starts_free_and_presets_still_apply() {
        use crate::App;
        use crate::crop::{CropRatio, centered_crop};
        use std::sync::Arc;

        let mut app = App::new();
        app.image = Some(Arc::new(image::DynamicImage::ImageRgba8(
            image::RgbaImage::new(160, 100),
        )));

        app.toggle_crop();
        assert_eq!(app.crop_ratio, CropRatio::Free);
        assert_eq!(
            app.crop_rect,
            Some(centered_crop(160, 100, CropRatio::Free))
        );

        app.choose_crop_ratio(CropRatio::Square);
        assert_eq!(app.crop_ratio, CropRatio::Square);
        assert_eq!(
            app.crop_rect,
            Some(centered_crop(160, 100, CropRatio::Square))
        );

        app.toggle_crop();
        assert_eq!(app.crop_ratio, CropRatio::Free);
    }

    #[test]
    fn arrow_mode_is_exclusive_with_crop_and_picker() {
        use crate::App;
        use std::sync::Arc;

        let mut app = App::new();
        app.image = Some(Arc::new(image::DynamicImage::ImageRgba8(
            image::RgbaImage::new(160, 100),
        )));

        app.toggle_crop();
        assert!(app.crop_active);
        app.toggle_arrow();
        assert!(app.arrow_active);
        assert!(!app.crop_active);
        assert!(app.crop_rect.is_none());

        app.arrows.push(crate::crop::Arrow::new(
            (10.0, 10.0),
            (50.0, 10.0),
            160,
            100,
        ));
        app.selected_arrow = Some(0);
        app.toggle_picker();
        assert!(app.picker_active);
        assert!(!app.arrow_active);
        assert!(app.arrows.is_empty());
        assert!(app.selected_arrow.is_none());
    }

    #[test]
    fn drawing_tool_switches_and_keeps_shapes() {
        use crate::App;
        use crate::crop::{Rect, RectDragMode};
        use crate::toolbar::DrawTool;
        use std::sync::Arc;

        let mut app = App::new();
        app.image = Some(Arc::new(image::DynamicImage::ImageRgba8(
            image::RgbaImage::new(160, 100),
        )));
        app.toggle_arrow();
        assert_eq!(app.draw_tool, DrawTool::Arrow);
        app.arrows.push(crate::crop::Arrow::new(
            (10.0, 10.0),
            (50.0, 10.0),
            160,
            100,
        ));

        app.select_draw_tool(DrawTool::Rectangle);
        assert_eq!(app.draw_tool, DrawTool::Rectangle);
        assert_eq!(app.arrows.len(), 1, "switching keeps existing shapes");
        app.rects
            .push(Rect::new((20.0, 20.0), (80.0, 60.0), 160, 100));
        app.selected_rect = Some(0);
        app.rect_drag = Some(crate::crop::RectDrag {
            mode: RectDragMode::Move,
            index: 0,
            start_image: (20.0, 20.0),
            start_rect: app.rects[0],
        });

        app.select_draw_tool(DrawTool::Arrow);
        assert_eq!(app.draw_tool, DrawTool::Arrow);
        assert_eq!(app.rects.len(), 1, "switching back keeps rectangles");
        assert!(app.selected_rect.is_none());
        assert!(app.rect_drag.is_none());

        app.undo_arrow();
        assert!(app.arrows.is_empty(), "undo removes arrow under arrow tool");
        assert_eq!(app.rects.len(), 1);

        app.select_draw_tool(DrawTool::Rectangle);
        app.undo_arrow();
        assert!(
            app.rects.is_empty(),
            "undo removes rectangle under rect tool"
        );
    }

    #[test]
    fn choosing_ratio_starts_crop_mode_with_that_ratio() {
        use crate::App;
        use crate::crop::{CropRatio, centered_crop};
        use std::sync::Arc;

        let mut app = App::new();
        app.image = Some(Arc::new(image::DynamicImage::ImageRgba8(
            image::RgbaImage::new(160, 100),
        )));

        app.choose_crop_ratio(CropRatio::SixteenNine);
        assert!(app.crop_active);
        assert_eq!(app.crop_ratio, CropRatio::SixteenNine);
        assert_eq!(
            app.crop_rect,
            Some(centered_crop(160, 100, CropRatio::SixteenNine))
        );

        app.choose_crop_ratio(CropRatio::FourThree);
        assert_eq!(app.crop_ratio, CropRatio::FourThree);
        assert_eq!(
            app.crop_rect,
            Some(centered_crop(160, 100, CropRatio::FourThree))
        );
    }
}
