/// Actions available from the bottom toolbar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ToolbarAction {
    Prev,
    Next,
    ZoomOut,
    ZoomIn,
    Fit,
    RotateLeft,
    RotateRight,
    Crop,
    Arrow,
    Picker,
    Info,
    Gallery,
    Slideshow,
    Delete,
}

/// Drawing tool selected inside annotation mode.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum DrawTool {
    #[default]
    Arrow,
    Rectangle,
}

/// Fixed button order and labels. Short ASCII labels keep glyph coverage
/// predictable with the bundled vector font.
pub(crate) const BUTTONS: [(ToolbarAction, &str); 14] = [
    (ToolbarAction::Prev, "Prev"),
    (ToolbarAction::Next, "Next"),
    (ToolbarAction::ZoomOut, "Out"),
    (ToolbarAction::ZoomIn, "In"),
    (ToolbarAction::Fit, "Fit"),
    (ToolbarAction::RotateLeft, "RotL"),
    (ToolbarAction::RotateRight, "RotR"),
    (ToolbarAction::Crop, "Crop"),
    (ToolbarAction::Arrow, "Arrow"),
    (ToolbarAction::Picker, "Pick"),
    (ToolbarAction::Info, "Info"),
    (ToolbarAction::Gallery, "Grid"),
    (ToolbarAction::Slideshow, "Show"),
    (ToolbarAction::Delete, "Del"),
];

/// Buttons of the sub-toolbar shown above the main toolbar while drawing.
pub(crate) const SUB_BUTTONS: [(DrawTool, &str); 2] =
    [(DrawTool::Arrow, "Arrow"), (DrawTool::Rectangle, "Rect")];

/// Runtime state used only for painting the toolbar.
#[derive(Clone, Copy, Default)]
pub(crate) struct ToolbarState {
    pub(crate) hovered: Option<ToolbarAction>,
    pub(crate) sub_hovered: Option<DrawTool>,
    pub(crate) crop_active: bool,
    pub(crate) arrow_active: bool,
    pub(crate) draw_tool: DrawTool,
    pub(crate) picker_active: bool,
    pub(crate) info_active: bool,
    pub(crate) slideshow_active: bool,
}

impl ToolbarState {
    pub(crate) fn is_active(self, action: ToolbarAction) -> bool {
        match action {
            ToolbarAction::Crop => self.crop_active,
            ToolbarAction::Arrow => self.arrow_active,
            ToolbarAction::Picker => self.picker_active,
            ToolbarAction::Info => self.info_active,
            ToolbarAction::Slideshow => self.slideshow_active,
            _ => false,
        }
    }

