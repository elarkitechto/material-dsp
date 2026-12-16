use crate::status_help::{ControlHelp, editing_help};
use crate::{
    App, View,
    teaching::{self, PianoKey},
};
use eframe::egui::{self, *};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
    time::{Duration, Instant},
};
pub(crate) const WORDMARK: &str = "M A R F I L";
pub(crate) const WORDMARK_FONT: &str = "Marfil Wordmark";
pub(crate) const IVORY: Color32 = Color32::from_rgb(255, 248, 229);
pub(crate) const INK: Color32 = Color32::from_rgb(43, 22, 9);
pub(crate) const DARK: Color32 = Color32::from_rgb(27, 19, 14);
pub(crate) const BLACK: Color32 = Color32::from_rgb(21, 16, 11);
pub(crate) const NUMERIC_STEPPER_WIDTH: f32 = 105.;
pub(crate) const NUMERIC_STEPPER_HEIGHT: f32 = 24.;
pub(crate) const NUMERIC_FIELD_FILL: Color32 = Color32::from_rgb(7, 5, 4);
pub(crate) const GOLD: Color32 = Color32::from_rgb(255, 174, 15);
const KNOB_ORANGE: Color32 = Color32::from_rgb(226, 136, 40);
pub(crate) const METER_ORANGE: Color32 = Color32::from_rgb(245, 155, 62);
const TOGGLE_ON_FILL: Color32 = Color32::from_rgb(49, 36, 27);
const TOGGLE_ON_RIM: Color32 = Color32::from_rgb(248, 149, 48);
pub(crate) const DEFAULT_METRONOME_VOLUME: u8 = 25;
const TAP_WIDTH: f32 = 36.;
const TAP_LABEL_SIZE: f32 = 10.;
const MODULE_BOTTOM: f32 = 556.;
pub(crate) const KEYBOARD_TOP: f32 = MODULE_BOTTOM + 14.;
pub(crate) const STATUS_TOP: f32 = 720.;
pub const WINDOW_HEIGHT: f32 = STATUS_TOP + 32.;
pub(crate) struct Note {
    pub(crate) midi: u8,
    pub(crate) pressed: bool,
    pub(crate) bass: bool,
    pub(crate) step: i16,
    pub(crate) accidental: i8,
    pub(crate) offset: f32,
    pub(crate) column: f32,
}
pub(crate) struct Trail {
    pub(crate) midi: u8,
    pub(crate) start: Instant,
    pub(crate) end: Option<Instant>,
}

#[derive(Clone, Copy)]
pub(crate) struct Canvas {
    pub(crate) origin: Pos2,
    pub(crate) sx: f32,
    pub(crate) sy: f32,
}
impl Canvas {
    pub(crate) fn point(self, x: f32, y: f32) -> Pos2 {
        self.origin + vec2(x * self.sx, y * self.sy)
    }
    pub(crate) fn rect(self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_min_max(self.point(x, y), self.point(x + w, y + h))
    }
    pub(crate) fn rigid(self, [x, y, w, h]: [f32; 4]) -> Self {
        let center = vec2(x + w * 0.5, y + h * 0.5);
        let scale = self.scale();
        Self {
            origin: self.point(center.x, center.y) - center * scale,
            sx: scale,
            sy: scale,
        }
    }
    pub(crate) fn rigid_right(self, bounds: [f32; 4]) -> Self {
        let [x, y, width, height] = bounds;
        let mut rigid = self.rigid(bounds);
        let right = self.point(x + width, y + height / 2.);
        rigid.origin.x += right.x - rigid.point(x + width, y + height / 2.).x;
        rigid
    }
    pub(crate) fn scale(self) -> f32 {
        self.sx.min(self.sy)
    }
    pub(crate) fn text(
        self,
        ui: &Ui,
        x: f32,
        y: f32,
        align: Align2,
        text: &str,
        size: f32,
        color: Color32,
    ) {
        let family = if color == INK {
            FontFamily::Name("Section".into())
        } else {
            FontFamily::Proportional
        };
        let size = size * self.scale();
        let font = FontId::new(size, family);
        let color = card_ink(color);
        let painter = ui.painter();
        let origin = self.point(x, y);
        if !text.contains(['♭', '♯', '♮']) {
            painter.text(origin, align, text, font, color);
            return;
        }
        let cap = painter.layout_no_wrap("H".into(), font.clone(), color);
        let runs = text_runs(painter, text, &font, color);
        let width = runs
            .iter()
            .map(|(symbol, g)| text_run_width(*symbol, g, size))
            .sum();
        let rect = align.anchor_size(origin, vec2(width, cap.size().y));
        let mut x = rect.left();
        for (symbol, galley) in runs {
            let advance = text_run_width(symbol, &galley, size);
            let pos = if symbol {
                let bounds = galley.mesh_bounds;
                pos2(
                    x + size * 0.035 - bounds.left(),
                    rect.top() + cap.mesh_bounds.center().y - bounds.center().y,
                )
            } else {
                pos2(x, rect.top())
            };
            painter.galley(pos, galley, color);
            x += advance;
        }
    }
    pub(crate) fn heading(self, ui: &Ui, x: f32, y: f32, label: &str, color: Color32) {
        ui.painter().text(
            self.point(x, y),
            Align2::LEFT_CENTER,
            label,
            FontId::new(17. * self.scale(), FontFamily::Name("Section".into())),
            card_ink(color),
        );
    }
    pub(crate) fn line(self, ui: &Ui, x1: f32, y1: f32, x2: f32, y2: f32, color: Color32) {
        ui.painter().line_segment(
            [self.point(x1, y1), self.point(x2, y2)],
            Stroke::new(self.scale(), color),
        );
    }
}

pub(crate) fn meter_indicator(ui: &Ui, center: Pos2, radius: f32, scale: f32, strength: f32, on_color: Color32) {
    let idle = Color32::from_rgb(91, 49, 27);
    if strength > 0. {
        let halo = epaint::RectShape::filled(
            Rect::from_center_size(center, Vec2::splat(11. * scale)),
            (6. * scale).round() as u8,
            on_color.gamma_multiply(0.48 * strength),
        )
        .with_blur_width(8. * scale);
        ui.painter().add(halo);
    }
    let light: Color32 = egui::lerp(Rgba::from(idle)..=Rgba::from(on_color), strength).into();
    ui.painter().circle_filled(center, radius * scale, light);
}

pub fn configure(ctx: &Context, notation_font: Option<&'static [u8]>) {
    let mut visual = Visuals::dark();
    visual.widgets.inactive.bg_fill = Color32::from_rgb(44, 32, 22);
    visual.widgets.hovered.bg_fill = Color32::from_rgb(69, 46, 26);
    visual.window_fill = DARK;
    visual.panel_fill = BLACK;
    visual.selection.bg_fill = Color32::from_rgb(106, 58, 13);
    visual.override_text_color = Some(IVORY);
    ctx.set_visuals(visual);
    let mut fonts = FontDefinitions::default();
    fonts.families.insert(
        FontFamily::Name(WORDMARK_FONT.into()),
        vec!["Ubuntu-Light".into()],
    );
    if let Some(font) = notation_font {
        fonts
            .font_data
            .insert("Bravura".into(), FontData::from_static(font).into());
        fonts
            .families
            .insert(FontFamily::Name("Bravura".into()), vec!["Bravura".into()]);
    }
    fonts.font_data.insert(
        "Barlow Semibold".into(),
        FontData::from_static(include_bytes!("assets/Barlow-SemiBold.ttf")).into(),
    );
    fonts.families.insert(
        FontFamily::Name("Section".into()),
        vec!["Barlow Semibold".into()],
    );
    for family in [FontFamily::Proportional, FontFamily::Monospace] {
        let stack = fonts.families.entry(family).or_default();
        if notation_font.is_none() {
            stack.insert(0, "Barlow Semibold".into());
        } else {
            stack.push("Barlow Semibold".into());
        }
    }
    fonts.font_data.insert(
        "Barlow Italic".into(),
        FontData::from_static(include_bytes!("assets/Barlow-Italic.ttf")).into(),
    );
    fonts.families.insert(
        FontFamily::Name("Dynamics".into()),
        vec!["Barlow Italic".into()],
    );
    ctx.set_fonts(fonts);
}

impl App {
    pub(crate) fn tap_tempo(&mut self, now: Instant) {
        let interval = self
            .last_tempo_tap
            .replace(now)
            .map(|previous| now - previous);
        let Some(interval) = interval.filter(|interval| *interval <= Duration::from_millis(2200))
        else {
            self.tempo_intervals.clear();
            return;
        };
        if self.tempo_intervals.len() == 4 {
            self.tempo_intervals.pop_front();
        }
        self.tempo_intervals.push_back(interval);
        let total: Duration = self.tempo_intervals.iter().sum();
        let average_bpm = 60. * self.tempo_intervals.len() as f64 / total.as_secs_f64();
        let bpm = average_bpm.round().clamp(30., 300.) as u16;
        self.click_bpm = bpm;
        self.send_metronome();
    }

