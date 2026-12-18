use crate::{app::*, audio::*, doc::*};
use eframe::egui::*;
use std::sync::atomic::Ordering;
use std::time::Duration;
mod about_panel;
mod updates;
mod actions;
mod analysis;
mod bottom;
const TITLE_HEIGHT: f32 = if cfg!(target_os = "macos") { 0. } else { 28. };
const CONTENT_TOP: f32 = TITLE_HEIGHT + 64.;
mod chrome;
mod tables;
use tables::*;
mod docks;
mod editor;
mod export;
mod layout;
mod options;
mod processing;
mod ruler;
mod session;
mod side;
#[cfg(any(target_os = "macos", test))]
mod sidechain;
mod skin;
pub use layout::Desk;
pub use options::{Options, Workspace};
pub(crate) use ruler::Scale;
pub(crate) use session::Closing;
use skin::*;
const BASE: Color32 = Color32::from_rgb(20, 21, 22);
const INK: Color32 = Color32::from_rgb(198, 207, 202);
const QUIET: Color32 = Color32::from_rgb(127, 137, 131);
const FIELD: Color32 = Color32::from_rgb(26, 28, 29);
const RAISED: Color32 = Color32::from_rgb(42, 45, 46);
const WAVE: Color32 = Color32::from_rgb(89, 207, 171);
const BG: Color32 = Color32::from_rgb(18, 20, 21);
const PANEL: Color32 = Color32::from_rgb(34, 36, 37);
const M: Color32 = Color32::from_rgb(157, 244, 201);
const DIM: Color32 = Color32::from_rgb(148, 159, 153);
const WAVE_GRID: Color32 = Color32::from_rgb(32, 66, 53);
const GRID: Color32 = Color32::from_rgb(52, 56, 57);
const SEL: Color32 = Color32::from_rgb(222, 233, 228);
const DARK: Color32 = Color32::from_rgb(40, 80, 68);
const RED: Color32 = Color32::from_rgb(222, 71, 74);
const YELLOW: Color32 = Color32::from_rgb(215, 189, 70);
fn time(i: usize, sr: u32) -> String {
    let ms = i as u64 * 1000 / sr as u64;
    format!("{:02}:{:02}.{:03}", ms / 60000, ms / 1000 % 60, ms % 1000)
}
fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(pos2(x, y), vec2(w, h))
}
fn btn(ui: &mut Ui, t: &str, c: &str, cmd: &mut String) {
    if ui.add(primary_widget(t)).on_hover_text(c).clicked() {
        *cmd = c.into();
    }
}
fn zoom(d: &mut Doc, f: f32, p: f32) {
    let n = d.snap.a.len();
    let [l, r] = d.view;
    let size = (((r - l) as f64 * f as f64).round() as usize).clamp(1, n);
    let start =
        ((l as f64 + ((r - l) as f64 - size as f64) * p as f64).round() as usize).min(n - size);
    d.view = [start, start + size];
}
const MENUS: &[(&str, &[&str])] = &[
    (
        "File",
        &[
            "New Audio File",
            "Open",
            "Open recent",
            "Close",
            "Close all",
            "Save",
            "Save as",
            "Save selection as",
            "Save all",
            "Batch export",
            "Export",
            "Metadata",
            "Recover",
            "Exit",
        ],
    ),
    (
        "Edit",
        &[
            "Undo",
            "Redo",
            "Enable all channels",
            "Cut",
            "Copy",
            "Copy to new",
            "Paste",
            "Delete",
            "Crop",
            "Select all",
            "Clear selection",
            "Split",
            "Insert silence",
            "Add marker",
            "Rename marker",
            "Delete marker",
            "Previous marker",
            "Next marker",
            "Adjust Selection Inward",
            "Adjust Selection Outward",
            "Adjust Left Side to Left",
            "Adjust Left Side to Right",
            "Adjust Right Side to Left",
            "Adjust Right Side to Right",
            "Snap",
            "Batch process",
            "Convert sample type",
            "Shortcuts",
            "Preferences",
        ],
    ),
    (
        "Effects",
        &[
            "Effects rack",
            "Invert",
            "Reverse",
            "Silence",
            "Generate Tones",
            "Match Loudness",
            "Gain",
            "Normalize peak",
            "Fade in",
            "Fade out",
            "Remove DC",
            "Match",
            "Add Gain",
            "Rack presets",
            "Preview",
            "Apply",
            "Plug-in manager",
        ],
    ),
    (
        "View",
        &[
            "Fit",
            "Zoom in",
            "Zoom out",
            "Zoom in at In Point",
            "Zoom in at Out Point",
            "Zoom selection",
            "All document tabs",
            "Levels",
            "Selection / View",
            "Left panels",
            "Right panels",
            "Commands",
        ],
    ),
    (
        "Window",
        &[
            "Workspaces",
            "Save workspace",
            "Reset workspace",
            "Analyze",
            "Batch process",
            "Diagnostics panel",
            "Maximize editor",
            "Effects rack",
            "Files",
            "Frequency analysis",
            "History",
            "Levels",
            "Markers",
            "Match Loudness",
            "Loudness queue",
            "Metadata",
            "Properties",
            "Selection / View",
            "Scan queue",
            "Group rack and batch",
        ],
    ),
    ("Help", &["Shortcuts", "Report an Issue", "Check for Updates…", "Support Development", "About Menta"]),
];
impl App {
    fn add_take(&mut self, name: String, a: Audio) {
        let mut d = Doc::new(name.into(), a);
        d.dirty = true;
        self.docs.push(d);
        self.switch(self.docs.len() - 1);
        self.changed();
    }
    fn windows(&mut self, ctx: &Context, cmd: &mut String) {
        if self.popup.is_empty() {
            return;
        }
        let title = self.popup.clone();
        let mut close = false;
        Window::new(&title)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .frame(
                Frame::window(&ctx.global_style())
                    .fill(PANEL)
                    .inner_margin(Margin {
                        top: 52,
                        ..Margin::same(16)
                    })
                    .corner_radius(4)
                    .stroke((1., GRID)),
            )
            .fade_in(false)
            .title_bar(false)
            .collapsible(false)
            .resizable(true)
            .default_width(if title == "Plug-in manager" {
                720.
            } else {
                380.
            })
            .show(ctx, |u| {
                u.add_enabled_ui(self.job.is_none(), |u| match title.as_str() {
                    "Check for Updates" => {
                        u.label(format!("Installed version {}", env!("MENTA_VERSION")));
                        if let Some(rx) = &self.desk.update_check {
                            use std::sync::mpsc::TryRecvError;
                            match rx.try_recv() {
                                Ok(msg) => { self.desk.update_status = msg; self.desk.update_check = None; }
                                Err(TryRecvError::Empty) => ctx.request_repaint_after(Duration::from_millis(100)),
                                Err(_) => { self.desk.update_status = "Could not check for updates.".into(); self.desk.update_check = None; }
                            }
                        }
                        u.label(&self.desk.update_status);
                        u.hyperlink_to("View releases", updates::RELEASES);
                        close = export::form_single(u, "Close", true);
                    }
                    "Delivery report" => {
                        ScrollArea::vertical().max_height(420.).show(u, |u| {
                            u.monospace(&self.report);
                        });
                        close = export::form_single(u, "OK", true);
                    }
                    "Gain" | "Normalize peak" | "Insert silence" => {
                        let sec = title == "Insert silence";
                        if sec {
                            u.label("Duration");
                            u.add(
                                DragValue::new(&mut self.value)
                                    .speed(0.01)
                                    .range(0.00001..=600.)
                                    .fixed_decimals(5)
                                    .suffix(" s"),
                            );
                            for (i, t) in ["At cursor", "At beginning", "At end"].iter().enumerate()
                            {
                                u.radio_value(&mut self.desk.insert_place, i, *t);
                            }
                        } else {
                            u.horizontal(|u| {
                                u.radio_value(&mut self.desk.percent, false, "Decibels");
                                u.radio_value(&mut self.desk.percent, true, "Percent");
                            });
                            if self.desk.percent {
                                let mut v = 100. * amp(self.value);
                                if u.add(DragValue::new(&mut v).range(0.0001..=25000.).suffix(" %"))
                                    .changed()
                                {
                                    self.value = db(v / 100.);
                                }
                            } else {
                                u.add(
                                    DragValue::new(&mut self.value)
                                        .speed(0.1)
                                        .range(-120.0..=48.)
                                        .suffix(" dB"),
                                );
                            }
                            if let Some(d) = self.docs.get(self.idx)
                                && d.snap.a.ch == 2
                            {
                                u.horizontal(|u| {
                                    for (mask, t) in [
                                        ([true, true], "Stereo"),
                                        ([true, false], "Left"),
                                        ([false, true], "Right"),
                                    ] {
                                        u.radio_value(&mut self.desk.edit_mask, mask, t);
                                    }
                                });
                            }
                        }
                        u.separator();
                        let (ok, cancel) = export::form_pair(u, "Apply", true, true);
                        close |= cancel;
                        if ok {
                            if !sec {
                                self.docs[self.idx].mask = self.desk.edit_mask;
                            }
                            *cmd = if sec {
                                ["Do Insert silence", "Do At start", "Do At end"]
                                    [self.desk.insert_place]
                                    .into()
                            } else {
                                format!("Do {title}")
                            };
                        }
                    }
                    "Diagnostics" => {
                        if let Some(s) = self.docs[self.idx].stats {
                            for (k, v) in [
                                ("Integrated", format!("{:.2} LUFS", s.lufs)),
                                ("True peak", format!("{:.2} dBTP", db(s.tp))),
                                ("Sample peak", format!("{:.2} dBFS", db(s.peak))),
                                ("RMS", format!("{:.2} dBFS", db(s.rms))),
                                ("Clipped samples", s.clips.to_string()),
                                ("DC offset", format!("{:.5} / {:.5}", s.dc[0], s.dc[1])),
                            ] {
                                u.horizontal(|u| {
                                    u.label(k);
                                    u.colored_label(M, v);
                                });
                            }
                            btn(u, "Remove DC", "Remove DC", cmd);
                        } else {
                            u.label(&self.status);
                        }
                    }
                    "Metadata" => {
                        let d = &mut self.docs[self.idx];
                        let tags = &mut self.desk.tags;
                        for key in [
                            "title",
                            "artist",
                            "album",
                            "genre",
                            "date",
                            "track",
                            "comment",
                            "copyright",
                            "composer",
                        ] {
                            if !tags.iter().any(|t| t.0 == key) {
                                tags.push((key.into(), String::new()));
                            }
                        }
                        ScrollArea::vertical().max_height(400.).show(u, |u| {
                            Grid::new("tags").show(u, |u| {
                                for (k, v) in tags.iter_mut() {
                                    u.label(&*k);
                                    u.add(singleline(v));
                                    u.end_row();
                                }
                            });
                        });
                        let mut applied = false;
                        let (ok, cancel) = export::form_pair(u, "Apply metadata", true, true);
                        close |= cancel;
                        if ok {
                            tags.retain(|t| !t.1.is_empty());
                            let mut s = d.snap.clone();
                            s.a.tags = tags.clone();
                            d.change(s);
                            close = true;
                            applied = true;
                        }

                        if applied {
                            self.changed();
                        }
                    }
                    "Save Favorite" => {
                        u.label("Name");
                        let response = u.add_sized([u.available_width(),28.],singleline(&mut self.name));
                        if response.gained_focus() || !u.memory(|m| m.has_focus(response.id)) {
                            response.request_focus();
                        }
                        let name = self.name.trim().to_owned();
                        let valid = !name.is_empty()
                            && !self.prefs.actions.contains_key(&name)
                            && !self.prefs.recordings.contains_key(&name)
                            && !self.prefs.fx_favorites.contains_key(&name);
                        if !valid && !name.is_empty() {
                            u.colored_label(RED, "Name already in use");
                        }
                        let (ok, cancel) = export::form_pair(u, "Save", valid, true);
                        close |= cancel;
                        if (ok
                            || u.input(|i| i.key_pressed(Key::Enter)))
                            && valid
                            && let Some(fx) = self.pending_favorite.take()
                        {
                            self.prefs.fx_favorites.insert(name.clone(), fx);
                            self.action = name;
                            close = true;
                        }
                    }
                    "Save favorite" => {
                        u.label("Favorite name");
                        let field = u.add_sized([u.available_width(), 28.], singleline(&mut self.name));
                        if !u.memory(|m| m.has_focus(field.id)) {
                            field.request_focus();
                        }
                        u.add_space(6.);
                        u.colored_label(DIM, "Recorded steps");
                        ScrollArea::vertical().max_height(210.).show(u, |u| {
                            for (i, step) in self.take.iter().enumerate() {
                                let text = match step {
                                    FavoriteStep::Edit(op, v, _) if OPS[..2].contains(&op.as_str()) => {
                                        format!("{op} {v:+.2} dB")
                                    }
                                    FavoriteStep::Edit(op, v, _) if OPS[2..5].contains(&op.as_str()) => {
                                        format!("{op} {v:.2} s")
                                    }
                                    FavoriteStep::Edit(op, ..) => op.clone(),
                                    FavoriteStep::Whole => "Entire file".into(),
                                    FavoriteStep::Selection(l, r) => format!("Select {l:.3}–{r:.3} s"),
                                    FavoriteStep::Cursor(t) => format!("Cursor {t:.3} s"),
                                    FavoriteStep::Rack(..) => "Apply Effects Rack".into(),
                                    FavoriteStep::Edge(s, out, ..) => {
                                        format!("Fade {} {s:.2} s", if *out { "out" } else { "in" })
                                    }
                                };
                                let r = u.allocate_space(vec2(u.available_width(), 22.)).1;
                                block(u, r, FIELD);
                                txt(
                                    u,
                                    rect(r.left() + 8., r.top(), 26., 22.),
                                    (i + 1).to_string(),
                                    DIM,
                                );
                                txt(u, r.with_min_x(r.left() + 35.), text, INK);
                            }
                        });
                        let name = self.name.trim().to_owned();
                        let taken = self.prefs.favorites().any(|k| *k == name);
                        if taken {
                            u.colored_label(RED, "Name already in use");
                        }
                        let valid = !taken && !name.is_empty() && !self.take.is_empty();
                        let (save, cancel) = export::form_pair(u, "Save", valid, true);
                        if cancel {
                            self.take.clear();
                            close = true;
                        } else if valid && (save || u.input(|i| i.key_pressed(Key::Enter))) {
                            self.prefs
                                .recordings
                                .insert(name.clone(), std::mem::take(&mut self.take));
                            self.action = name;
                            close = true;
                        }
                    }
                    "Favorites" => {
                        u.add(singleline(&mut self.name));
                        u.menu_button("+ Add step", |u| {
                            for t in OPS {
                                if u.button(t).clicked() {
                                    self.steps
                                        .push((t.into(), if t.contains("At ") { 1.5 } else { 0. }));
                                    u.close();
                                }
                            }
                        });
                        let mut del = None;
                        for (i, (op, v)) in self.steps.iter_mut().enumerate() {
                            u.horizontal(|u| {
                                u.label(&*op);
                                if OPS[..5].contains(&op.as_str()) {
                                    u.add(DragValue::new(v).speed(0.1).suffix(
                                        if OPS[..2].contains(&op.as_str()) {
                                            " dB"
                                        } else {
                                            " s"
                                        },
                                    ));
                                }
                                if u.button("×").clicked() {
                                    del = Some(i)
                                }
                            });
                        }
                        if let Some(i) = del {
                            self.steps.remove(i);
                        }
                        if u.add_enabled(
                            !self.name.trim().is_empty()
                                && !self.prefs.recordings.contains_key(&self.name)
                                && !self.prefs.fx_favorites.contains_key(&self.name)
                                && !self.steps.is_empty(),
                            primary_widget("Save favorite"),
                        )
                        .clicked()
                        {
                            self.prefs
                                .actions
                                .insert(self.name.clone(), self.steps.clone());
                            self.action = self.name.clone();
                            close = true;
                        }
                        let mut removed = None;
                        for k in self.prefs.fx_favorites.keys().chain(self.prefs.recordings.keys()) {
                            u.horizontal(|u| {
                                u.label(k);
                                if u.button("Remove").clicked() {
                                    removed = Some(k.clone());
                                }
                            });
                        }
                        if let Some(k) = removed {
                            self.prefs.recordings.remove(&k);
                            self.prefs.fx_favorites.remove(&k);
                            if self.action == k {
                                self.action.clear();
                            }
                            if self.desk.batch_recipe == k {self.desk.batch_recipe.clear();}
                            if self.recipe == k {
                                self.recipe.clear();
                            }
                        }
                        for (k, v) in &self.prefs.actions {
                            if u.button(k).clicked() {
                                self.steps = v.clone();
                                self.name = k.clone();
                            }
                        }
                    }
                    "Shortcuts" => {
                        u.label(if cfg!(target_os = "macos") {
                            "Cmd, Option, Shift + key. Leave empty to unbind."
                        } else {
                            "Ctrl, Alt, Shift + key. Leave empty to unbind."
                        });
                        if u.button("Restore defaults").clicked() {
                            self.prefs.keys = Prefs::default().keys;
                        }
                        ScrollArea::vertical().max_height(455.).show(u, |u| {
                            Grid::new("keys").show(u, |u| {
                                for (k, v) in &mut self.prefs.keys {
                                    u.label(k);
                                    let mut display = shortcut_label(v);
                                    if u.add(singleline(&mut display)).changed() {
                                        *v = display.replace("Cmd+", "Ctrl+").replace("Option+", "Alt+");
                                    }
                                    u.end_row();
                                }
                            });
                        });
                    }
                    "Rack presets" => {
                        u.label("Preset name");
                        u.add_sized([u.available_width(),28.],singleline(&mut self.name));
                        let valid=!self.name.trim().is_empty() && !matches!(self.name.trim(),"(Default)"|"(Last Applied Rack)") && !self.prefs.racks.contains_key(self.name.trim());
                        if !valid && !self.name.trim().is_empty(){u.colored_label(RED,"Name already in use");}
                        let (ok,cancel)=export::form_pair(u,"Save",valid,true);
                        close=cancel;
                        if ok {
                            self.name = self.name.trim().to_string();
                            close = true;
                            self.prefs
                                .racks
                                .insert(self.name.clone(), self.prefs.rack.clone());
                            self.desk.rack_name = self.name.clone();
                            if self.desk.star {
                                self.prefs.favorite_racks.insert(self.name.clone());
                            }
                        }
                    }
                    _ => close = self.extra_dialog(u, &title),
                });
                let body = u.min_rect();
                let bar = rect(body.left() - 16., body.top() - 52., body.width() + 32., 36.);
                u.set_clip_rect(u.clip_rect().union(bar).intersect(ctx.content_rect()));
                close |= export::title_bar(
                    u,
                    bar,
                    if title=="Save favorite" {"Save Favorite"} else if title=="Rack presets" {if self.desk.star {"Save Rack Favorite"}else{"Save Rack Preset"}} else if title == "Record Audio File" {
                        "New Audio File"
                    } else {
                        &title
                    },
                );
            });
        if close {
            if title == "Save Favorite" {
                self.pending_favorite = None;
            }
            self.desk.overwrite = false;
            self.popup.clear();
            if let Err(e) = self.persist() {
                self.status = e.to_string();
            }
        }
    }
}

