use super::*;
impl App {
    pub(super) fn chrome(&mut self, u: &mut Ui, w: f32, cmd: &mut String) {
        block(u, rect(0., 0., w, TITLE_HEIGHT + 24.), PANEL);
        if !cfg!(target_os = "macos") {
            let title = self
                .docs
                .get(self.idx)
                .map(|d| format!("{} — Menta", d.name()))
                .unwrap_or_default();
            let p = u.painter();
            let texture = self.desk.brand.get_or_insert_with(|| {
                u.ctx().load_texture(
                    "Menta",
                    ColorImage::from_rgba_unmultiplied(
                        [128, 128],
                        include_bytes!(concat!(env!("OUT_DIR"), "/mark.rgba")),
                    ),
                    TextureOptions::LINEAR,
                )
            });
            p.image(
                texture.id(),
                rect(8., 6., 16., 16.),
                rect(0., 0., 1., 1.),
                Color32::WHITE,
            );
            text(
                u,
                rect(31., 0., 82., 28.),
                "Menta",
                Color32::WHITE,
                11.,
                Align2::LEFT_CENTER,
                2,
            );
            text(
                u,
                rect(140., 0., w - 280., 28.),
                title,
                Color32::WHITE,
                11.,
                Align2::CENTER_CENTER,
                0,
            );
            let maximized = u.input(|i| i.viewport().maximized.unwrap_or(false));
            let title = u.interact(
                rect(4., 3., w - 142., 25.),
                Id::new("drag-title"),
                Sense::click_and_drag(),
            );
            if title.double_clicked() {
                u.ctx()
                    .send_viewport_cmd(ViewportCommand::Maximized(!maximized));
            }
            if title.drag_started() {
                u.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
            }
            for (i, (name, action)) in [
                ("Minimize", ViewportCommand::Minimized(true)),
                (
                    if maximized { "Restore" } else { "Maximize" },
                    ViewportCommand::Maximized(!maximized),
                ),
                ("Close", ViewportCommand::Close),
            ]
            .into_iter()
            .enumerate()
            {
                let r = rect(w - 138. + i as f32 * 46., 0., 46., 28.);
                let res = hit(u, r);
                if res.hovered() {
                    block(u, r, if i == 2 { RED } else { GRID });
                }
                let c = r.center();
                let stroke = Stroke::new(1.1_f32, Color32::WHITE);
                let line = |x, y, x2, y2| {
                    u.painter()
                        .line_segment([c + vec2(x, y), c + vec2(x2, y2)], stroke)
                };
                match name {
                    "Minimize" => {
                        line(-5., 0., 5., 0.);
                    }
                    "Maximize" => {
                        u.painter().rect_stroke(
                            Rect::from_center_size(c, vec2(10., 10.)),
                            1.,
                            stroke,
                            StrokeKind::Inside,
                        );
                    }
                    "Restore" => {
                        line(-3., -5., 5., -5.);
                        line(5., -5., 5., 3.);
                        u.painter().rect_stroke(
                            Rect::from_center_size(c + vec2(-1., 1.), vec2(8., 8.)),
                            1.,
                            stroke,
                            StrokeKind::Inside,
                        );
                    }
                    _ => {
                        line(-5., -5., 5., 5.);
                        line(-5., 5., 5., -5.);
                    }
                }
                if res.clicked() {
                    if name == "Close" {
                        *cmd = "Exit".into();
                    } else {
                        u.ctx().send_viewport_cmd(action);
                    }
                }
            }
        }
        block(u, rect(0., CONTENT_TOP - 5., w, 1.), GRID);
        let mut x = 12.;
        for (name, items) in MENUS {
            let width = u
                .painter()
                .layout_no_wrap(name.to_string(), FontId::proportional(12.), DIM)
                .size()
                .x
                .ceil()
                + 14.;
            let r = rect(x - 6., TITLE_HEIGHT, width, 24.);
            let res = hit(u, r);
            if res.hovered() {
                block(u, r, RAISED);
            }
            text(
                u,
                r.shrink2(vec2(6., 0.)),
                name,
                DIM,
                12.,
                Align2::LEFT_CENTER,
                0,
            );
            let popup = Popup::menu(&res);
            if res.hovered()
                && !res.clicked()
                && MENUS
                    .iter()
                    .any(|(label, _)| Popup::is_id_open(u.ctx(), Id::new(("main-menu", label))))
                && !Popup::is_id_open(u.ctx(), Id::new(("main-menu", name)))
            {
                Popup::open_id(u.ctx(), Id::new(("main-menu", name)));
            }
            popup.id(Id::new(("main-menu", name))).show(|p| {
                menu_style(p);
                let first_row = p.cursor().top();
                if *name == "View" {
                    ruler::time_menu(p, &mut self.desk, cmd, !self.docs.is_empty());
                    p.separator();
                }
                for &item in *items {
                    if *name == "Help" {
                        if matches!(item, "Report an Issue" | "Support Development") {
                            p.separator();
                        }
                        let label = if item == "Shortcuts" { "Keyboard Shortcuts" } else { item };
                        if p.button(label).clicked() {
                            match item {
                                "Report an Issue" => p.ctx().open_url(OpenUrl::new_tab("https://github.com/elarkitechto/material-dsp/issues/new?title=%5BMenta%5D%20")),
                                "Support Development" => p.ctx().open_url(OpenUrl::new_tab("https://ko-fi.com/genaroochoa")),
                                "Check for Updates…" => {
                                    self.desk.update_status = "Checking for updates…".into();
                                    self.desk.update_check = Some(updates::check());
                                    self.popup = "Check for Updates".into();
                                }
                                _ => *cmd = item.into(),
                            }
                            p.close();
                        }
                        continue;
                    }
                    if *name == "Edit" && item == "Snap" {
                        ruler::snapping(p, &mut self.desk);
                        continue;
                    }
                    if *name == "Edit" && (item.ends_with("marker") || item.starts_with("Adjust "))
                    {
                        let markers = item == "Add marker";
                        if markers || item == "Adjust Selection Inward" {
                            p.menu_button(
                                if markers { "Markers" } else { "Zero Crossings" },
                                |ui| {
                                    menu_style(ui);
                                    for &entry in *items {
                                        if !(if markers {
                                            entry.ends_with("marker")
                                        } else {
                                            entry.starts_with("Adjust ")
                                        }) {
                                            continue;
                                        }
                                        let mut button = Button::new(entry);
                                        if let Some(k) = self.prefs.keys.get(entry) {
                                            button = button.shortcut_text(shortcut_label(k));
                                        }
                                        if ui
                                            .add_enabled(self.command_available(entry), button)
                                            .clicked()
                                        {
                                            *cmd = entry.into();
                                            ui.close();
                                        }
                                    }
                                },
                            );
                        }
                        continue;
                    }
                    if item == "Generate Tones" {
                        p.menu_button("Generate", |ui| {
                            menu_style(ui);
                            if ui.button("Tones…").clicked() {
                                *cmd = item.into();
                                ui.close();
                            }
                            if ui
                                .add_enabled(
                                    self.command_available("Insert silence"),
                                    Button::new("Silence…"),
                                )
                                .clicked()
                            {
                                *cmd = "Insert silence".into();
                                ui.close();
                            }
                        });
                        continue;
                    }
                    if *name == "View" && item.starts_with("Zoom") {
                        continue;
                    }
                    if item == "Open recent" && !self.prefs.recent.is_empty() {
                        p.menu_button("Open recent", |ui| {
                            menu_style(ui);
                            let mut chosen = None;
                            for path in &self.prefs.recent {
                                if ui
                                    .button(
                                        path.file_name()
                                            .unwrap_or_default()
                                            .to_string_lossy()
                                            .as_ref(),
                                    )
                                    .on_hover_text(path.display().to_string())
                                    .clicked()
                                {
                                    chosen = Some(path.clone());
                                    ui.close();
                                }
                            }
                            if let Some(path) = chosen {
                                self.open(vec![path]);
                            }
                            if ui.button("Clear recent files").clicked() {
                                self.prefs.recent.clear();
                                ui.close();
                            }
                        });
                        continue;
                    }
                    if p.cursor().top() > first_row && matches!((*name, item),
                        ("File", "Close" | "Save" | "Batch export" | "Exit")
                        | ("Edit", "Cut" | "Select all" | "Insert silence" | "Batch process" | "Shortcuts")
                        | ("Effects", "Invert" | "Match Loudness" | "Add Gain" | "Plug-in manager")
                        | ("View", "All document tabs" | "Commands")
                        | ("Window", "Analyze" | "Scan queue")
                    ) {
                        p.separator();
                    }
                    let label = match item {
                        "Effects rack" if *name == "Effects" => "Show Effects Rack",
                        "Effects rack" => "Effects Rack",
                        "Plug-in manager" => "Plug-in Manager…",
                        "Batch process" => "Batch Process",
                        "Loudness queue" => "Match Loudness Queue",
                        "Frequency analysis" => "Frequency Analysis",
                        "Shortcuts" => "Keyboard Shortcuts…",
                        "Analyze" => "Amplitude Statistics",
                        "Fit" => "Zoom Out Full",
                        "Match" => "Match Loudness…",
                        "New Audio File" => "New Audio File…",
                        _ => item,
                    };
                    let mut button = Button::new(label);
                    if let Some(key) = self.prefs.keys.get(item).filter(|v| !v.is_empty()) {
                        button = button.shortcut_text(shortcut_label(key));
                    }
                    if p.add_enabled(self.command_available(item), button).clicked() {
                        *cmd = item.into();
                        p.close();
                    }
                }
            });
            x += width;
        }
        block(u, rect(0., TITLE_HEIGHT + 24., w, 36.), PANEL);
        for x in [100.,170.] {
            block(u, rect(x, TITLE_HEIGHT + 31., 1., 22.), GRID);
        }
        for (x,name) in [(8.,"New Audio File"),(38.,"Save"),(68.,"Export"),(108.,"Undo"),(138.,"Redo"),(178.,"Add marker")] {
            let disabled = !self.command_available(name);
            if disabled {
                glyph(
                    u.painter(),
                    pos2(x + 14., TITLE_HEIGHT + 42.),
                    name,
                    QUIET.gamma_multiply(0.62),
                );
                continue;
            }
            if icon(u,x,TITLE_HEIGHT+28.,name,false).clicked(){*cmd=name.into();}
        }
        let compact = w < 1040.;
        let x = if compact { w - 380. } else { w - 550. };
        if !compact {
            txt(
                u,
                rect(x - 60., TITLE_HEIGHT + 30., 58., 24.),
                "Favorites",
                QUIET,
            );
        }
        let recording = self.recording_favorite;
        let steps = self
            .take
            .iter()
            .filter(|s| {
                !matches!(
                    s,
                    FavoriteStep::Selection(..) | FavoriteStep::Cursor(..) | FavoriteStep::Whole
                )
            })
            .count();
        let count = if steps == 1 {
            "1 step".to_owned()
        } else {
            format!("{steps} steps")
        };
        let label = if recording {
            count.as_str()
        } else if self.action.is_empty() {
            if compact { "Favorites" } else { "Select…" }
        } else {
            &self.action
        };
        let res = button(u, rect(x, TITLE_HEIGHT + 30., 94., 24.), label, true);
        Popup::menu(&res).show(|p| {
            for key in self.prefs.favorites() {
                if p.selectable_label(self.action == *key, key).clicked() {
                    self.action = key.clone();
                    p.close();
                }
            }
            p.separator();
            for key in &self.prefs.favorite_racks {
                if let Some(rack) = self.prefs.racks.get(key)
                    && p.button(format!("Rack · {key}")).clicked()
                {
                    self.desk.rack_name = key.clone();
                    self.prefs.rack = rack.clone();
                    self.preview = None;
                    p.close();
                }
            }
            if p.button("Edit favorites…").clicked() {
                *cmd = "Favorites".into();
                p.close();
            }
            if !recording && !self.take.is_empty() && p.button("Save recording…").clicked() {
                self.popup = "Save favorite".into();
                p.close();
            }
        });
        if !recording && action_button(
            u,
            rect(x + 97., TITLE_HEIGHT + 30., 39., 24.),
            "Run",
            !recording && !self.action.is_empty() && self.command_available("Run"),
        ) {
            *cmd = "Run".into();
        }
        let r = if recording {
            rect(x + 97., TITLE_HEIGHT + 30., 66., 24.)
        } else {
            rect(x + 139., TITLE_HEIGHT + 30., 24., 24.)
        };
        let toggle = hit(u, r).on_hover_text(if recording {
            "Stop recording favorite"
        } else {
            "Record favorite"
        });
        fill(
            u,
            r,
            if toggle.hovered() || recording {
                RAISED
            } else {
                FIELD
            },
        );
        if recording {
            fill(u, r, if toggle.hovered() { RED } else { RED.gamma_multiply(0.28) });
            fill(u, Rect::from_center_size(r.left_center()+vec2(13.,0.), Vec2::splat(10.)), Color32::WHITE);
            txt(u,r.with_min_x(r.left()+22.),"Stop",Color32::WHITE);
        } else {
            u.painter()
                .circle_filled(r.center(), 5., if self.docs.is_empty() { QUIET } else { M });
        }
        if toggle.clicked() && self.job.is_none() && (recording || !self.docs.is_empty()) {
            if recording {
                self.recording_favorite = false;
                if self.take.is_empty() {
                    self.status = "No operations recorded".into();
                } else {
                    self.name.clear();
                    self.popup = "Save favorite".into();
                }
            } else if !self.take.is_empty() {
                self.popup = "Save favorite".into();
            } else {
                self.recording_favorite = true;
                self.status = "Recording favorite".into();
            }
        }
        let d=&mut self.desk;
        let center=(w*0.5-104.).min(if compact {w-595.}else{w-824.}).max(210.);
        for (i,label,g) in [(false,"Waveform","Waveform view"),(true,"Spectrum","chart-no-axes-combined")] {
            let b=rect(center+if i {106.}else{0.},TITLE_HEIGHT+29.,104.,26.);
            let active=d.freq==i;
            let resp=hit(u,b);
            fill(u,b,if active {DARK}else if resp.hovered(){GRID}else{FIELD});
            let color=if active {M}else{DIM};
            glyph(u.painter(),b.left_center()+vec2(15.,0.),g,color);
            txt(u,b.with_min_x(b.left()+29.),label,color);
            if resp.clicked() && (!i || !self.docs.is_empty()) {d.freq=i;self.spectrum.clear();}
        }
        if icon(u,w-32.,TITLE_HEIGHT+28.,"Preferences",false).clicked(){*cmd="Preferences".into();}
        let shift=if compact {170.}else{0.};
        if icon(u, w - 380.+shift, TITLE_HEIGHT + 28., "Show Levels", !d.no_levels).clicked() {
            d.full_editor = false;
            d.no_levels = !d.no_levels;
        }
        if icon(u, w - 352.+shift, TITLE_HEIGHT + 28., "Show Selection", !d.no_sel).clicked() {
            d.full_editor = false;
            d.no_sel = !d.no_sel;
        }
        if icon(u, w - 94., TITLE_HEIGHT + 28., "Left panels", !d.no_left).clicked() {
            d.full_editor = false;
            d.no_left = !d.no_left;
        }
        if icon(u, w - 64., TITLE_HEIGHT + 28., "Right panels", d.right).clicked() {
            d.full_editor = false;
            d.right = !d.right;
        }
        if compact && hit(u,rect(w-142.,TITLE_HEIGHT+30.,34.,24.)).clicked(){d.find=true;}
        let expanded=compact && (d.find || u.memory(|m|m.has_focus(Id::new("command-field"))));
        let shift=if expanded {0.}else{shift};
        let r = rect(w - 312.+shift, TITLE_HEIGHT + 30., 208.-shift, 24.);
        fill(u, r, FIELD);
        glyph(u.painter(), r.left_center() + vec2(16., 0.), "Search", DIM);
        if compact && !expanded {return;}
        let edit = u.put(
            rect(r.left() + 30., r.top() + 2., 172.-shift, 20.),
            singleline(&mut self.command)
                .id(Id::new("command-field"))
                .frame(Frame::NONE)
                .hint_text("Find command…"),
        );
        if d.find {
            edit.request_focus();
            d.find = false;
        }
        if !compact && self.command.is_empty() && !edit.has_focus() {
            text(
                u,
                r.shrink2(vec2(8., 0.)),
                shortcut_label("Ctrl+K"),
                QUIET,
                11.,
                Align2::RIGHT_CENTER,
                0,
            );
        }
        let results = Id::new("command-results");
        let in_results = u.ctx().memory(|m| m.area_rect(results)).is_some_and(|r| {
            u.input(|i| i.pointer.interact_pos().is_some_and(|pt| r.contains(pt)))
        });
        if edit.lost_focus() && in_results {
            edit.request_focus();
        }
        if edit.has_focus() || edit.lost_focus() && u.input(|i| i.key_pressed(Key::Enter)) {
            let query = self.command.to_lowercase();
            let mut items = Vec::new();
            for (_, list) in MENUS {
                for &t in *list {
                    if self.command_available(t)
                        && t != "Commands"
                        && !items.contains(&t)
                        && t.to_lowercase().contains(&query)
                    {
                        items.push(t);
                    }
                }
            }
            if u.input(|i| i.key_pressed(Key::Enter))
                && let Some(t) = items.first()
            {
                *cmd = (*t).into();
            }
            Area::new(results)
                .movable(false)
                .order(Order::Foreground)
                .fixed_pos(r.left_bottom())
                .fade_in(false)
                .show(u.ctx(), |ui| {
                    Frame::new()
                        .fill(PANEL)
                        .stroke((1., GRID))
                        .inner_margin(4)
                        .show(ui, |ui| {
                            ui.set_width(216.);
                            ScrollArea::vertical().max_height(310.).show(ui, |ui| {
                                if items.is_empty() {
                                    ui.label("No matches");
                                }
                                for t in items {
                                    let row = ui.allocate_response(vec2(208., 21.), Sense::click());
                                    if row.hovered() {
                                        block(ui, row.rect, GRID);
                                    }
                                    txt(ui, row.rect.shrink2(vec2(5., 0.)), t, INK);
                                    if let Some(key) = self.prefs.keys.get(t) {
                                        text(
                                            ui,
                                            row.rect.shrink2(vec2(6., 0.)),
                                            shortcut_label(key),
                                            QUIET,
                                            10.,
                                            Align2::RIGHT_CENTER,
                                            0,
                                        );
                                    }
                                    if row.clicked() {
                                        *cmd = t.into();
                                    }
                                }
                            });
                        });
                });
            if !cmd.is_empty() || u.input(|i| i.key_pressed(Key::Escape)) {
                edit.surrender_focus();
                self.command.clear();
            }
        } else if !edit.has_focus() {
            self.command.clear();
        }
    }
    pub(super) fn status_bar(&mut self, u: &mut Ui, w: f32, h: f32) {
        let y = h - 21.;
        block(u, rect(0., y, w, 21.), PANEL);
        block(u, rect(0., y, w, 1.), GRID);
        let state = if let Some(c) = &self.desk.capture {
            if c.paused.load(Ordering::Relaxed) {
                "Paused"
            } else {
                "Recording"
            }
        } else if self.player.is_some() {
            "Playing"
        } else if self.status.is_empty() || self.status == "Ready" {
            "Stopped"
        } else {
            &self.status
        };
        let r = rect(10., y, w - 545., 21.);
        let detail=if let Some(doc)=self.docs.get(self.idx).filter(|_| self.desk.capture.is_none()) {
            format!("{}   ·   {}   ·   Cursor {}   ·   Selection {} – {}   ·   {}",state,doc.name(),time(doc.pos,doc.snap.a.sr),time(doc.sel[0],doc.snap.a.sr),time(doc.sel[1],doc.snap.a.sr),time(doc.sel[1].abs_diff(doc.sel[0]),doc.snap.a.sr))
        } else {format!("{}   ·   {} files   ·   {} batch   ·   {} loudness",state,self.docs.len()+self.tray.len(),self.lists[0].len(),self.lists[1].len())};
        text(u, r, &detail, DIM, 11., Align2::LEFT_CENTER, 0);
        hit(u, r).on_hover_text(detail);
        let path = self.prefs.options.cache.primary_dir();
        let free = self.desk.disk.read(u.ctx(), &path);
        let disk = rect(w - 124., y, 120., 21.);
        let label = free.map_or_else(|| "— GiB free".into(), |n| format!("{:.1} GiB free", n as f64 / 1073741824.));
        text(u, disk, &label, DIM, 11., Align2::CENTER_CENTER, 0);
        hit(u, disk).on_hover_text(format!(
            "Free space for temporary audio\n{}",
            path.display()
        ));
        if let Some(c) = &self.desk.capture {
            let label = format!(
                "{} Hz · {}-bit · {}     {}",
                self.desk.new_rate,
                self.desk.record_bits,
                if self.desk.new_channels == 1 {
                    "Mono"
                } else {
                    "Stereo"
                },
                time(c.frames(), c.sr)
            );
            text(
                u,
                rect(w - 600., y, 463., 21.),
                label,
                DIM,
                11.,
                Align2::RIGHT_CENTER,
                0,
            );
        } else if let Some(d) = self.docs.get(self.idx) {
            let a = &d.snap.a;
            let mut right = w - 124.;
            for (width, label) in [
                (
                    74.,
                    format!(
                        "{:.1} MB",
                        a.x.len() as f32
                            * match a.format.as_str() {
                                "pcm_s8" | "pcm_u8" => 1.,
                                "pcm_f64le" | "pcm_f64be" => 8.,
                                "pcm_s24le" | "pcm_s24be" => 3.,
                                "pcm_s16le" | "pcm_s16be" => 2.,
                                _ => 4.,
                            }
                            / 1e6
                    ),
                ),
                (78., time(a.len(), a.sr)),
                (
                    58.,
                    if a.ch == 2 {
                        "Stereo".into()
                    } else {
                        "Mono".into()
                    },
                ),
                (104., format_name(a).into()),
                (74., format!("{} kHz", a.sr as f32 / 1000.)),
            ] {
                right -= width;
                block(u, rect(right, y + 4., 1., 13.), GRID);
                text(
                    u,
                    rect(right + 2., y, width - 4., 21.),
                    label,
                    DIM,
                    11.,
                    Align2::CENTER_CENTER,
                    0,
                );
            }
        }
    }
}
pub(super) fn format_name(a: &Audio) -> &str {
    match a.format.as_str() {
        "pcm_s8" | "pcm_u8" => "8-bit PCM",
        "pcm_f64le" | "pcm_f64be" => "64-bit float",
        "pcm_s24le" | "pcm_s24be" => "24-bit PCM",
        "pcm_s16le" | "pcm_s16be" => "16-bit PCM",
        "pcm_f32le" | "pcm_f32be" => "32-bit float",
        "pcm_s32le" | "pcm_s32be" => "32-bit PCM",
        s => s,
    }
}

