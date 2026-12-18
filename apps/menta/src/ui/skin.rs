use super::*;
use kurbo::{BezPath, PathEl};
use std::{collections::HashMap, sync::OnceLock};
pub(super) fn setup(ctx: &Context) {
    let mut f = FontDefinitions::default();
    for (key, bytes, family) in [
        (
            "Inter",
            include_bytes!("../../assets/Inter-Regular.ttf").as_slice(),
            FontFamily::Proportional,
        ),
        (
            "Semi",
            include_bytes!("../../assets/Inter-SemiBold.ttf").as_slice(),
            FontFamily::Name("Semi".into()),
        ),
        (
            "IBM",
            include_bytes!("../../assets/IBMPlexMono-Regular.ttf").as_slice(),
            FontFamily::Monospace,
        ),
    ] {
        f.font_data
            .insert(key.into(), FontData::from_static(bytes).into());
        f.families.entry(family).or_default().insert(0, key.into());
    }
    ctx.set_fonts(f);
}
type Lines = HashMap<String, Vec<Vec<Vec2>>>;
fn paths() -> &'static Lines {
    static CACHE: OnceLock<Lines> = OnceLock::new();
    CACHE.get_or_init(|| {
        let src: HashMap<String, String> =
            serde_json::from_str(include_str!("../../assets/icons.json")).unwrap();
        src.into_iter()
            .map(|(key, d)| {
                let mut lines: Vec<Vec<Vec2>> = vec![];
                kurbo::flatten(BezPath::from_svg(&d).unwrap(), 0.045, |el| match el {
                    PathEl::MoveTo(p) => lines.push(vec![vec2(p.x as f32, p.y as f32)]),
                    PathEl::LineTo(p) => {
                        lines.last_mut().unwrap().push(vec2(p.x as f32, p.y as f32))
                    }
                    PathEl::ClosePath => {
                        let v = lines.last_mut().unwrap();
                        v.push(v[0]);
                    }
                    _ => unreachable!(),
                });
                (key, lines)
            })
            .collect()
    })
}
pub(super) fn glyph(p: &Painter, center: Pos2, name: &str, c: Color32) {
    match name {
        "Add marker" => return super::editor::marker(p, center.x, center.y - 6.75, 0.9, c),
        "Panel menu" => {
            for y in [-4., 0., 4.] {
                p.hline(center.x - 6. ..=center.x + 6., center.y + y, (1.35, c));
            }
            return;
        }
        "Favorite rack" => {
            let pts = (0..=10)
                .map(|i| {
                    center
                        + Vec2::angled((i as f32 - 2.5) * std::f32::consts::PI / 5.)
                            * if i % 2 == 0 { 9. } else { 4.5 }
                })
                .collect();
            p.add(Shape::line(pts, (1.4, c)));
            return;
        }
        "Record" => {
            p.circle_filled(center, 5.8, Color32::from_rgb(241, 55, 58));
            return;
        }
        _ => {}
    }
    let size = match name {
        "Small close" => 10.,
        "Search" => 14.,
        "Power" => 14.,
        "Selection" => 16.,
        "Fade in" | "Fade out" | "Down" => 12.,
        "Close" | "Maximize" | "Minimize" | "Restore" | "Check" => 15.,
        _ => 18.,
    };
    for line in &paths()[name] {
        if line.len() < 2 {
            continue;
        }
        let pts = line
            .iter()
            .map(|v| {
                let mut d = *v - vec2(12., 12.);
                if matches!(name,"Fade out" | "chart-no-axes-combined") {
                    d.x = -d.x;
                }
                center + d * (size / 24.)
            })
            .collect();
        if matches!(
            name,
            "Play" | "Stop" | "Pause" | "Back" | "Forward" | "Panel menu"
        ) && line.len() > 3
        {
            p.add(Shape::convex_polygon(pts, c, Stroke::NONE));
        } else {
            p.add(Shape::line(pts, (if size < 16. { 1.15 } else { 1.55 }, c)));
        }
    }
}
pub(super) fn hit(u: &mut Ui, r: Rect) -> Response {
    u.interact(
        r,
        u.auto_id_with(("hit", r.left().to_bits(), r.top().to_bits())),
        Sense::click(),
    )
}
pub(super) fn block(u: &Ui, r: Rect, c: Color32) {
    u.painter().rect_filled(r, 0., c);
}
pub(super) fn fill(u: &Ui, r: Rect, c: Color32) {
    u.painter().rect_filled(r, 4., c);
}
pub(super) fn text(
    u: &Ui,
    r: Rect,
    t: impl ToString,
    c: Color32,
    size: f32,
    anchor: Align2,
    kind: u8,
) {
    if !r.is_positive() {
        return;
    }
    let font = match kind {
        1 => FontId::monospace(size),
        2 => FontId::new(size, FontFamily::Name("Semi".into())),
        _ => FontId::proportional(size),
    };
    let at = match anchor {
        Align2::RIGHT_CENTER => r.right_center(),
        Align2::CENTER_CENTER => r.center(),
        _ => r.left_center(),
    };
    u.painter().with_clip_rect(r).text(at, anchor, t, font, c);
}
pub(super) fn txt(u: &Ui, r: Rect, t: impl ToString, c: Color32) {
    text(u, r, t, c, 11., Align2::LEFT_CENTER, 0)
}
pub(super) fn mono(u: &Ui, r: Rect, t: impl ToString, c: Color32) {
    text(u, r, t, c, 11., Align2::LEFT_CENTER, 1)
}
pub(super) fn icon(u: &mut Ui, x: f32, y: f32, name: &str, active: bool) -> Response {
    icon_slot(u, x, y, name, active, 28.)
}
pub(super) const PANEL_STEP: f32 = 24.;
pub(super) fn panel_icon(u: &mut Ui, x: f32, y: f32, name: &str, active: bool) -> Response {
    icon_slot(u, x, y, name, active, PANEL_STEP)
}
fn icon_slot(u: &mut Ui, x: f32, y: f32, name: &str, active: bool, width: f32) -> Response {
    let r = rect(x, y, width, 28.);
    let res = hit(u, r);
    if res.hovered() {
        fill(u, r, RAISED);
    }
    glyph(
        u.painter(),
        r.center(),
        name,
        if active || res.hovered() {
            M
        } else if name == "Panel menu" {
            QUIET
        } else {
            DIM
        },
    );
    if name == "Trash" {
        res
    } else {
        res.on_hover_text(match name {
            "New Audio File" => "New audio file",
            "Record" => "Record",
            "Favorite rack" => "Toggle favorite",
            "Open file" => "Open file",
            "Import files" => "Import to Files",
            "Save" => "Save file",
            "Export" => "Export file",
            "Add marker" => "Add marker",
            "Undo" => "Undo the last edit",
            "Redo" => "Restore the last undone edit",
            "Loop" => "Repeat the selection or the entire file",
            "Back" => "Move to the start of the file",
            "Forward" => "Move to the end of the file",
            "Snap" => "Snap selection edges to nearby points enabled in Snapping",
            "Vertical zoom in" => "Enlarge the waveform without changing gain",
            "Vertical zoom out" => "Reduce waveform height without changing gain",
            "Zoom in" => "Show less time in more detail",
            "Zoom out" => "Show a longer time range",
            "Fit all" => "Fit the entire file in the editor",
            "Zoom selection" => "Fill the editor with the selected time range",
            "Show Levels" => "Show or hide the level meters",
            "Show Selection" => "Show or hide selection times",
            "Left panels" => "Show or hide the left dock",
            "Right panels" => "Show or hide the right dock",
            _ => name,
        })
    }
}
pub(super) fn action_button(u: &mut Ui, r: Rect, label: &str, enabled: bool) -> bool {
    if enabled {
        return button(u, r, label, false).clicked();
    }
    fill(u, r, RAISED);
    text(u, r, label, QUIET, 11., Align2::CENTER_CENTER, 0);
    false
}
pub(super) fn button(u: &mut Ui, r: Rect, t: &str, down: bool) -> Response {
    let res = hit(u, r);
    fill(u, r, if res.hovered() { GRID } else { RAISED });
    if down {
        txt(u, r.shrink2(vec2(8., 0.)), t, INK);
        let x = r.right() - 11.;
        let y = r.center().y;
        u.painter().add(Shape::convex_polygon(
            vec![pos2(x - 3., y - 2.), pos2(x + 3., y - 2.), pos2(x, y + 2.)],
            QUIET,
            Stroke::NONE,
        ));
    } else {
        text(u, r, t, INK, 11., Align2::CENTER_CENTER, 0)
    }
    res
}
pub(super) fn tab(u: &mut Ui, r: Rect, t: &str, active: bool) -> Response {
    let res = hit(u, r);
    txt(
        u,
        r.shrink2(vec2(8., 0.)),
        t,
        if active || res.hovered() { INK } else { QUIET },
    );
    if active {
        block(
            u,
            rect(r.left() + 8., r.bottom() - 1., r.width() - 16., 1.),
            WAVE,
        );
    }
    res
}
pub(super) fn singleline(value: &mut dyn TextBuffer) -> TextEdit<'_> {
    TextEdit::singleline(value).vertical_align(Align::Center)
}
pub(super) fn field(u: &mut Ui, r: Rect, s: &mut String, hint: &str) -> Response {
    fill(u, r, FIELD);
    u.put(
        r.shrink2(vec2(6., 1.)),
        singleline(s)
            .frame(Frame::NONE)
            .hint_text(hint)
            .desired_width(r.width() - 12.),
    )
}
pub(super) fn search(u: &mut Ui, r: Rect, s: &mut String) {
    fill(u, r, FIELD);
    glyph(
        u.painter(),
        r.left_center() + vec2(11., 0.),
        "Search",
        QUIET,
    );
    field(
        u,
        rect(r.left() + 19., r.top(), r.width() - 19., r.height()),
        s,
        "Search",
    );
}
pub(super) fn close_panel(u: &mut Ui, x: f32, y: f32) -> bool {
    let r = rect(x, y, 28., 28.);
    let res = hit(u, r).on_hover_text("Close panel");
    if res.hovered() {
        block(u, r, RAISED);
    }
    glyph(
        u.painter(),
        r.center(),
        "Small close",
        if res.hovered() { INK } else { DIM },
    );
    res.clicked()
}
pub(super) fn check(u: &mut Ui, r: Rect, t: &str, v: &mut bool) {
    let res = hit(u, r);
    let b = Rect::from_center_size(r.left_center() + vec2(7., 0.), vec2(14., 14.));
    u.painter().rect(
        b,
        2.,
        FIELD,
        (1., if res.hovered() { M } else { GRID }),
        StrokeKind::Inside,
    );
    if *v {
        glyph(u.painter(), b.center(), "Check", M);
    }
    txt(
        u,
        rect(r.left() + 21., r.top(), r.width() - 21., r.height()),
        t,
        DIM,
    );
    if res.clicked() {
        *v = !*v;
    }
}
pub(super) fn child(u: &mut Ui, r: Rect, id: &str) -> Ui {
    let mut sub = u.new_child(
        UiBuilder::new()
            .id_salt(id)
            .max_rect(r)
            .layout(Layout::top_down(Align::Min)),
    );
    sub.set_clip_rect(r.intersect(u.clip_rect()));
    sub.spacing_mut().item_spacing = Vec2::ZERO;
    sub
}
pub(super) fn cell_width(u:&Ui,t:&str)->f32{
    u.painter().layout_no_wrap(t.into(),FontId::proportional(11.),INK).size().x.ceil()+22.
}
pub(super) fn row(u: &Ui, r: Rect, widths: &[f32], cells: &[&str], header: bool, active: bool) {
    block(
        u,
        r,
        if header {
            RAISED
        } else if active {
            DARK
        } else {
            PANEL
        },
    );
    let measure=Id::new(("measure-table",r.left().round() as i32,widths.len()));
    let mut sizes=u.data(|d|d.get_temp::<Vec<f32>>(measure)).unwrap_or_else(||vec![0.;widths.len()]);
    let mut x = r.left();
    for (i, (&width, t)) in widths.iter().zip(cells).enumerate() {
        if header {sizes[i]=0.;}
        if width<=0. {continue;}
        sizes[i]=sizes[i].max(cell_width(u,t));
        if i > 0 && header {
            block(u, rect(x, r.top() + 4., 1., 16.), GRID);
        }
        text(
            u,
            rect(x + 8., r.top(), width - 9., r.height()),
            t,
            if header {
                QUIET
            } else if active {
                M
            } else {
                INK
            },
            11.,
            Align2::LEFT_CENTER,
            if i > 0 && !header && t.chars().any(|c| c.is_ascii_digit()) {
                1
            } else {
                0
            },
        );
        x += width;
    }
    u.data_mut(|d|d.insert_temp(measure,sizes));
    if !header {
        block(u, rect(r.left(), r.bottom() - 1., r.width(), 1.), GRID);
    }
}
#[test]
fn icons_parse() {
    assert!(paths().len() > 42);
    for v in paths().values() {
        assert!(!v.is_empty())
    }
}