fn shortcut_label(value: &str) -> String {
    if cfg!(target_os = "macos") {
        value.replace("Ctrl+", "Cmd+").replace("Alt+", "Option+")
    } else {
        value.to_owned()
    }
}

impl eframe::App for App {
    #[cfg(target_os = "macos")]
    fn raw_input_hook(&mut self, _: &Context, input: &mut RawInput) {
        for event in &mut input.events {
            match event {
                Event::PointerButton { button, pressed, modifiers, .. } if *button == PointerButton::Primary => {
                    if *pressed { self.desk.control_click = modifiers.ctrl; }
                    if self.desk.control_click { *button = PointerButton::Secondary; }
                    if !*pressed { self.desk.control_click = false; }
                }
                Event::WindowFocused(false) => self.desk.control_click = false,
                _ => {}
            }
        }
    }

    fn ui(&mut self, u: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = u.ctx().clone();
        if let Some(p) = &self.audition {
            if !self.desk.files_visible
                || self.desk.no_files
                || self.desk.full_editor
                || self.player.is_some()
                || p.cursor.load(Ordering::Relaxed) >= p.end
            {
                self.audition = None;
            } else {
                ctx.request_repaint_after(Duration::from_millis(30));
            }
        }
        let size = u.max_rect().size() * ctx.zoom_factor();
        let scale = self
            .prefs
            .options
            .scale
            .min((size.x / 1060.).min(size.y / 720.))
            .clamp(0.6, 1.5);
        if (scale - ctx.zoom_factor()).abs() > 0.005 {
            ctx.set_zoom_factor(scale);
            if size.x / ctx.zoom_factor() < 1000. || size.y / ctx.zoom_factor() < 680. {
                ctx.request_repaint();
                return;
            }
        }
        self.poll_scan();
        if self.desk.scanning.is_some() {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        if self.host.slots.values().any(|s| s.open || s.reopen) {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        #[cfg(windows)]
        {
            self.host.dialog_active =
                matches!(self.popup.as_str(), "Save Favorite");
            match self.host.editor_actions(
                &mut self.prefs.rack,
                self.popup.is_empty() && self.job.is_none(),
            ) {
                Ok(Some((name, fx))) => {
                    self.name = name;
                    self.pending_favorite = Some(fx);
                    self.popup = "Save Favorite".into();
                    self.host.dialog_active = true;
                    ctx.send_viewport_cmd(ViewportCommand::Focus);
                }
                Ok(None) => {}
                Err(err) => {
                    self.status = err.to_string();
                }
            }
        }
        #[cfg(any(target_os = "macos", test))]
        if cfg!(target_os = "macos") && self.popup.is_empty() && self.job.is_none()
            && let Err(error) = self.mac_editor_controls(&ctx)
        {
            self.status = error.to_string();
        }
        if let Some(t) = self.host.level_changed {
            self.preview = None;
            let delay = Duration::from_millis(300);
            if t.elapsed() >= delay {
                self.host.route_changed = true;
            } else {
                ctx.request_repaint_after(delay.saturating_sub(t.elapsed()));
            }
        }
        if self.host.route_changed {
            self.host.level_changed = None;
            self.host.route_changed = false;
            self.preview = None;
            if let Err(e) = self.persist() {
                self.status = e.to_string();
            }
        }
        if crate::rack::sidechain::prune(&mut self.prefs.rack) {
            self.status =
                "Invalid raw sidechain settings cleared".into();
            self.preview = None;
        }
        if let Err(e) = self.monitor().and_then(|_| self.poll()) {
            if self.closing.is_none() {
                self.host.slots.clear();
            }
            self.player = None;
            self.report = format!("{e:#}");
            self.status = self.report.clone();
            self.popup = "Operation failed".into();
            self.failed_close();
        }
        if self.offer_recovery && self.job.is_none() && self.popup.is_empty() {
            self.offer_recovery = false;
            self.popup = "Recover session".into();
            self.prompt_focus = 0;
        }
        let native_close = ctx.input(|i| i.viewport().close_requested()) && !self.quit;
        if native_close {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            if self.job.is_some() && self.closing.is_none() {
                self.exit_pending = true;
                self.popup = "Wait for task".into();
                self.prompt_focus = 0;
            } else if self.popup.is_empty() && self.desk.capture.is_none() {
                self.begin_close(true, true);
            }
        }
        if self.exit_pending && self.job.is_none() {
            self.exit_pending = false;
            if self.popup == "Wait for task" {
                self.popup.clear();
            }
            if self.popup.is_empty() {
                self.begin_close(true, true);
            }
        }
        if !native_close && let Err(e) = self.advance_close(&ctx) {
            self.report = format!("{e:#}");
            self.failed_close();
        }
        if self.quit {
            return;
        }
        for doc in &mut self.docs {
            if let Some(error) = doc.backup.as_ref().and_then(|b| b.error()) {
                doc.protected = None;
                self.recovery_due = Some(std::time::Instant::now());
                self.status = error;
            }
        }
        if !self.prefs.options.recovery {
            self.recovery_due = None;
        } else if self.recovery_due.is_none()
            && self
                .docs
                .iter()
                .any(|d| d.dirty && d.protected != Some(d.revision))
        {
            self.recovery_due = Some(std::time::Instant::now());
        }
        if let Some(t) = self.recovery_due
            && t.elapsed() > Duration::from_secs(self.prefs.options.delay)
            && self.job.is_none()
        {
            self.recovery_due = None;
            self.journal.reset();
            for d in &mut self.docs {
                if d.dirty
                    && let Err(e) = d.backup_audio()
                {
                    self.status = format!("Recovery failed: {e}");
                }
            }
        }
        if !self.quit
            && self.job.is_none()
            && self.closing.is_none()
            && let Err(e) = self.checkpoint(false)
        {
            self.status = format!("Session backup failed: {e}");
        }
        if self.journal.enabled && !self.docs.is_empty() && self.prefs.options.recovery {
            let busy = self.journal.busy()
                || self
                    .docs
                    .iter()
                    .any(|d| d.backup.as_ref().is_some_and(|b| b.busy()));
            ctx.request_repaint_after(Duration::from_millis(if busy { 150 } else { 3000 }));
        }
        let mut cmd = String::new();
        if self.desk.capture.is_some() {
            ctx.request_repaint_after(Duration::from_millis(33));
            self.desktop(u, &mut cmd);
            self.capture_command(
                &cmd,
                native_close,
                ctx.input(|i| i.key_pressed(Key::Escape) || i.key_pressed(Key::Space)),
            );
            return;
        }
        if ctx.input(|i| {
            i.modifiers.command && !i.modifiers.shift && !i.modifiers.alt && i.key_pressed(Key::K)
        }) && self.popup.is_empty()
        {
            cmd = "Commands".into();
        }
        if self.exit_pending && ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.exit_pending = false;
            self.popup.clear();
        }
        if self.job.is_none() {
            let paths: Vec<_> = ctx.input(|i| {
                i.raw
                    .dropped_files
                    .iter()
                    .filter_map(|v| v.path.clone())
                    .collect()
            });
            if !paths.is_empty() && self.popup.is_empty() {
                let target = ctx.input(|i| i.pointer.latest_pos()).and_then(|pt| {
                    self.desk
                        .drop_zones
                        .iter()
                        .find(|(r, _)| r.contains(pt))
                        .map(|(_, q)| *q)
                });
                self.load_into(paths, true, target);
            }
            if self.job.is_none() && self.popup.is_empty() && !ctx.egui_wants_keyboard_input() {
                ctx.input(|i| {
                    for (k, v) in &self.prefs.keys {
                        let ctrl = v.contains("Ctrl+");
                        if ctrl == i.modifiers.command
                            && i.modifiers.shift == v.contains("Shift+")
                            && i.modifiers.alt == v.contains("Alt+")
                            && let Some(key) = Key::from_name(v.rsplit('+').next().unwrap_or(""))
                            && self.command_available(k)
                            && i.key_pressed(key)
                        {
                            cmd = k.clone();
                        }
                    }
                });
            }
            if ctx.input(|i| i.key_pressed(Key::Escape)) {
                if self.closing.is_some() {
                    self.cancel_close();
                } else if self.popup == "Delete recovery" {
                    self.popup = "Recover session".into();
                } else if !self.desk.dialog.is_empty() {
                    self.desk.dialog.clear();
                    if let Some(v) = self.desk.old.take() {
                        self.prefs.export = v;
                    }
                } else {
                    self.popup.clear();
                    self.desk.overwrite = false;
                }
                self.player = None;
                self.audition = None;
            }
        }
        if let Some(p) = &mut self.player {
            p.meters = p.controls.meters();
        }
        if self.popup != "Rack presets" {
            self.desk.star = false;
        }
        self.desktop(u, &mut cmd);
        if !self.popup.is_empty() && !matches!(self.popup.as_str(), "Export")
        {
            block(u, u.max_rect(), Color32::from_black_alpha(110));
        }

        if self.popup == "About Menta" {
            self.about(u);
        } else if self.popup == "Export" {
            self.delivery(u);
        } else if matches!(
            self.popup.as_str(),
            "Save before closing"
                | "Recover session"
                | "Delete recovery"
                | "Wait for task"
                | "Close failed"
        ) {
            self.session_prompt(u);
        } else if matches!(
            self.popup.as_str(),
            "Operation failed"
                | "History storage"
                | "Clear history?"
                | "Save modified WAV files?"
                | "Replace original?"
                | "Delete rack preset?"
                | "Clear rack?"
        ) {
            self.message(u, &mut cmd);
        } else if self.popup == "Preferences" {
            self.preferences(u);
        } else {
            self.windows(&ctx, &mut cmd);
        }
        if !cmd.is_empty() {
            self.dispatch(&cmd);
        }
        if self.popup != "Wait for task" {
            self.processing_overlay(u);
        }
        if self.closing.as_ref().is_some_and(|plan| !plan.deciding) && self.job.is_none() {
            ctx.request_repaint();
        }
        if self.job.is_some() || self.player.is_some() || self.recovery_due.is_some() {
            ctx.request_repaint_after(Duration::from_millis(if self.player.is_some() {
                16
            } else {
                80
            }));
        }
    }
}
pub fn start() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_icon(IconData {
                rgba: include_bytes!(concat!(env!("OUT_DIR"), "/mark.rgba")).to_vec(),
                width: 128,
                height: 128,
            })
            .with_decorations(cfg!(target_os = "macos"))
            .with_title_shown(!cfg!(target_os = "macos"))
            .with_inner_size(
                if std::env::var_os("EFRAME_SCREENSHOT_TO").is_some()
                    && std::env::var_os("MENTA_COMPACT").is_some()
                {
                    [1060., 720.]
                } else {
                    [1600., 960.]
                },
            )
            .with_min_inner_size([1060., 720.])
            .with_drag_and_drop(true),
        ..Default::default()
    };
    eframe::run_native(
        "Menta",
        options,
        Box::new(|cc| {
            setup(&cc.egui_ctx);
            cc.egui_ctx.global_style_mut(|s| {
                s.visuals = Visuals::dark();
                s.visuals.disabled_alpha = 0.55;
                for k in [TextStyle::Body, TextStyle::Button, TextStyle::Monospace] {
                    s.text_styles.get_mut(&k).unwrap().size = 11.;
                }
                s.visuals.widgets.inactive.bg_fill = FIELD;
                s.visuals.widgets.inactive.weak_bg_fill = RAISED;
                s.visuals.widgets.inactive.bg_stroke = Stroke::new(1_f32, GRID);
                s.visuals.widgets.hovered.bg_fill = GRID;
                s.visuals.widgets.noninteractive.bg_stroke = Stroke::new(1_f32, GRID);

                s.visuals.panel_fill = BG;
                s.visuals.window_fill = PANEL;
                s.visuals.window_highlight_topmost = false;
                s.visuals.selection.bg_fill = DARK;
                s.visuals.selection.stroke = Stroke::new(1_f32, M);
                s.visuals.override_text_color = Some(INK);

                s.visuals.extreme_bg_color = BG;
                s.spacing.item_spacing = vec2(6., 4.);
                s.spacing.button_padding = vec2(7., 3.);
            });
            let mut prefs = std::fs::read(home().join("prefs.json"))
                .ok()
                .and_then(|v| serde_json::from_slice::<Prefs>(&v).ok())
                .unwrap_or_default();
            prefs.options.cache.install();
            crate::pcm::set_ram_limit(prefs.options.ram_limit_mib);
            for (k, v) in Prefs::default().keys {
                let conflict = prefs.keys.values().any(|s| *s == v);
                prefs
                    .keys
                    .entry(k)
                    .or_insert(if conflict { String::new() } else { v });
            }
            let mut app = App {
                action: String::new(),
                prefs,
                zoom: 1.,
                ..Default::default()
            };
            if let Some(layout) = app.prefs.layout.clone() {
                app.restore(layout);
            }
            if std::env::var_os("EFRAME_SCREENSHOT_TO").is_none() {
                app.journal.enabled = true;
                app.recoverable = crate::journal::Group::discover(&home());
                app.offer_recovery = !app.recoverable.is_empty();
                app.scan_effects(false);
            }
            let paths: Vec<_> = std::env::args_os()
                .skip(1)
                .map(std::path::PathBuf::from)
                .collect();
            if !paths.is_empty() {
                if std::env::var_os("EFRAME_SCREENSHOT_TO").is_some() {
                    for p in paths {
                        if let Ok(a) = Audio::read(&p) {
                            app.docs.push(Doc::new(p, a));
                        }
                    }
                } else {
                    app.open(paths);
                }
            }
            if let Some((name, _)) = app
                .prefs
                .racks
                .iter()
                .find(|(_, fx)| **fx == app.prefs.rack)
            {
                app.desk.rack_name = name.clone();
            }
            Ok(Box::new(app))
        }),
    )
}