    pub(crate) fn is_draw_tool_active(self, tool: DrawTool) -> bool {
        self.arrow_active && self.draw_tool == tool
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ToolbarButton {
    pub(crate) action: ToolbarAction,
    pub(crate) label: &'static str,
    /// Physical pixel rectangle: (x, y, width, height).
    pub(crate) rect: (i64, i64, u32, u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ToolbarLayout {
    pub(crate) panel: (i64, i64, u32, u32),
    pub(crate) buttons: [ToolbarButton; 14],
}

impl ToolbarLayout {
    pub(crate) fn hit_test(&self, x: f64, y: f64) -> Option<ToolbarAction> {
        self.buttons.iter().find_map(|button| {
            let (bx, by, bw, bh) = button.rect;
            let inside = x >= bx as f64
                && x < (bx + bw as i64) as f64
                && y >= by as f64
                && y < (by + bh as i64) as f64;
            inside.then_some(button.action)
        })
    }
}

/// Builds the toolbar geometry in physical pixels. Returns `None` when the
/// window is too small to show readable buttons.
pub(crate) fn layout(width: u32, height: u32, scale_factor: f64) -> Option<ToolbarLayout> {
    // Keep UI scale close to the info overlay so both share visual sizing.
    if width == 0 || height == 0 {
        return None;
    }

    let ui_scale = scale_factor.clamp(1.0, 2.0);
    let screen_margin = (16.0 * ui_scale).round() as i64;
    let bottom_margin = (12.0 * ui_scale).round() as i64;
    let panel_padding = (8.0 * ui_scale).round() as i64;
    let gap = (4.0 * ui_scale).round() as i64;
    let panel_height = (44.0 * ui_scale).round() as i64;
    let min_button_width = (28.0 * ui_scale).round() as i64;
    let preferred_button_width = (58.0 * ui_scale).round() as i64;
    let count = BUTTONS.len() as i64;

    let available = width as i64 - screen_margin * 2;
    if available <= panel_padding * 2 {
        return None;
    }

    let max_button_width = (available - panel_padding * 2 - gap * (count - 1)).div_euclid(count);
    let button_width = preferred_button_width.min(max_button_width);
    if button_width < min_button_width || height as i64 <= panel_height + bottom_margin {
        return None;
    }

    let panel_width = button_width * count + gap * (count - 1) + panel_padding * 2;
    let panel_x = (width as i64 - panel_width) / 2;
    let panel_y = height as i64 - bottom_margin - panel_height;

    let mut buttons = [ToolbarButton {
        action: ToolbarAction::Prev,
        label: "",
        rect: (0, 0, 0, 0),
    }; 14];
    for (index, (action, label)) in BUTTONS.iter().enumerate() {
        let x = panel_x + panel_padding + index as i64 * (button_width + gap);
        let y = panel_y + panel_padding / 2;
        let h = panel_height - (panel_padding / 2) * 2;
        buttons[index] = ToolbarButton {
            action: *action,
            label,
            rect: (x, y, button_width as u32, h as u32),
        };
    }

    Some(ToolbarLayout {
        panel: (panel_x, panel_y, panel_width as u32, panel_height as u32),
        buttons,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SubToolbarButton {
    pub(crate) tool: DrawTool,
    pub(crate) label: &'static str,
    /// Physical pixel rectangle: (x, y, width, height).
    pub(crate) rect: (i64, i64, u32, u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SubToolbarLayout {
    pub(crate) panel: (i64, i64, u32, u32),
    pub(crate) buttons: [SubToolbarButton; 2],
}

impl SubToolbarLayout {
    pub(crate) fn hit_test(&self, x: f64, y: f64) -> Option<DrawTool> {
        self.buttons.iter().find_map(|button| {
            let (bx, by, bw, bh) = button.rect;
            let inside = x >= bx as f64
                && x < (bx + bw as i64) as f64
                && y >= by as f64
                && y < (by + bh as i64) as f64;
            inside.then_some(button.tool)
        })
    }
}

/// Builds the annotation sub-toolbar centered directly above the main toolbar.
pub(crate) fn sub_layout(width: u32, height: u32, scale_factor: f64) -> Option<SubToolbarLayout> {
    let main = layout(width, height, scale_factor)?;
    let ui_scale = scale_factor.clamp(1.0, 2.0);
    let gap_above_main = (6.0 * ui_scale).round() as i64;
    let panel_padding = (8.0 * ui_scale).round() as i64;
    let gap = (4.0 * ui_scale).round() as i64;
    let panel_height = (44.0 * ui_scale).round() as i64;
    let button_width = main.buttons[0].rect.2 as i64;
    let button_height = main.buttons[0].rect.3 as i64;
    let count = SUB_BUTTONS.len() as i64;
    let panel_width = button_width * count + gap * (count - 1) + panel_padding * 2;
    let panel_x = (width as i64 - panel_width) / 2;
    let panel_y = main.panel.1 - gap_above_main - panel_height;
    if panel_x < 0 || panel_y < 0 {
        return None;
    }

    let mut buttons = [SubToolbarButton {
        tool: DrawTool::Arrow,
        label: "",
        rect: (0, 0, 0, 0),
    }; 2];
    for (index, (tool, label)) in SUB_BUTTONS.iter().enumerate() {
        let x = panel_x + panel_padding + index as i64 * (button_width + gap);
        let y = panel_y + panel_padding / 2;
        buttons[index] = SubToolbarButton {
            tool: *tool,
            label,
            rect: (x, y, button_width as u32, button_height as u32),
        };
    }

    Some(SubToolbarLayout {
        panel: (panel_x, panel_y, panel_width as u32, panel_height as u32),
        buttons,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_centers_panel_and_fits_inside_window() {
        let toolbar = layout(1200, 800, 1.0).expect("toolbar should fit");
        let (px, py, pw, ph) = toolbar.panel;
        assert!(px >= 0);
        assert!(py >= 0);
        assert!(px + pw as i64 <= 1200);
        assert!(py + ph as i64 <= 800);
        assert_eq!(toolbar.buttons.len(), BUTTONS.len());
        assert_eq!(toolbar.buttons[0].action, ToolbarAction::Prev);
        assert_eq!(toolbar.buttons[8].action, ToolbarAction::Arrow);
        assert_eq!(toolbar.buttons[12].action, ToolbarAction::Slideshow);
        assert_eq!(toolbar.buttons[13].action, ToolbarAction::Delete);
    }

    #[test]
    fn hit_test_maps_click_to_button() {
        let toolbar = layout(1200, 800, 1.0).unwrap();
        for button in toolbar.buttons {
            let (x, y, w, h) = button.rect;
            let hit = toolbar.hit_test(x as f64 + w as f64 / 2.0, y as f64 + h as f64 / 2.0);
            assert_eq!(hit, Some(button.action));
        }
        assert_eq!(toolbar.hit_test(0.0, 0.0), None);
    }

    #[test]
    fn narrow_window_shrinks_buttons_or_hides_toolbar() {
        let wide = layout(1200, 800, 1.0).unwrap();
        let narrow = layout(520, 400, 1.0).unwrap();
        let wide_btn = wide.buttons[0].rect.2;
        let narrow_btn = narrow.buttons[0].rect.2;
        assert!(narrow_btn < wide_btn);
        let (px, _, pw, _) = narrow.panel;
        assert!(px >= 0 && px + pw as i64 <= 520);
        assert!(layout(260, 400, 1.0).is_none());
        assert!(layout(1024, 720, 2.0).is_some());
        assert!(layout(1024, 720, 0.0).is_some());
    }

    #[test]
    fn sub_toolbar_is_centered_above_main_toolbar() {
        let main = layout(1200, 800, 1.0).unwrap();
        let sub = sub_layout(1200, 800, 1.0).expect("sub-toolbar should fit");
        let (mx, my, mw, _) = main.panel;
        let (sx, sy, sw, sh) = sub.panel;
        assert_eq!(sx + sw as i64 / 2, mx + mw as i64 / 2, "same center");
        assert!(sy + (sh as i64) < my, "sits above main toolbar");
        assert_eq!(sub.buttons.len(), SUB_BUTTONS.len());
        assert_eq!(sub.buttons[0].tool, DrawTool::Arrow);
        assert_eq!(sub.buttons[1].tool, DrawTool::Rectangle);
        for button in sub.buttons {
            let (x, y, w, h) = button.rect;
            let hit = sub.hit_test(x as f64 + w as f64 / 2.0, y as f64 + h as f64 / 2.0);
            assert_eq!(hit, Some(button.tool));
        }
        assert_eq!(sub.hit_test(0.0, 0.0), None);
        assert!(sub_layout(1200, 100, 1.0).is_none());
    }
}