    pub(crate) fn player(&mut self, ui: &mut Ui, window: Canvas) {
        let content = window.rect(24., 76., 1152., 400.);
        let gutter = 12. * window.sx;
        let sidebar_width = (408. * window.sx)
            .max(382. * window.sy)
            .min((content.width() - gutter) * 0.55);
        let sidebar_x = content.right() - sidebar_width;
        let staff_sx = (sidebar_x - gutter - content.left()) / 764.;
        let staff_canvas = Canvas {
            origin: pos2(content.left() - 24. * staff_sx, window.origin.y),
            sx: staff_sx,
            sy: window.sy,
        };
        let sidebar_sx = sidebar_width / 376.;
        let c = Canvas {
            origin: pos2(sidebar_x - 800. * sidebar_sx, window.origin.y),
            sx: sidebar_sx,
            sy: window.sy,
        };
        dark_panel(ui, staff_canvas.rect(24., 76., 764., 400.));
        player_text(ui, staff_canvas, [42., 106., 240.], "Notes", 17., IVORY);
        let zoom_control = staff_canvas.rigid([734., 91., 35., 30.]);
        let zoom_rect = zoom_control.rect(734., 91., 35., 30.);
        let (symbol, label, hint) = if self.staff_closeup {
            ("−", "Exit Notes close-up", "Exit Notes close-up (Z)")
        } else {
            ("+", "Enlarge Notes", "Enlarge Notes (Z)")
        };
        let zoom = styled_button(ui, zoom_rect, symbol, false, true, false).control_help(hint);
        zoom.widget_info(|| WidgetInfo::labeled(Role::Button, zoom.enabled(), label));
        if zoom.clicked() {
            self.staff_closeup = !self.staff_closeup;
        }
        glass(ui, c, [800., 76., 376., 336.], "Detected Chord");
        let pitches = self.notes.iter().map(|note| note.midi).collect::<Vec<_>>();
        let mut readings = teaching::chord_readings(&pitches);
        let primary = readings.next();
        let mut stacked = teaching::stacked_chords(&pitches).into_iter();
        let primary_stacked = primary.is_none().then(|| stacked.next()).flatten();
        let chord = primary
            .as_ref()
            .map(teaching::Chord::label)
            .or_else(|| primary_stacked.as_ref().map(teaching::StackedChord::label));
        if let Some(label) = chord.as_deref() {
            player_text(ui, c, [818., 179., 340.], label, 50., IVORY);
        }
        let mut names = BTreeMap::new();
        for note in &self.notes {
            names.entry(note.midi % 12).or_insert(note.midi);
        }
        let names = names
            .values()
            .filter_map(|&m| self.notes.iter().find(|note| note.midi == m))
            .map(|note| contextual_pitch(note).0)
            .collect::<Vec<_>>()
            .join("   ");
        player_text(ui, c, [818., 248., 340.], &names, 18., IVORY);
        c.line(ui, 818., 282., 1158., 282., Color32::from_rgb(74, 55, 43));
        if let Some(label) = chord.as_deref() {
            let position = match &primary {
                Some(chord) if !chord.interval => Some(chord.bass_position(&pitches)),
                None => Some("Stacked voicing"),
                _ => None,
            };
            if let Some(position) = position {
                player_text(ui, c, [818., 301., 340.], position, 13., IVORY);
            }
            let alternate = stacked
                .map(|candidate| candidate.label())
                .find(|candidate| candidate != label)
                .or_else(|| {
                    readings
                        .filter(|candidate| !candidate.interval)
                        .map(|candidate| candidate.label())
                        .find(|candidate| candidate != label)
                });
            let enharmonic = primary
                .as_ref()
                .and_then(teaching::Chord::enharmonic_label)
                .or_else(|| {
                    primary_stacked
                        .as_ref()
                        .and_then(teaching::StackedChord::enharmonic_label)
                });
            for (row, reading) in [alternate, enharmonic].into_iter().flatten().enumerate() {
                player_text(
                    ui,
                    c,
                    [818., 327. + 29. * row as f32, 340.],
                    &reading,
                    18.,
                    IVORY,
                );
            }
        }
        let metronome_canvas = Canvas {
            origin: c.origin + vec2(0., 46. * c.sy),
            ..c
        };
        self.player_metronome(ui, metronome_canvas);
        // Fixed grand staff with room for the full 88-key range and ledger lines.
        {
            let center = staff_canvas.point(406., 269.);
            let gap = 5.7;
            let zoom = if self.staff_closeup {
                self.notes.iter().fold(1.75_f32, |zoom, note| {
                    let step = if note.bass { note.step - 14 } else { note.step };
                    let extent = (f32::from(step).abs() + 1.) * gap;
                    let room = if step > 0 { 182. } else { 195. };
                    zoom.min((room / extent).max(1.2))
                })
            } else {
                1.2
            };
            let staff_scale_x =
                (window.sx.max(window.sy) * zoom).min(staff_canvas.sx * (668. / 262.));
            let closeup_scale = if self.staff_closeup { 0.95 } else { 1. };
            let staff_scale_x = staff_scale_x * closeup_scale;
            let staff_scale_y = window.sy * zoom * closeup_scale;
            let c = Canvas {
                origin: center - vec2(406. * staff_scale_x, 269. * staff_scale_y),
                sx: staff_scale_x,
                sy: staff_scale_y,
            };
            let y = |step: i16| 269. - f32::from(step) * gap;
            for (bottom, clef) in [(0, "𝄞"), (-14, "𝄢")] {
                for i in 0..5 {
                    c.line(
                        ui,
                        275.,
                        y(bottom + i * 2),
                        537.,
                        y(bottom + i * 2),
                        IVORY.gamma_multiply(0.69),
                    );
                }
                draw_clef(
                    ui,
                    c,
                    clef,
                    283.,
                    y(bottom + if bottom == 0 { 2 } else { 6 }),
                    gap,
                );
            }
            let point_size = 4. * gap * c.sy;
            let staff_space = 2. * gap * c.sy;
            let family = FontFamily::Name("Bravura".into());
            let layout_head = |size| {
                ui.painter().layout_no_wrap(
                    "\u{e0a3}".into(),
                    FontId::new(size, family.clone()),
                    IVORY,
                )
            };
            let nominal = layout_head(point_size);
            let glyph_size = point_size * staff_space / nominal.mesh_bounds.height().max(1.);
            let head = layout_head(glyph_size);
            let mut altered_unison = [false; 2];
            let mut occupied = BTreeSet::new();
            for note in &self.notes {
                if !occupied.insert((note.bass, note.step)) {
                    altered_unison[usize::from(note.bass)] = true;
                }
            }
            let head_width = head.mesh_bounds.width() / c.sx;
            let head_x = |note: &Note| {
                let spacing = if altered_unison[usize::from(note.bass)] {
                    1.04
                } else {
                    0.84
                };
                444. + note.offset * head_width * spacing
            };
            let mut ledgers: BTreeMap<(bool, i16), (f32, f32)> = BTreeMap::new();
            for note in &self.notes {
                let x = head_x(note);
                for step in (-36..=-2)
                    .step_by(2)
                    .filter(|&s| s >= note.step)
                    .chain((10..=36).step_by(2).filter(|&s| s <= note.step))
                {
                    let span = ledgers.entry((note.bass, step)).or_insert((x, x));
                    span.0 = span.0.min(x);
                    span.1 = span.1.max(x);
                }
            }
            for ((bass, step), (left, right)) in ledgers {
                let yy = y(if bass { -14 + step } else { step });
                let margin = 0.7 * head_width;
                c.line(ui, left - margin, yy, right + margin, yy, IVORY);
            }
            for note in &self.notes {
                let bottom = if note.bass { -14 } else { 0 };
                let x = head_x(note);
                let yy = y(bottom + note.step);
                let origin = c.point(x, yy) - head.mesh_bounds.center().to_vec2();
                ui.painter().galley(origin, head.clone(), IVORY);
                let sign = accidental_symbol(note.accidental);
                if !sign.is_empty() {
                    let sign = ui.painter().layout_no_wrap(
                        sign.into(),
                        FontId::new(glyph_size * 0.89, family.clone()),
                        IVORY,
                    );
                    let anchor = c.point(444., yy);
                    let right = anchor.x - staff_space * (1.55 + 1.15 * note.column);
                    let mesh = sign.mesh_bounds;
                    let flat_offset = if note.accidental == -1 {
                        staff_space * 0.5
                    } else {
                        0.
                    };
                    let origin = pos2(
                        right - mesh.right(),
                        anchor.y - mesh.center().y - flat_offset,
                    );
                    ui.painter().galley(origin, sign, IVORY);
                }
            }
        }
    }

