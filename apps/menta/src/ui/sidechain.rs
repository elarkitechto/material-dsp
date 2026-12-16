use super::*;
use crate::rack::{Fx, sidechain::SendRoute};

fn label(i: usize, f: &Fx) -> String {
    let name = f
        .path
        .as_ref()
        .and_then(|p| p.file_stem())
        .and_then(|s| s.to_str())
        .unwrap_or("Gain");
    format!("Slot {:02}  ·  {name}", i + 1)
}
// El editor nativo vive en el auxiliar. La barra pertenece a Menta y sigue a la ranura.
#[cfg(any(target_os = "macos", test))]
impl App {
    pub(super) fn mac_editor_controls(&mut self, ctx: &Context) -> anyhow::Result<()> {
        use plughost::StatePurpose;
        for (&i, slot) in &mut self.host.slots {
            let Some(fx) = self.prefs.rack.get_mut(i) else { continue };
            if !slot.open || slot.fx.path != fx.path || slot.fx.state != fx.state {
                continue;
            }
            let ab = &mut slot.comparison;
            if ab.inputs.is_none() {
                ab.inputs = Some(crate::rack::sidechain::buses(&mut slot.chain.borrow_mut(), slot.index)?);
            }
            let inputs = ab.inputs.as_ref().unwrap();
            let mut db = fx.routing.level();
            let window = ViewportBuilder::default()
                .with_title(label(i, fx))
                .with_inner_size([318., 40.])
                .with_close_button(false)
                .with_resizable(false)
                .with_always_on_top();
            let (switch, copy, toggle, level) = ctx.show_viewport_immediate(
                ViewportId::from_hash_of(("editor-controls", i)), window, |root, _| {
                    CentralPanel::default().frame(Frame::new().fill(PANEL).inner_margin(7.))
                        .show_inside(root, |u| {
                            u.horizontal(|u| {
                                let mut control = |title: &str, active, enabled, tip| {
                                    u.add_enabled(enabled, Button::new(RichText::new(title)
                                        .color(if active { M } else { INK }))
                                        .min_size(vec2(52., 25.)).fill(RAISED))
                                        .on_hover_text(tip).clicked()
                                };
                                let switch = control(if ab.b { "B" } else { "A" }, true, true,
                                    if ab.b { "Switch to A" } else { "Switch to B" });
                                let copy = control(if ab.b { "A → B" } else { "B → A" }, false, ab.other.is_some(),
                                    if ab.b { "Copy from A" } else { "Copy from B" });
                                let toggle = control("Sidechain", fx.routing.send.is_some(), !inputs.is_empty(),
                                    "Raw Sidechain");
                                let level = !inputs.is_empty() && knob(u, &mut db, fx.routing.send.is_some());
                                (switch, copy, toggle, level)
                            }).inner
                        }).inner
                });
            if switch || copy {
                let mut chain = slot.chain.borrow_mut();
                let current = if switch { Some(chain.save_state(slot.index, StatePurpose::Project)?) } else { None };
                if let Some(other) = &ab.other {
                    chain.restore_state(slot.index, other, StatePurpose::Project)?;
                }
                if switch {
                    ab.other = current;
                    ab.b = !ab.b;
                }
                self.preview = None;
            }
            if toggle && let Some(&(bus, _, channels)) = inputs.first() {
                let r = &mut fx.routing;
                if r.send.is_some() || r.parked.is_some() {
                    std::mem::swap(&mut r.send, &mut r.parked);
                } else {
                    r.send = Some(SendRoute { source: 0, bus, channels, db: 0. });
                }
                self.host.route_changed = true;
            }
            if level && fx.routing.send.is_some() {
                fx.routing.set_level(db, None);
                if let Some(gain) = &slot.raw_gain {
                    gain.store(amp(db).to_bits(), Ordering::Relaxed);
                }
                self.host.level_changed = Some(std::time::Instant::now());
            }
        }
        Ok(())
    }
}

fn knob(u: &mut Ui, db: &mut f32, active: bool) -> bool {
    let (r, response) = u.allocate_exact_size(vec2(26., 25.), if active { Sense::click_and_drag() } else { Sense::hover() });
    let before = *db;
    if active && response.double_clicked() {
        *db = 0.;
    } else if active && response.dragged() {
        *db = (*db - response.drag_delta().y * 0.3).clamp(-60., 12.);
    }
    let color = if active { M } else { QUIET.gamma_multiply(0.7) };
    let point = |v: f32, radius| r.center() + Vec2::angled((135. + v * 270.).to_radians()) * radius;
    let value = (*db + 60.) / 72.;
    for (end, ink) in [(1., GRID), (value, color)] {
        let arc = (0..=48).map(|i| point(end * i as f32 / 48., 9.)).collect();
        u.painter().add(Shape::line(arc, Stroke::new(2., ink)));
    }
    u.painter().line_segment([point(value, 2.), point(value, 6.)], Stroke::new(2., color));
    if response.dragged() {
        response.show_tooltip_text(format!("{:+.1} dB", *db));
    } else {
        response.on_hover_text("Sidechain Input");
    }
    *db != before
}
