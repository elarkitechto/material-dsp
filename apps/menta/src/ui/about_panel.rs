// Menta About panel. Artwork is drawn in logical points.
use eframe::egui::*;

#[derive(PartialEq)]
pub enum Action {
    None,
    Close,
}

pub struct Panel<'a> {
    pub name: &'static str,
    pub title_font: FontFamily,
    pub version: &'a str,
    pub description: &'static str,
    pub back_label: &'static str,
    pub colors: [Color32; 3],
    pub icons: (&'static str, &'static str),
    pub notices: &'static [&'static str],
}

impl Panel<'_> {
    pub fn show(&self, ui: &mut Ui, center: Pos2, scale: f32, audio: Option<&str>) -> Action {
        let [bg, ink, accent] = self.colors;
        let muted = bg.lerp_to_gamma(ink, 0.75);
        let s = scale
            .min(ui.clip_rect().width() / 804.)
            .min(ui.clip_rect().height() / 496.);
        let panel = Rect::from_center_size(center, vec2(804., 496.) * s);
        let rect = |x, y, w, h| Rect::from_min_size(panel.min + vec2(x, y) * s, vec2(w, h) * s);
        let p = ui.painter().clone();
        let radius = (14. * s).round();
        p.rect_filled(panel, radius, bg);
        let text = |x, y, w, msg: &str, size, color| {
            let galley = p.layout(msg.into(), FontId::proportional(size * s), color, w * s);
            p.galley(panel.min + vec2(x, y) * s, galley, color);
        };
        let button = |ui: &Ui, r: Rect, label: &str, size, color| {
            let response = ui
                .interact(r, ui.make_persistent_id(("about", label)), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand);
            if response.hovered() || response.has_focus() {
                p.rect_filled(r, 5. * s, bg.lerp_to_gamma(accent, 0.16));
            }
            p.text(
                r.center(),
                Align2::CENTER_CENTER,
                label,
                FontId::proportional(size * s),
                color,
            );
            response.clicked()
        };
        let id = ui.make_persistent_id("about-state");
        let frame = ui.ctx().cumulative_frame_nr();
        let (_, mut legal, mut copied) = ui
            .ctx()
            .data(|d| d.get_temp::<(u64, bool, bool)>(id))
            .filter(|(last, _, _)| frame.saturating_sub(*last) <= 1)
            .unwrap_or_default();
        let mut result = Action::None;
        let art = rect(423., 0., 381., 496.);
        artwork(ui, art, s);
        p.vline(
            art.left(),
            art.y_range(),
            (1. / ui.ctx().pixels_per_point(), ink.gamma_multiply(0.06)),
        );
        if legal {
            if button(ui, rect(315., 27., 72., 32.), self.back_label, 14., accent) {
                legal = false;
            }
            text(36., 31., 265., "Legal Notices", 20., ink);
            let mut body = ui.new_child(
                UiBuilder::new()
                    .max_rect(rect(36., 72., 351., 397.))
                    .layout(Layout::top_down(Align::Min)),
            );
            ScrollArea::vertical().show(&mut body, |ui| {
                ui.spacing_mut().item_spacing.y = 10. * s;
                ui.spacing_mut().interact_size.y = 14. * s;
                let mut paragraph = |msg: &str| {
                    ui.label(RichText::new(msg.trim()).size(12. * s).line_height(Some(16. * s)).color(ink));
                };
                paragraph(&format!(
                    "{} © 2026 Genaro Ochoa.\nLicensed under the GNU Affero General Public License v3.0.",
                    self.name
                ));
                paragraph("The interface uses egui and eframe by Emil Ernerfeldt and contributors (MIT or Apache 2.0).");
                for msg in self.notices {
                    paragraph(msg);
                }
                paragraph("VST is a trademark of Steinberg Media Technologies GmbH.");
                #[cfg(windows)]
                paragraph("ASIO is a trademark and software of Steinberg Media Technologies GmbH. The ASIO SDK is used under the GNU GPL v3.");
                let (label, url) = self.icons;
                ui.hyperlink_to(RichText::new(label).size(12. * s).color(accent), url);
            });
        } else {
            let heading = |x, y, t: &str, size, c| {
                p.text(
                    rect(x, y, 1., 1.).min,
                    Align2::LEFT_TOP,
                    t,
                    FontId::new(size * s, self.title_font.clone()),
                    c,
                );
            };
            heading(36., 32., self.name, 36., accent);
            text(36., 73., 350., self.description, 18., muted);
            let (version, date) = self.version.split_once(" · ").unwrap_or((self.version, ""));
            heading(36., 252., version, 15., ink);
            let os = match std::env::consts::OS {
                "windows" => "Windows",
                "macos" => "macOS",
                "linux" => "Linux",
                other => other,
            };
            let arch = match std::env::consts::ARCH {
                "x86_64" => "x64",
                "aarch64" => "ARM64",
                other => other,
            };
            let platform = format!("{os} {arch}");
            text(36., 275., 350., &format!("{platform} · {date}"), 14., muted);
            let link = |r: Rect, label: &str, size: f32, color| {
                let res = ui
                    .interact(r, ui.make_persistent_id(("about", label)), Sense::click())
                    .on_hover_cursor(CursorIcon::PointingHand);
                let area = p.text(
                    r.left_center(),
                    Align2::LEFT_CENTER,
                    label,
                    FontId::proportional(size * s),
                    if res.hovered() { ink } else { color },
                );
                if res.hovered() || res.has_focus() {
                    p.hline(area.x_range(), area.bottom(), (s, accent));
                }
                res.clicked()
            };
            text(
                36.,
                392.,
                351.,
                "I built this because I wanted it to exist.",
                14.,
                muted,
            );
            let line = rect(36., 412., 351., 24.);
            let prefix = p.text(
                line.left_center(),
                Align2::LEFT_CENTER,
                "If you find it useful, consider",
                FontId::proportional(14. * s),
                muted,
            );
            let support = Rect::from_min_size(
                pos2(prefix.right() + 4. * s, line.top()),
                vec2(143., 24.) * s,
            );
            if link(support, "supporting my work.", 14., accent) {
                ui.ctx()
                    .open_url(OpenUrl::new_tab("https://ko-fi.com/genaroochoa"));
            }
            text(
                36.,
                113.,
                365.,
                "Designed and developed by Genaro Ochoa",
                13.,
                ink,
            );
            if link(
                rect(36., 130., 165., 23.),
                "labs.genaroochoa.com ↗",
                13.,
                accent,
            ) {
                ui.ctx()
                    .open_url(OpenUrl::new_tab("https://labs.genaroochoa.com"));
            }
            text(36., 157., 350., "© 2026 Genaro Ochoa", 13., muted);
            let footer = bg.lerp_to_gamma(ink, 0.55);
            for x in [128., 240.] {
                p.circle_filled(
                    rect(x, 465., 0., 0.).min,
                    1.3 * s,
                    bg.lerp_to_gamma(ink, 0.48),
                );
            }
            if link(rect(36., 452., 82., 26.), "Source Code", 13., footer) {
                ui.ctx().open_url(OpenUrl::new_tab(
                    "https://github.com/elarkitechto/material-dsp",
                ));
            }
            if link(rect(142., 452., 90., 26.), "Legal Notices", 13., footer) {
                legal = true;
            }
            if link(
                rect(254., 452., 133., 26.),
                if copied {
                    "Copied!"
                } else {
                    "Copy Diagnostics"
                },
                13.,
                if copied { accent } else { footer },
            ) {
                ui.ctx().copy_text(format!(
                    "{} {}\n{}{}",
                    self.name,
                    self.version,
                    platform,
                    audio.unwrap_or_default()
                ));
                copied = true;
            }
        }
        p.rect_stroke(
            panel,
            radius,
            (
                1. / ui.ctx().pixels_per_point(),
                bg.lerp_to_gamma(accent, 0.25),
            ),
            StrokeKind::Inside,
        );
        let close = rect(754., 16., 32., 32.);
        let response = ui
            .interact(close, id.with("close"), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text("Close");
        if response.hovered() || response.has_focus() {
            p.rect_filled(close, 5. * s, bg.lerp_to_gamma(accent, 0.16));
        }
        for sign in [-1., 1.] {
            let arm = vec2(5., sign * 5.) * s;
            p.line_segment([close.center() - arm, close.center() + arm], (1.5 * s, ink));
        }
        if response.clicked() {
            result = Action::Close;
        }
        ui.ctx().data_mut(|d| {
            d.insert_temp(
                id,
                if result == Action::None {
                    (frame, legal, copied)
                } else {
                    (frame, false, false)
                },
            )
        });
        result
    }
}