    fn player_metronome(&mut self, ui: &mut Ui, c: Canvas) {
        dark_panel(ui, c.rect(800., 378., 376., 52.));
        metronome_icon(ui, c);
        let scale = c.scale();
        let dot = c.point(846., 404.);
        let mut strength = 0.;
        if self.click_on
            && let Some(beat) = self.last_metronome_beat
        {
            let elapsed = beat.elapsed();
            let pulse = Duration::from_millis(120);
            if elapsed < pulse {
                strength = (1. - elapsed.as_secs_f32() / pulse.as_secs_f32()).powi(2);
                ui.ctx().request_repaint_after(Duration::from_millis(16));
            }
        }
        const DOT_RADIUS: f32 = 4.;
        let dot_radius = DOT_RADIUS * scale;
        meter_indicator(ui, dot, DOT_RADIUS, scale, strength, METER_ORANGE);
        let mut changed = false;
        let volume_radius = 14. * scale;
        let toggle_x = 1176. - 18. - 52.;
        let toggle_y = 389.5;
        let bpm_width = NUMERIC_STEPPER_WIDTH;
        let tap_x = bpm_width + 8.;
        let tempo_width = (tap_x + TAP_WIDTH) * scale;

        // Keep the outer groups anchored and move each middle group as a unit.
        let dot_right = dot.x + dot_radius;
        let toggle_left = toggle_rect(c, toggle_x, toggle_y).left();
        let volume_width = (933. - 875.) * c.sx + volume_radius;
        let group_gap = (toggle_left - dot_right - volume_width - tempo_width) / 3.;
        let volume_shift = dot_right + group_gap - c.point(875., 404.).x;
        let volume = Canvas {
            origin: c.origin + vec2(volume_shift, 0.),
            ..c
        };
        let volume_center = volume.point(933., 404.);
        let tempo = Canvas {
            origin: pos2(
                volume_center.x + volume_radius + group_gap,
                volume_center.y - 16. * scale,
            ),
            sx: scale,
            sy: scale,
        };
        let (change, typed) = stepper(
            ui,
            tempo,
            [0., (32. - NUMERIC_STEPPER_HEIGHT) / 2., bpm_width, NUMERIC_STEPPER_HEIGHT],
            "bpm",
            &format!("{} BPM", self.click_bpm),
            [self.click_bpm < 300, self.click_bpm > 30],
            true,
        );
        if let Some(value) = typed {
            self.click_bpm = value.round().clamp(30., 300.) as u16;
            self.last_tempo_tap = None;
            changed = true;
        } else if change != 0 {
            self.click_bpm = (self.click_bpm as i16 + i16::from(change)).clamp(30, 300) as u16;
            self.last_tempo_tap = None;
            changed = true;
        }
        let tap = tempo.rect(tap_x, 1.5, TAP_WIDTH, 29.);
        let response = ui
            .interact(tap, ui.scope_id().with("tap-tempo"), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand)
            .control_help("Tap tempo · Tap several times to set the BPM (T).");
        response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), "Tap tempo"));
        let now = Instant::now();
        if response.clicked() {
            self.tap_tempo(now);
        }
        let flash = self
            .last_tempo_tap
            .and_then(|last| Duration::from_millis(130).checked_sub(now.duration_since(last)))
            .filter(|remaining| !remaining.is_zero());
        let radius = 4. * scale;
        let (fill, ink) = if let Some(remaining) = flash {
            ui.ctx().request_repaint_after(remaining);
            (TOGGLE_ON_FILL, METER_ORANGE)
        } else {
            let highlighted = response.hovered() || response.has_focus();
            (
                if highlighted { DARK } else { BLACK },
                IVORY.gamma_multiply(if highlighted { 0.72 } else { 0.59 }),
            )
        };
        ui.painter().rect_filled(tap, radius, fill);
        ui.painter().text(
            tap.center(),
            Align2::CENTER_CENTER,
            "TAP",
            FontId::proportional(TAP_LABEL_SIZE * scale),
            ink,
        );
        volume.text(ui, 875., 404., Align2::LEFT_CENTER, "Volume", 12., INK);
        let volume_control = ui
            .interact(
                volume.rect(914., 384., 38., 40.),
                ui.scope_id().with("click-volume"),
                Sense::click_and_drag(),
            )
            .control_help("Metronome volume · Adjust with the up and down arrows.");
        let scroll = if volume_control.hovered() {
            ui.input(|i| i.smooth_scroll_delta.y)
        } else {
            0.
        };
        if volume_control.double_clicked() {
            self.click_volume = DEFAULT_METRONOME_VOLUME;
            changed = true;
        } else if volume_control.dragged() || scroll != 0. {
            self.click_volume = (f32::from(self.click_volume)
                + (scroll * 0.16 - volume_control.drag_motion().y).round())
            .clamp(0., 100.) as u8;
            changed = true;
        }
        paint_knob(
            ui.painter(),
            ui.scope_id().with("metronome-volume-body"),
            volume_center,
            scale,
            volume_radius,
            f32::from(self.click_volume) / 100.,
        );
        if toggle_button(ui, c, toggle_x, toggle_y, self.click_on, true)
            .control_help("Turn the metronome on or off (M).")
            .clicked()
        {
            self.click_on = !self.click_on;
            changed = true;
        }
        if changed {
            self.send_metronome();
        }
    }

    pub(crate) fn piano(&mut self, ui: &mut Ui, window: Canvas, deck_top: f32) -> Option<Rect> {
        let reserved_height = if self.show_status_bar {
            WINDOW_HEIGHT - STATUS_TOP
        } else {
            0.
        };
        let wheel_width = if self.show_wheels { 76. } else { 0. };
        let available = window.rect(
            wheel_width,
            KEYBOARD_TOP - reserved_height,
            1200. - wheel_width,
            WINDOW_HEIGHT - KEYBOARD_TOP,
        );
        let max_height = (WINDOW_HEIGHT - KEYBOARD_TOP) * window.sy;
        let focused_width = (((STATUS_TOP - KEYBOARD_TOP) * window.sy).min(176.) / 4.6).max(1.);
        let white_keys = self
            .keys
            .iter()
            .filter(|key| !key.black)
            .map(|key| key.midi)
            .collect::<Vec<_>>();
        if white_keys.is_empty() {
            return None;
        }
        let count = if self.focus.is_some() {
            (available.width() / focused_width).floor().max(2.) as usize
        } else {
            white_keys.len()
        }
        .min(white_keys.len());
        // Cap the key height in narrow windows while allowing the full deck at normal widths.
        let full = count == white_keys.len();
        let aspect = if full { 468. / 74. } else { 4.6 };
        let start = if let Some(octave) = self.focus {
            let anchor = if octave == 0 {
                21
            } else {
                (octave as u8 + 1) * 12
            };
            white_keys
                .partition_point(|&midi| midi < anchor)
                .min(white_keys.len() - count)
        } else {
            0
        };
        let lo = white_keys[start];
        let hi = white_keys[start + count - 1];
        let visible = self
            .keys
            .iter()
            .filter(|key| (lo..=hi).contains(&key.midi))
            .collect::<Vec<_>>();
        let width = available.width();
        let height = (width / count as f32 * aspect).min(max_height);
        let scale = height / 150.;
        let black_key_lift = height * (5. / 468.);
        let white_key_travel = height * (5. / 468.);
        let x = available.left();
        let c = Canvas {
            origin: pos2(x, available.bottom() - 720. * scale),
            sx: scale,
            sy: scale,
        };
        let width = width / scale;
        let keyboard = c.rect(0., 570., width, 150.);
        let left = visible.first().map_or(0., |k| k.left);
        let right = visible.last().map_or(1., |k| k.left + k.width);
        let coords = |key: &PianoKey| {
            (
                (key.left - left) / (right - left) * width,
                key.width / (right - left) * width,
            )
        };
        if self.view == View::Player {
            ui.painter().rect_filled(
                Rect::from_min_max(pos2(window.origin.x, deck_top), available.right_bottom()),
                0.,
                BLACK,
            );
        }
        if self.view != View::Player {
            let cut = c.point(0., 567.).y;
            ui.painter().rect_filled(
                Rect::from_min_max(pos2(window.origin.x, cut), available.right_bottom()),
                0.,
                BLACK,
            );
        }
        ui.painter().rect_filled(keyboard, 0., BLACK);
        let felt = Rect::from_min_max(
            keyboard.left_top() - vec2(0., height * (10. / 468.)),
            keyboard.right_top(),
        );
        key_surface(
            ui.painter(),
            [
                felt.left_top(),
                felt.right_top(),
                felt.right_bottom(),
                felt.left_bottom(),
            ],
            Color32::from_rgb(96, 17, 24),
            Color32::from_rgb(151, 30, 38),
        );
        if self.modal.is_none() {
            let (pressed, down, pointer) = ui.input(|i| {
                (
                    i.pointer.primary_pressed(),
                    i.pointer.primary_down(),
                    i.pointer.interact_pos(),
                )
            });
            if pressed && pointer.is_some_and(|p| keyboard.contains(p)) {
                self.pointer_playing = true;
            }
            let note = if self.pointer_playing && down {
                pointer.and_then(|pos| {
                    visible
                        .iter()
                        .filter(|k| k.black)
                        .chain(visible.iter().filter(|k| !k.black))
                        .find(|k| {
                            let (x, w) = coords(k);
                            c.rect(x, 570., w, 150. * k.height).contains(pos)
                        })
                        .map(|k| k.midi)
                })
            } else {
                None
            };
            if note != self.pointer_note {
                if let Some(previous) = self.pointer_note {
                    super::send_note(&mut self.host, previous, 0);
                }
                if let Some(next) = note {
                    super::send_note(&mut self.host, next, 96);
                }
                self.pointer_note = note;
            }
            if !down {
                self.pointer_playing = false;
            }
            ui.interact(
                keyboard,
                ui.scope_id().with("playable-keyboard"),
                Sense::hover(),
            )
            .on_hover_cursor(CursorIcon::PointingHand);
        } else if let Some(note) = self.pointer_note.take() {
            super::send_note(&mut self.host, note, 0);
            self.pointer_playing = false;
        }
        if self.view == View::Player {
            let now = Instant::now();
            self.trails.retain(|t| {
                t.end
                    .is_none_or(|end| now.duration_since(end).as_secs_f32() < 1.2)
            });
            for trail in &self.trails {
                let Some(key) = visible.iter().find(|k| k.midi == trail.midi) else {
                    continue;
                };
                let (x, w) = coords(key);
                let front = 551. - now.duration_since(trail.end.unwrap_or(now)).as_secs_f32() * 69.;
                let back = (551. - now.duration_since(trail.start).as_secs_f32() * 69.)
                    .max((deck_top - c.origin.y) / scale);
                if front > back {
                    ui.painter().rect_filled(
                        c.rect(x + 1., back, w - 2., front - back),
                        4.,
                        if key.black {
                            Color32::from_rgb(241, 117, 12)
                        } else {
                            GOLD
                        },
                    );
                }
            }
        }
        let painter = ui
            .painter()
            .with_clip_rect(keyboard.intersect(ui.clip_rect()));
        let black_painter = ui.painter().with_clip_rect(
            Rect::from_min_max(keyboard.min - vec2(0., black_key_lift), keyboard.max)
                .intersect(ui.clip_rect()),
        );
        let white_width = keyboard.width() / count as f32;
        let pixels = ui.ctx().pixels_per_point();
        let seam_pixels = (white_width * pixels * (2.8 / 74.)).round().max(1.);
        let snap_x = |x: f32| (x * pixels).round() / pixels;
        let pressed_keys = self.snapshot.pressed;
        let is_pressed = |midi: u8| {
            let index = usize::from(midi);
            pressed_keys[index / 32] & (1 << (index % 32)) != 0
        };
        for key in visible
            .iter()
            .filter(|k| !k.black)
            .chain(visible.iter().filter(|k| k.black))
        {
            let (x, w) = coords(key);
            let active = is_pressed(key.midi);
            let y = 570.;
            let h = 150. * key.height;
            let mut key_rect = c.rect(x, y, w, h);
            if key.black {
                let seam_x = keyboard.left()
                    + ((key_rect.center().x - keyboard.left()) / white_width).round() * white_width;
                let next_white_pressed = is_pressed(key.midi + 1);
                paint_black_key(
                    &black_painter,
                    ui.scope_id().with(("black-key-art", key.midi)),
                    key_rect,
                    seam_x,
                    black_key_lift,
                    active,
                    next_white_pressed,
                );
            } else {
                key_rect.max.y -= height * (6. / 468.) - if active { white_key_travel } else { 0. };
                key_rect.min.x = snap_x(key_rect.left()) + (seam_pixels * 0.5).floor() / pixels;
                key_rect.max.x = snap_x(key_rect.right()) - (seam_pixels * 0.5).ceil() / pixels;
                paint_white_key(&painter, key_rect, active);
                if active {
                    let surface = key_rect;
                    let shadow = painter.with_clip_rect(surface.intersect(painter.clip_rect()));
                    if let Some(left_key) = visible
                        .iter()
                        .rev()
                        .find(|left| !left.black && left.midi < key.midi)
                        && !is_pressed(left_key.midi)
                    {
                        paint_key_shadow(
                            &shadow,
                            surface.left_top(),
                            surface.width() * 0.30,
                            surface.height(),
                            83,
                            &WHITE_KEY_SHADOW,
                            2.8,
                        );
                    }
                    if let Some(black) = visible
                        .iter()
                        .find(|black| black.black && black.midi + 1 == key.midi)
                    {
                        let (left, width) = coords(black);
                        let black_rect = c.rect(left, y, width, 150. * black.height);
                        paint_key_shadow(
                            &shadow,
                            black_rect.right_top() - vec2(black_rect.width() * 0.025, 0.),
                            surface.width() * 0.42,
                            black_rect.height() * 1.01,
                            103,
                            &black_key_shadow_profile(),
                            f32::INFINITY,
                        );
                    }
                }
            }
            if !key.black && key.midi % 12 == 0 {
                c.text(
                    ui,
                    x + w / 2.,
                    701.,
                    Align2::CENTER_CENTER,
                    &pitch(key.midi),
                    8.,
                    Color32::from_rgb(91, 71, 52),
                );
            }
        }
        if self.view == View::Player {
            let divider_y = c.point(0., 552.).y;
            ui.painter().hline(
                window.origin.x..=keyboard.right(),
                divider_y,
                Stroke::new(c.scale(), Color32::from_rgb(89, 54, 30)),
            );
            let mut labels = self
                .notes
                .iter()
                .filter(|note| note.pressed)
                .filter_map(|note| {
                    let key = visible.iter().find(|key| key.midi == note.midi)?;
                    let (x, w) = coords(key);
                    Some((c.point(x + w * 0.5, 560.), note))
                })
                .collect::<Vec<_>>();
            labels.sort_by(|a, b| a.0.x.total_cmp(&b.0.x));
            for (i, &(center, note)) in labels.iter().enumerate() {
                let left = i
                    .checked_sub(1)
                    .map_or(keyboard.left(), |j| (labels[j].0.x + center.x) * 0.5);
                let right = labels
                    .get(i + 1)
                    .map_or(keyboard.right(), |next| (next.0.x + center.x) * 0.5);
                let max_width = (center.x - left).min(right - center.x) * 2. - 1.;
                let (pitch, octave) = contextual_pitch(note);
                paint_key_label(
                    ui,
                    center,
                    &pitch,
                    octave,
                    (10. * scale).clamp(5., 13.),
                    max_width,
                );
            }
            if !self.trails.is_empty() {
                ui.ctx().request_repaint_after(Duration::from_millis(16));
            }
        }
        Some(keyboard)
    }
}
pub(crate) fn paint_output_meter(
    painter: &Painter,
    meter: Rect,
    pixels_per_point: f32,
    levels: [u8; 2],
) {
    painter.rect_filled(meter, 0., BLACK);

    // Anchor whole pixel rows at the bottom. Fractional scaling changes how many
    // rows fit, while each lit row and the line above it keep the same thickness.
    const ROW_PIXELS: i32 = 2;
    const PITCH_PIXELS: i32 = 3;
    const CHANNEL_GAP_PIXELS: i32 = 2;
    let pixel = 1. / pixels_per_point;
    let left = (meter.left() * pixels_per_point).ceil() as i32;
    let right = (meter.right() * pixels_per_point).floor() as i32;
    let top = (meter.top() * pixels_per_point).ceil() as i32;
    let bottom = (meter.bottom() * pixels_per_point).floor() as i32;
    let channel_width = (right - left - CHANNEL_GAP_PIXELS) / 2;
    let row_count = ((bottom - top + 1) / PITCH_PIXELS).max(0);
    if channel_width <= 0 {
        return;
    }

    let right_channel_start = right - channel_width;
    let left_channel_end = right_channel_start - CHANNEL_GAP_PIXELS;
    let lanes = [
        (left_channel_end - channel_width, left_channel_end),
        (right_channel_start, right),
    ];
    for ((x0, x1), level) in lanes.into_iter().zip(levels) {
        for row in 0..row_count {
            let threshold = (row * 15 / (row_count - 1).max(1)) as u8;
            let color = if threshold >= level {
                Color32::from_rgb(65, 52, 43)
            } else if threshold >= 13 {
                Color32::from_rgb(241, 85, 61)
            } else {
                METER_ORANGE
            };
            let y1 = bottom - row * PITCH_PIXELS;
            let y0 = y1 - ROW_PIXELS;
            let rect = Rect::from_min_max(
                pos2(x0 as f32 * pixel, y0 as f32 * pixel),
                pos2(x1 as f32 * pixel, y1 as f32 * pixel),
            );
            painter.rect_filled(rect, 0., color);
        }
    }
}

