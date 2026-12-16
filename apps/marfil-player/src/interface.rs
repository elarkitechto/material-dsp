use super::*;
use crate::status_help::{ControlHelp, control_help_at, status_hint};
use crate::vector_icon::VectorIcon;
use eframe::egui;

const PREFERENCES_PANEL: [f32; 4] = [252., 126., 696., 520.];
const PREFERENCES_FOOTER: f32 = 592.;
const MODAL_DIVIDER: Color32 = Color32::from_rgb(74, 55, 43);
const RIM: Color32 = Color32::from_rgb(93, 63, 39);
const DIAL_FIELD_OFFSET: f32 = 62.;
const DIAL_CAPTION_OFFSET: f32 = 37.;
const CONTROL_LABEL_SIZE: f32 = 12.;
const CARD_BODY_TOP: f32 = 60.;
const CARD_DROPDOWN_HEIGHT: f32 = 34.;
const MODAL_TEXT_SIZE: f32 = 13.;
const CONTENT_RIGHT: f32 = 1176.;
const HEADER_SIDE_MARGIN: f32 = 42.;
const LOADER_HEIGHT: f32 = 34.;
const LOADER_CENTER_Y: f32 = 39.;
const LOADER_ACTION_WIDTH: f32 = 124.;
const LOADER_ACTION_END_PADDING: f32 = 11.;
const LOADER_ICON_SIZE: f32 = 18.;
const LOADER_HOVER_INK: Color32 = Color32::from_rgb(255, 205, 112);
const LOADER_CLOSE_ICON_SIZE: f32 = 13.5;
const LOADER_POWER_SLOT: f32 = 32.;
const LOADER_CAP_INSET: f32 = 4.;
const CONTENT_GRID_GUTTER: f32 = 12.;
const CONTENT_GRID_COLUMN: f32 = (CONTENT_RIGHT - 24. - 11. * CONTENT_GRID_GUTTER) / 12.;
const LOADER_SELECTOR_WIDTH: f32 = 3. * CONTENT_GRID_COLUMN + 2. * CONTENT_GRID_GUTTER;
const LOADER_SELECTOR_RIGHT: f32 = CONTENT_RIGHT - LOADER_ACTION_WIDTH;
const LOADER_SELECTOR_LEFT: f32 = LOADER_SELECTOR_RIGHT - LOADER_SELECTOR_WIDTH;
const LOADER_LEFT: f32 = LOADER_SELECTOR_LEFT - LOADER_POWER_SLOT;
const LOADER_BOUNDS: [f32; 4] = [
    LOADER_LEFT,
    LOADER_CENTER_Y - LOADER_HEIGHT / 2.,
    CONTENT_RIGHT - LOADER_LEFT,
    LOADER_HEIGHT,
];
const STATUS_TEXT_SIZE: f32 = 11.;

pub(crate) struct UiIcons {
    sliders: VectorIcon,
    library: VectorIcon,
    settings: VectorIcon,
    close: VectorIcon,
}

impl UiIcons {
    pub(crate) fn load() -> Self {
        Self {
            sliders: VectorIcon::from_svg(include_str!("assets/streamline/motion-photos-on-fill.svg")),
            library: VectorIcon::from_svg(include_str!("assets/streamline/bookmarks-fill.svg")),
            settings: VectorIcon::from_svg(include_str!("assets/streamline/settings-fill.svg")),
            close: VectorIcon::from_svg(include_str!("assets/streamline/close-fill.svg")),
        }
    }
}

#[cfg(test)]
#[test]
fn ui_icons_tessellate_from_embedded_svgs() {
    UiIcons::load();
}

impl App {
    pub(crate) fn header(&mut self, ui: &mut Ui, c: Canvas) {
        let mark = ui.painter().text(
            c.point(HEADER_SIDE_MARGIN, 36.),
            Align2::LEFT_CENTER,
            WORDMARK,
            FontId::new(33. * c.scale(), FontFamily::Name(WORDMARK_FONT.into())),
            IVORY,
        );
        let subtitle = ui.painter().text(
            c.point(HEADER_SIDE_MARGIN, 56.),
            Align2::LEFT_CENTER,
            "P L A Y E R",
            FontId::proportional(10. * c.scale()),
            IVORY,
        );
        if ui
            .interact(
                mark.union(subtitle).expand(3. * c.scale()),
                Id::unique("about"),
                Sense::click(),
            )
            .on_hover_cursor(CursorIcon::PointingHand)
            .control_help("About Marfil Player")
            .clicked()
        {
            self.open(Dialog::About);
        }
        let mut loader = c.rigid(LOADER_BOUNDS);
        let header_right = 1200. - HEADER_SIDE_MARGIN;
        loader.origin.x +=
            c.point(header_right, LOADER_CENTER_Y).x - loader.point(CONTENT_RIGHT, LOADER_CENTER_Y).x;
        self.instrument_loader(ui, loader);
    }

    fn instrument_loader(&mut self, ui: &mut Ui, c: Canvas) {
        let scale = c.scale();
        let loaded = !self.snapshot.instrument.is_empty();
        let available = !self.snapshot.loading;

        let [x, y, width, height] = LOADER_BOUNDS;
        let strip = c.rect(x, y, width, height);
        ui.painter()
            .rect_filled(strip, height * 0.5 * scale, Color32::from_rgba_unmultiplied(84, 39, 8, 100));
        let selector = c.rect(LOADER_SELECTOR_LEFT, 24., LOADER_SELECTOR_WIDTH, 30.);
        ui.painter().rect(
            selector,
            7.2 * scale,
            control_fill(ui, selector, BLACK),
            Stroke::new(1., GOLD),
            StrokeKind::Inside,
        );

        let power_bounds = Rect::from_min_max(strip.min, pos2(selector.left(), strip.bottom()));
        let on = loaded && !self.muted;
        let power_button = loader_button(
            ui,
            power_bounds,
            scale,
            "instrument-power",
            if on {
                "Mute instrument (X)"
            } else {
                "Enable instrument audio (X)"
            },
            loaded && available,
        );
        let power_center = pos2(
            (strip.left() + LOADER_CAP_INSET * scale + selector.left()) / 2.,
            selector.center().y,
        );
        meter_indicator(
            ui, power_center, 5.5, scale, if on { 1. } else { 0. },
            Color32::from_rgb(171, 188, 131),
        );
        if power_button.clicked() {
            self.toggle_mute();
        }

        let dirty = loaded && !self.snapshot.session.is_empty()
            && (self.snapshot.session_dirty
                || self.saved_controls.as_ref().is_some_and(|saved| *saved != self.controls));
        let label = if !loaded {
            "Load Instrument…".into()
        } else if self.snapshot.session.is_empty() {
            self.snapshot.instrument.clone()
        } else {
            format!("{} ({})", self.snapshot.session, self.snapshot.instrument)
        };
        let arrow_bounds = c.rect(LOADER_SELECTOR_RIGHT - 32., 24., 32., 30.);
        let field = Rect::from_min_max(selector.min, pos2(arrow_bounds.left(), selector.bottom()));
        let main_label = if loaded {
            "Edit instrument"
        } else {
            "Open Instrument Browser"
        };
        let field_button = loader_button(
            ui,
            field,
            scale,
            "instrument-loader-field",
            &format!("{main_label} ({})", command_hint(if loaded { "E" } else { "I" })),
            available,
        );
        field_button.widget_info(|| {
            WidgetInfo::labeled(
                Role::Button,
                field_button.enabled(),
                if dirty {
                    format!("{label}. Modified. {main_label}")
                } else {
                    format!("{label}. {main_label}")
                },
            )
        });
        let label_bounds = selector.shrink2(vec2(32. * scale, 0.));
        let font = FontId::proportional(12. * scale);
        let mut job = egui::text::LayoutJob::simple_singleline(label, font.clone(), GOLD);
        job.sections[0].format.italics = dirty;
        let marker = dirty.then(|| {
            let mut marker = egui::text::LayoutJob::simple_singleline(" *".into(), font, GOLD);
            marker.sections[0].format.italics = true;
            ui.fonts_mut(|fonts| fonts.layout_job(marker))
        });
        let marker_width = marker.as_ref().map_or(0., |marker| marker.size().x);
        job.wrap = egui::text::TextWrapping::truncate_at_width(
            (label_bounds.width() - marker_width).max(0.),
        );
        let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
        let painter = ui.painter().with_clip_rect(label_bounds.intersect(ui.clip_rect()));
        let left = label_bounds.center().x - (galley.size().x + marker_width) / 2.;
        if let Some(marker) = marker {
            painter.galley(
                pos2(left + galley.size().x, label_bounds.center().y - marker.size().y / 2.),
                marker,
                GOLD,
            );
        }
        painter.galley(pos2(left, label_bounds.center().y - galley.size().y / 2.), galley, GOLD);
        if field_button.clicked() {
            if loaded {
                self.open_instrument_editor(ui.ctx());
            } else {
                self.open(Dialog::Instruments);
            }
        }

        let arrow = loader_button(
            ui,
            arrow_bounds,
            scale,
            "instrument-menu",
            "Choose an instrument. Double-click to open the browser",
            available,
        );
        let menu_id = Popup::default_response_id(&arrow);
        let menu_open = Popup::is_id_open(ui.ctx(), menu_id);
        let arrow_hover = hover_amount(ui, arrow.id, arrow.hovered());
        chevron(
            ui,
            selector.right_center() - vec2(16. * scale, 0.),
            vec2(0., 1.),
            scale,
            if arrow.enabled() {
                GOLD.lerp_to_gamma(LOADER_HOVER_INK, if menu_open { 1. } else { arrow_hover })
            } else {
                GOLD.gamma_multiply(0.45)
            },
        );
        if arrow.double_clicked() {
            Popup::close_id(ui.ctx(), menu_id);
            self.open(Dialog::Instruments);
        } else if self.dialog.is_none() && (menu_open || arrow.clicked()) {
            let anchor = selector;
            let instruments: Vec<_> = self
                .snapshot
                .plugins
                .iter()
                .filter(|row| !row.disabled)
                .collect();
            let mut labels: Vec<_> = instruments
                .iter()
                .map(|row| format!("{} · {}", row.name, row.format))
                .collect();
            let active = instruments.iter().position(|row| row.id == self.snapshot.instrument_id);
            let browse = labels.len();
            labels.push("Browse Instruments…".into());
            let labels: Vec<_> = labels.iter().map(String::as_str).collect();
            let menu = choice_menu(
                ui,
                c,
                &arrow,
                anchor,
                anchor.width(),
                active,
                &labels,
                Some(browse),
            );
            match menu {
                Some(index) if index == browse => self.open(Dialog::Instruments),
                Some(index) if Some(index) != active => {
                    let id = instruments[index].id.clone();
                    self.load(&id, false);
                }
                _ => {}
            }
        }

        let editing = self.view == View::Controls;
        let view_icon = if editing {
            &self.ui_icons.close
        } else {
            &self.ui_icons.sliders
        };
        let icon_widths = [&self.ui_icons.library, view_icon, &self.ui_icons.settings]
            .map(|icon| icon.scaled_size(LOADER_ICON_SIZE).x);
        let gap = (LOADER_ACTION_WIDTH - LOADER_ACTION_END_PADDING
            - icon_widths.iter().sum::<f32>()) / 3.;
        let mut left = LOADER_SELECTOR_RIGHT + gap;
        let [sessions, settings, gear] = icon_widths.map(|width| {
            let center = c.point(left + width / 2., LOADER_CENTER_Y);
            left += width + gap;
            center
        });
        let preset = header_icon_button(
            ui,
            sessions,
            scale,
            "session-browser",
            &format!("Session Browser ({})", command_hint("O")),
            true,
        );
        paint_header_icon(ui, &self.ui_icons.library, &preset, scale, false);

        let settings_button = header_icon_button(
            ui,
            settings,
            scale,
            "instrument-settings",
            if editing {
                "Return to Player (Tab or Esc)"
            } else {
                "MIDI Controls (Tab)"
            },
            true,
        );
        paint_header_icon(ui, view_icon, &settings_button, scale, editing);
        if settings_button.clicked() {
            self.toggle_controls();
        }

        let preferences = header_icon_button(
            ui,
            gear,
            scale,
            "preferences",
            &format!("Preferences ({})", command_hint(",")),
            true,
        );
        paint_header_icon(ui, &self.ui_icons.settings, &preferences, scale, false);
        if preset.clicked() {
            self.open(Dialog::Sessions);
        } else if preferences.clicked() {
            self.open(Dialog::Preferences);
        }
    }

