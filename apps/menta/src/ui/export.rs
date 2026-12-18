use super::*;
pub(super) fn panel(u: &mut Ui, r: Rect, title: &str) -> bool {
    fill(u, r, PANEL);
    title_bar(u, rect(r.left(), r.top(), r.width(), 36.), title)
}

// Los índices describen la decisión. Solo la posición depende del sistema.
const MAC: bool = cfg!(target_os = "macos");
const PAD: f32 = 16.;
const GAP: f32 = 10.;
const HEIGHT: f32 = 24.;
const HEADER: f32 = 36.;
const ICON: f32 = 28.;

pub(super) fn visual_index(index: usize, count: usize, mac: bool) -> usize {
    if mac { count - 1 - index } else { index }
}

#[derive(Clone, Copy)]
pub(super) struct Actions {
    count: usize,
    width: f32,
}

impl Actions {
    pub(super) fn new(u: &Ui, labels: &[&str]) -> Self {
        let width = labels.iter().map(|label| {
            let font = FontId::new(11., FontFamily::Name("Semi".into()));
            u.painter().layout_no_wrap((*label).into(), font, INK).size().x.ceil() + 24.
        }).fold(80., f32::max);
        Self { count: labels.len(), width }
    }
    fn span(self) -> f32 {
        self.count as f32 * (self.width + GAP) - GAP
    }
    pub(super) fn at(self, frame: Rect, index: usize) -> Rect {
        self.on_platform(frame, index, MAC)
    }
    fn on_platform(self, frame: Rect, index: usize, mac: bool) -> Rect {
        let position = visual_index(index, self.count, mac) as f32;
        rect(frame.right() - PAD - self.span() + position * (self.width + GAP),
             frame.bottom() - PAD - HEIGHT, self.width, HEIGHT)
    }
}

pub(super) fn pair(u: &mut Ui, r: Rect, label: &str) -> (bool, bool) {
    let row = Actions::new(u, &[label, "Cancel"]);
    let ok = primary(u, row.at(r, 0), label).clicked();
    let cancel = button(u, row.at(r, 1), "Cancel", false).clicked();
    (ok, cancel)
}

fn form_row(u: &mut Ui, row: Actions) -> Rect {
    u.add_space(8.);
    let width = u.available_width().max(row.span());
    let (r, _) = u.allocate_exact_size(vec2(width, HEIGHT), Sense::hover());
    r.expand(PAD)
}

pub(super) fn form_single(u: &mut Ui, label: &str, recommend: bool) -> bool {
    let row = Actions::new(u, &[label]);
    let frame = form_row(u, row);
    let r = row.at(frame, 0);
    if recommend { primary(u, r, label).clicked() } else { button(u, r, label, false).clicked() }
}

pub(super) fn form_pair(u: &mut Ui, label: &str, enabled: bool, recommend: bool) -> (bool, bool) {
    let row = Actions::new(u, &[label, "Cancel"]);
    let frame = form_row(u, row);
    let accept = row.at(frame, 0);
    let ok = if !enabled {
        fill(u, accept, FIELD);
        text(u, accept, label, QUIET, 11., Align2::CENTER_CENTER, 0);
        false
    } else if recommend {
        primary(u, accept, label).clicked()
    } else {
        button(u, accept, label, false).clicked()
    };
    (ok, button(u, row.at(frame, 1), "Cancel", false).clicked())
}