fn knob_disc(center: Pos2, radius: f32, feather: f32, top: u8, bottom: u8) -> Shape {
    const SIDES: u32 = 80;
    let shade = |fraction: f32| {
        Color32::from_gray(lerp(f32::from(top)..=f32::from(bottom), fraction).round() as u8)
    };
    let mut mesh = Mesh::default();
    mesh.vertices.reserve(1 + SIDES as usize * 2);
    mesh.indices.reserve(SIDES as usize * 9);
    mesh.colored_vertex(center, shade(0.5));
    for index in 0..SIDES {
        let angle = std::f32::consts::TAU * index as f32 / SIDES as f32;
        let direction = vec2(angle.cos(), angle.sin());
        let edge = center + direction * radius;
        let color = shade((direction.y + 1.) * 0.5);
        mesh.colored_vertex(edge - direction * feather, color);
        mesh.colored_vertex(edge + direction * feather, Color32::TRANSPARENT);
        let inner = 2 * index + 1;
        let next = 2 * ((index + 1) % SIDES) + 1;
        mesh.add_triangle(0, inner, next);
        mesh.add_triangle(inner, inner + 1, next);
        mesh.add_triangle(next, inner + 1, next + 1);
    }
    Shape::mesh(mesh)
}

#[derive(Clone)]
struct KnobBody {
    center: Pos2,
    radius: f32,
    pixels: f32,
    shapes: Arc<[Shape; 4]>,
}

pub(crate) fn paint_knob(
    painter: &Painter,
    id: Id,
    center: Pos2,
    scale: f32,
    r: f32,
    position: f32,
) {
    let pixels = painter.ctx().pixels_per_point();
    let body = painter
        .ctx()
        .data(|data| data.get_temp::<KnobBody>(id))
        .filter(|body| body.center == center && body.radius == r && body.pixels == pixels)
        .unwrap_or_else(|| {
            let feather = 0.5 / pixels;
            let body = KnobBody {
                center,
                radius: r,
                pixels,
                shapes: Arc::new([
                    knob_disc(center, r, feather, 50, 12),
                    Shape::circle_filled(center, r * 0.90, Color32::from_rgb(22, 20, 19)),
                    knob_disc(center, r * 0.765, feather, 103, 35),
                    knob_disc(center, r * 0.732, feather, 49, 29),
                ]),
            };
            painter
                .ctx()
                .data_mut(|data| data.insert_temp(id, body.clone()));
            body
        });
    painter.extend(body.shapes.iter().cloned());

    let start = 135_f32.to_radians();
    let angle = start + position.clamp(0., 1.) * 270_f32.to_radians();
    let marker = vec2(angle.cos(), angle.sin());
    if angle > start {
        let arc = (0..=36)
            .map(|index| {
                let theta = lerp(start..=angle, index as f32 / 36.);
                center + vec2(theta.cos(), theta.sin()) * (r * 0.83)
            })
            .collect();
        painter.add(Shape::line(arc, Stroke::new(1.8 * scale, KNOB_ORANGE)));
    }
    let pointer = [center + marker * (r * 0.47), center + marker * (r * 0.69)];
    painter.line_segment(pointer, Stroke::new(2.1 * scale, IVORY));
    for point in pointer {
        painter.circle_filled(point, 1.05 * scale, IVORY);
    }
}

// On macOS the embedded editor delivers a wheel line as 20 points.
const WHEEL_POINT_SCALE: f32 = if cfg!(target_os = "macos") { 1.5 } else { 1. };

fn wheel_delta(ui: &Ui, rect: Rect, enabled: bool) -> f32 {
    if enabled && ui.is_enabled() && ui.rect_contains_pointer(rect) {
        ui.input_mut(|input| {
            let mut scroll = 0.;
            input.events.retain(|event| {
                if let Event::MouseWheel { unit, delta, .. } = event {
                    let scale = match unit {
                        MouseWheelUnit::Point => WHEEL_POINT_SCALE,
                        MouseWheelUnit::Line => 30.,
                        MouseWheelUnit::Page => 120.,
                    };
                    scroll += delta.y * scale;
                    false
                } else {
                    true
                }
            });
            if scroll != 0. {
                input.smooth_scroll_delta.y = 0.;
            }
            scroll
        })
    } else {
        0.
    }
}

fn wheel_steps(scroll: f32) -> f32 {
    (scroll.abs() / 30.).round().max(1.).copysign(scroll)
}