fn artwork(ui: &Ui, art: Rect, s: f32) {
    let p = ui.painter().with_clip_rect(art);
    let dark = super::BG;
    p.rect_filled(
        art,
        CornerRadius {
            ne: (14. * s) as u8,
            se: (14. * s) as u8,
            ..Default::default()
        },
        dark,
    );
    let target = ui
        .input(|i| i.pointer.hover_pos())
        .filter(|pt| art.contains(*pt))
        .map_or(Vec2::ZERO, |pt| (pt - art.center()) / (art.size() * 0.5));
    let id = ui.make_persistent_id("menta-parallax");
    let previous = ui.data(|d| d.get_temp::<Vec2>(id)).unwrap_or_default();
    let delta = target - previous;
    let shift = if delta.length() > 0.002 {
        ui.ctx().request_repaint();
        previous + delta * (1. - (-12. * ui.input(|i| i.stable_dt.min(0.05))).exp())
    } else {
        target
    };
    ui.data_mut(|d| d.insert_temp(id, shift));
    let stroke = (1. / ui.ctx().pixels_per_point(), super::WAVE_GRID);
    let grid = art.translate(-shift * 6. * s);
    let bounds = art.shrink(15. * s);
    let lines = p.with_clip_rect(bounds);
    let mid = grid.center().y;
    let half = art.height() / 2.;
    let mut last = grid.top() + 6.;
    for db in [1, 3, 6, 9, 12, 15, 21] {
        let dist = half * super::amp(-(db as f32));
        let y = (mid - dist).round();
        if y - last >= 11. && mid - y >= 11. {
            for sign in [-1., 1.] {
                lines.hline(art.x_range(), (mid + sign * dist).round(), stroke);
            }
            last = y;
        }
    }
    lines.hline(art.x_range(), mid, (1., super::DARK));
    let span = 48000 * 10;
    let (major, _) = super::ruler::steps(span, art.width(), 48000, false);
    for frame in (major..span).step_by(major) {
        let x = grid.left() + art.width() * frame as f32 / span as f32;
        lines.vline(x.round(), art.y_range(), stroke);
    }
    // Fade the moving grid into the panel and light the space behind the mark.
    let mut veil = Mesh::default();
    const N: u32 = 32;
    for row in 0..=N {
        for col in 0..=N {
            let uv = vec2(col as f32, row as f32) / N as f32;
            let pos = bounds.min + uv * bounds.size();
            let offset = (uv * 2. - Vec2::splat(1.)).abs();
            // Keep the grid visible in the corners until it approaches the panel edges.
            let radius = offset.max_elem() * 0.75 + offset.length() * 0.25;
            let t = ((radius - 0.46) / 0.54).clamp(0., 1.);
            let fade = t * t * (3. - 2. * t);
            let glow = 0.07 * (1. - radius.powi(4)).max(0.);
            veil.colored_vertex(pos, dark.gamma_multiply(fade).lerp_to_gamma(super::M, glow));
            if row > 0 && col > 0 {
                let i = row * (N + 1) + col;
                veil.add_triangle(i - N - 2, i - N - 1, i);
                veil.add_triangle(i - N - 2, i, i - 1);
            }
        }
    }
    p.add(Shape::mesh(veil));
    let id = ui.make_persistent_id("menta-app-icon");
    let logo = ui
        .data(|d| d.get_temp::<TextureHandle>(id))
        .unwrap_or_else(|| {
            let texture = ui.ctx().load_texture(
                "menta-icon",
                ColorImage::from_rgba_unmultiplied(
                    [512, 512],
                    include_bytes!(concat!(env!("OUT_DIR"), "/about.rgba")),
                ),
                TextureOptions::LINEAR,
            );
            ui.data_mut(|d| d.insert_temp(id, texture.clone()));
            texture
        });
    p.image(
        logo.id(),
        Rect::from_center_size(art.center() + shift * 10. * s, Vec2::splat(250. * s)),
        Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
        Color32::WHITE,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn about_links_dispatch_distinct_urls() {
        let ctx = Context::default();
        let panel = Panel {
            name: "Test",
            version: "1",
            title_font: FontFamily::Proportional,
            description: "Test",
            back_label: "< Back",
            colors: [Color32::BLACK, Color32::WHITE, Color32::GREEN],
            icons: ("Icons", "https://lucide.dev/"),
            notices: &[],
        };
        let render = |events| {
            let mut output = ctx.run_ui(
                RawInput {
                    events,
                    ..Default::default()
                },
                |ui| {
                    panel.show(ui, pos2(402., 248.), 1., None);
                },
            );
            output.textures_delta.clear();
            output.platform_output.commands
        };
        render(vec![]);
        for (pos, expected) in [
            (pos2(260., 424.), "https://ko-fi.com/genaroochoa"),
            (pos2(80., 141.), "https://labs.genaroochoa.com"),
            (
                pos2(55., 465.),
                "https://github.com/elarkitechto/material-dsp",
            ),
        ] {
            let click = |pressed| Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            };
            render(vec![Event::PointerMoved(pos), click(true)]);
            let commands = render(vec![click(false)]);
            assert!(
                commands
                    .iter()
                    .any(|cmd| matches!(cmd, OutputCommand::OpenUrl(url) if url.url == expected)),
                "{expected}"
            );
        }
    }
}