pub(super) fn notice(u: &mut Ui, title: &str, message: &str, actions: Actions) -> (Rect, bool) {
    let warning = !matches!(title, "About Menta" | "History storage" | "Recording");
    let inset = PAD + if warning { ICON + PAD } else { 0. };
    let font = FontId::proportional(12.);
    let width = 384_f32.max(actions.span() + PAD * 2.);
    let text_width = width - inset - PAD;
    let galley = u.painter().layout(message.into(), font, INK, text_width);
    let max_body = 224.;
    let body_height = galley.size().y.clamp(ICON, max_body);
    let height = HEADER + PAD + body_height + PAD + HEIGHT + PAD;
    let r = Rect::from_center_size(u.max_rect().center(), vec2(width, height));
    let caption = match title {
        "Save before closing" | "Save modified WAV files?" | "Replace original?" => {
            "Unsaved changes"
        }
        "Recover session" => "Session recovery",
        "Delete recovery" => "Session recovery",
        "Wait for task" => "Task in progress",
        "Clear history?" => "Undo history",
        "Delete rack preset?" => "Rack preset",
        "Clear rack?" => "Effects Rack",
        _ => title,
    };
    let close = panel(u, r, caption);
    let body = rect(r.left() + inset, r.top() + HEADER + PAD, text_width, body_height);
    if warning {
        let c = pos2(r.left() + PAD + ICON / 2., body.top() + ICON / 2.);
        u.painter().circle_stroke(c, ICON / 2. - 1., Stroke::new(1.8, YELLOW));
        text(u, Rect::from_center_size(c, Vec2::splat(ICON)), "!", YELLOW, 18., Align2::CENTER_CENTER, 2);
    }
    if galley.size().y <= max_body {
        let origin = body.left_center() - vec2(0., galley.size().y * 0.5);
        u.painter().galley(origin, galley, INK);
    } else {
        let mut inner = child(u, body, "notice");
        ScrollArea::vertical().id_salt((title, message)).show(&mut inner, |ui| {
            ui.label(RichText::new(message).size(12.).color(INK));
        });
    }
    (r, close)
}