fn metronome_icon(ui: &mut Ui, c: Canvas) {
    let rect = c.rect(812., 391., 26., 26.);
    ui.interact(rect, ui.scope_id().with("metronome-icon"), Sense::hover())
        .control_help("Metronome · Keeps time at the selected tempo.");
    let point = |x, y| rect.center() + vec2(x, y) * c.scale();
    let stroke = Stroke::new(1.65 * c.scale(), card_ink(INK));
    let painter = ui.painter();
    painter.add(Shape::closed_line(
        vec![point(-8., 8.), point(-1., -8.), point(7., 8.)],
        stroke,
    ));
    painter.line_segment([point(-1., 4.), point(8., -7.)], stroke);
}

fn accidental_symbol(accidental: i8) -> &'static str {
    match accidental {
        -1 => "\u{e260}",
        2 => "\u{e261}",
        1 => "\u{e262}",
        _ => "",
    }
}

fn key_surface(painter: &Painter, corners: [Pos2; 4], back: Color32, front: Color32) {
    painter.add(key_surface_shape(corners, back, front));
}

fn key_surface_shape(corners: [Pos2; 4], back: Color32, front: Color32) -> Shape {
    let mut mesh = Mesh::default();
    for (index, point) in corners.into_iter().enumerate() {
        mesh.colored_vertex(point, if index < 2 { back } else { front });
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    Shape::mesh(mesh)
}

fn paint_white_key(painter: &Painter, face: Rect, active: bool) {
    let radius = (face.width() * (6. / 74.)).round().clamp(1., 6.) as u8;
    let fill = if active {
        Color32::from_rgb(252, 170, 58)
    } else {
        Color32::from_rgb(255, 253, 239)
    };
    painter.rect_filled(
        face,
        CornerRadius {
            nw: 0,
            ne: 0,
            sw: radius,
            se: radius,
        },
        fill,
    );
}

// Each row gives the depth, width and opacity as fractions of the shadow bounds.
const WHITE_KEY_SHADOW: [(f32, f32, f32); 4] = [
    (0., 0.10, 0.18),
    (0.34, 0.35, 0.40),
    (0.68, 0.70, 0.73),
    (1., 1., 1.),
];
fn black_key_shadow_profile() -> [(f32, f32, f32); 25] {
    let curve = |coordinates| {
        egui::epaint::CubicBezierShape::from_points_stroke(
            coordinates,
            false,
            Color32::TRANSPARENT,
            Stroke::NONE,
        )
    };
    let outward = curve([
        pos2(0.10, 0.),
        pos2(0.29, 0.25),
        pos2(1., 0.64),
        pos2(1., 0.79),
    ]);
    let inward = curve([
        pos2(1., 0.79),
        pos2(1., 0.90),
        pos2(0.50, 0.98),
        pos2(0.04, 1.),
    ]);
    std::array::from_fn(|row| {
        let edge = if row <= 12 {
            outward.sample(row as f32 / 12.)
        } else {
            inward.sample((row - 12) as f32 / 12.)
        };
        let depth = edge.y;
        let end_fade = ((1. - depth) / 0.24).clamp(0., 1.);
        let strength = (1. - 0.45 * depth) * end_fade * end_fade * (3. - 2. * end_fade);
        (depth, edge.x, strength)
    })
}

fn paint_key_shadow(
    painter: &Painter,
    origin: Pos2,
    width: f32,
    height: f32,
    opacity: u8,
    profile: &[(f32, f32, f32)],
    feather_width: f32,
) {
    const COLUMNS: u32 = 9;
    let subdivisions = if profile.len() > 4 { 1 } else { 4 };
    let rows = profile
        .windows(2)
        .flat_map(|pair| {
            let [
                (depth, spread, strength),
                (next_depth, next_spread, next_strength),
            ] = [pair[0], pair[1]];
            (0..subdivisions).map(move |step| {
                let t = step as f32 / subdivisions as f32;
                (
                    lerp(depth..=next_depth, t),
                    lerp(spread..=next_spread, t),
                    lerp(strength..=next_strength, t),
                )
            })
        })
        .chain(profile.last().copied());
    let mut mesh = Mesh::default();
    for (depth, spread, strength) in rows {
        let row_width = width * spread;
        let feather = row_width.min(feather_width);
        for column in 0..COLUMNS {
            let across = column as f32 / (COLUMNS - 1) as f32;
            let distance = row_width * across;
            let fade = if feather > 0. {
                ((row_width - distance) / feather).clamp(0., 1.)
            } else {
                0.
            };
            let falloff = fade * fade * (3. - 2. * fade);
            let contact = 1. - 0.47 * across;
            mesh.colored_vertex(
                origin + vec2(distance, height * depth),
                Color32::from_black_alpha(
                    (f32::from(opacity) * strength * falloff * contact) as u8,
                ),
            );
        }
    }
    let stride = COLUMNS;
    for row in 0..mesh.vertices.len() as u32 / stride - 1 {
        for column in 0..stride - 1 {
            let vertex = row * stride + column;
            mesh.add_triangle(vertex, vertex + 1, vertex + stride + 1);
            mesh.add_triangle(vertex, vertex + stride + 1, vertex + stride);
        }
    }
    painter.add(Shape::mesh(mesh));
}

#[derive(Clone)]
struct ClippedKeyShape {
    clip: Option<Rect>,
    shape: Shape,
}

#[derive(Clone, Copy, PartialEq)]
struct BlackKeyGeometry {
    rect: Rect,
    seam_x: f32,
    lift: f32,
    pixels: f32,
}

#[derive(Clone)]
struct BlackKeyCache {
    geometry: BlackKeyGeometry,
    /// Four combinations of key pressed and adjacent white key pressed.
    artwork: [Option<Arc<[ClippedKeyShape]>>; 4],
}

fn paint_black_key(
    painter: &Painter,
    id: Id,
    rect: Rect,
    seam_x: f32,
    lift: f32,
    active: bool,
    next_white_pressed: bool,
) {
    let pixels = painter.ctx().pixels_per_point();
    let geometry = BlackKeyGeometry {
        rect,
        seam_x,
        lift,
        pixels,
    };
    let variant = usize::from(active) * 2 + usize::from(next_white_pressed);
    let mut cache = painter
        .ctx()
        .data(|data| data.get_temp::<BlackKeyCache>(id))
        .filter(|cache| cache.geometry == geometry)
        .unwrap_or_else(|| BlackKeyCache {
            geometry,
            artwork: Default::default(),
        });
    let artwork = if let Some(artwork) = &cache.artwork[variant] {
        Arc::clone(artwork)
    } else {
        let artwork: Arc<[_]> =
            black_key_artwork(rect, seam_x, lift, pixels, active, next_white_pressed).into();
        cache.artwork[variant] = Some(Arc::clone(&artwork));
        painter.ctx().data_mut(|data| data.insert_temp(id, cache));
        artwork
    };
    // Only the lower-face reflection needs a narrower clip. Submit the rest in batches.
    for group in artwork.chunk_by(|left, right| left.clip == right.clip) {
        let clip = group[0].clip;
        let shapes = group.iter().map(|item| item.shape.clone());
        if let Some(clip) = clip {
            painter.with_clip_rect(clip).extend(shapes);
        } else {
            painter.extend(shapes);
        }
    }
}

fn black_key_artwork(
    rect: Rect,
    seam_x: f32,
    lift: f32,
    pixels: f32,
    active: bool,
    next_white_pressed: bool,
) -> Vec<ClippedKeyShape> {
    let mut shapes = Vec::with_capacity(if active { 5 } else { 16 });
    let mut add = |shape| shapes.push(ClippedKeyShape { clip: None, shape });
    let w = rect.width();
    let h = rect.height();
    let bottom = rect.bottom() - h * 0.006;
    let shoulder = (h * 0.185).min(w * 1.70);
    let front = bottom - shoulder;
    let ridge = front + shoulder * (9. / 28.);
    let x = rect.left();
    let point = |fraction: f32, y| pos2(x + fraction * w, y);
    let y = rect.top() - lift;
    if !next_white_pressed {
        // A lateral cast shadow with a softer, shorter falloff at the toe.
        let mut shadow = Mesh::default();
        let columns = [
            (0.92, 1.0),
            (1.0, 0.90),
            (1.08, 0.52),
            (1.17, 0.18),
            (1.28, 0.0),
        ];
        for (column, opacity) in columns {
            for (y, spread, strength) in [
                (rect.top(), 0.82, 64.),
                (rect.top() + h * 0.52, 1.0, 75.),
                (ridge, 1.0, 66.),
                (bottom - w * 0.08, 0.76, 44.),
                (bottom + w * 0.07, 0.68, 0.),
            ] {
                let alpha = (opacity * strength) as u8;
                shadow.colored_vertex(
                    point(1.0 + (column - 1.0) * spread, y),
                    Color32::from_black_alpha(alpha),
                );
            }
        }
        for column in 0..4 {
            for row in 0..4 {
                let back = column * 5 + row;
                shadow.add_triangle(back, back + 5, back + 6);
                shadow.add_triangle(back, back + 6, back + 1);
            }
        }
        add(Shape::mesh(shadow));
    }
    let well = Rect::from_min_max(point(0.012, y), point(0.988, bottom));
    let snap = |p: Pos2| {
        pos2(
            (p.x * pixels).round() / pixels,
            (p.y * pixels).round() / pixels,
        )
    };
    let well = Rect::from_min_max(snap(well.min), snap(well.max));
    add(Shape::rect_filled(
        well,
        (w * 0.035).min(1.5),
        Color32::from_gray(3),
    ));
    if active {
        let inset = (w * pixels * 0.084).round().max(1.) / pixels;
        let body = Rect::from_min_max(well.min + vec2(inset, 0.), well.max - vec2(inset, inset));
        let top = body.top();
        let pressed_bottom = body.bottom();
        let inner = |fraction: f32, y: f32| pos2(lerp(body.left()..=body.right(), fraction), y);
        let bevel_top = pressed_bottom - (h * 0.074).min(w * 0.58);
        add(Shape::rect_filled(
            body,
            (w * 0.065).min(2.),
            Color32::from_rgb(231, 109, 24),
        ));
        add(key_surface_shape(
            [
                inner(0.06, top + w * 0.06),
                inner(0.94, top + w * 0.06),
                inner(0.94, bevel_top),
                inner(0.06, bevel_top),
            ],
            Color32::from_rgb(224, 108, 28),
            Color32::from_rgb(238, 121, 35),
        ));
        add(key_surface_shape(
            [
                inner(0.06, bevel_top),
                inner(0.94, bevel_top),
                inner(0.97, pressed_bottom - w * 0.03),
                inner(0.03, pressed_bottom - w * 0.03),
            ],
            Color32::from_rgb(229, 109, 29),
            Color32::from_rgb(173, 72, 16),
        ));
        return shapes;
    }

    let cap_top = y + h * 0.006;
    let cap_rows = [(0., 20), (0.54, 21), (0.77, 29), (0.9, 40), (1., 45)];
    for rows in cap_rows.windows(2) {
        let [(start, dark), (end, light)] = [rows[0], rows[1]];
        let start = lerp(cap_top..=ridge, start);
        let end = lerp(cap_top..=ridge, end);
        add(key_surface_shape(
            [
                point(0.125, start),
                point(0.875, start),
                point(0.875, end),
                point(0.125, end),
            ],
            Color32::from_gray(dark),
            Color32::from_gray(light),
        ));
    }

    // The face and its dark rim cover the ends of these continuous reflections.
    for (left, right) in [(0.094, 0.146), (0.854, 0.906)] {
        let rail_bottom = ridge + h * 0.048;
        let rail_rows = [(0., 47), (0.42, 68), (0.89, 90), (1., 82)];
        for rows in rail_rows.windows(2) {
            let [(start, dark), (end, light)] = [rows[0], rows[1]];
            let start_y = lerp(cap_top..=rail_bottom, start);
            let end_y = lerp(cap_top..=rail_bottom, end);
            add(key_surface_shape(
                [
                    point(left, start_y),
                    point(right, start_y),
                    point(right, end_y),
                    point(left, end_y),
                ],
                Color32::from_gray(dark),
                Color32::from_gray(light),
            ));
        }
    }

    let face_left = point(0.10, ridge);
    let face_right = point(0.90, face_left.y);
    let base_left = point(0.053, bottom - h * (8. / 310.));
    let base_right = point(0.947, base_left.y);
    let mut face_mesh = Mesh::default();
    let contour = [
        (0., 0.26, 0.095),
        (0.035, 0.181, 0.047),
        (0.08, 0.112, 0.021),
        (0.15, 0.050, 0.006),
        (0.24, 0.015, 0.),
        (0.36, 0.003, 0.),
        (0.50, 0., 0.),
        (0.64, 0.003, 0.),
        (0.76, 0.015, 0.),
        (0.85, 0.050, 0.006),
        (0.92, 0.112, 0.021),
        (0.965, 0.181, 0.047),
        (1., 0.26, 0.095),
    ];
    for (across, drop, rise) in contour {
        face_mesh.colored_vertex(
            face_left.lerp(face_right, across) + vec2(0., w * drop),
            Color32::from_gray(66),
        );
        face_mesh.colored_vertex(
            base_left.lerp(base_right, across) - vec2(0., w * rise),
            Color32::from_gray(56),
        );
    }
    for column in 0..contour.len() as u32 - 1 {
        let edge = column * 2;
        face_mesh.add_triangle(edge, edge + 2, edge + 3);
        face_mesh.add_triangle(edge, edge + 3, edge + 1);
    }
    add(Shape::mesh(face_mesh));
    add(Shape::line(
        contour
            .iter()
            .map(|&(across, drop, _)| face_left.lerp(face_right, across) + vec2(0., w * drop))
            .collect(),
        Stroke::new(1. / pixels, Color32::from_gray(9)),
    ));

    // Only the lower face reflects the dark join between the white keys.
    let seam_x = seam_x.clamp(face_left.x + w * 0.075, face_right.x - w * 0.075);
    let seam_top = lerp(face_left.y..=base_left.y, 0.065);
    let seam_bottom = base_left.y;
    let seam = key_surface_shape(
        [
            pos2(seam_x - w * 0.009, seam_top),
            pos2(seam_x + w * 0.009, seam_top),
            pos2(seam_x + w * 0.012, seam_bottom),
            pos2(seam_x - w * 0.012, seam_bottom),
        ],
        Color32::from_black_alpha(36),
        Color32::from_black_alpha(102),
    );
    let mut glint = Mesh::default();
    let glint_contour = [
        (0.22, 0.076, 38),
        (0.27, 0.035, 72),
        (0.35, 0.008, 124),
        (0.50, 0., 133),
        (0.65, 0.008, 124),
        (0.73, 0.035, 72),
        (0.78, 0.076, 38),
    ];
    let glint_height = h * (5. / 310.);
    for (across, rise, peak) in glint_contour {
        let lower = point(across, ridge - w * rise);
        glint.colored_vertex(lower - vec2(0., glint_height), Color32::from_gray(43));
        glint.colored_vertex(
            lower - vec2(0., glint_height * 0.3),
            Color32::from_gray(peak),
        );
        glint.colored_vertex(lower, Color32::from_gray(24));
    }
    for column in 0..glint_contour.len() as u32 - 1 {
        for row in 0..2 {
            let vertex = column * 3 + row;
            glint.add_triangle(vertex, vertex + 3, vertex + 4);
            glint.add_triangle(vertex, vertex + 4, vertex + 1);
        }
    }
    shapes.push(ClippedKeyShape {
        clip: Some(Rect::from_min_max(pos2(base_left.x, ridge), base_right)),
        shape: seam,
    });
    shapes.push(ClippedKeyShape {
        clip: None,
        shape: Shape::mesh(glint),
    });
    shapes
}

fn paint_key_label(ui: &Ui, center: Pos2, pitch: &str, octave: i16, size: f32, max_width: f32) {
    if max_width <= 0. {
        return;
    }
    let mut chars = pitch.chars();
    let letter = chars.next().unwrap_or(' ');
    let accidental = match chars.next() {
        Some('♭') => "\u{e260}",
        Some('♯') => "\u{e262}",
        _ => "",
    };
    let parts = [
        letter.to_string(),
        accidental.to_owned(),
        octave.to_string(),
    ];
    let painter = ui.painter();
    let layout = |size: f32| {
        parts
            .iter()
            .enumerate()
            .filter(|(_, part)| !part.is_empty())
            .map(|(index, part)| {
                let font = if index == 1 {
                    FontId::new(size * 0.95, FontFamily::Name("Bravura".into()))
                } else {
                    FontId::proportional(size)
                };
                painter.layout_no_wrap(part.clone(), font, IVORY)
            })
            .collect::<Vec<_>>()
    };
    let width = |labels: &[std::sync::Arc<Galley>]| {
        labels.iter().map(|g| g.mesh_bounds.width()).sum::<f32>()
    };
    let initial = layout(size);
    let size = size * (max_width / (width(&initial) + size * 0.16)).min(1.);
    let labels = layout(size);
    let spacing = size * 0.08;
    let mut x = center.x - (width(&labels) + spacing * labels.len().saturating_sub(1) as f32) * 0.5;
    for label in labels {
        let bounds = label.mesh_bounds;
        painter.galley(
            pos2(x - bounds.left(), center.y - bounds.center().y),
            label,
            IVORY,
        );
        x += bounds.width() + spacing;
    }
}

fn contextual_pitch(note: &Note) -> (String, i16) {
    let degree = note.step + if note.bass { 25 } else { 37 };
    let letter = ["C", "D", "E", "F", "G", "A", "B"][degree.rem_euclid(7) as usize];
    let accidental = match note.accidental {
        -1 => "♭",
        1 => "♯",
        _ => "",
    };
    (format!("{letter}{accidental}"), degree.div_euclid(7) - 1)
}

fn pitch_class(midi: u8) -> &'static str {
    [
        "C", "C♯", "D", "E♭", "E", "F", "F♯", "G", "A♭", "A", "B♭", "B",
    ][usize::from(midi % 12)]
}
fn pitch(midi: u8) -> String {
    format!("{}{}", pitch_class(midi), i16::from(midi / 12) - 1)
}