    pub(crate) fn status_bar(&mut self, ui: &mut Ui, c: Canvas) {
        ui.painter()
            .rect_filled(c.rect(0., STATUS_TOP, 1200., 32.), 0., DARK);
        let y = STATUS_TOP + 16.;
        let text_color = Color32::from_rgb(190, 177, 161);
        let loading = self.snapshot.loading || self.snapshot.scanning;
        let clipping = self
            .clipping_until
            .is_some_and(|until| until > Instant::now());
        let error = !self.error.is_empty() || !self.snapshot.audio_error.is_empty();
        let hint = status_hint(ui.ctx());
        let notice = hint.is_none()
            && !error
            && !loading
            && !clipping
            && !self.dismissed_instrument_notice
            && !self.snapshot.instrument.is_empty()
            && self.snapshot.muted;
        let message = if !self.error.is_empty() {
            &self.error
        } else if !self.snapshot.audio_error.is_empty() {
            &self.snapshot.audio_error
        } else if self.snapshot.loading {
            "Loading instrument…"
        } else if self.snapshot.scanning {
            "Scanning installed instruments…"
        } else if clipping {
            "Output clipping · Lower Gain or Output Level"
        } else {
            hint.as_deref().unwrap_or("Ready · Press F1 for keyboard shortcuts")
        };
        let color = if error || clipping || notice {
            Color32::from_rgb(255, 171, 135)
        } else if loading {
            GOLD
        } else {
            Color32::from_rgb(171, 188, 131)
        };
        if notice || !message.is_empty() {
            ui.painter()
                .circle_filled(c.point(25., y), 3.5 * c.scale(), color);
        }
        let text_width = |label: &str| {
            ui.painter()
                .layout_no_wrap(
                    label.into(),
                    FontId::proportional(STATUS_TEXT_SIZE * c.scale()),
                    text_color,
                )
                .size()
                .x
                / c.sx
        };
        let panic_height = 22.;
        let panic_width = panic_height * c.sy / c.sx;
        let meter_width = self.keys.last().map_or(1. / 52., |key| key.width) * 600.;
        let mut right = 1200. - meter_width - 15.;
        let mut place = |width: f32| {
            let left = right - width;
            right = left - 17.;
            left
        };
        let midi_text_width = text_width("MIDI");
        let midi_x = place(midi_text_width + 16.);
        let panic_x = place(panic_width);
        let divider_x = place(1.);
        let memory = format!(
            "Memory: {} MB",
            (self.snapshot.slot_memory + 500_000) / 1_000_000
        );
        let memory_x = place(text_width(&memory));
        let engine_width = text_width("Engine") + 7. + 58.;
        let engine_x = place(engine_width);
        let buffer = if self.devices.buffer > 0 {
            format!("{} samples", self.devices.buffer)
        } else {
            "Buffer —".into()
        };
        let rate = if self.devices.rate > 0 {
            format!("{} kHz", f64::from(self.devices.rate) / 1000.)
        } else {
            "Rate —".into()
        };
        let buffer_x = place(text_width(&buffer));
        let rate_x = place(text_width(&rate));
        let message_area = c.rect(39., STATUS_TOP, (right - 39.).max(0.), 32.);
        if notice {
            let label = "Output muted";
            let action = "Unmute output";
            let width = text_width(label) + 4.;
            let link = c
                .rect(39., STATUS_TOP + 5., width, 22.)
                .intersect(message_area);
            let response = ui
                .interact(
                    link,
                    ui.scope_id().with("instrument-status-action"),
                    Sense::click(),
                )
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text("Unmute output (X)");
            response.widget_info(|| {
                WidgetInfo::labeled(
                    Role::Button,
                    response.enabled(),
                    format!("{label}. {action}"),
                )
            });
            clipped_text(ui, link, label, Align2::LEFT_CENTER, STATUS_TEXT_SIZE * c.scale(), color);
            if response.hovered() || response.has_focus() {
                let y = link.bottom() - 4. * c.sy;
                ui.painter()
                    .hline(link.x_range(), y, Stroke::new(c.scale(), color));
            }
            if response.clicked() {
                self.toggle_mute();
            }

            let dismiss = c
                .rect(46. + width, STATUS_TOP + 5., 22., 22.)
                .intersect(message_area);
            let response = ui
                .interact(
                    dismiss,
                    ui.scope_id().with("dismiss-instrument-status"),
                    Sense::click(),
                )
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text("Dismiss mute notice");
            response.widget_info(|| {
                WidgetInfo::labeled(
                    Role::Button,
                    response.enabled(),
                    "Dismiss mute notice",
                )
            });
            let ink = if response.hovered() || response.has_focus() {
                IVORY
            } else {
                text_color
            };
            let center = dismiss.center();
            for direction in [-1., 1.] {
                let diagonal = vec2(3., 3. * direction) * c.scale();
                ui.painter().line_segment(
                    [center - diagonal, center + diagonal],
                    Stroke::new(c.scale(), ink),
                );
            }
            if response.clicked() {
                self.dismissed_instrument_notice = true;
            }
        } else if !message.is_empty() {
            let message_color = if error || clipping { color } else { text_color };
            live_status(
                ui,
                "footer-status",
                message_area,
                message,
                STATUS_TEXT_SIZE * c.scale(),
                message_color,
            );
        }
        c.text(
            ui,
            memory_x,
            y,
            Align2::LEFT_CENTER,
            &memory,
            11.,
            text_color,
        );
        ui.interact(
            c.rect(memory_x, STATUS_TOP, text_width(&memory), 32.),
            ui.scope_id().with("slot-memory"),
            Sense::hover(),
        )
        .on_hover_text("Estimated memory added to the audio host while the instrument is loaded.");

        c.text(ui, rate_x, y, Align2::LEFT_CENTER, &rate, 11., text_color);
        c.text(
            ui,
            buffer_x,
            y,
            Align2::LEFT_CENTER,
            &buffer,
            11.,
            text_color,
        );
        c.text(
            ui,
            engine_x,
            y,
            Align2::LEFT_CENTER,
            "Engine",
            11.,
            text_color,
        );
        let meter = c.rect(engine_x + engine_width - 58., y - 3., 58., 6.);
        let load = self.snapshot.audio_load.clamp(0., 1.);
        ui.painter()
            .rect_filled(meter, 2. * c.scale(), Color32::from_rgb(65, 52, 43));
        if load > 0. {
            let fill = Rect::from_min_size(meter.min, vec2(meter.width() * load, meter.height()));
            let ink = if load >= 0.9 {
                Color32::from_rgb(241, 85, 61)
            } else if load >= 0.7 {
                METER_ORANGE
            } else {
                Color32::from_rgb(178, 192, 127)
            };
            ui.painter().rect_filled(fill, 2. * c.scale(), ink);
        }
        ui.interact(meter, ui.scope_id().with("audio-health"), Sense::hover())
            .on_hover_text(format!("Audio callback load: {:.0}%", load * 100.));
        c.line(
            ui,
            divider_x,
            y - 7.,
            divider_x,
            y + 7.,
            Color32::from_rgb(82, 66, 53),
        );
        c.text(ui, midi_x, y, Align2::LEFT_CENTER, "MIDI", STATUS_TEXT_SIZE, text_color);
        ui.painter().circle_filled(
            c.point(midi_x + midi_text_width + 11., y),
            3.5 * c.scale(),
            if self
                .midi_activity
                .is_some_and(|t| t.elapsed() < Duration::from_millis(180))
            {
                Color32::from_rgb(241, 36, 35)
            } else {
                Color32::from_rgb(105, 47, 39)
            },
        );
        let meter = c.rect(1200. - meter_width, STATUS_TOP, meter_width, 32.);
        let levels = self.meter_peaks.map(|peak| {
            let db = 20. * peak.log10();
            if db >= -0.5 {
                16
            } else {
                ((db + 51.) / 3.).clamp(0., 15.) as u8
            }
        });
        paint_output_meter(ui.painter(), meter, ui.ctx().pixels_per_point(), levels);
        let db = |peak: f32| {
            if peak > 0.0 {
                format!("{:+.1} dBFS", 20. * peak.log10())
            } else {
                "−∞ dBFS".into()
            }
        };
        ui.interact(
            meter,
            ui.scope_id().with("stereo-output-meter"),
            Sense::hover(),
        )
        .on_hover_text(format!(
            "Before output clipping
Left {} · Right {}
Plug-in output before host gain: {}",
            db(self.meter_peaks[0]),
            db(self.meter_peaks[1]),
            db(self.plugin_peak)
        ));
        let panic = c.rect(panic_x, STATUS_TOP + 5., panic_width, panic_height);
        let (fill, stroke, label, radius) = if ui.is_enabled() && ui.rect_contains_pointer(panic) {
            (
                DARK,
                Stroke::new(c.scale(), Color32::from_rgb(92, 75, 60)),
                text_color,
                5.,
            )
        } else {
            (BLACK, Stroke::NONE, IVORY.gamma_multiply(0.59), 4.)
        };
        let response = ui
            .put(
                panic,
                Button::new(
                    RichText::new("!")
                        .font(FontId::new(
                            STATUS_TEXT_SIZE * c.scale(),
                            FontFamily::Name("Section".into()),
                        ))
                        .color(label),
                )
                    .fill(control_fill(ui, panic, fill))
                    .stroke(stroke)
                    .corner_radius(radius * c.scale()),
            )
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text("Stop all notes and reset pedal states.");
        response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), "Panic"));
        if response.clicked() {
            self.command(json!({"op":"panic"}));
            self.notes.clear();
            self.trails.clear();
            self.pointer_note = None;
            self.pointer_playing = false;
        }
    }

    pub(crate) fn performance_wheels(&mut self, ui: &mut Ui, c: Canvas, keyboard: Rect) {
        let housing = Rect::from_min_max(pos2(c.origin.x, keyboard.top()), keyboard.left_bottom());
        ui.painter()
            .rect_filled(housing, 0., Color32::from_rgb(29, 22, 15));
        ui.painter().vline(
            housing.right() - 1.,
            housing.y_range(),
            Stroke::new(1., BLACK),
        );
        let width = housing.width() / 76.;
        let height = keyboard.height() / 140.5;
        let wheel_top = housing.top() + 17.17 * height;
        for (label, center, min, max, previous) in [
            ("Pitch", 23.21, -8192., 8191., self.bend),
            ("Mod", 52.79, 0., 127., i16::from(self.modulation)),
        ] {
            let x = housing.left() + center * width;
            let top = wheel_top;
            let socket = Rect::from_min_size(
                pos2(x - 10.49 * width, top),
                vec2(20.98 * width, 90.67 * height),
            );
            let rim = Rect::from_min_size(
                pos2(x - 8.24 * width, top + 5.99 * height),
                vec2(16.49 * width, 77.93 * height),
            );
            let face = rim.shrink2(vec2(1.124 * width, 0.));
            let travel = (face.top() + 11.2 * height)..=(face.bottom() - 11.2 * height);
            let response = ui
                .interact(
                    socket,
                    ui.scope_id().with(("wheel", label)),
                    Sense::click_and_drag(),
                )
                .on_hover_cursor(CursorIcon::ResizeVertical)
                .control_help(if label == "Pitch" {
                    "Pitch bend · returns to center"
                } else {
                    "Modulation · CC 1"
                });
            let mut value = previous;
            if (response.dragged() || response.clicked())
                && let Some(pointer) = response.interact_pointer_pos()
            {
                let fraction =
                    ((*travel.end() - pointer.y) / (*travel.end() - *travel.start())).clamp(0., 1.);
                value = (min + fraction * (max - min)).round() as i16;
            }
            if label == "Pitch" {
                if response.drag_started() {
                    self.pitch_dragging = true;
                }
                if response.clicked()
                    || self.pitch_dragging
                        && (response.drag_stopped()
                            || !ui.input(|input| input.pointer.primary_down()))
                {
                    value = 0;
                    self.pitch_dragging = false;
                }
            }
            if value != previous {
                if label == "Pitch" {
                    self.bend = value;
                } else {
                    self.modulation = value as u8;
                }
                let _ = self
                    .host
                    .call(json!({"op":"wheel", "kind":label, "value":value}));
            }
            let scale = width.min(height);
            let painter = ui.painter();
            painter.rect(
                socket,
                6. * scale,
                Color32::from_rgb(16, 12, 9),
                Stroke::new(scale, Color32::from_rgb(53, 38, 23)),
                StrokeKind::Inside,
            );
            painter.rect_filled(
                socket.shrink2(vec2(1.5 * width, 2.25 * height)),
                5.2 * scale,
                Color32::from_rgb(9, 8, 7),
            );
            let amber = [
                (0., [39, 24, 14]),
                (0.20, [138, 83, 27]),
                (0.43, [255, 174, 15]),
                (0.64, [226, 136, 40]),
                (0.85, [89, 56, 25]),
                (1., [32, 20, 13]),
            ];
            let barrel = [
                (0., [16, 15, 14]),
                (0.13, [38, 37, 38]),
                (0.30, [62, 61, 60]),
                (0.52, [42, 41, 40]),
                (0.77, [25, 24, 24]),
                (0.90, [19, 18, 18]),
                (1., [9, 9, 9]),
            ];
            let opaque = |(stop, [r, g, b]): (f32, [u8; 3])| (stop, Color32::from_rgb(r, g, b));
            wheel_gradient(painter, rim, 5.25 * scale, &amber.map(opaque), false);
            wheel_gradient(painter, face, 4.5 * scale, &barrel.map(opaque), false);
            let shoulders = [
                (0., Color32::from_rgba_unmultiplied(237, 229, 215, 51)),
                (0.16, Color32::from_rgba_unmultiplied(237, 229, 215, 9)),
                (0.65, Color32::TRANSPARENT),
                (0.86, Color32::from_black_alpha(43)),
                (1., Color32::from_black_alpha(166)),
            ];
            wheel_gradient(
                painter,
                face.shrink2(vec2(0.375 * width, 0.75 * height)),
                3.75 * scale,
                &shoulders,
                true,
            );
            let fraction = (f32::from(value) - min) / (max - min);
            let marker = pos2(x, lerp(travel, 1. - fraction));
            let indicator = Rect::from_center_size(marker, vec2(9.74 * width, 2.62 * height));
            painter.rect_filled(indicator, scale, Color32::from_rgb(21, 20, 18));
            painter.rect_filled(
                Rect::from_center_size(
                    marker - vec2(0., 0.3 * height),
                    vec2(8.99 * width, 1.24 * height),
                ),
                scale,
                IVORY,
            );
            if response.has_focus() {
                painter.rect_stroke(
                    socket,
                    6. * scale,
                    Stroke::new(scale, GOLD),
                    StrokeKind::Inside,
                );
            }
            painter.text(
                pos2(x, top + 102.3 * height),
                Align2::CENTER_CENTER,
                label,
                FontId::proportional(11. * scale),
                IVORY,
            );
        }
    }

    pub(crate) fn controls_view(&mut self, ui: &mut Ui, c: Canvas) {
        const TOP: f32 = 76.;
        const CARD_HEIGHT: f32 = 190.;
        const GUTTER: f32 = CONTENT_GRID_GUTTER;
        const PADDING: f32 = 18.;
        const INSTRUMENT_LEFT: f32 = 24.;
        const INSTRUMENT_WIDTH: f32 = 424.;
        const OUTPUT_LEFT: f32 = INSTRUMENT_LEFT + INSTRUMENT_WIDTH + GUTTER;
        const OUTPUT_WIDTH: f32 = 376.;
        const MAP_LEFT: f32 = OUTPUT_LEFT + OUTPUT_WIDTH + GUTTER;
        const RIGHT: f32 = CONTENT_RIGHT;
        const DIAL_SLOT: f32 = (OUTPUT_WIDTH - 2. * PADDING) / 3.;
        const DIAL_FIRST: f32 = OUTPUT_LEFT + PADDING + DIAL_SLOT / 2.;
        const KNOB_CENTER: f32 = TOP + CARD_BODY_TOP + DIAL_FIELD_OFFSET;
        const SECOND_ROW: f32 = TOP + CARD_HEIGHT + 14.;
        const SECOND_HEIGHT: f32 = 556. - SECOND_ROW;
        const FIELD_TOP: f32 = SECOND_ROW + CARD_BODY_TOP;
        const ROW_HEIGHT: f32 = 24.;
        const MAPPING_STRIDE: f32 = (CARD_HEIGHT - CARD_BODY_TOP - PADDING - ROW_HEIGHT) / 2.;
        const PLOT_LEFT: f32 = 592.;
        const PLOT_RIGHT_PADDING: f32 = 86.;
        const VELOCITY_PLOT: [f32; 4] = [
            PLOT_LEFT,
            FIELD_TOP,
            RIGHT - PLOT_RIGHT_PADDING - PLOT_LEFT,
            162.,
        ];
        const CONTENT_BOTTOM: f32 = VELOCITY_PLOT[1] + VELOCITY_PLOT[3];
        const VELOCITY_CONTROLS_LEFT: f32 = INSTRUMENT_LEFT + PADDING;
        const VELOCITY_DIAL_FIRST: f32 = 260. - DIAL_SLOT;
        const VELOCITY_CURVE_CENTER: f32 = VELOCITY_DIAL_FIRST + 1.5 * DIAL_SLOT;
        const VELOCITY_KNOB_CENTER: f32 =
            CONTENT_BOTTOM - CONTROL_LABEL_SIZE / 2. - DIAL_CAPTION_OFFSET;

        let mut changed =
            self.midi_input_card(ui, c, [INSTRUMENT_LEFT, TOP, INSTRUMENT_WIDTH, CARD_HEIGHT]);
        glass(
            ui,
            c,
            [OUTPUT_LEFT, TOP, OUTPUT_WIDTH, CARD_HEIGHT],
            "Audio Output",
        );
        glass(
            ui,
            c,
            [MAP_LEFT, TOP, RIGHT - MAP_LEFT, CARD_HEIGHT],
            "MIDI Mapping",
        );
        glass(
            ui,
            c,
            [
                INSTRUMENT_LEFT,
                SECOND_ROW,
                RIGHT - INSTRUMENT_LEFT,
                SECOND_HEIGHT,
            ],
            "MIDI Velocity",
        );
        for (x, label, value, range, reset) in [
            (DIAL_FIRST, "Gain", &mut self.controls.gain, 0.0..=2.0, 1.0),
            (
                DIAL_FIRST + DIAL_SLOT,
                "Stereo Width",
                &mut self.controls.width,
                0.0..=2.0,
                1.,
            ),
            (
                DIAL_FIRST + 2. * DIAL_SLOT,
                "Pan",
                &mut self.controls.pan,
                -1.0..=1.0,
                0.,
            ),
        ] {
            changed |= dial(ui, c, x, KNOB_CENTER, label, value, range, reset);
        }
        for (i, label) in ["Modulation", "Sustain", "Expression"]
            .into_iter()
            .enumerate()
        {
            let y = TOP + CARD_BODY_TOP + MAPPING_STRIDE * i as f32;
            c.text(
                ui,
                MAP_LEFT + PADDING,
                y + ROW_HEIGHT / 2.,
                Align2::LEFT_CENTER,
                label,
                12.,
                INK,
            );
            let mut value = f32::from(self.controls.cc[i]);
            let (step, typed) = stepper(
                ui,
                c,
                [RIGHT - PADDING - 72. - 8. - 90., y, 90., ROW_HEIGHT],
                label,
                &format!("CC {}", value as u8),
                [value < 119., value > 0.],
                true,
            );
            if let Some(next) = typed {
                value = next;
            } else {
                value += f32::from(step);
            }
            let next = value.round().clamp(0., 119.) as u8;
            changed |= next != self.controls.cc[i];
            self.controls.cc[i] = next;
            control_help_at(
                ui,
                c.rect(RIGHT - PADDING - 72., y, 72., ROW_HEIGHT),
                format!("Learn {label} · Move a MIDI control to assign it."),
            );
            let listening = self.learn == Some(i);
            if action(
                ui,
                c,
                [RIGHT - PADDING - 72., y, 72., ROW_HEIGHT],
                if listening { "Cancel" } else { "Learn" },
                true,
                listening,
            ) {
                self.learn = (!listening).then_some(i);
                self.command(
                    json!({"op":"learn", "index":self.learn.map_or(-1, |index| index as i32)}),
                );
            }
        }
        c.text(
            ui,
            VELOCITY_CONTROLS_LEFT,
            FIELD_TOP + CARD_DROPDOWN_HEIGHT / 2.,
            Align2::LEFT_CENTER,
            "Curve Type",
            14.,
            INK,
        );
        let curve_width = 70. + DIAL_SLOT * c.sx / c.scale();
        changed |= select_at(
            ui,
            c,
            [
                VELOCITY_CURVE_CENTER - curve_width / 2.,
                FIELD_TOP,
                curve_width,
                CARD_DROPDOWN_HEIGHT,
            ],
            "curve",
            &mut self.controls.curve,
            &[0, 1, 2, 3, 4, 5],
            |index| CURVES[*index].into(),
        );
        changed |= dial(
            ui,
            c,
            VELOCITY_DIAL_FIRST,
            VELOCITY_KNOB_CENTER,
            "Hardness",
            &mut self.controls.hardness,
            -1.0..=1.0,
            0.,
        );
        let mut low = f32::from(self.controls.min);
        let mut high = f32::from(self.controls.max);
        changed |= dial(
            ui,
            c,
            VELOCITY_DIAL_FIRST + DIAL_SLOT,
            VELOCITY_KNOB_CENTER,
            "Min Velocity",
            &mut low,
            0.0..=high,
            0.,
        );
        changed |= dial(
            ui,
            c,
            VELOCITY_DIAL_FIRST + 2. * DIAL_SLOT,
            VELOCITY_KNOB_CENTER,
            "Max Velocity",
            &mut high,
            low.round()..=127.0,
            127.,
        );
        self.controls.min = low.round() as u8;
        self.controls.max = high.round() as u8;
        let [plot_x, plot_y, plot_width, plot_height] = VELOCITY_PLOT;
        let plot = c.rect(plot_x, plot_y, plot_width, plot_height);
        ui.painter().rect_filled(plot, 2., NUMERIC_FIELD_FILL);
        for (i, dynamic) in ["fff", "f", "mf", "p", "ppp"].into_iter().enumerate() {
            let fraction = i as f32 / 4.;
            let stroke = Stroke::new(1., Color32::from_rgb(87, 65, 48));
            ui.painter()
                .vline(lerp(plot.x_range(), fraction), plot.y_range(), stroke);
            ui.painter()
                .hline(plot.x_range(), lerp(plot.y_range(), fraction), stroke);
            c.text(
                ui,
                plot_x + plot_width * fraction,
                plot_y + plot_height + 13.,
                Align2::CENTER_CENTER,
                &format!("{:.0}", fraction * 127.),
                10.,
                IVORY,
            );
            ui.painter().text(
                c.point(plot_x - 9., plot_y + plot_height * fraction),
                Align2::RIGHT_CENTER,
                dynamic,
                FontId::new(11.5 * c.scale(), FontFamily::Name("Dynamics".into())),
                IVORY.gamma_multiply(0.78),
            );
        }
        let curve = VelocityCurve::new(
            self.controls.curve,
            self.controls.hardness,
            self.controls.min,
            self.controls.max,
        );
        let points = (0..=512)
            .map(|i| {
                let input = i as f64 * 127. / 512.;
                let output = curve.map(input) as f32;
                pos2(
                    lerp(plot.x_range(), (input / 127.) as f32),
                    lerp(plot.y_range(), 1. - output),
                )
            })
            .collect();
        ui.painter()
            .add(Shape::line(points, Stroke::new(2. * c.scale(), GOLD)));
        if let Some(age) = self.last_velocity_note.map(|time| time.elapsed())
            && age < VELOCITY_NOTE_FADE
        {
            let sample = self.snapshot.velocity_sample;
            let input = ((sample >> 7) & 127) as f32 / 127.;
            let output = (sample & 127) as f32 / 127.;
            let point = pos2(lerp(plot.x_range(), input), lerp(plot.y_range(), 1. - output));
            let opacity = 1. - age.as_secs_f32() / VELOCITY_NOTE_FADE.as_secs_f32();
            let painter = ui.painter().with_clip_rect(plot.expand(5. * c.scale()));
            painter.line_segment(
                [pos2(point.x, plot.bottom()), point],
                Stroke::new(c.scale(), GOLD.gamma_multiply(opacity * 0.50)),
            );
            painter.circle_filled(point, 4. * c.scale(), IVORY.gamma_multiply(opacity));
            ui.ctx().request_repaint_after(Duration::from_millis(16));
        }
        if changed {
            self.send_controls();
        }
    }

    fn midi_input_card(&mut self, ui: &mut Ui, c: Canvas, bounds: [f32; 4]) -> bool {
        glass(ui, c, bounds, "MIDI Input");
        let [left, top, width, height] = bounds;
        let row_height = NUMERIC_STEPPER_HEIGHT;
        let stride = (height - CARD_BODY_TOP - 18. - row_height) / 2.;
        let label_x = left + 18.;
        let right = left + width - 18.;
        let first = top + CARD_BODY_TOP;
        let mut devices = self.devices.clone();
        let input_ids = std::iter::once(String::new())
            .chain(devices.inputs.iter().map(|input| input.id.clone()))
            .collect::<Vec<_>>();
        c.text(ui, label_x, first + 12., Align2::LEFT_CENTER, "MIDI Device", 12., INK);
        let device_bounds = [
            right - 245.,
            first + (row_height - CARD_DROPDOWN_HEIGHT) / 2.,
            245.,
            CARD_DROPDOWN_HEIGHT,
        ];
        let device_changed = select_at(
            ui,
            c.rigid_right(device_bounds),
            device_bounds,
            "midi-device",
            &mut devices.midi_input,
            &input_ids,
            |id| {
                devices
                    .inputs
                    .iter()
                    .find(|input| input.id == *id)
                    .map_or_else(
                        || {
                            if id.is_empty() {
                                "On-screen keyboard only".into()
                            } else {
                                id.clone()
                            }
                        },
                        |input| input.name.clone(),
                    )
            },
        );
        if device_changed {
            self.commit_devices(devices);
        }

        let mut changed = false;
        for (i, (title, value, min, max, unit)) in [
            ("Octave Shift", &mut self.controls.octave, -4, 4, "oct."),
            ("Transpose", &mut self.controls.transpose, -11, 11, "st."),
        ]
        .into_iter()
        .enumerate()
        {
            let y = first + stride * (i + 1) as f32;
            c.text(ui, label_x, y + 12., Align2::LEFT_CENTER, title, 12., INK);
            let bounds = [right - NUMERIC_STEPPER_WIDTH, y, NUMERIC_STEPPER_WIDTH, row_height];
            let (step, typed) = stepper(
                ui,
                c.rigid_right(bounds),
                bounds,
                title,
                &format!("{value:+} {unit}"),
                [*value < max, *value > min],
                true,
            );
            if let Some(next) =
                typed.or_else(|| (step != 0).then_some(f32::from(*value) + f32::from(step)))
            {
                let next = next.round().clamp(f32::from(min), f32::from(max)) as i8;
                changed |= next != *value;
                *value = next;
            }
        }
        changed
    }

    pub(crate) fn show_dialog(&mut self, ctx: &Context, window: Canvas, dialog: Dialog) {
        let area = Area::new(Id::unique("marfil-modal-layer"))
            .kind(UiKind::Modal)
            .order(Order::Foreground)
            .fixed_pos(window.origin)
            .fade_in(false)
            .constrain(false);
        ctx.memory_mut(|memory| memory.set_modal_layer(area.layer()));
        area.show(ctx, |layer| {
            let size = vec2(1200. * window.sx, WINDOW_HEIGHT * window.sy);
            layer.set_min_size(size);
            layer.set_max_size(size);
            self.modal_contents(layer, window, dialog);
        });
    }

    fn modal_contents(&mut self, ui: &mut Ui, window: Canvas, dialog: Dialog) {
        let full = ui.max_rect();
        ui.painter()
            .rect_filled(full, 0., Color32::from_black_alpha(122));
        let bounds = match dialog {
            Dialog::Instruments | Dialog::Sessions => [65., 41., 1070., 638.],
            Dialog::Preferences => PREFERENCES_PANEL,
            Dialog::SaveSession | Dialog::DeleteSession => [350., 250., 500., 232.],
            Dialog::About => [310., 177., 580., 398.],
            Dialog::ScanReport => [145., 91., 910., 544.],
            Dialog::Shortcuts => [320., 87., 560., 578.],
        };
        let [x, y, w, h] = bounds;
        let c = if matches!(
            dialog,
            Dialog::Preferences | Dialog::SaveSession | Dialog::DeleteSession | Dialog::Shortcuts
        ) {
            window.rigid(bounds)
        } else {
            window
        };
        let panel = if dialog == Dialog::About {
            Rect::from_center_size(full.center(), vec2(580., 398.) * window.scale())
        } else {
            c.rect(x, y, w, h)
        };
        if !Popup::is_any_open(ui.ctx())
            && ui.input(|input| {
                input.key_pressed(Key::Escape)
                    || (input.pointer.any_click()
                        && input
                            .pointer
                            .interact_pos()
                            .is_some_and(|pos| !panel.contains(pos)))
            })
        {
            self.dialog = match dialog {
                Dialog::ScanReport => Some(Dialog::Instruments),
                Dialog::DeleteSession => Some(Dialog::Sessions),
                _ => None,
            };
            return;
        }
        dark_panel(ui, panel);
        match dialog {
            Dialog::Instruments | Dialog::Sessions => {
                let sessions = dialog == Dialog::Sessions;
                c.text(
                    ui,
                    84.,
                    65.,
                    Align2::LEFT_CENTER,
                    if sessions {
                        "Session Browser"
                    } else {
                        "Instrument Browser"
                    },
                    16.,
                    IVORY,
                );
                self.library_dialog(ui, c, sessions);
            }
            Dialog::Preferences => self.preferences_dialog(ui, c),
            Dialog::SaveSession => {
                c.heading(ui, 368., 276., "Save Session", IVORY);
                self.save_dialog(ui, c);
            }
            Dialog::DeleteSession => self.delete_session_dialog(ui, c),
            Dialog::About => self.about_modal(ui, panel, window.scale(), window.scale()),
            Dialog::ScanReport => self.scan_report_dialog(ui, c),
            Dialog::Shortcuts => self.shortcuts_dialog(ui, c),
        }
        if !self.error.is_empty() {
            let message = if dialog == Dialog::Preferences {
                c.rect(275., PREFERENCES_FOOTER, 432., 30.)
            } else {
                match dialog {
                    Dialog::SaveSession | Dialog::DeleteSession => c.rect(375., 374., 450., 20.),
                    Dialog::Instruments | Dialog::Sessions => c.rect(668., 618., 216., 32.),
                    _ => c.rect(x + 20., y + h - 92., w - 40., 20.),
                }
            };
            live_status(
                ui,
                "dialog-error",
                message,
                &self.error,
                12. * c.scale(),
                Color32::LIGHT_RED,
            );
        }
    }

    fn shortcuts_dialog(&mut self, ui: &mut Ui, c: Canvas) {
        c.heading(ui, 344., 116., "Keyboard Shortcuts", IVORY);
        let groups = [
            ("Instrument and sessions", vec![
                ("Open Instrument Browser", command_hint("I")),
                ("Edit loaded instrument", command_hint("E")),
                ("Close plug-in editor", format!("Esc or {}", command_hint("W"))),
                ("Open Session Browser", command_hint("O")),
                ("Save current session", command_hint("S")),
            ]),
            ("Player and MIDI Controls", vec![
                ("Switch between Player and MIDI Controls", "Tab".into()),
                ("Return to Player from MIDI Controls", "Esc".into()),
                ("Toggle instrument mute", "X".into()),
                ("Show or hide pitch and modulation wheels", "P".into()),
                ("Toggle focused keyboard range", "F".into()),
                ("Shift focused keyboard range", "Left / Right".into()),
                ("Toggle Notes close-up", "Z".into()),
                ("Stop stuck notes in Player", "Esc".into()),
            ]),
            ("Metronome", vec![
                ("Toggle metronome", "M".into()),
                ("Tap tempo", "T".into()),
                ("Adjust metronome volume", "Up / Down".into()),
            ]),
            ("Dialogs and browsers", vec![
                ("Open Preferences", command_hint(",")),
                ("Open Keyboard Shortcuts", "F1".into()),
                ("Move through browser results", "Up / Down".into()),
                ("Load selected browser result", "Enter".into()),
                ("Close dialog", "Esc".into()),
            ]),
        ];
        let mut y = 147.;
        for (group, shortcuts) in groups {
            c.text(ui, 344., y, Align2::LEFT_CENTER, group, 12., GOLD);
            y += 19.;
            for (label, key) in shortcuts {
                c.text(ui, 344., y, Align2::LEFT_CENTER, label, 12., IVORY);
                c.text(ui, 856., y, Align2::RIGHT_CENTER, &key, 12., IVORY);
                let row = ui.interact(
                    c.rect(344., y - 9., 512., 18.),
                    ui.scope_id().with(("shortcut-description", label)),
                    Sense::hover(),
                );
                row.widget_info(|| WidgetInfo::labeled(Role::Label, true, format!("{label}, {key}")));
                y += 18.;
            }
            y += 6.;
        }
        if action(ui, c, [760., 614., 96., 30.], "Done", true, true) {
            self.dialog = None;
        }
    }

    const SUPPORT_MESSAGE: &str = "MARFIL is free to use. If you enjoy playing it, consider supporting its continued development and my future creative projects.";

    fn about_modal(&mut self, ui: &mut Ui, panel: Rect, scale: f32, wordmark_scale: f32) {
        let c = Canvas {
            origin: panel.min,
            sx: scale,
            sy: scale,
        };
        let muted = IVORY.gamma_multiply(0.76);
        let centered = Align2::CENTER_CENTER;
        let version = format!(
            "Version {} · Build {} · {}",
            env!("CARGO_PKG_VERSION"),
            option_env!("MARFIL_BUILD_NUMBER").unwrap_or("local"),
            option_env!("MARFIL_BUILD_DATE").unwrap_or(std::env::consts::OS),
        );
        ui.painter().text(
            c.point(290., 38.),
            centered,
            WORDMARK,
            FontId::new(33. * wordmark_scale, FontFamily::Name(WORDMARK_FONT.into())),
            METER_ORANGE,
        );
        ui.painter().text(
            c.point(290., 73.),
            centered,
            &version,
            FontId::new(11. * scale, FontFamily::Name("Dynamics".into())),
            IVORY.gamma_multiply(0.60),
        );
        c.text(
            ui,
            290.,
            109.,
            centered,
            "Designed and developed by Genaro Ochoa",
            17.,
            IVORY,
        );
        c.text(
            ui,
            290.,
            135.,
            centered,
            "An independent exploration of music, software and technology.",
            13.,
            muted,
        );
        ui.put(
            c.rect(175., 147., 230., 24.),
            Hyperlink::from_label_and_url(
                RichText::new("Free icons from Streamline").size(12. * scale),
                "https://www.streamlinehq.com/",
            ),
        );
        let site_label = "labs.genaroochoa.com";
        let site_font = FontId::proportional(14. * scale);
        let label_width = ui
            .painter()
            .layout_no_wrap(site_label.into(), site_font.clone(), METER_ORANGE)
            .size()
            .x
            / scale;
        let site_rect = c.rect(290. - label_width / 2. - 18., 168., label_width + 28., 26.);
        let site = ui
            .scope(|ui| {
                ui.visuals_mut().hyperlink_color = METER_ORANGE;
                ui.put(
                    site_rect,
                    Link::new(RichText::new(site_label).font(site_font)),
                )
            })
            .inner;
        let arrow_start = pos2(
            site_rect.right() - 11. * scale,
            site_rect.center().y + 3. * scale,
        );
        ui.painter().arrow(
            arrow_start,
            vec2(6., -6.) * scale,
            Stroke::new(1.2 * scale, METER_ORANGE),
        );
        c.text(ui, 290., 195., centered, "© 2026 Genaro Ochoa", 12., muted);
        c.line(ui, 32., 212., 548., 212., Color32::from_rgb(74, 55, 43));

        ui.put(
            c.rect(42., 223., 496., 52.),
            Label::new(
                RichText::new(Self::SUPPORT_MESSAGE)
                    .size(14. * scale)
                    .color(IVORY),
            )
            .halign(Align::Center)
            .wrap(),
        );
        let support_rect = c.rect(208., 288., 164., 36.);
        // Keep the cursor and fill stable across redraws, including the button's inside edge.
        let pointer = ui.input(|input| input.pointer.hover_pos());
        let over_support = pointer.is_some_and(|pos| support_rect.contains(pos));
        if over_support || pointer.is_some_and(|pos| site_rect.contains(pos)) {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        let support_hover_fill = DARK.lerp_to_gamma(METER_ORANGE, 0.24);
        let support_fill = if over_support {
            let pressing_support = ui.input(|input| {
                input.pointer.primary_down()
                    && input
                        .pointer
                        .press_origin()
                        .is_some_and(|pos| support_rect.contains(pos))
            });
            if pressing_support {
                DARK.lerp_to_gamma(METER_ORANGE, 0.12)
            } else {
                support_hover_fill
            }
        } else {
            DARK
        };
        let heart = Atom::paint(vec2(20., 14.) * scale, |ui, args| {
            let center = args.rect.center() - vec2(3., 0.) * scale;
            let curves = [
                [[0., -2.8], [-4., -8.], [-10., -2.], [0., 5.5]],
                [[0., 5.5], [10., -2.], [4., -8.], [0., -2.8]],
            ];
            for curve in curves {
                ui.painter()
                    .add(egui::epaint::CubicBezierShape::from_points_stroke(
                        curve.map(|[x, y]| center + vec2(x, y) * scale),
                        false,
                        Color32::TRANSPARENT,
                        Stroke::new(1.25 * scale, METER_ORANGE),
                    ));
            }
        });
        let support = ui.put(
            support_rect,
            Button::new((
                heart,
                RichText::new("Support my work")
                    .size(14. * scale)
                    .color(METER_ORANGE),
            ))
            .fill(support_fill)
            .stroke(Stroke::NONE)
            .corner_radius(8. * scale),
        );
        let border_color = if over_support || support.has_focus() {
            METER_ORANGE.lerp_to_gamma(IVORY, 0.21)
        } else {
            METER_ORANGE
        };
        let mut outline = Vec::new();
        egui::epaint::tessellator::path::rounded_rectangle(
            &mut outline,
            egui::epaint::RoundedRect::new(support_rect.shrink(0.6 * scale), 8. * scale),
        );
        outline.push(outline[0]);
        ui.painter().extend(Shape::dashed_line(
            &outline,
            Stroke::new(1.2 * scale, border_color),
            4. * scale,
            3. * scale,
        ));
        if site.clicked() || support.clicked() {
            ui.ctx()
                .open_url(OpenUrl::new_tab("https://labs.genaroochoa.com"));
        }

        if let Some(feedback) = self.about_feedback {
            c.text(ui, 290., 335., centered, feedback, 12., muted);
        }
        let copy = ui
            .put(
                c.rect(32., 347., 112., 30.),
                Button::new(
                    RichText::new("Copy diagnostics")
                        .size(12. * scale)
                        .color(muted),
                )
                .frame(false),
            )
            .on_hover_cursor(CursorIcon::PointingHand);
        if copy.clicked() {
            let diagnostics = format!(
                "Marfil Player {version}\n{} · {}\nAudio system: {}\nOutput: {}\nSample rate: {} Hz\nBuffer: {} samples",
                std::env::consts::OS,
                std::env::consts::ARCH,
                self.devices.api,
                self.devices.output,
                self.devices.rate,
                self.devices.buffer,
            );
            ui.ctx().copy_text(diagnostics);
            self.about_feedback = Some("Diagnostics copied.");
        }
        if button(ui, c.rect(212.5, 347., 155., 30.), "Keyboard Shortcuts…", false, true) {
            self.open(Dialog::Shortcuts);
        }
        if button(ui, c.rect(460., 347., 88., 30.), "Done", false, true) {
            self.dialog = None;
        }
    }

    fn preferences_dialog(&mut self, ui: &mut Ui, c: Canvas) {
        const LEFT: f32 = 275.;
        const RIGHT: f32 = 925.;
        const COLUMN_GAP: f32 = 12.;
        const COLUMN_WIDTH: f32 = (RIGHT - LEFT - 2. * COLUMN_GAP) / 3.;
        const FIELD_TOPS: [f32; 5] = [207., 287., 365., 443., 521.];
        const FIELD_HEIGHT: f32 = 30.;
        let field_at = |column: usize, row: usize, span: usize| {
            [
                LEFT + column as f32 * (COLUMN_WIDTH + COLUMN_GAP),
                FIELD_TOPS[row],
                COLUMN_WIDTH * span as f32 + COLUMN_GAP * (span - 1) as f32,
                FIELD_HEIGHT,
            ]
        };
        c.heading(ui, LEFT, 155., "Preferences", IVORY);
        c.text(
            ui,
            RIGHT,
            155.,
            Align2::RIGHT_CENTER,
            concat!("v", env!("CARGO_PKG_VERSION"), " · Instrument Host"),
            11.,
            IVORY.gamma_multiply(0.72),
        );
        c.text(
            ui,
            LEFT,
            193.,
            Align2::LEFT_CENTER,
            "Plug-in Folders",
            12.,
            IVORY,
        );
        let folder_label = match self.folders.as_slice() {
            [] => "No additional folders".into(),
            [path] => path.clone(),
            many => format!("{} additional folders", many.len()),
        };
        let field = choice_field(
            ui,
            c,
            field_at(0, 0, 2),
            "plugin-folders",
            &folder_label,
            false,
            !self.folders.is_empty(),
        )
        .on_hover_text("Additional folders scanned for VST3 plug-ins")
        .on_disabled_hover_text("Additional folders scanned for VST3 plug-ins");
        let mut remove = None;
        if !self.folders.is_empty() {
            Popup::from_toggle_button_response(&field)
                .kind(PopupKind::Tooltip)
                .frame(Frame::popup(ui.style()).fill(DARK))
                .show(|ui| {
                    for (i, path) in self.folders.iter().enumerate() {
                        ui.horizontal(|ui| {
                            ui.label(path);
                            if ui.small_button("Remove").clicked() {
                                remove = Some(i);
                                ui.close();
                            }
                        });
                    }
                });
        }
        if let Some(i) = remove {
            self.folders.remove(i);
        }
        if action(
            ui,
            c,
            [field_at(2, 0, 1)[0], FIELD_TOPS[0], 112., FIELD_HEIGHT],
            "Add Folders…",
            true,
            false,
        ) && let Some(paths) = rfd::FileDialog::new()
            .set_title("Choose VST3 plug-in folders")
            .pick_folders()
        {
            for path in paths {
                let path = path.to_string_lossy().into_owned();
                if !self.folders.contains(&path) {
                    self.folders.push(path);
                }
            }
        }
        if action(
            ui,
            c,
            [RIGHT - 84., FIELD_TOPS[0], 84., FIELD_HEIGHT],
            "Scan…",
            !self.snapshot.scanning,
            false,
        ) && self
            .command(json!({"op":"folders","paths":self.folders}))
            .is_some()
            && self.command(self.scan_command()).is_some()
        {
            self.open(Dialog::Instruments);
        }

        let draft = &mut self.draft_devices;
        if preference(
            ui,
            c,
            field_at(0, 1, 1),
            "Audio system",
            &mut draft.api,
            &draft.systems,
            String::clone,
        ) {
            let api = draft.api.clone();
            if let Ok(data) = self.host.call(json!({"op":"deviceOutputs","api":api}))
                && let Ok(outputs) = serde_json::from_value::<Vec<String>>(data["outputs"].clone())
            {
                draft.outputs = outputs;
                draft.output = draft.outputs.first().cloned().unwrap_or_default();
            }
            draft.pair = 0;
            draft.rate = 0;
            draft.buffer = 0;
        }
        if preference(
            ui,
            c,
            field_at(1, 1, 1),
            "Output device",
            &mut draft.output,
            &draft.outputs,
            String::clone,
        ) {
            draft.pair = 0;
            draft.rate = 0;
            draft.buffer = 0;
        }
        preference(
            ui,
            c,
            field_at(2, 1, 1),
            "Output Level",
            &mut draft.level,
            &[-48, -36, -24, -18, -12, -6, 0],
            |level| {
                if *level == -12 {
                    "−12 dB (Default)".into()
                } else {
                    format!("{level} dB")
                }
            },
        );
        let same_output = self.devices.api == draft.api && self.devices.output == draft.output;
        let pairs = if same_output {
            draft.pairs.as_slice()
        } else {
            &[0]
        };
        preference(
            ui,
            c,
            field_at(0, 2, 1),
            "Physical outputs",
            &mut draft.pair,
            pairs,
            |pair| format!("{}–{}", pair * 2 + 1, pair * 2 + 2),
        );
        let rates = std::iter::once(0)
            .chain(draft.rates.iter().copied().filter(|_| same_output))
            .collect::<Vec<_>>();
        let rate_changed = preference(
            ui,
            c,
            field_at(1, 2, 1),
            "Sample rate",
            &mut draft.rate,
            &rates,
            |rate| {
                if *rate == 0 {
                    "Default".into()
                } else if same_output && draft.rates.len() == 1 {
                    format!("{} kHz (device rate)", f64::from(*rate) / 1000.)
                } else {
                    format!("{} kHz", f64::from(*rate) / 1000.)
                }
            },
        );
        if rate_changed && draft.rate != self.devices.rate {
            draft.buffer = 0;
        }
        let buffers = std::iter::once(0)
            .chain(draft.buffers.iter().copied().filter(|_| same_output))
            .collect::<Vec<_>>();
        preference(
            ui,
            c,
            field_at(2, 2, 1),
            "Buffer size",
            &mut draft.buffer,
            &buffers,
            |frames| {
                if *frames == 0 {
                    "Driver Default".into()
                } else {
                    format!("{frames} samples")
                }
            },
        );
        let outputs = draft.inputs.iter().map(|input| input.id.clone());
        let midi = std::iter::once(String::new())
            .chain(outputs)
            .collect::<Vec<_>>();
        preference(
            ui,
            c,
            field_at(0, 3, 2),
            "MIDI input",
            &mut draft.midi_input,
            &midi,
            |id| {
                draft
                    .inputs
                    .iter()
                    .find(|input| input.id == *id)
                    .map_or("On-screen keyboard only".into(), |input| input.name.clone())
            },
        );
        let channels = (0..=16).collect::<Vec<_>>();
        preference(
            ui,
            c,
            field_at(2, 3, 1),
            "MIDI channel",
            &mut draft.channel,
            &channels,
            channel_name,
        );
        preference(
            ui,
            c,
            field_at(0, 4, 1),
            "Keyboard Display",
            &mut self.draft_display[1],
            &[false, true],
            |focused| {
                if *focused {
                    "Focused Range".into()
                } else {
                    "Full Range".into()
                }
            },
        );
        preference(
            ui,
            c,
            field_at(1, 4, 1),
            "Pitch / Mod Wheels",
            &mut self.draft_display[2],
            &[true, false],
            |visible| {
                if *visible {
                    "Show".into()
                } else {
                    "Hide".into()
                }
            },
        );
        preference(
            ui,
            c,
            field_at(2, 4, 1),
            "Status Bar",
            &mut self.draft_display[0],
            &[false, true],
            |visible| if *visible { "On".into() } else { "Off".into() },
        );
        c.line(
            ui,
            LEFT,
            PREFERENCES_FOOTER - 16.,
            RIGHT,
            PREFERENCES_FOOTER - 16.,
            MODAL_DIVIDER,
        );
        if action(
            ui,
            c,
            [RIGHT - 196., PREFERENCES_FOOTER, 88., FIELD_HEIGHT],
            "Cancel",
            true,
            false,
        ) {
            self.dialog = None;
        }
        if action(
            ui,
            c,
            [RIGHT - 96., PREFERENCES_FOOTER, 96., FIELD_HEIGHT],
            "Done",
            true,
            true,
        ) {
            let draft = &self.draft_devices;
            let active = &self.devices;
            if (draft.api != active.api
                || draft.output != active.output
                || draft.rate != active.rate
                || draft.buffer != active.buffer
                || draft.pair != active.pair
                || draft.level != active.level
                || draft.midi_input != active.midi_input
                || draft.channel != active.channel)
                && !self.commit_devices(draft.clone())
            {
                return;
            }
            if self.folders != self.snapshot.folders
                && self
                    .command(json!({"op":"folders","paths":self.folders}))
                    .is_none()
            {
                return;
            }
            let [visible, focused, wheels] = self.draft_display;
            if self
                .command(json!({"op":"range", "focused":focused, "statusVisible":visible, "wheelsVisible":wheels}))
                .is_some()
            {
                self.show_status_bar = visible;
                self.show_wheels = wheels;
                self.focus = focused.then(|| self.focus.unwrap_or(2));
                self.dialog = None;
            }
        }
    }

    fn commit_devices(&mut self, device: Devices) -> bool {
        let request = json!({"op":"audio", "api":device.api, "output":device.output, "rate":device.rate,
            "buffer":device.buffer, "midiInput":device.midi_input, "channel":device.channel,
            "pair":device.pair, "level":device.level});
        let Some(reply) = self.command(request) else {
            return false;
        };
        match serde_json::from_value(reply) {
            Ok(applied) => {
                self.devices = applied;
                true
            }
            Err(error) => {
                self.error = error.to_string();
                false
            }
        }
    }

    fn scan_report_dialog(&mut self, ui: &mut Ui, c: Canvas) {
        c.heading(ui, 165., 117., "Plug-in Scan Report", IVORY);
        let list = c.rect(165., 145., 870., 422.);
        ui.scope_builder(UiBuilder::new().max_rect(list), |ui| {
            ui.set_clip_rect(list.intersect(ui.clip_rect()));
            ScrollArea::vertical()
                .max_height(list.height())
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.;
                    for issue in &self.scan_issues {
                        let (row, response) = ui.allocate_exact_size(
                            vec2(list.width() - 9. * c.sx, 72. * c.sy),
                            Sense::hover(),
                        );
                        response.on_hover_text(format!("{}\n{}", issue.reason, issue.path));
                        for (offset, height, size, color, text) in [
                            (4., 24., 13., IVORY, &issue.name),
                            (28., 20., 12., IVORY, &issue.reason),
                            (48., 18., 11., IVORY.gamma_multiply(0.72), &issue.path),
                        ] {
                            clipped_text(
                                ui,
                                Rect::from_min_size(
                                    row.min + vec2(10. * c.sx, offset * c.sy),
                                    vec2(row.width() - 20. * c.sx, height * c.sy),
                                ),
                                text,
                                Align2::LEFT_CENTER,
                                size * c.scale(),
                                color,
                            );
                        }
                        ui.painter().hline(
                            row.x_range(),
                            row.bottom(),
                            Stroke::new(c.scale(), MODAL_DIVIDER),
                        );
                    }
                });
        });
        rule(ui, c, 165., 571., 1035., 571.);
        if action(ui, c, [939., 583., 96., 30.], "Back", true, true) {
            self.dialog = Some(Dialog::Instruments);
        }
    }

    fn library_dialog(&mut self, ui: &mut Ui, c: Canvas, session: bool) {
        let search = library_search(ui, c, &mut self.query, session);
        if std::mem::take(&mut self.focus_library_search) {
            search.request_focus();
        }
        if search.changed() {
            self.selected = None;
        }
        c.text(ui, 85., 101., Align2::LEFT_CENTER, "Library", 12., IVORY);
        let options: &[(usize, &str)] = if session {
            &[(0, "All Sessions"), (1, "Favorites")]
        } else {
            &[
                (1, "Favorites"),
                (0, "All Instruments"),
                (2, "Enabled"),
                (3, "Disabled"),
            ]
        };
        for (row, &(filter, label)) in options.iter().enumerate() {
            if button(
                ui,
                c.rect(85., 120. + 42. * row as f32, 187., 34.),
                label,
                self.plugin_filter == filter,
                true,
            ) && self.plugin_filter != filter
            {
                self.plugin_filter = filter;
                self.selected = None;
            }
        }
        c.line(ui, 298., 85., 298., 609., Color32::from_rgb(102, 77, 59));
        rule(ui, c, 85., 600., 1113., 600.);
        let head = c.rect(315., 89., 798., 32.);
        ui.painter()
            .rect_filled(head, 5., Color32::from_rgb(50, 37, 26));
        for (x, label) in [
            (353., if session { "Session" } else { "Instrument" }),
            (
                675.,
                if session {
                    "Instrument"
                } else {
                    "Manufacturer"
                },
            ),
            (if session { 966. } else { 898. }, "Format"),
        ] {
            c.text(ui, x, 105., Align2::LEFT_CENTER, label, 11.5, IVORY);
        }
        c.text(
            ui,
            if session { 1084. } else { 1040. },
            105.,
            Align2::CENTER_CENTER,
            if session { "Delete" } else { "Available" },
            11.5,
            IVORY,
        );
        let rows = if session {
            &self.snapshot.sessions
        } else {
            &self.snapshot.plugins
        };
        let query = self.query.to_lowercase();
        let rows = rows
            .iter()
            .filter(|row| match self.plugin_filter {
                1 => row.favorite,
                2 => !row.disabled,
                3 => row.disabled,
                _ => true,
            })
            .filter(|r| {
                [&r.name, &r.maker, &r.format]
                    .iter()
                    .any(|s| s.to_lowercase().contains(&query))
            })
            .collect::<Vec<_>>();
        let list_has_keys = search.has_focus() || !ui.ctx().egui_wants_keyboard_input();
        let (step, enter) = if list_has_keys {
            ui.input(|input| {
                (
                    input.key_pressed(Key::ArrowDown) as isize
                        - input.key_pressed(Key::ArrowUp) as isize,
                    input.key_pressed(Key::Enter),
                )
            })
        } else {
            (0, false)
        };
        if step != 0 {
            let mut loadable = rows.iter().filter(|row| !row.disabled).collect::<Vec<_>>();
            if step < 0 {
                loadable.reverse();
            }
            let index = loadable
                .iter()
                .position(|row| Some(&row.id) == self.selected.as_ref());
            if let Some(row) = match index {
                Some(index) => loadable.get(index + 1),
                None => loadable.first(),
            } {
                self.selected = Some(row.id.clone());
            }
        }
        let list = c.rect(315., 126., 798., 472.);
        let mut load = None;
        let mut toggle = None;
        let mut favorite_toggle = None;
        let mut delete = None;
        ui.scope_builder(UiBuilder::new().max_rect(list), |ui| {
            ui.set_clip_rect(list.intersect(ui.clip_rect()));
            ScrollArea::vertical()
                .id_salt("library-list")
                .max_height(list.height())
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 2. * c.sy;
                    if rows.is_empty() {
                        let message = if self.snapshot.scanning && !session {
                            "Scanning…"
                        } else if !query.is_empty() {
                            "No matches"
                        } else if session && self.plugin_filter == 1 {
                            "Use the stars in All Sessions to add favorites."
                        } else if session {
                            "Use Save Session to save the instrument and Player settings."
                        } else if self.plugin_filter == 1 {
                            "Use the stars in All Instruments to add favorites."
                        } else if self.plugin_filter != 0 {
                            "No instruments match this filter."
                        } else {
                            "Choose Scan to look for installed instruments."
                        };
                        let (rect, _) = ui.allocate_exact_size(
                            vec2(list.width(), 34. * c.sy),
                            Sense::hover(),
                        );
                        clipped_text(
                            ui,
                            rect.shrink2(vec2(18. * c.sx, 0.)),
                            message,
                            Align2::LEFT_CENTER,
                            12. * c.scale(),
                            IVORY.gamma_multiply(0.75),
                        );
                    }
                    for row in &rows {
                        let (rect, _) = ui.allocate_exact_size(
                            vec2(list.width() - 9. * c.sx, 27. * c.sy),
                            Sense::hover(),
                        );
                        let row_hit = Rect::from_min_max(
                            rect.min + vec2(35. * c.sx, 0.),
                            pos2(
                                if session { c.point(1065., 0.).x } else { rect.right() - 130. * c.sx },
                                rect.bottom(),
                            ),
                        );
                        let response = ui.interact(
                            row_hit,
                            ui.scope_id().with(("instrument-row", &row.id)),
                            Sense::click(),
                        );
                        let selected = self.selected.as_ref() == Some(&row.id);
                        response.widget_info(|| WidgetInfo::selected(Role::Button, true, selected, &row.name));
                        if selected && step != 0 {
                            response.scroll_to_me(None);
                        }
                        let hover = hover_amount(ui, response.id, response.hovered());
                        let fill = if selected {
                            Color32::from_rgb(103, 57, 8)
                        } else {
                            DARK.lerp_to_gamma(Color32::from_rgb(52, 38, 27), hover)
                        };
                        ui.painter().rect_filled(rect, 4., fill);
                        if response.has_focus() {
                            ui.painter().rect_stroke(row_hit, 4., Stroke::new(c.scale(), GOLD), StrokeKind::Inside);
                        }
                        for (offset, width, text) in [
                            (
                                38.,
                                290.,
                                &row.name,
                            ),
                            (360., if session { 275. } else { 210. }, &row.maker),
                            (
                                if session { 651. } else { 583. },
                                if session { 98. } else { 67. },
                                &row.format,
                            ),
                        ] {
                            let cell = Rect::from_min_size(
                                pos2(list.left() + offset * c.sx, rect.top()),
                                vec2(width * c.sx, rect.height()),
                            );
                            clipped_text(
                                ui,
                                cell,
                                text,
                                Align2::LEFT_CENTER,
                                12. * c.scale(),
                                if row.disabled {
                                    IVORY.gamma_multiply(0.66)
                                } else {
                                    IVORY
                                },
                            );
                        }
                        if favorite_star(ui, c, rect, (session, &row.id), row.favorite) {
                            favorite_toggle = Some((row.id.clone(), !row.favorite));
                        }
                        if session {
                            let delete_rect = Rect::from_center_size(
                                pos2(c.point(1084., 0.).x, rect.center().y),
                                vec2(34. * c.sx, rect.height()),
                            );
                            let remove = loader_button(
                                ui,
                                delete_rect,
                                c.scale(),
                                &format!("delete-session-{}", row.id),
                                &format!("Delete {}", row.name),
                                !self.snapshot.loading,
                            );
                            self.ui_icons.close.paint(
                                ui.painter(),
                                remove.rect.center(),
                                LOADER_ICON_SIZE * 0.75 * c.scale(),
                                if remove.enabled() { GOLD } else { GOLD.gamma_multiply(0.45) },
                            );
                            if remove.clicked() {
                                delete = Some(row.id.clone());
                            }
                        } else if instrument_available_button(ui, c, rect, row) {
                            toggle = Some((row.id.clone(), row.disabled));
                        }
                        let response = if row.path.is_empty() {
                            response
                        } else {
                            response.on_hover_text(&row.path)
                        };
                        if response.clicked() {
                            self.selected = Some(row.id.clone());
                        }
                        if response.double_clicked() && !row.disabled && !self.snapshot.loading {
                            load = Some(row.id.clone());
                        }
                    }
                });
        });
        let can_load = !self.snapshot.loading
            && self
                .selected
                .as_ref()
                .is_some_and(|id| rows.iter().any(|row| row.id == *id && !row.disabled));
        if session {
            if action(
                ui,
                c,
                [85., 618., 128., 32.],
                "Save Session…",
                !self.snapshot.instrument.is_empty(),
                false,
            ) {
                self.open(Dialog::SaveSession);
            }
        } else {
            let label = if self.snapshot.scanning {
                "Stop Scan"
            } else {
                "Scan"
            };
            if action(
                ui,
                c,
                [85., 618., 91., 32.],
                label,
                !self.snapshot.loading,
                false,
            ) {
                self.command(if self.snapshot.scanning {
                    json!({"op":"cancelScan"})
                } else {
                    self.scan_command()
                });
            }
            if action(
                ui,
                c,
                [187., 618., 91., 32.],
                "Unload",
                !self.snapshot.instrument.is_empty(),
                false,
            ) && self.command(json!({"op":"unload"})).is_some()
            {
                self.dialog = None;
            }
        }
        if self.snapshot.loading && self.error.is_empty() {
            live_status(
                ui,
                "browser-loading",
                c.rect(665., 618., 216., 32.),
                "Loading instrument…",
                12. * c.scale(),
                GOLD,
            );
        }
        if !session {
            let enabled = self
                .snapshot
                .plugins
                .iter()
                .filter(|item| !item.disabled)
                .count();
            let progress = if self.snapshot.scanning {
                format!(
                    "Scanning {} / {} modules",
                    self.snapshot.scan_done, self.snapshot.scan_total
                )
            } else if self.snapshot.scan_cancelled {
                format!("Scan stopped · {enabled} enabled")
            } else {
                format!(
                    "{} instruments · {enabled} enabled",
                    self.snapshot.plugins.len()
                )
            };
            c.text(ui, 299., 634., Align2::LEFT_CENTER, &progress, 12., IVORY);
            if self.snapshot.failures > 0
                && action(
                    ui,
                    c,
                    [505., 618., 140., 32.],
                    &format!("Scan issues ({})", self.snapshot.failures),
                    true,
                    false,
                )
                && let Some(report) = self.command(json!({"op":"scanReport"}))
                && let Ok(issues) = serde_json::from_value(report["modules"].clone())
            {
                self.scan_issues = issues;
                self.dialog = Some(Dialog::ScanReport);
            }
        }
        if action(ui, c, [899., 618., 95., 32.], "Cancel", true, false) {
            self.dialog = None;
        }
        if let Some(id) = delete {
            self.error.clear();
            self.selected = Some(id);
            self.dialog = Some(Dialog::DeleteSession);
            return;
        }
        if let Some((id, favorite)) = favorite_toggle {
            let request = if session {
                json!({"op":"sessionFavorite","file":id,"favorite":favorite})
            } else {
                json!({"op":"instrumentFavorite","id":id,"favorite":favorite})
            };
            if self.command(request).is_some() {
                let rows = if session { &mut self.snapshot.sessions } else { &mut self.snapshot.plugins };
                if let Some(row) = rows.iter_mut().find(|row| row.id == id) {
                    row.favorite = favorite;
                }
                if self.plugin_filter == 1 && !favorite && self.selected.as_ref() == Some(&id) {
                    self.selected = None;
                }
            }
            return;
        }
        if let Some((id, enabled)) = toggle {
            if self
                .command(json!({"op":"instrumentEnabled","id":id,"enabled":enabled}))
                .is_some()
            {
                if let Some(row) = self.snapshot.plugins.iter_mut().find(|row| row.id == id) {
                    row.disabled = !enabled;
                }
            }
            return;
        }
        if action(ui, c, [1007., 618., 106., 32.], "Load", can_load, true)
            || (can_load && enter)
        {
            load.clone_from(&self.selected);
        }
        if let Some(id) = load {
            self.load(&id, session);
        }
    }

    fn delete_session_dialog(&mut self, ui: &mut Ui, c: Canvas) {
        let Some(row) = self.snapshot.sessions.iter().find(|row| Some(&row.id) == self.selected.as_ref()) else {
            self.dialog = Some(Dialog::Sessions);
            return;
        };
        c.heading(ui, 375., 280., "Delete session?", IVORY);
        clipped_text(
            ui,
            c.rect(375., 303., 450., 28.),
            &row.name,
            Align2::LEFT_CENTER,
            15. * c.scale(),
            IVORY,
        );
        c.text(
            ui, 375., 350., Align2::LEFT_CENTER,
            "This permanently deletes the saved session.", 13., IVORY,
        );
        if action(ui, c, [588., 419., 94., 32.], "Cancel", true, false) {
            self.error.clear();
            self.dialog = Some(Dialog::Sessions);
        }
        if action(ui, c, [694., 419., 131., 32.], "Delete Session", true, true) {
            let id = row.id.clone();
            if self.command(json!({"op":"deleteSession","file":id})).is_some() {
                self.snapshot.sessions.retain(|row| row.id != id);
                self.selected = None;
                self.dialog = Some(Dialog::Sessions);
            }
        }
    }

    fn save_dialog(&mut self, ui: &mut Ui, c: Canvas) {
        c.text(ui, 375., 322., Align2::LEFT_CENTER, "Name", 12., IVORY);
        let name = modal_text_field(
            ui,
            c,
            [375., 337., 450., 30.],
            12.,
            TextEdit::singleline(&mut self.save_name),
        );
        rule(ui, c, 375., 403., 825., 403.);
        if !ui.ctx().egui_wants_keyboard_input() {
            name.request_focus();
        }
        if action(ui, c, [625., 419., 94., 32.], "Cancel", true, false) {
            self.dialog = None;
        }
        let enabled = !self.save_name.trim().is_empty();
        if (action(ui, c, [731., 419., 94., 32.], "Save", enabled, true)
            || (enabled && name.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))))
            && self
                .command(json!({"op":"save","name":self.save_name,"controls":self.controls}))
                .is_some()
        {
            self.saved_controls = Some(self.controls.clone());
            self.dialog = None;
        }
    }
}

