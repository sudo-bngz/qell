//! Cody on screen: a round body with a face, a speech bubble, a box to
//! ask him something. Drawn over everything; drag him anywhere.

use std::f32::consts::PI;

use egui::{Align2, Area, Color32, FontId, Id, Key, Order, Pos2, Rect, RichText, Sense, Shape, Stroke, Vec2};

use crate::app::QellApp;
use crate::companion::Mood;

const SIZE: f32 = 64.0;
const BODY: Color32 = Color32::from_rgb(0xec, 0xe7, 0xdf);
const SHADE: Color32 = Color32::from_rgb(0xcf, 0xc8, 0xbd);
const INK: Color32 = Color32::from_rgb(0x1c, 0x19, 0x17);
const BLUSH: Color32 = Color32::from_rgb(0xf2, 0xa7, 0xa0);

fn arc(c: Pos2, r: Vec2, from: f32, to: f32) -> Vec<Pos2> {
    (0..=12)
        .map(|i| {
            let a = from + (to - from) * i as f32 / 12.0;
            c + Vec2::new(a.cos() * r.x, a.sin() * r.y)
        })
        .collect()
}

/// Draw the face for `mood` in `rect`; `look` (-1..1 each way) is where
/// the eyes turn, `blink` closes them.
pub fn face(painter: &egui::Painter, rect: Rect, mood: Mood, look: Vec2, blink: bool) {
    let c = rect.center();
    let r = rect.width() / 2.0;
    let u = r / 32.0; // one unit at the default size
    let ink = Stroke::new(2.2 * u, INK);
    // The sphere: a shadow under it, a darker rim, a highlight.
    painter.add(Shape::ellipse_filled(c + Vec2::new(0.0, r * 0.98), Vec2::new(r * 0.7, r * 0.12), Color32::from_black_alpha(70)));
    painter.circle_filled(c, r, SHADE);
    painter.circle_filled(c - Vec2::new(1.5 * u, 2.0 * u), r - 2.5 * u, BODY);
    painter.add(Shape::ellipse_filled(
        c + Vec2::new(-11.0 * u, -17.0 * u),
        Vec2::new(7.0 * u, 4.0 * u),
        Color32::from_white_alpha(170),
    ));

    let eye_y = c.y - 2.0 * u + look.y * 1.5 * u;
    let (lx, rx) = (c.x - 10.5 * u + look.x * 2.0 * u, c.x + 10.5 * u + look.x * 2.0 * u);
    let mouth = Pos2::new(c.x + look.x * 1.2 * u, c.y + 9.5 * u + look.y * u);
    // Cheeks.
    for x in [lx - 5.5 * u, rx + 5.5 * u] {
        painter.add(Shape::ellipse_filled(
            Pos2::new(x, eye_y + 8.0 * u),
            Vec2::new(4.2 * u, 2.6 * u),
            BLUSH.gamma_multiply(0.75),
        ));
    }
    let round = |x: f32, size: f32| {
        painter.add(Shape::ellipse_filled(Pos2::new(x, eye_y), Vec2::new(3.4 * u * size, 4.4 * u * size), INK));
        painter.circle_filled(Pos2::new(x - 1.1 * u, eye_y - 1.6 * u), 1.3 * u * size, Color32::WHITE);
    };
    let closed = |x: f32| painter.add(Shape::line(vec![Pos2::new(x - 3.6 * u, eye_y), Pos2::new(x + 3.6 * u, eye_y)], ink));
    // ^ ^
    let smile_eye =
        |x: f32| painter.add(Shape::line(arc(Pos2::new(x, eye_y + 1.5 * u), Vec2::new(3.8 * u, 4.0 * u), PI, 2.0 * PI), ink));
    let smile = |w: f32, h: f32| {
        painter.add(Shape::line(arc(mouth - Vec2::new(0.0, h * u * 0.5), Vec2::new(w * u, h * u), 0.15 * PI, 0.85 * PI), ink))
    };

    if blink && !matches!(mood, Mood::Happy | Mood::Proud | Mood::Sleepy) {
        closed(lx);
        closed(rx);
    }
    match mood {
        Mood::Neutral => {
            if !blink {
                round(lx, 1.0);
                round(rx, 1.0);
            }
            smile(4.5, 3.0);
        }
        Mood::Happy => {
            smile_eye(lx);
            smile_eye(rx);
            // An open, happy mouth.
            let mut pts = arc(mouth - Vec2::new(0.0, 1.5 * u), Vec2::new(5.5 * u, 6.0 * u), 0.0, PI);
            pts.push(pts[0]);
            painter.add(Shape::convex_polygon(pts, Color32::from_rgb(0x8a, 0x3b, 0x3b), ink));
        }
        Mood::Proud => {
            smile_eye(lx);
            smile_eye(rx);
            smile(7.0, 5.0);
            // A sparkle.
            let s = c + Vec2::new(21.0 * u, -20.0 * u);
            for (dx, dy) in [(4.5, 0.0), (0.0, 4.5)] {
                painter.line_segment(
                    [s - Vec2::new(dx * u, dy * u), s + Vec2::new(dx * u, dy * u)],
                    Stroke::new(1.8 * u, Color32::WHITE),
                );
            }
        }
        Mood::Worried => {
            if !blink {
                round(lx, 0.9);
                round(rx, 0.9);
            }
            // Brows up in the middle, a small wavy mouth, a drop of sweat.
            painter.line_segment([Pos2::new(lx - 4.0 * u, eye_y - 7.0 * u), Pos2::new(lx + 3.0 * u, eye_y - 9.5 * u)], ink);
            painter.line_segment([Pos2::new(rx + 4.0 * u, eye_y - 7.0 * u), Pos2::new(rx - 3.0 * u, eye_y - 9.5 * u)], ink);
            painter
                .add(Shape::line(arc(mouth + Vec2::new(0.0, 3.0 * u), Vec2::new(4.0 * u, 2.5 * u), 1.15 * PI, 1.85 * PI), ink));
            let d = c + Vec2::new(23.0 * u, -9.0 * u);
            painter.add(Shape::ellipse_filled(d, Vec2::new(2.2 * u, 3.4 * u), Color32::from_rgb(0x8f, 0xc7, 0xe8)));
        }
        Mood::Surprised => {
            if !blink {
                round(lx, 1.25);
                round(rx, 1.25);
            }
            painter.add(Shape::ellipse_filled(mouth + Vec2::new(0.0, 1.0 * u), Vec2::new(2.8 * u, 3.6 * u), INK));
        }
        Mood::Thinking => {
            if !blink {
                // Looking up and aside.
                for x in [lx, rx] {
                    painter.add(Shape::ellipse_filled(Pos2::new(x + 1.5 * u, eye_y - 1.5 * u), Vec2::new(3.2 * u, 4.0 * u), INK));
                    painter.circle_filled(Pos2::new(x + 2.6 * u, eye_y - 3.2 * u), 1.2 * u, Color32::WHITE);
                }
            }
            painter.line_segment([mouth + Vec2::new(-3.0 * u, 0.5 * u), mouth + Vec2::new(3.5 * u, -0.8 * u)], ink);
            for i in 0..3 {
                painter.circle_filled(
                    c + Vec2::new((15.0 + 5.0 * i as f32) * u, -24.0 * u),
                    1.4 * u,
                    Color32::from_white_alpha(200),
                );
            }
        }
        Mood::Cheeky => {
            if !blink {
                round(lx, 1.0);
            }
            smile_eye(rx); // a wink
            smile(6.0, 4.0);
            // The tip of a tongue.
            painter.add(Shape::ellipse_filled(
                mouth + Vec2::new(2.5 * u, 3.2 * u),
                Vec2::new(2.4 * u, 2.2 * u),
                Color32::from_rgb(0xe8, 0x7d, 0x7d),
            ));
        }
        Mood::Sleepy => {
            for x in [lx, rx] {
                painter
                    .add(Shape::line(arc(Pos2::new(x, eye_y - 1.0 * u), Vec2::new(3.6 * u, 2.6 * u), 0.1 * PI, 0.9 * PI), ink));
            }
            painter.add(Shape::ellipse_filled(mouth, Vec2::new(1.8 * u, 1.4 * u), INK));
            let font = |s: f32| FontId::proportional(s * u);
            painter.text(
                c + Vec2::new(19.0 * u, -19.0 * u),
                Align2::CENTER_CENTER,
                "z",
                font(9.0),
                Color32::from_white_alpha(210),
            );
            painter.text(
                c + Vec2::new(26.0 * u, -27.0 * u),
                Align2::CENTER_CENTER,
                "z",
                font(7.0),
                Color32::from_white_alpha(150),
            );
        }
    }
}