fn toggle_rect(c: Canvas, x: f32, y: f32) -> Rect {
    c.rigid([x, y, 52., 29.]).rect(x, y, 52., 29.)
}

pub(crate) fn toggle_button(ui: &mut Ui, c: Canvas, x: f32, y: f32, on: bool, enabled: bool) -> Response {
    let rect = toggle_rect(c, x, y);
    ui.add_enabled_ui(enabled, |ui| {
        ui.put(
            rect,
            Button::new(
                RichText::new(if on { "ON" } else { "OFF" })
                    .size(11.5 * c.scale())
                    .strong()
                    .color(if on { GOLD } else { IVORY.gamma_multiply(0.84) }),
            )
            .fill(control_fill(
                ui,
                rect,
                if on {
                    TOGGLE_ON_FILL
                } else {
                    Color32::from_rgba_unmultiplied(83, 40, 10, 156)
                },
            ))
            .stroke(Stroke::new(
                c.scale(),
                if on {
                    TOGGLE_ON_RIM
                } else {
                    Color32::from_rgb(77, 70, 66)
                },
            ))
            .corner_radius(rect.height() * 0.5),
        )
    })
    .inner
}

fn numeric_value(label: &str) -> Option<f32> {
    if label == "−∞ dB" {
        return Some(-120.);
    }
    if label.trim().eq_ignore_ascii_case("C") || label.trim().eq_ignore_ascii_case("Center") {
        return Some(0.);
    }
    let mut words = label.split_whitespace();
    let value = words
        .next()?
        .trim_end_matches(['×', '%'])
        .parse::<f32>()
        .ok()?;
    let value = match words.next().map(str::to_ascii_lowercase).as_deref() {
        Some("khz") => value * 1000.,
        Some("l") => -value.abs(),
        Some("r") => value.abs(),
        _ => value,
    };
    value.is_finite().then_some(value)
}