fn command_hint(key: &str) -> String {
    let modifier = if cfg!(target_os = "macos") {
        "Cmd"
    } else {
        "Ctrl"
    };
    format!("{modifier}+{key}")
}

fn live_status(ui: &Ui, id: &str, bounds: Rect, text: &str, size: f32, color: Color32) {
    clipped_text(ui, bounds, text, Align2::LEFT_CENTER, size, color);
    let response = ui.interact(bounds, ui.scope_id().with(id), Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(Role::Status, ui.is_enabled(), text));
    ui.ctx().accesskit_node_builder(response.id, |node| {
        node.set_live(egui::accesskit::Live::Polite);
    });
}

fn rule(ui: &Ui, c: Canvas, x: f32, y: f32, x2: f32, y2: f32) {
    ui.painter()
        .line_segment([c.point(x, y), c.point(x2, y2)], Stroke::new(c.scale(), MODAL_DIVIDER));
}

fn action(
    ui: &mut Ui,
    c: Canvas,
    bounds: [f32; 4],
    label: &str,
    enabled: bool,
    accent: bool,
) -> bool {
    let [x, y, w, h] = bounds;
    let c = c.rigid(bounds);
    button(ui, c.rect(x, y, w, h), label, accent, enabled)
}

fn select_at<T: Clone + PartialEq>(
    ui: &mut Ui,
    c: Canvas,
    bounds: [f32; 4],
    id: &str,
    current: &mut T,
    options: &[T],
    name: impl Fn(&T) -> String,
) -> bool {
    let help = match id {
        "midi-device" => Some("MIDI Device · Choose the input that plays the instrument."),
        "curve" => Some("Curve Type · Choose how key strikes map to MIDI velocity."),
        _ => None,
    };
    if let Some(help) = help {
        let [x, y, width, height] = bounds;
        control_help_at(ui, c.rigid(bounds).rect(x, y, width, height), help);
    }
    let labels = options.iter().map(name).collect::<Vec<_>>();
    let labels = labels.iter().map(String::as_str).collect::<Vec<_>>();
    let index = options.iter().position(|option| option == current);
    if let Some(next) = choice_popup(ui, c, bounds, id, index, &labels) {
        let changed = index != Some(next);
        *current = options[next].clone();
        return changed;
    }
    false
}

