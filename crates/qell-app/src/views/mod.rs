//! The panels that make up the window. Each one is a function taking the
//! whole app so it can read state and queue commands; none of them keeps
//! state of its own beyond what egui remembers between frames.

pub mod agent;
pub mod aws;
pub mod companion;
pub mod editor;
pub mod find;
pub mod ime;
pub mod k8s;
pub mod media;
pub mod menu;
pub mod minimap;
pub mod outline;
pub mod palette;
pub mod problems;
pub mod scm;
pub mod search;
pub mod settings;
pub mod sidebar;
pub mod status;
pub mod terminal;
pub mod tests;

thread_local! {
    /// The editor's font size over the default, set once a frame.
    static SCALE: std::cell::Cell<f32> = const { std::cell::Cell::new(1.0) };
}

/// The editor's default font size: the size the panes were drawn for.
pub const DEFAULT_FONT_SIZE: f32 = 14.0;

/// Follow this editor font size (its zoom aside, which scales everything)
/// in the panes drawn this frame.
pub fn set_font_size(size: f32) {
    SCALE.set((size / DEFAULT_FONT_SIZE).clamp(0.5, 3.0));
}

/// A size of a pane (text, row, icon) as drawn at the default font size,
/// scaled to the editor's: the sidebar, the bottom panel and the find bar
/// keep in step with the code.
pub fn px(size: f32) -> f32 {
    size * SCALE.get()
}

/// The text styles of `ui` (buttons, text boxes, labels without a size of
/// their own) scaled the same way. Call it once at the top of a pane.
pub fn scale_text(ui: &mut egui::Ui) {
    let scale = SCALE.get();
    if (scale - 1.0).abs() < f32::EPSILON {
        return;
    }
    let base = ui.ctx().style();
    let style = ui.style_mut();
    for (name, font) in style.text_styles.iter_mut() {
        if let Some(b) = base.text_styles.get(name) {
            font.size = b.size * scale;
        }
    }
    style.spacing.interact_size.y = base.spacing.interact_size.y * scale;
}

/// A curly underline from `x0` to `x1` along `y`, the way errors are
/// marked: in the editor under the faulty code, in the file tree under
/// the file (and the folders holding it).
pub fn wavy_line(painter: &egui::Painter, x0: f32, x1: f32, y: f32, color: egui::Color32) {
    const STEP: f32 = 2.0;
    const HEIGHT: f32 = 1.5;
    if x1 <= x0 {
        return;
    }
    let mut points = Vec::with_capacity(((x1 - x0) / STEP) as usize + 2);
    let mut x = x0;
    let mut up = true;
    while x < x1 {
        points.push(egui::pos2(x, if up { y - HEIGHT } else { y + HEIGHT }));
        x += STEP;
        up = !up;
    }
    points.push(egui::pos2(x1, if up { y - HEIGHT } else { y + HEIGHT }));
    painter.add(egui::Shape::line(points, egui::Stroke::new(1.0_f32, color)));
}

/// Hold egui's keyboard focus for a pane that reads keys itself (the
/// editor, the terminal) while it is the active one.
///
/// egui reads Tab and the arrow keys at the start of every frame to move
/// focus between widgets, and Space/Enter "click" the focused one. Without
/// this, a shell's Tab completion and ↑/↓ history moved focus into the file
/// tree (scrolling it to follow) and Enter then opened or closed whatever
/// row was focused. A focus lock keeps those keys in the pane, as egui's own
/// text fields do. The focus is held by an invisible, non-clickable widget,
/// so Space/Enter never turn into a click on the pane itself.
pub fn hold_keyboard(ui: &egui::Ui, id: egui::Id, at: egui::Pos2) {
    let rect = egui::Rect::from_min_size(at, egui::Vec2::ZERO);
    let holder = ui.interact(rect, id, egui::Sense::focusable_noninteractive()).id;
    ui.memory_mut(|m| {
        m.request_focus(holder);
        m.set_focus_lock_filter(
            holder,
            egui::EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: true },
        );
    });
}

#[cfg(test)]
mod scale_tests {
    use super::{px, set_font_size};

    #[test]
    fn pane_sizes_follow_the_editor_font_size() {
        set_font_size(14.0);
        assert_eq!(px(11.0), 11.0);
        set_font_size(21.0);
        assert_eq!(px(14.0), 21.0);
        assert_eq!(px(22.0), 33.0);
        // A silly size doesn't make the panes unusable.
        set_font_size(200.0);
        assert_eq!(px(10.0), 30.0);
        set_font_size(14.0);
    }
}