pub fn show(app: &mut QellApp, ctx: &egui::Context) {
    if !app.config.companion.enabled {
        return;
    }
    let screen = ctx.content_rect();
    let default = screen.right_bottom() - Vec2::new(SIZE + 28.0, SIZE + 64.0);
    let mut pos = app.companion.pos.unwrap_or(default);
    // Never lost outside the window.
    pos.x = pos.x.clamp(screen.left(), (screen.right() - SIZE).max(screen.left()));
    pos.y = pos.y.clamp(screen.top(), (screen.bottom() - SIZE - 6.0).max(screen.top()));
    // Off fixing code: by the cursor, on his way there or back.
    let working = app.companion.fix.position(pos, app.completion.anchor, SIZE);
    if let Some(p) = working {
        pos = Pos2::new(p.x.clamp(screen.left(), screen.right() - SIZE), p.y.clamp(screen.top(), screen.bottom() - SIZE));
        ctx.request_repaint();
    }
    app.companion.fix.drawn = Some(pos);

    let time = ctx.input(|i| i.time);
    let lively = app.companion.thinking() || app.companion.mood_until.is_some() || working.is_some();
    // A little bounce while something is going on; still otherwise.
    let bob = if lively { (time * 5.0).sin() as f32 * 2.0 } else { 0.0 };
    // A blink every few seconds.
    let phase = time % 5.2;
    let blink = phase < 0.13;
    if lively {
        ctx.request_repaint_after(std::time::Duration::from_millis(33));
    } else {
        let next = if blink { 0.13 - phase } else { 5.2 - phase };
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(next + 0.01));
    }

    let mut ask = false;
    let mut fix = false;
    let mut quiet = false;
    let mut dismiss = false;
    let resp = Area::new(app.wid("cody")).order(Order::Foreground).fixed_pos(pos).show(ctx, |ui| {
        let (rect, resp) = ui.allocate_exact_size(Vec2::splat(SIZE), Sense::click_and_drag());
        let rect = rect.translate(Vec2::new(0.0, bob));
        // The eyes follow the pointer.
        let look = ctx
            .pointer_latest_pos()
            .map(|p| {
                let d = p - rect.center();
                let far = d.length().max(1.0);
                d / far * (far / 300.0).min(1.0)
            })
            .unwrap_or(Vec2::ZERO);
        let mood = if resp.dragged() { Mood::Surprised } else { app.companion.mood };
        face(ui.painter(), rect, mood, look, blink);
        resp.context_menu(|ui| {
            if ui.button("What do you think of this code?").clicked() {
                ask = true;
                ui.close();
            }
            if ui.add_enabled(!app.companion.fix.busy(), egui::Button::new("Fix this code")).clicked() {
                fix = true;
                ui.close();
            }
            let label = if app.config.companion.quiet { "Let Cody comment again" } else { "Quiet (speak only when asked)" };
            if ui.button(label).clicked() {
                quiet = true;
                ui.close();
            }
            ui.separator();
            if ui.button("Dismiss Cody").clicked() {
                dismiss = true;
                ui.close();
            }
        });
        resp.on_hover_cursor(egui::CursorIcon::Grab)
    });
    let resp = resp.inner;
    if resp.dragged() && working.is_none() {
        app.companion.pos = Some(pos + resp.drag_delta());
    }
    if resp.drag_stopped() {
        app.companion_moved(app.companion.pos.unwrap_or(pos));
    }
    if resp.clicked() {
        // A click: close what he says, or open the box to ask.
        if app.companion.bubble.take().is_none() || app.companion.input.is_none() {
            let open = app.companion.input.is_none();
            app.companion.input = open.then(String::new);
            app.companion.focus_input = open;
        }
    }

    // The bubble: beside him, on the side with room.
    let thinking = app.companion.thinking();
    let has_bubble = app.companion.bubble.is_some() || app.companion.input.is_some() || thinking;
    let mut typing = false;
    let mut send: Option<String> = None;
    let mut fix_answer: Option<bool> = None;
    if has_bubble {
        let width = 300.0_f32.min(screen.width() - SIZE - 40.0).max(160.0);
        let left_side = pos.x - screen.left() > width + 24.0;
        let (anchor, pivot) = if left_side {
            (pos + Vec2::new(-10.0, SIZE * 0.35), Align2::RIGHT_CENTER)
        } else {
            (pos + Vec2::new(SIZE + 10.0, SIZE * 0.35), Align2::LEFT_CENTER)
        };
        let size = app.font_size.clamp(12.0, 16.0);
        let (fill, border, text, dim) = (app.palette.chrome_bg, app.palette.border, app.palette.text, app.palette.text_dim);
        let mut close = false;
        Area::new(app.wid("cody-bubble")).order(Order::Foreground).pivot(pivot).fixed_pos(anchor).constrain_to(screen).show(
            ctx,
            |ui| {
                egui::Frame::new().fill(fill).stroke(Stroke::new(1.0_f32, border)).corner_radius(10.0).inner_margin(10.0).show(
                    ui,
                    |ui| {
                        ui.set_max_width(width);
                        if let Some(b) = &app.companion.bubble {
                            let r = ui.add(
                                egui::Label::new(RichText::new(&b.text).size(size).color(text)).wrap().sense(Sense::click()),
                            );
                            close = r.on_hover_text("Click to close").clicked();
                            // A change to make, or one to offer.
                            if app.companion.fix.proposal.is_some() {
                                ui.add_space(6.0);
                                ui.horizontal(|ui| {
                                    if ui.button(RichText::new("Do it").size(size).strong()).clicked() {
                                        fix_answer = Some(true);
                                    }
                                    if ui.button(RichText::new("No thanks").size(size)).clicked() {
                                        fix_answer = Some(false);
                                    }
                                });
                            } else if app.companion.fix.offer && !app.companion.fix.busy() {
                                ui.add_space(6.0);
                                if ui.button(RichText::new("Fix it?").size(size)).clicked() {
                                    fix = true;
                                }
                            }
                        } else if thinking {
                            let dots = ".".repeat(1 + (time * 2.5) as usize % 3);
                            ui.label(RichText::new(format!("hmm{dots}")).size(size).color(dim));
                        }
                        if let Some(input) = &mut app.companion.input {
                            if app.companion.bubble.is_some() || thinking {
                                ui.add_space(4.0);
                            }
                            let id = Id::new("cody-input");
                            if ui.memory(|m| m.has_focus(id))
                                && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Enter))
                            {
                                send = Some(std::mem::take(input));
                            }
                            let r = ui.add(
                                egui::TextEdit::multiline(input)
                                    .id(id)
                                    .hint_text(RichText::new("Ask Cody… (Enter; empty: about this code)").size(size).color(dim))
                                    .font(FontId::proportional(size))
                                    .desired_rows(1)
                                    .desired_width(width)
                                    .frame(false),
                            );
                            if std::mem::take(&mut app.companion.focus_input) {
                                r.request_focus();
                            }
                            typing = r.has_focus();
                            if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Escape)) {
                                close = true;
                            }
                        }
                    },
                );
            },
        );
        if close {
            app.companion.bubble = None;
            app.companion.input = None;
            app.companion.fix.proposal = None;
            app.companion.fix.offer = false;
        }
    }
    app.companion.typing = typing && app.companion.input.is_some();
    if app.companion.bubble.is_none() {
        app.companion.fix.offer = false;
    }
    match fix_answer {
        Some(true) => app.cody_do_fix(),
        Some(false) => {
            app.companion.fix.proposal = None;
            app.companion.say(crate::companion::Mood::Happy, "Fine, I'll keep my paws off.");
        }
        None => {}
    }
    if fix {
        app.cody_fix("");
    }
    if let Some(q) = send {
        app.companion.input = None;
        app.companion.bubble = None;
        app.companion.typing = false;
        // "fix …": a change, not an answer.
        let lower = q.trim().to_lowercase();
        if lower == "fix" || lower.starts_with("fix ") || lower.starts_with("corrige") {
            app.cody_fix(&q);
        } else {
            app.companion_ask(&q);
        }
    }
    if ask {
        app.companion.bubble = None;
        app.companion_ask("");
    }
    if quiet {
        app.companion_quiet();
    }
    if dismiss {
        app.companion_toggle();
    }
}