fn preference<T: Clone + PartialEq>(
    ui: &mut Ui,
    c: Canvas,
    bounds: [f32; 4],
    label: &str,
    current: &mut T,
    options: &[T],
    name: impl Fn(&T) -> String,
) -> bool {
    c.text(
        ui,
        bounds[0],
        bounds[1] - 14.,
        Align2::LEFT_CENTER,
        label,
        12.,
        IVORY,
    );
    select_at(ui, c, bounds, label, current, options, name)
}

fn channel_name(value: &u8) -> String {
    if *value == 0 {
        "Omni".into()
    } else {
        value.to_string()
    }
}

fn library_search(ui: &mut Ui, c: Canvas, query: &mut String, session: bool) -> Response {
    let bounds = [873., 50., 240., 30.];
    let scale = c.scale();
    let placeholder = if session {
        "Search sessions"
    } else {
        "Search instruments"
    };
    let response = modal_text_field(
        ui,
        c,
        bounds,
        34.,
        TextEdit::singleline(query)
            .id_salt(("library-search", session))
            .hint_text(RichText::new(placeholder).size(MODAL_TEXT_SIZE * scale))
            .return_key(None),
    );
    let painter = ui.painter();
    let center = response.rect.left_center() + vec2(16., -1.) * scale;
    let stroke = Stroke::new(1.4 * scale, IVORY);
    painter.circle_stroke(center, 4.5 * scale, stroke);
    painter.line_segment(
        [
            center + vec2(3.2, 3.2) * scale,
            center + vec2(6.4, 6.4) * scale,
        ],
        stroke,
    );
    response
}