#[cfg(test)]
mod checks;

impl App {
    fn capture_command(&mut self, cmd: &str, native_close: bool, stop: bool) {
        let c = self.desk.capture.as_ref().unwrap();
        let failed = c.failed.load(Ordering::Acquire);
        if cmd == "Pause" {
            c.paused.fetch_xor(true, Ordering::Relaxed);
        }
        if failed || native_close || cmd == "Stop" || c.frames() == c.limit() || stop {
            let mut a = self.desk.capture.take().unwrap().finish();
            let record_at = self.desk.record_at.take();
            if a.len() > 0 {
                let d = &self.desk;
                let opt = Export {
                    rate: d.new_rate,
                    channels: d.new_channels,
                    bits: if d.record_bits == 32 {
                        33
                    } else {
                        d.record_bits
                    },
                    source: false,
                    ..Default::default()
                };
                let raw = a.clone();
                a = raw.converted(opt).unwrap_or_else(|e| {
                    self.report = e.to_string();
                    self.popup = "Operation failed".into();
                    a
                });
                let n = a.len();
                if let Some(at)=record_at && let Some(doc)=self.docs.get_mut(self.idx) {
                    let mut snap=doc.snap.clone();
                    let ch=snap.a.ch;
                    let end=(at+n).min(snap.a.len());
                    if a.sr==snap.a.sr && a.ch==ch && let Ok(x)=snap.a.x.replace(at*ch..end*ch,&a.x){
                        snap.a.x=x;
                        let view = editor::take_view(doc.view, snap.a.len(), at + n);
                        doc.change(snap);
                        doc.pos = at + n;
                        doc.sel = [doc.pos; 2];
                        doc.view = view;
                        self.changed();
                    }else{self.add_take("Recovered take.wav".into(),a);}
                }else{
                self.add_take(
                    format!("{}.wav", self.name.trim().trim_end_matches(".wav")),
                    a,
                );
                self.docs[self.idx].sel = [0, n];
                self.docs[self.idx].pos = n;
                }
            }
            self.desk.focus = None;
            if native_close {
                self.exit_pending = true;
            }
            self.status = if failed {
                "Input disconnected"
            } else {
                "Stopped"
            }
            .into();
        }
    }
}