#[derive(Default)]
pub(super) struct DiskSpace {
    path: std::path::PathBuf,
    bytes: Option<u64>,
    checked: Option<std::time::Instant>,
    pending: Option<std::sync::mpsc::Receiver<Option<u64>>>,
}

impl DiskSpace {
    fn read(&mut self, ctx: &Context, path: &std::path::Path) -> Option<u64> {
        use std::time::{Duration, Instant};
        if self.path != path {
            *self = Self { path: path.to_owned(), ..Default::default() };
        }
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Ok(value) => { self.bytes = value; self.pending = None; }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.pending = None,
                Err(_) => {}
            }
        }
        let interval = Duration::from_secs(15);
        if self.pending.is_none() && self.checked.is_none_or(|t| t.elapsed() >= interval) {
            let (tx, rx) = std::sync::mpsc::channel();
            self.checked = Some(Instant::now());
            self.pending = Some(rx);
            let path = path.to_owned();
            let ctx = ctx.clone();
            let _ = std::thread::Builder::new().spawn(move || {
                let _ = tx.send(crate::recovery::free_space(&path));
                ctx.request_repaint();
            });
        }
        ctx.request_repaint_after(interval);
        self.bytes
    }
}

#[test]
fn disk_space_refreshes_after_the_first_frame() {
    let mut disk = DiskSpace::default();
    let ctx = Context::default();
    let path = std::env::temp_dir();
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(bytes) = disk.read(&ctx, &path) {
            println!("Temporary disk: {:.1} GiB free", bytes as f64 / 1073741824.);
            assert_eq!(disk.read(&ctx, &path), Some(bytes));
            break;
        }
        assert!(std::time::Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(10));
    }
}

pub(super) fn menu_style(ui: &mut Ui) {
    ui.set_min_width(224.);
    let style = ui.style_mut();
    style.override_font_id = Some(FontId::proportional(11.));
    style.spacing.interact_size.y = 24.;
    style.spacing.button_padding = vec2(8., 2.);
    style.spacing.item_spacing.y = 1.;
    style.visuals.override_text_color = Some(INK);
    style.visuals.widgets.hovered.corner_radius = CornerRadius::ZERO;
    style.visuals.widgets.hovered.expansion = 0.;
    style.visuals.widgets.hovered.weak_bg_fill = GRID;
}