fn modal_text_field(
    ui: &mut Ui,
    c: Canvas,
    bounds: [f32; 4],
    left_inset: f32,
    edit: TextEdit<'_>,
) -> Response {
    let [x, y, w, h] = bounds;
    let c = c.rigid(bounds);
    let rect = c.rect(x, y, w, h);
    let scale = c.scale();
    let response = ui.put(
        rect,
        edit.font(FontId::proportional(MODAL_TEXT_SIZE * scale))
            .text_color(IVORY)
            .min_size(rect.size())
            .align(Align2::LEFT_CENTER)
            .frame(
                Frame::new()
                    .fill(BLACK)
                    .corner_radius(7. * scale)
                    .inner_margin(Margin {
                        left: (left_inset * scale).round() as i8,
                        right: (12. * scale).round() as i8,
                        top: 0,
                        bottom: 0,
                    }),
            ),
    );
    let hover = hover_amount(ui, response.id, response.hovered());
    let border = if response.has_focus() {
        METER_ORANGE
    } else {
        RIM.lerp_to_gamma(Color32::from_rgb(151, 107, 69), hover)
    };
    ui.painter().rect_stroke(
        rect,
        7. * scale,
        Stroke::new(scale, border),
        StrokeKind::Inside,
    );
    response
}

fn loader_button(
    ui: &mut Ui,
    rect: Rect,
    scale: f32,
    id: &str,
    label: &str,
    enabled: bool,
) -> Response {
    let response = ui
        .add_enabled_ui(enabled, |ui| {
            ui.interact(rect, ui.make_persistent_id(id), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand)
        })
        .inner
        .control_help(label)
        .on_disabled_hover_text(label);
    if response.enabled() && response.has_focus() {
        ui.painter().rect_stroke(
            rect.shrink(2. * scale),
            6. * scale,
            Stroke::new(scale, GOLD),
            StrokeKind::Inside,
        );
    }
    let name = label.split(" (").next().unwrap_or(label);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, response.enabled(), name));
    response
}