// Numeric controls sit on the panel until hovered or focused.
pub(super) fn numeric(u: &mut Ui, r: Rect, value: DragValue<'_>) -> Response {
    let mut field = child(u, r, &format!("inline-{}-{}", r.left(), r.top()));
    field.spacing_mut().button_padding = vec2(0., 0.);
    field.spacing_mut().interact_size = vec2(0., r.height());
    let idle = &mut field.visuals_mut().widgets.inactive;
    idle.weak_bg_fill = Color32::TRANSPARENT;
    idle.bg_fill = Color32::TRANSPARENT;
    idle.bg_stroke = Stroke::NONE;
    field.put(r, value.update_while_editing(false))
}
pub(super) fn time_value(
    u: &mut Ui,
    r: Rect,
    t: &mut usize,
    max: usize,
    sr: u32,
    samples: bool,
    c: Color32,
) -> bool {
    time_field(u, r, t, max, sr, samples, c, false)
}

pub(super) fn selection_time_value(
    u: &mut Ui,
    r: Rect,
    t: &mut usize,
    max: usize,
    sr: u32,
    samples: bool,
    c: Color32,
) -> bool {
    time_field(u, r, t, max, sr, samples, c, true)
}

fn time_field(
    u: &mut Ui,
    r: Rect,
    t: &mut usize,
    max: usize,
    sr: u32,
    samples: bool,
    c: Color32,
    tenths: bool,
) -> bool {
    let before = *t;
    let mut f = child(u, r, &format!("time-{}-{}", r.left(), r.top()));
    f.visuals_mut().override_text_color = Some(c);
    let response = numeric(
        &mut f,
        r,
        DragValue::new(t)
            .range(0..=max)
            .speed(if samples {
                1.
            } else if tenths {
                sr as f64 / 10.
            } else {
                sr as f64 / 1000.
            })
            .custom_formatter(|v, _| {
                if samples {
                    (v as usize).to_string()
                } else {
                    time(v as usize, sr)
                }
            })
            .custom_parser(|v| {
                if samples {
                    return v.trim().parse().ok();
                }
                let sec = v.trim().split(':').try_fold(0., |total, part| {
                    Some(total * 60. + part.parse::<f64>().ok()?)
                })?;
                sec.is_finite().then_some((sec * sr as f64).round())
            }),
    );
    if tenths && !samples && (response.dragged() || response.drag_stopped()) {
        // Anchor to the original frame, avoiding smart-aim rounding and cumulative drift.
        let key = response.id.with("tenths");
        if response.drag_started() {
            u.data_mut(|data| data.insert_temp(key, (before, 0.0f64)));
        }
        let (origin, mut delta) = u
            .data(|data| data.get_temp::<(usize, f64)>(key))
            .unwrap_or((before, 0.));
        let motion = response.drag_delta();
        delta += (motion.x - motion.y) as f64;
        u.data_mut(|data| data.insert_temp(key, (origin, delta)));
        *t = (origin as f64 + delta.round() * sr as f64 / 10.)
            .round()
            .clamp(0., max as f64) as usize;
        return *t != before;
    }
    response.changed()
}

pub(super) fn primary(u: &mut Ui, r: Rect, label: &str) -> Response {
    let res = hit(u, r);
    fill(u, r, if res.hovered() { M } else { WAVE });
    text(u, r, label, BASE, 11., Align2::CENTER_CENTER, 2);
    res
}
pub(super) fn primary_widget(label: &str) -> Button<'static> {
    Button::new(RichText::new(label.to_owned()).color(BASE).strong())
        .fill(WAVE)
        .min_size(vec2(72., 24.))
}
pub(super) fn inactive_icon(u: &Ui, x: f32, y: f32, name: &str) {
    glyph(
        u.painter(),
        pos2(x + 14., y + 14.),
        name,
        QUIET.gamma_multiply(0.62),
    );
}