pub(crate) fn numeric_field(
    ui: &mut Ui,
    c: Canvas,
    rect: Rect,
    key: impl std::hash::Hash + std::fmt::Debug,
    label: &str,
    color: Color32,
    enabled: bool,
) -> Option<f32> {
    let help = format!("{label} · Click to type a value. Press Enter to apply.");
    let id = ui.scope_id().with(("numeric-field", key));
    if let Some(mut draft) = ui.ctx().data_mut(|data| data.get_temp::<String>(id)) {
        let response = ui.put(
            rect,
            TextEdit::singleline(&mut draft)
                .id(id)
                .desired_width(rect.width())
                .margin(Margin::symmetric(3, 0))
                .frame(Frame::NONE)
                .text_color(color)
                .font(FontId::proportional(11.5 * c.scale()))
                .align(Align2::CENTER_CENTER),
        );
        editing_help(&response, &help);
        if ui.input(|i| i.key_pressed(Key::Escape)) {
            ui.ctx().data_mut(|data| data.remove::<String>(id));
            response.surrender_focus();
        } else if response.lost_focus() || ui.input(|i| i.key_pressed(Key::Enter)) {
            ui.ctx().data_mut(|data| data.remove::<String>(id));
            response.surrender_focus();
            return numeric_value(&draft);
        } else {
            ui.ctx().data_mut(|data| data.insert_temp(id, draft));
        }
    } else {
        let click = ui.interact(rect, id.with("display"), Sense::click()).control_help(&help);
        let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            label,
            FontId::new(
                11.5 * c.scale(),
                if color == INK {
                    FontFamily::Name("Section".into())
                } else {
                    FontFamily::Proportional
                },
            ),
            if enabled && click.is_pointer_button_down_on() {
                IVORY
            } else if enabled && click.hovered() {
                ui.output_mut(|output| output.cursor_icon = CursorIcon::Text);
                color.lerp_to_gamma(Color32::WHITE, 0.28)
            } else {
                color
            },
        );
        if enabled
            && click.clicked()
            && let Some(value) = numeric_value(label)
        {
            let draft = value.to_string();
            let mut state = TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
            state
                .cursor
                .set_char_range(Some(egui::text::CCursorRange::two(
                    egui::text::CCursor::default(),
                    egui::text::CCursor::new(draft.chars().count()),
                )));
            state.store(ui.ctx(), id);
            ui.ctx().data_mut(|data| data.insert_temp(id, draft));
            ui.memory_mut(|mem| mem.request_focus(id));
        }
    }
    None
}

pub(crate) fn stepper(
    ui: &mut Ui,
    c: Canvas,
    [x, y, w, h]: [f32; 4],
    id: impl std::hash::Hash + std::fmt::Debug,
    label: &str,
    enabled: [bool; 2],
    editable: bool,
) -> (i8, Option<f32>) {
    let c = c.rigid([x, y, w, h]);
    let field = c.rect(x, y, w, h);
    let radius = (4. * c.scale()).round() as u8;
    let buttons = c.rect(x, y, 25., h);
    ui.painter().rect_filled(field, radius, NUMERIC_FIELD_FILL);
    ui.painter().rect_filled(
        buttons,
        CornerRadius {
            nw: radius,
            sw: radius,
            ne: 0,
            se: 0,
        },
        Color32::from_rgb(65, 43, 26),
    );
    ui.painter().line_segment(
        [buttons.left_center(), buttons.right_center()],
        Stroke::new(c.scale(), BLACK),
    );
    let id = ui.scope_id().with(id);
    let numeric_edit = ui.scope_id().with(("numeric-field", id));
    let editing = ui.memory(|memory| memory.has_focus(numeric_edit));
    let wheel = wheel_delta(ui, field, editable && !editing);
    let mut change = if (wheel > 0. && enabled[0]) || (wheel < 0. && enabled[1]) {
        if cfg!(target_os = "macos") {
            wheel_steps(wheel) as i8
        } else {
            wheel.signum() as i8
        }
    } else {
        0
    };
    for (i, direction) in [1, -1].into_iter().enumerate() {
        let rect = c.rect(x, y + i as f32 * h / 2., 25., h / 2.);
        let hit = ui.interact(rect, id.with(i), Sense::click()).control_help(
            if direction > 0 { format!("Increase {label}") } else { format!("Decrease {label}") },
        );
        if enabled[i] && hit.clicked() {
            change = direction;
        }
        chevron(
            ui,
            rect.center(),
            vec2(0., -direction as f32),
            0.8 * c.scale() * (h / 32.).sqrt(),
            if !enabled[i] {
                IVORY.gamma_multiply(0.45)
            } else if hit.is_pointer_button_down_on() {
                ui.output_mut(|output| output.cursor_icon = CursorIcon::PointingHand);
                Color32::WHITE
            } else if hit.hovered() {
                ui.output_mut(|output| output.cursor_icon = CursorIcon::PointingHand);
                GOLD
            } else {
                IVORY
            },
        );
    }
    (
        change,
        numeric_field(
            ui,
            c,
            c.rect(x + 25., y, w - 25., h),
            id,
            label,
            GOLD,
            editable,
        ),
    )
}

pub(crate) fn button(ui: &mut Ui, rect: Rect, text: &str, active: bool, enabled: bool) -> bool {
    styled_button(ui, rect, text, active, enabled, false).clicked()
}

pub(crate) fn styled_button(
    ui: &mut Ui,
    rect: Rect,
    text: &str,
    active: bool,
    enabled: bool,
    italic: bool,
) -> Response {
    let is_modal_action = matches!(text, "Load" | "Done" | "Save" | "Back");
    let fill = if active && is_modal_action {
        GOLD
    } else if active {
        BLACK
    } else {
        Color32::from_rgb(65, 43, 26)
    };
    ui.add_enabled_ui(enabled, |ui| {
        let label =
            RichText::new(text)
                .size(rect.height() * 0.40)
                .color(if active && is_modal_action {
                    INK
                } else if active {
                    GOLD
                } else {
                    IVORY
                });
        let label = if italic { label.italics() } else { label };
        ui.put(
            rect,
            Button::new(label)
                .corner_radius(
                    (rect.height()
                        * if matches!(text, "ON" | "OFF") {
                            0.5
                        } else {
                            0.24
                        })
                    .clamp(3., 12.),
                )
                .fill(control_fill(ui, rect, fill))
                .stroke(if !is_modal_action {
                    Stroke::new(
                        1.0_f32,
                        if active {
                            GOLD
                        } else {
                            Color32::from_rgb(116, 78, 45)
                        },
                    )
                } else {
                    Stroke::NONE
                }),
        )
    })
    .inner
}
pub(crate) fn clipped_text(
    ui: &Ui,
    rect: Rect,
    label: &str,
    align: Align2,
    size: f32,
    color: Color32,
) {
    ui.painter()
        .with_clip_rect(rect.intersect(ui.clip_rect()))
        .text(
            align.pos_in_rect(&rect),
            align,
            label,
            FontId::proportional(size),
            color,
        );
}

const CARD_TITLE_CENTER: f32 = 28.;

fn card_ink(color: Color32) -> Color32 {
    if color == INK { IVORY } else { color }
}

pub(crate) fn glass(ui: &Ui, c: Canvas, rect: [f32; 4], title: &str) {
    let [x, y, w, h] = rect;
    dark_panel(ui, c.rect(x, y, w, h));
    c.heading(ui, x + 18., y + CARD_TITLE_CENTER, title, INK);
}

pub(crate) fn dark_panel(ui: &Ui, rect: Rect) {
    ui.painter().rect_filled(rect, 15., DARK);
}
const BACKGROUND_LEFT: Color32 = Color32::from_rgb(238, 99, 0);
const BACKGROUND_MIDDLE: Color32 = Color32::from_rgb(255, 150, 13);
const BACKGROUND_RIGHT: Color32 = Color32::from_rgb(237, 106, 0);