fn header_icon_button(
    ui: &mut Ui,
    center: Pos2,
    scale: f32,
    id: &str,
    label: &str,
    enabled: bool,
) -> Response {
    loader_button(
        ui,
        Rect::from_center_size(center, vec2(34., 34.) * scale),
        scale,
        id,
        label,
        enabled,
    )
}

fn paint_header_icon(ui: &Ui, icon: &VectorIcon, response: &Response, scale: f32, active: bool) {
    let hover = hover_amount(ui, response.id, response.hovered());
    let (size, color) = if active {
        (LOADER_CLOSE_ICON_SIZE, Color32::WHITE)
    } else if !response.enabled() {
        (LOADER_ICON_SIZE, GOLD.gamma_multiply(0.45))
    } else if response.is_pointer_button_down_on() {
        (LOADER_ICON_SIZE, GOLD.lerp_to_gamma(METER_ORANGE, 0.65))
    } else {
        (LOADER_ICON_SIZE, GOLD.lerp_to_gamma(LOADER_HOVER_INK, hover))
    };
    icon.paint(ui.painter(), response.rect.center(), size * scale, color);
}

fn wheel_gradient(
    painter: &Painter,
    rect: Rect,
    radius: f32,
    stops: &[(f32, Color32)],
    across: bool,
) {
    let color_at = |t: f32| {
        let segment = stops
            .windows(2)
            .find(|segment| t <= segment[1].0)
            .unwrap_or(&stops[stops.len() - 2..]);
        let [(start, first), (end, last)] = [segment[0], segment[1]];
        let portion = ((t - start) / (end - start)).clamp(0., 1.);
        first.lerp_to_gamma(last, portion)
    };
    let mut mesh = Mesh::default();
    let count = if across { 24 } else { 56 };
    let main = if across { rect.width() } else { rect.height() };
    for i in 0..=count {
        let fraction = i as f32 / count as f32;
        let position = fraction * main;
        let edge = (radius - position.min(main - position)).max(0.);
        let trim = radius - (radius * radius - edge * edge).max(0.).sqrt();
        let (a, b) = if across {
            let x = rect.left() + position;
            (pos2(x, rect.top() + trim), pos2(x, rect.bottom() - trim))
        } else {
            let y = rect.top() + position;
            (pos2(rect.left() + trim, y), pos2(rect.right() - trim, y))
        };
        let color = color_at(fraction);
        mesh.colored_vertex(a, color);
        mesh.colored_vertex(b, color);
        if i > 0 {
            let v = 2 * (i - 1);
            mesh.add_triangle(v, v + 1, v + 2);
            mesh.add_triangle(v + 1, v + 3, v + 2);
        }
    }
    painter.add(Shape::mesh(mesh));
}

