use super::*;

fn remaining(seconds: u64) -> String {
    match seconds {
        0 | 1 => "1 second".into(),
        2..60 => format!("{seconds} seconds"),
        60..3600 => format!("{} min {:02} sec", seconds / 60, seconds % 60),
        _ => format!("{} h {:02} min", seconds / 3600, seconds / 60 % 60),
    }
}

impl App {
    pub(super) fn processing_overlay(&self, u: &mut Ui) {
        let Some(p) = &self.progress else { return };
        let elapsed = p.started.elapsed().as_secs_f32();
        if elapsed < 0.35 {
            return;
        }
        let bounds = u.max_rect();
        let editor = self.desk.editor_area.unwrap_or(bounds);
        let center = if self.popup.is_empty() {
            block(u, editor, Color32::from_black_alpha(108));
            editor.center()
        } else {
            bounds.center()
        };
        let ctx = u.ctx().clone();
        let width = (ctx.fonts_mut(|f| {
            f.layout_no_wrap(p.label.clone(), FontId::proportional(12.), INK)
                .size()
                .x
        }) + 122.)
            .max(248.)
            .min(bounds.width());
        let size = vec2(width, 64.);
        let draw = |ui: &mut Ui| {
            let (r, _) = ui.allocate_exact_size(size, Sense::hover());
            let x = r.left();
            let y = r.top();
            ui.painter()
                .rect_filled(r.expand(3.), 6., Color32::from_black_alpha(38));
            fill(ui, r, PANEL);
            ui.painter()
                .rect_stroke(r, 4., (1., GRID), StrokeKind::Inside);
            let value = p.fraction();
            let stopping = p.cancelled();
            let label = if stopping { "Cancelling…" } else { &p.label };
            text(
                ui,
                rect(x + 14., y + 6., width - 108., 24.),
                label,
                INK,
                12.,
                Align2::LEFT_CENTER,
                0,
            );
            let c = pos2(r.right() - 78., y + 18.);
            ui.painter().circle_stroke(c, 6., (1.8, GRID));
            let known = value > 0.;
            let angle = if known { 0. } else { elapsed };
            let span = if known { value as f32 } else { 0.28 };
            let arc = (0..=40)
                .map(|i| {
                    c + Vec2::angled(std::f32::consts::TAU * (angle + span * i as f32 / 40. - 0.25))
                        * 6.
                })
                .collect();
            ui.painter().add(Shape::line(arc, Stroke::new(1.8, M)));
            if known {
                let percent = ((value * 100.) as u32).min(99);
                mono(
                    ui,
                    rect(c.x + 12., y + 6., 37., 24.),
                    format!("{percent}%"),
                    M,
                );
            } else {
                ctx.request_repaint_after(Duration::from_millis(32));
            }
            let detail = if stopping || value >= 1. {
                if stopping {
                    "Waiting for the current block…".into()
                } else {
                    "Finishing…".into()
                }
            } else if let Some(seconds) = p.remaining() {
                format!("Time remaining: {}", remaining(seconds))
            } else {
                "Estimating time…".into()
            };
            txt(ui, rect(x + 14., y + 32., width - 28., 22.), detail, DIM);
            if p.cancellable && !stopping {
                let close = rect(r.right() - 31., y + 4., 28., 28.);
                let response = hit(ui, close).on_hover_text("Cancel processing");
                if response.hovered() {
                    fill(ui, close, RAISED);
                }
                glyph(
                    ui.painter(),
                    close.center(),
                    "Small close",
                    if response.hovered() { M } else { INK },
                );
                if response.clicked() {
                    p.cancel();
                }
            }
        };
        if self.popup.is_empty() {
            let r = Rect::from_center_size(center, size);
            let mut panel = child(u, r, "processing-overlay");
            panel.set_clip_rect(r.expand(3.).intersect(bounds));
            draw(&mut panel);
        } else {
            Area::new(Id::new("processing-overlay"))
                .order(Order::Foreground)
                .fixed_pos(center - size * 0.5)
                .default_size(size)
                .movable(false)
                .fade_in(false)
                .show(&ctx, draw);
        }
    }
}