pub(crate) fn gradient(ui: &Ui, rect: Rect) {
    let mut mesh = Mesh::default();
    for (x, color) in [
        (rect.left(), BACKGROUND_LEFT),
        (rect.center().x, BACKGROUND_MIDDLE),
        (rect.right(), BACKGROUND_RIGHT),
    ] {
        for y in [rect.top(), rect.bottom()] {
            mesh.colored_vertex(pos2(x, y), color);
        }
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(2, 1, 3);
    mesh.add_triangle(2, 3, 4);
    mesh.add_triangle(4, 3, 5);
    ui.painter().add(Shape::mesh(mesh));
}

fn text_runs(
    painter: &Painter,
    text: &str,
    font: &FontId,
    color: Color32,
) -> Vec<(bool, std::sync::Arc<Galley>)> {
    let size = font.size;
    let mut runs = Vec::new();
    let mut plain = String::new();
    for ch in text.chars() {
        let glyph = match ch {
            '♭' => "\u{e260}",
            '♮' => "\u{e261}",
            '♯' => "\u{e262}",
            _ => {
                plain.push(ch);
                continue;
            }
        };
        if !plain.is_empty() {
            runs.push((
                false,
                painter.layout_no_wrap(std::mem::take(&mut plain), font.clone(), color),
            ));
        }
        runs.push((
            true,
            painter.layout_no_wrap(
                glyph.to_owned(),
                FontId::new(size * 0.86, FontFamily::Name("Bravura".into())),
                color,
            ),
        ));
    }
    if !plain.is_empty() {
        runs.push((false, painter.layout_no_wrap(plain, font.clone(), color)));
    }
    runs
}

fn text_run_width(symbol: bool, galley: &Galley, size: f32) -> f32 {
    if symbol {
        galley.mesh_bounds.width() + size * 0.07
    } else {
        galley.size().x
    }
}

// Lay out the actual glyphs once at a stable size, then scale the complete
// line to the card. Resizing changes the shape transform, not font layout.
fn player_text(
    ui: &Ui,
    c: Canvas,
    [x, y, width]: [f32; 3],
    label: &str,
    size: f32,
    color: Color32,
) {
    if label.is_empty() {
        return;
    }
    const REFERENCE_SIZE: f32 = 48.;
    let family = if color == INK {
        FontFamily::Name("Section".into())
    } else {
        FontFamily::Proportional
    };
    let font = FontId::new(REFERENCE_SIZE, family);
    let painter = ui.painter();
    let cap = painter.layout_no_wrap("H".into(), font.clone(), color);
    let mut ink_bounds = Rect::NOTHING;
    let mut advance = 0.;
    let runs = text_runs(painter, label, &font, color)
        .into_iter()
        .map(|(symbol, galley)| {
            let bounds = galley.mesh_bounds;
            let pos = if symbol {
                pos2(
                    advance + REFERENCE_SIZE * 0.035 - bounds.left(),
                    cap.mesh_bounds.center().y - bounds.center().y,
                )
            } else {
                pos2(advance, 0.)
            };
            if bounds.is_finite() {
                ink_bounds = ink_bounds.union(bounds.translate(pos.to_vec2()));
            }
            advance += text_run_width(symbol, &galley, REFERENCE_SIZE);
            (pos, galley)
        })
        .collect::<Vec<_>>();
    if !ink_bounds.is_finite() {
        return;
    }
    let available = (width * c.sx - 4.).max(1.);
    let preferred_scale = size * c.sy / REFERENCE_SIZE;
    let scale = preferred_scale.min(available / ink_bounds.width().max(1.));
    let anchor = c.point(x, y);
    let row = &cap.rows[0];
    let baseline = row.pos.y + row.glyphs[0].pos.y;
    let baseline_y = anchor.y + (baseline - cap.mesh_bounds.center().y) * preferred_scale;
    let translate = vec2(
        anchor.x - ink_bounds.left() * scale,
        baseline_y - baseline * scale,
    );
    let transform = emath::TSTransform::new(translate, scale);
    for (pos, galley) in runs {
        let mut shape = epaint::TextShape::new(pos, galley, color);
        shape.transform(transform);
        painter.add(shape);
    }
}

fn mask_texture(ui: &Ui, name: &str, bytes: &[u8]) -> (TextureHandle, usize, usize) {
    let width = usize::from(u16::from_le_bytes([bytes[0], bytes[1]]));
    let height = usize::from(u16::from_le_bytes([bytes[2], bytes[3]]));
    let id = Id::unique(("marfil-mask", name));
    let texture = if let Some(handle) = ui.ctx().data(|data| data.get_temp::<TextureHandle>(id)) {
        handle
    } else {
        let pixels = bytes[4..]
            .iter()
            .map(|&a| Color32::from_white_alpha(a))
            .collect();
        let handle = ui.ctx().load_texture(
            name,
            ColorImage::new([width, height], pixels),
            TextureOptions::LINEAR,
        );
        ui.ctx()
            .data_mut(|data| data.insert_temp(id, handle.clone()));
        handle
    };
    (texture, width, height)
}

fn draw_clef(ui: &Ui, c: Canvas, clef: &str, x: f32, y: f32, gap: f32) {
    let treble = clef == "𝄞";
    let bytes: &[u8] = if treble {
        include_bytes!("assets/treble.a8")
    } else {
        include_bytes!("assets/bass.a8")
    };
    let (texture, width, height) = mask_texture(ui, if treble { "treble" } else { "bass" }, bytes);
    let scale = gap / 6.;
    let top = y - if treble { 52.8 * scale } else { 12.6 * scale };
    ui.painter().image(
        texture.id(),
        Rect::from_min_size(
            c.point(x, top),
            vec2(width as f32, height as f32) * (scale * c.sy / 3.),
        ),
        Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
        IVORY,
    );
}

pub(crate) fn chevron(ui: &Ui, center: Pos2, direction: Vec2, scale: f32, color: Color32) {
    let side = vec2(direction.y, -direction.x);
    ui.painter().add(Shape::line(
        vec![
            center + (side * 4. - direction * 2.) * scale,
            center + direction * 2. * scale,
            center + (-side * 4. - direction * 2.) * scale,
        ],
        Stroke::new(1.4 * scale, color),
    ));
}

pub(crate) fn hover_amount(ui: &Ui, id: Id, hovered: bool) -> f32 {
    let duration = if hovered { 0.12 } else { 0.09 };
    let amount = ui.ctx().animate_bool_with_time(id.with("hover"), hovered, duration);
    amount * amount * (3. - 2. * amount)
}

pub(crate) fn control_fill(ui: &Ui, rect: Rect, resting: Color32) -> Color32 {
    let hovered = ui.is_enabled() && ui.rect_contains_pointer(rect);
    let amount = hover_amount(ui, ui.next_auto_id(), hovered);
    if !ui.is_enabled() {
        return resting;
    }
    if hovered {
        ui.output_mut(|output| output.cursor_icon = CursorIcon::PointingHand);
        let pressed = ui.input(|input| {
            input.pointer.primary_down()
                && input
                    .pointer
                    .press_origin()
                    .is_some_and(|p| rect.contains(p))
        });
        if pressed {
            return resting.lerp_to_gamma(Color32::BLACK, 0.28);
        }
    }
    resting.lerp_to_gamma(IVORY, 0.10 * amount)
}

pub(crate) fn choice_popup(
    ui: &mut Ui,
    c: Canvas,
    rect: [f32; 4],
    id: impl std::hash::Hash + std::fmt::Debug,
    index: Option<usize>,
    options: &[&str],
) -> Option<usize> {
    choice_popup_with_tooltip(ui, c, rect, id, index, options, None)
}

fn choice_popup_with_tooltip(
    ui: &mut Ui,
    c: Canvas,
    rect: [f32; 4],
    id: impl std::hash::Hash + std::fmt::Debug,
    index: Option<usize>,
    options: &[&str],
    tooltip: Option<String>,
) -> Option<usize> {
    let c = c.rigid(rect);
    let [x, y, w, h] = rect;
    let field = c.rect(x, y, w, h);
    let label = index.and_then(|i| options.get(i).copied()).unwrap_or("—");
    let mut response = choice_field(ui, c, rect, id, label, false, !options.is_empty());
    if let Some(tooltip) = tooltip {
        response = response.on_hover_text(tooltip);
    }
    let width = options
        .iter()
        .map(|option| {
            ui.painter()
                .layout_no_wrap(
                    (*option).into(),
                    FontId::proportional(13. * c.scale()),
                    IVORY,
                )
                .size()
                .x
        })
        .fold(field.width(), |width, label| width.max(label + 30. * c.sx));
    if options.is_empty() {
        return None;
    }
    choice_menu(ui, c, &response, field, width, index, options, None)
}

pub(crate) fn choice_menu(
    ui: &Ui,
    c: Canvas,
    response: &Response,
    anchor: Rect,
    width: f32,
    index: Option<usize>,
    options: &[&str],
    footer: Option<usize>,
) -> Option<usize> {
    let row_height = 27. * c.sy;
    let frame = Frame::popup(ui.style())
        .fill(DARK)
        .stroke(Stroke::new(1., Color32::from_rgb(110, 73, 44)));
    let content_width = (width - frame.total_margin().sum().x).max(0.);
    let rows = footer.unwrap_or(options.len());
    let height = (rows as f32 * row_height).min(270. * c.sy);
    Popup::from_toggle_button_response(response)
        .anchor(anchor)
        .gap(0.)
        .kind(PopupKind::Tooltip)
        .width(width)
        .frame(frame)
        .show(|ui| {
            ui.set_width(content_width);
            ui.spacing_mut().item_spacing.y = 0.;
            let mut selected = None;
            if rows > 0 {
                ScrollArea::vertical()
                    .wheel_scroll_multiplier(vec2(1., WHEEL_POINT_SCALE))
                    .id_salt(response.id)
                    .max_height(height)
                    .min_scrolled_height(height)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for (i, label) in options[..rows].iter().enumerate() {
                            if choice_menu_row(ui, c, label, Some(i) == index, row_height).clicked() {
                                selected = Some(i);
                            }
                        }
                    });
            }
            if let Some(i) = footer {
                if rows > 0 {
                    ui.separator();
                }
                if choice_menu_row(ui, c, options[i], false, row_height).clicked() {
                    selected = Some(i);
                }
            }
            if selected.is_some() {
                ui.close();
            }
            selected
        })
        .and_then(|response| response.inner)
}

fn choice_menu_row(ui: &mut Ui, c: Canvas, label: &str, selected: bool, height: f32) -> Response {
    ui.add_sized(
        [ui.available_width(), height],
        Button::selectable(selected, RichText::new(label).size(13. * c.scale())).truncate(),
    )
}

pub(crate) fn choice_field(
    ui: &mut Ui,
    c: Canvas,
    rect: [f32; 4],
    id: impl std::hash::Hash + std::fmt::Debug,
    label: &str,
    selector: bool,
    enabled: bool,
) -> Response {
    let c = c.rigid(rect);
    let [x, y, w, h] = rect;
    let field = c.rect(x, y, w, h);
    let response = ui
        .push_id(id, |ui| {
            ui.add_enabled_ui(enabled, |ui| {
                ui.put(
                    field,
                    Button::new("")
                        .fill(control_fill(ui, field, BLACK))
                        .corner_radius((field.height() * 0.24).clamp(3., 12.))
                        .stroke(Stroke::new(
                            c.scale(),
                            if selector {
                                GOLD
                            } else {
                                Color32::from_rgb(92, 63, 40)
                            },
                        )),
                )
            })
            .inner
        })
        .inner;
    response.widget_info(|| WidgetInfo::labeled(Role::Button, response.enabled(), label));
    if selector {
        clipped_text(
            ui,
            c.rect(x + 32., y, w - 64., h),
            label,
            Align2::CENTER_CENTER,
            13. * c.scale(),
            GOLD,
        );
    } else {
        clipped_text(
            ui,
            c.rect(x + 14., y, w - 40., h),
            label,
            Align2::LEFT_CENTER,
            13. * c.scale(),
            IVORY,
        );
    }
    chevron(
        ui,
        field.right_center() - vec2(14. * c.sx, 0.),
        vec2(0., 1.),
        c.scale(),
        IVORY,
    );
    response
}