fn dial(
    ui: &mut Ui,
    c: Canvas,
    x: f32,
    y: f32,
    label: &str,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    reset: f32,
) -> bool {
    let radius = 24. * c.scale();
    let center = c.point(x, y);
    let response = ui
        .interact(
            Rect::from_center_size(center, Vec2::splat(radius * 2.4)),
            ui.scope_id().with(label),
            Sense::click_and_drag(),
        );
    let previous = *value;
    let min = *range.start();
    let max = *range.end();
    if response.double_clicked() {
        *value = reset.clamp(min, max);
    } else {
        let wheel = if response.hovered() {
            ui.input(|input| input.smooth_scroll_delta.y)
        } else {
            0.
        };
        *value = (*value + (wheel * 0.2 - response.drag_motion().y) * (max - min) / 155.)
            .clamp(min, max);
    }
    paint_knob(
        ui.painter(),
        response.id,
        center,
        c.scale(),
        radius,
        (*value - min) / (max - min).max(0.01),
    );
    let label_value = if label == "Gain" {
        if *value > 0.0 {
            let db = (200. * value.log10()).round() / 10.;
            if db > 0.0 {
                format!("+{db:.1} dB")
            } else if db == 0.0 {
                "0.0 dB".into()
            } else {
                format!("{db:.1} dB")
            }
        } else {
            "−∞ dB".into()
        }
    } else if label == "Pan" {
        let percent = (*value * 100.).round() as i32;
        match percent.cmp(&0) {
            std::cmp::Ordering::Less => format!("{} L", -percent),
            std::cmp::Ordering::Greater => format!("{percent} R"),
            std::cmp::Ordering::Equal => "C".into(),
        }
    } else if label == "Stereo Width" {
        format!("{:.0} %", *value * 100.)
    } else if label == "Hardness" {
        let percent = (*value * 1000.).round() / 10.;
        if percent == 0. {
            "0.0 %".into()
        } else {
            format!("{percent:+.1} %")
        }
    } else if matches!(label, "Min Velocity" | "Max Velocity") {
        format!("{:.0}", *value)
    } else {
        format!("{:.2}", *value)
    };
    let explanation = match label {
        "Gain" => "Sets how loud the instrument is.",
        "Stereo Width" => "Narrows or widens the instrument’s stereo image.",
        "Pan" => "Moves the instrument left or right.",
        "Hardness" => "Higher values raise mapped velocity. Lower values soften it.",
        "Min Velocity" => "Input threshold for the softest output.",
        "Max Velocity" => "Input threshold for the loudest output.",
        _ => "Changes the control value.",
    };
    let help = format!("{label} {label_value} · {explanation}");
    response.control_help(&help);
    let field = c.rigid([x - 35., y - DIAL_FIELD_OFFSET, 70., 22.]).rect(
        x - 35.,
        y - DIAL_FIELD_OFFSET,
        70.,
        22.,
    );
    ui.painter()
        .rect_filled(field, 4. * c.scale(), NUMERIC_FIELD_FILL);
    control_help_at(ui, field, &help);
    if let Some(input) = numeric_field(
        ui,
        c,
        field,
        ("knob-value", label),
        &label_value,
        GOLD,
        ui.is_enabled(),
    ) {
        let position = match label {
            "Gain" if input <= -120. => 0.,
            "Gain" => 10.0_f32.powf(input / 20.),
            "Stereo Width" | "Pan" | "Hardness" => input / 100.,
            "Min Velocity" | "Max Velocity" => input.round(),
            _ => input,
        };
        *value = position.clamp(min, max);
    }
    c.text(
        ui,
        x,
        y + DIAL_CAPTION_OFFSET,
        Align2::CENTER_CENTER,
        label,
        CONTROL_LABEL_SIZE,
        INK,
    );
    *value != previous
}