pub(super) fn title_bar(u: &mut Ui, r: Rect, title: &str) -> bool {
    let corners = CornerRadius {
        nw: 4,
        ne: 4,
        ..Default::default()
    };
    u.painter().rect_filled(r, corners, GRID);
    text(
        u,
        rect(r.left() + if MAC { 46. } else { PAD }, r.top(), r.width() - 62., HEADER),
        title,
        Color32::WHITE,
        11.,
        Align2::LEFT_CENTER,
        2,
    );
    let button = rect(if MAC { r.left() + 8. } else { r.right() - 42. }, r.top() + 4., 28., 28.);
    let close = hit(u, button);
    if close.hovered() {
        fill(u, button, RAISED);
    }
    glyph(u.painter(), button.center(), "Close", Color32::WHITE);
    close.clicked()
}
fn well(u: &mut Ui, r: Rect, value: &str, down: bool) -> Response {
    let res = hit(u, r);
    fill(u, r, if res.hovered() { GRID } else { FIELD });
    txt(u, r.shrink2(vec2(8., 0.)), value, INK);
    if down {
        glyph(u.painter(), r.right_center() - vec2(10., 0.), "Down", QUIET);
    }
    res
}
fn bits(n: u32) -> String {
    if n == 33 {
        "32-bit float".into()
    } else {
        format!("{n}-bit")
    }
}
fn rate(n: u32) -> String {
    if n == 0 {
        "Source".into()
    } else {
        format!("{} kHz", n as f32 / 1000.)
    }
}
fn picker<T: Copy + PartialEq>(
    u: &mut Ui,
    r: Rect,
    v: &mut T,
    values: &[T],
    label: impl Fn(T) -> String,
) -> bool {
    let res = button(u, r, &label(*v), true);
    let mut changed = false;
    Popup::menu(&res).show(|p| {
        p.set_min_width(r.width() - 12.);
        for &n in values {
            if p.selectable_value(v, n, label(n)).clicked() {
                changed = true;
                p.close();
            }
        }
    });
    changed
}
impl App {
    pub(super) fn delivery(&mut self, u: &mut Ui) {
        let bounds = u.max_rect();
        block(u, bounds, Color32::from_black_alpha(130));
        let r = Rect::from_center_size(bounds.center(), vec2(528., 416.));
        let x = r.left();
        let y = r.top();
        let mut close = false;
        let mut run = false;
        let d = &mut self.desk;
        let o = &mut self.prefs.export;
        let doc = if self.batch_export {
            let q = d.export_queue;
            let Some(doc) = self.lists[q].iter().find(|doc| doc.queues[q].included) else {
                return;
            };
            doc
        } else {
            &self.docs[self.idx]
        };
        let a = &doc.snap.a;
        let base = doc.path.file_stem().unwrap_or_default().to_string_lossy();
        let types = FMTS
            .iter()
            .zip(o.formats)
            .filter(|(_, on)| *on)
            .map(|(t, _)| t.to_uppercase())
            .collect::<Vec<_>>();
        let format = types.join(" + ");
        let filename = o.filename(
            &base,
            1,
            &types.first().map_or("wav".into(), |v| v.to_lowercase()),
        );
        let (srcbits, srcch) = (
            match a.format.as_str() {
                "pcm_s8" | "pcm_u8" => 8,
                "pcm_s16le" | "pcm_s16be" => 16,
                "pcm_s32le" | "pcm_s32be" => 32,
                "pcm_f32le" | "pcm_f32be" | "pcm_f64le" | "pcm_f64be" => 33,
                _ => 24,
            },
            a.ch,
        );
        let sample = if o.source {
            "Same as source".into()
        } else {
            format!(
                "{} · {} · {}",
                rate(o.rate),
                match o.channels {
                    1 => "Mono",
                    2 => "Stereo",
                    _ => "Source channels",
                },
                bits(o.bits)
            )
        };
        let aiff_float = if o.source { srcbits } else { o.bits } == 33;
        let enc = if types.len() > 1 {
            "Multiple formats".into()
        } else if o.formats[1] {
            "FLAC · Lossless".into()
        } else if o.formats[2] {
            if o.vbr {
                format!("MP3 · VBR Q{}", o.quality)
            } else {
                format!("MP3 · {} kbps", o.kbps)
            }
        } else if o.formats[3] {
            if aiff_float {
                "AIFF-C · Float".into()
            } else {
                "AIFF · PCM".into()
            }
        } else if o.rf64 {
            "PCM · RF64".into()
        } else {
            "PCM · Standard WAV".into()
        };
        u.add_enabled_ui(d.dialog.is_empty(), |u| {
            close = panel(
                u,
                r,
                if d.selection_export {
                    "Export Selection"
                } else if self.batch_export {
                    "Batch Export Settings"
                } else {
                    "Export Settings"
                },
            );
            for (t, dy) in [
                ("File name", 50.),
                ("Destination", 148.),
                ("Audio format", 226.),
            ] {
                text(
                    u,
                    rect(x + 16., y + dy, 200., 24.),
                    t,
                    INK,
                    11.,
                    Align2::LEFT_CENTER,
                    2,
                );
            }
            let res = well(
                u,
                rect(x + 352., y + 50., 160., 24.),
                if o.template.is_empty(){"Prefix / Suffix"}else{"Template"},
                true,
            );
            Popup::menu(&res).show(|ui| {
                if ui.button("Prefix / Suffix").clicked(){o.template.clear();ui.close();}
 if ui.button("Name template…").clicked(){o.template="{index}_{name}".into();ui.close();}
                if ui.button("Use original name").clicked() {
                    o.template.clear();o.prefix.clear();
                    o.suffix.clear();
                    ui.close();
                }

            });
            if !o.template.is_empty(){txt(u,rect(x+16.,y+80.,496.,16.),"Template   ·   {index}   {name}   {format}   ·   extension added automatically",DIM);field(u,rect(x+16.,y+98.,496.,24.),&mut o.template,"{name}");}
 else{for (dx, label, value) in [
                (16., "Prefix", &mut o.prefix),
                (268., "Suffix", &mut o.suffix),
            ] {
                txt(u, rect(x + dx, y + 80., 120., 16.), label, DIM);
                field(u, rect(x + dx, y + 98., 244., 24.), value, "");
            }
            }txt(u, rect(x + 16., y + 124., 76., 24.), "Output name", QUIET);
            mono(u, rect(x + 92., y + 124., 420., 24.), filename, DIM);
            if d.source_folder {
                well(
                    u,
                    rect(x + 16., y + 174., 400., 24.),
                    "Source folder",
                    false,
                );
            } else {
                field(
                    u,
                    rect(x + 16., y + 174., 400., 24.),
                    &mut d.destination,
                    "Choose folder…",
                );
            }
            if button(u, rect(x + 424., y + 174., 88., 24.), "Browse…", false).clicked()
                && let Some(path) = rfd::FileDialog::new().pick_folder()
            {
                d.destination = path.display().to_string();
                d.source_folder = false;
            }
            check(
                u,
                rect(x + 16., y + 201., 157., 20.),
                "Use source folder",
                &mut d.source_folder,
            );
            check(
                u,
                rect(x + 180., y + 201., 206., 20.),
                "Overwrite existing files",
                &mut d.overwrite,
            );
            for (i, label) in ["Format", "Sample Type", "Format Settings"]
                .iter()
                .enumerate()
            {
                let yy = y + 256. + i as f32 * 32.;
                txt(u, rect(x + 16., yy, 116., 24.), label, DIM);
                let res = well(
                    u,
                    rect(x + 132., yy, 284., 24.),
                    [&format, &sample, &enc][i],
                    i == 0,
                );
                if i == 0 {
                    Popup::menu(&res)
                        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
                        .show(|ui| {
                            for (j, t) in FMTS.iter().enumerate() {
                                ui.checkbox(&mut o.formats[j], t.to_uppercase());
                            }
                            ui.separator();

                        });
                } else if button(u, rect(x + 424., yy, 88., 24.), "Change…", false).clicked()
                    || res.clicked()
                {
                    d.old = Some(o.clone());
                    d.dialog = label.to_string();
                }
            }
            let mut include = !o.no_metadata;
            check(
                u,
                rect(x + 16., y + 353., 240., 20.),
                "Include markers and metadata",
                &mut include,
            );
            o.no_metadata = !include;if self.batch_export{check(u,rect(x+266.,y+353.,240.,20.),"Dequeue successful files",&mut o.dequeue);}
            let b=rect(x+16.,r.bottom()-PAD-HEIGHT,135.,HEIGHT);
            let res=button(u,b,"Export options",false);
            Popup::menu(&res).close_behavior(PopupCloseBehavior::CloseOnClickOutside).show(|ui|{
                ui.checkbox(&mut self.use_rack,"Apply Effects Rack");
                ui.checkbox(&mut o.normalize,"Match loudness");
                if o.normalize {side::targets(ui,o,ui.cursor().left(),ui.cursor().top());ui.add_space(28.);}
                let recipe = if self.batch_export && d.export_queue == 0 { &mut d.batch_recipe } else { &mut self.recipe };
                ui.menu_button("Favorite",|ui|{
                    ui.selectable_value(recipe,String::new(),"None");
                    for key in self.prefs.actions.keys().chain(self.prefs.fx_favorites.keys()).chain(self.prefs.recordings.keys()){ui.selectable_value(recipe,key.clone(),key);}
                });
                ui.separator();
                for (key,preset) in &self.prefs.exports {if ui.button(key).clicked(){*o=preset.clone();ui.close();}}
                ui.add(singleline(&mut self.name).hint_text("Preset name"));
                if ui.add_enabled(!self.name.trim().is_empty(),Button::new("Save export preset")).clicked(){self.prefs.exports.insert(self.name.trim().into(),o.clone());ui.close();}
            });
            let (accept, cancel) = pair(u, r, "Export");
            close |= cancel;
            run |= accept;
        });
        if !d.dialog.is_empty() {
            block(u, bounds, Color32::from_black_alpha(76));
            let sample = d.dialog == "Sample Type";
            let h = if sample {
                240.
            } else if o.formats[2] {
                214.
            } else {
                176.
            };
            let r = Rect::from_center_size(bounds.center(), vec2(384., h));
            let x = r.left();
            let y = r.top();
            let mut cancel = panel(u, r, &d.dialog);
            let rr = |i: usize| rect(x + 144., y + 48. + i as f32 * 28., 224., 24.);
            let labels: &[&str] = if sample {
                &[
                    "Conversion",
                    "Sample rate",
                    "Channels",
                    "Bit depth",
                    "Dither",
                ]
            } else {
                &[
                    "Format",
                    if o.formats[2] && !o.formats[0] {
                        "Encoding"
                    } else {
                        "Container"
                    },
                ]
            };
            for (i, label) in labels.iter().enumerate() {
                txt(u, rect(x + 16., rr(i).top(), 124., 24.), label, DIM);
            }
            if sample {
                picker(u, rr(0), &mut o.source, &[true, false], |v| {
                    if v { "Same as source" } else { "Custom" }.into()
                });
                if o.source {
                    o.rate = 0;
                    o.channels = 0;
                    o.bits = srcbits;
                    o.dither = false;
                }
                let mut custom = picker(
                    u,
                    rr(1),
                    &mut o.rate,
                    &[
                        0, 8000, 11025, 12000, 16000, 22050, 24000, 32000, 44100, 48000, 88200,
                        96000, 176400, 192000,
                    ],
                    |v| if v == 0 { rate(a.sr) } else { rate(v) },
                );
                custom |= picker(u, rr(2), &mut o.channels, &[0, 1, 2], |v| {
                    match v {
                        0 => {
                            if srcch == 2 {
                                "Stereo (source)"
                            } else {
                                "Mono (source)"
                            }
                        }
                        1 => "Mono",
                        _ => "Stereo",
                    }
                    .into()
                });
                custom |= picker(u, rr(3), &mut o.bits, &[8, 16, 24, 32, 33], bits);
                custom |= picker(u, rr(4), &mut o.dither, &[false, true], |v| {
                    if v { "Triangular (TPDF)" } else { "None" }.into()
                });
                if custom {
                    o.source = false;
                }
            } else {
                txt(u, rr(0), format, INK);
                if o.formats[0] {
                    picker(u, rr(1), &mut o.rf64, &[false, true], |v| {
                        if v { "RF64" } else { "Standard WAV" }.into()
                    });
                } else if !o.formats[2] {
                    txt(
                        u,
                        rr(1),
                        if o.formats[3] {
                            if o.formats[1] {
                                "FLAC + AIFF"
                            } else if aiff_float {
                                "AIFF-C · Float"
                            } else {
                                "AIFF · PCM"
                            }
                        } else {
                            "FLAC · Lossless"
                        },
                        INK,
                    );
                }
                if o.formats[2] {
                    let i = if o.formats[0] { 2 } else { 1 };
                    if i == 2 {
                        txt(
                            u,
                            rect(x + 16., rr(i).top(), 124., 24.),
                            "MP3 encoding",
                            DIM,
                        );
                    }
                    picker(u, rr(i), &mut o.vbr, &[false, true], |v| {
                        if v {
                            "Variable (VBR)".into()
                        } else {
                            "Constant (CBR)".into()
                        }
                    });
                    txt(
                        u,
                        rect(x + 16., rr(i + 1).top(), 124., 24.),
                        if o.vbr { "Quality" } else { "Bitrate" },
                        DIM,
                    );
                    if o.vbr {
                        picker(
                            u,
                            rr(i + 1),
                            &mut o.quality,
                            &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9],
                            |v| format!("Q{v}  ·  0 best"),
                        );
                    } else {
                        picker(
                            u,
                            rr(i + 1),
                            &mut o.kbps,
                            &[64, 96, 128, 160, 192, 224, 256, 320],
                            |v| format!("{v} kbps"),
                        );
                    }
                }
            }
            let (accept, dismiss) = pair(u, r, "OK");
            cancel |= dismiss;
            if cancel || accept {
                if cancel && let Some(v) = d.old.take() {
                    *o = v;
                }
                d.dialog.clear();
            }
        }
        if close {
            self.popup.clear();
            d.overwrite = false;
        } else if run && let Err(e) = self.export() {
            self.status = format!("{e:#}");
            self.report = self.status.clone();
            self.popup = "Operation failed".into();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn os_order_reverses_without_moving_the_group() {
        for count in 1..=5 {
            let row = Actions { count, width: 80. };
            let frame = rect(100., 120., 520., 136.);
            for i in 0..count {
                let windows = row.on_platform(frame, i, false);
                let mac = row.on_platform(frame, count - 1 - i, true);
                assert_eq!(windows, mac);
                assert_eq!(windows.size(), vec2(80., 24.));
                assert_eq!(windows.bottom(), frame.bottom() - 16.);
                if i == 0 {
                    assert!(windows.left() >= frame.left() + 16.);
                } else {
                    assert_eq!(windows.left() - row.on_platform(frame, i - 1, false).right(), 10.);
                }
            }
            assert_eq!(row.on_platform(frame, 0, true).right(), frame.right() - 16.);
            let indices = |mac| (0..count).map(|i| visual_index(i, count, mac)).collect::<Vec<_>>();
            assert_eq!(indices(false), (0..count).collect::<Vec<_>>());
            assert_eq!(indices(true), (0..count).rev().collect::<Vec<_>>());
            for mac in [false, true] {
                for i in 0..count {
                    assert_eq!(visual_index(visual_index(i, count, mac), count, mac), i);
                }
            }
        }
    }
}