fn instrument_available_button(ui: &mut Ui, c: Canvas, row_rect: Rect, row: &Row) -> bool {
    let scale = c.scale();
    let rect = Rect::from_center_size(
        pos2(c.point(1040., 0.).x, row_rect.center().y),
        vec2(34., 24.) * scale,
    );
    let enabled = !row.disabled;
    let action = if enabled { "Click to disable" } else { "Click to enable" };
    let status = if enabled { "Available" } else { "Disabled" };
    let response = ui
        .interact(rect, ui.scope_id().with(("instrument-availability", &row.id)), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(format!("{status} · {action}"));
    response.widget_info(|| WidgetInfo::selected(
        Role::CheckBox, response.enabled(), enabled, format!("{} available", row.name),
    ));
    let painter = ui.painter();
    let center = rect.center();
    let ink = if enabled { GOLD } else { IVORY.gamma_multiply(0.48) };
    if enabled {
        painter.circle_filled(center, 4.5 * scale, ink);
    } else {
        painter.circle_stroke(center, 4.5 * scale, Stroke::new(1.2 * scale, ink));
    }
    if response.hovered() || response.has_focus() {
        painter.rect_stroke(rect.shrink(scale), 5. * scale, Stroke::new(scale, ink), StrokeKind::Inside);
    }
    response.clicked()
}

fn favorite_star(
    ui: &mut Ui,
    c: Canvas,
    rect: Rect,
    id: impl std::hash::Hash + std::fmt::Debug,
    favorite: bool,
) -> bool {
    let hit = Rect::from_min_max(rect.min, pos2(rect.left() + 35. * c.sx, rect.bottom()));
    let response = ui
        .interact(hit, ui.scope_id().with((id, "star")), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(if favorite {
            "Remove from favorites"
        } else {
            "Add to favorites"
        });
    let points = (0..10)
        .map(|i| {
            let angle = i as f32 * std::f32::consts::PI / 5. - std::f32::consts::FRAC_PI_2;
            let radius = if i % 2 == 0 { 7.5 } else { 3.4 };
            hit.center() + vec2(angle.cos(), angle.sin()) * radius * c.scale()
        })
        .collect::<Vec<_>>();
    let painter = ui.painter();
    if favorite {
        let mut mesh = Mesh::default();
        mesh.colored_vertex(hit.center(), GOLD);
        for &point in &points {
            mesh.colored_vertex(point, GOLD);
        }
        for i in 0..10 {
            mesh.add_triangle(0, i + 1, (i + 1) % 10 + 1);
        }
        painter.add(Shape::mesh(mesh));
    } else {
        painter.add(Shape::closed_line(
            points,
            Stroke::new(
                c.scale(),
                IVORY.gamma_multiply(0.30).lerp_to_gamma(
                    GOLD,
                    hover_amount(ui, response.id, response.hovered()),
                ),
            ),
        ));
    }
    response.widget_info(|| {
        WidgetInfo::labeled(
            Role::Button,
            ui.is_enabled(),
            if favorite {
                "Remove from favorites"
            } else {
                "Add to favorites"
            },
        )
    });
    response.clicked()
}
