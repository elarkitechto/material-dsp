use super::*;
impl App {
    pub(super) fn queue_drop(&mut self, u: &mut Ui, r: Rect, q: usize) {
        if !DragAndDrop::has_payload_of_type::<usize>(u.ctx()) {
            return;
        }
        if u.input(|i| i.pointer.hover_pos().is_some_and(|p| r.contains(p))) {
            u.painter().rect_stroke(r, 0., (2., M), StrokeKind::Inside);
            if u.input(|i| i.pointer.any_released())
                && let Some(index) = DragAndDrop::take_payload::<usize>(u.ctx())
                && let Some(d) = self.docs.iter().chain(&self.tray).nth(*index)
            {
                let copy = Doc::new(d.path.clone(), d.snap.a.clone());
                self.enqueue(q, copy);
            }
        }
    }
    pub(super) fn files_pane(&mut self, u: &mut Ui, r: Rect, cmd: &mut String) {
        let (dx, y, width, fh) = (r.left() - 4., r.top(), r.width(), r.height());
        let e = width - 300.;
        let buttons=if self.markers {vec![("Add marker","Add marker"),("Trash","Delete marker")]}else{vec![("Open file","Open"),("Import files","Import files"),("Trash","Delete")]};
        let sx=8.+buttons.len() as f32*PANEL_STEP+5.;
        for (i,(name,action)) in buttons.into_iter().enumerate(){
            let x=dx+8.+i as f32*PANEL_STEP;
            let enabled=if action=="Delete" {self.docs.len()+self.tray.len()>0} else {self.command_available(action)};
            if !enabled {inactive_icon(u,x,y+29.,name);continue;}
            let res=panel_icon(u,x,y+29.,name,false);
            let res=if name=="Trash" {res.on_hover_text(if self.markers{"Delete marker"}else{"Close selected file"})}else{res};
            if res.clicked(){*cmd=action.into();}
        }
        search(u,rect(dx+sx,y+32.,300.+e-sx,24.),&mut self.search);
        let filter = self.search.to_lowercase();

        if self.markers {
            self.marker_list(u, rect(dx + 8., y + 60., 292. + e, fh - 64.), &filter);
        } else {
            let mut table = child(u, rect(dx + 8., y + 60., 292. + e, fh - 90.), "files");
            let mut pick = None;
            let mut preview = false;
            ScrollArea::both()
                .auto_shrink([false, false])
                .show(&mut table, |ui| {
                    let labels = [
                        "Name",
                        "Duration",
                        "Sample Rate",
                        "Channels",
                        "Format",
                        "Path",
                        "File Size",
                        "Markers",
                        "Frames",
                    ];
                    let widths = [190. + e, 102., 100., 80., 120., 420., 110., 110., 95.];
                    let hidden = &mut self.prefs.hidden_columns;
                    let ids: Vec<_> = (0..labels.len())
                        .filter(|&i| !hidden.iter().any(|h| h == labels[i]))
                        .collect();
                    let mut files: Vec<_> = ids.iter().map(|&i| {
                        let key = Id::new(("files-column", i));
                        (widths[i] + ui.data(|data| data.get_temp::<f32>(key)).unwrap_or(0.)).max(48.)
                    }).collect();
                    let width = files.iter().sum();
                    let head = ui.allocate_space(vec2(width, 24.)).1;
                    row(
                        ui,
                        head,
                        &files,
                        &ids.iter().map(|&i| labels[i]).collect::<Vec<_>>(),
                        true,
                        false,
                    );
                    hit(ui, head).context_menu(|u| {
                        for label in &labels[1..] {
                            let mut show = !hidden.iter().any(|v| v == label);
                            if u.checkbox(&mut show, *label).changed() {
                                if show {
                                    hidden.retain(|v| v != label)
                                } else {
                                    hidden.push(label.to_string())
                                }
                            }
                        }
                    });
                    let mut edge = head.left();
                    for (&i, size) in ids.iter().zip(&mut files) {
                        edge += *size;
                        let key = Id::new(("files-column", i));
                        let grip = ui.interact(rect(edge-3., head.top(), 6., 24.), key, Sense::click_and_drag())
                            .on_hover_cursor(CursorIcon::ResizeHorizontal);
                        if grip.double_clicked() {
                            let target=self.docs.iter().chain(&self.tray).map(|doc|file_cells(doc)[i].clone()).chain(std::iter::once(labels[i].to_owned())).map(|v|cell_width(ui,&v)).fold(48f32,f32::max);
                            ui.data_mut(|data| data.insert_temp(key,target-widths[i]));
                        } else if grip.dragged() {
                            let shift = (*size + grip.drag_delta().x).clamp(48., 1200.) - widths[i];
                            ui.data_mut(|data| data.insert_temp(key, shift));
                        }
                    }
                    for (i, d) in self.docs.iter().chain(&self.tray).enumerate() {
                        if !d.name().to_lowercase().contains(&filter) {
                            continue;
                        }
                        let r = ui.allocate_space(vec2(width, 24.)).1;
                        let cells=file_cells(d);
                        row(
                            ui,
                            r,
                            &files,
                            &ids.iter().map(|&i| cells[i].as_str()).collect::<Vec<_>>(),
                            false,
                            i == self.desk.file_row.unwrap_or(self.idx),
                        );
                        let response = ui
                            .interact(r, Id::new(("file-row", i)), Sense::click_and_drag())
                            .on_hover_text(d.path.display().to_string());
                        response.dnd_set_drag_payload(i);
                        if response.dragged() {
                            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
                        }
                        if response.double_clicked() {
                            pick = Some(i);
                        } else if response.clicked() {
                            self.desk.file_row = Some(i);
                            self.audition = None;
                            preview = self.desk.file_auto;
                        }
                    }
                });
            if let Some(i) = pick {
                if i>=self.docs.len() {
                    let mut doc=self.tray.remove(i-self.docs.len());
                    doc.history_states=self.prefs.options.history_states;
                    self.docs.push(doc);
                    self.switch(self.docs.len()-1);
                }else{self.switch(i);}
                self.desk.focus=None;
            }
            {
                let x = dx + 4. + width * 0.5 - 42.;
                let y = y + fh - 29.;
                block(u, rect(dx + 8., y - 1., width - 8., 1.), GRID);
                if self.docs.is_empty() && self.tray.is_empty() {
                    inactive_icon(u, x, y, "Play");
                } else if icon(
                    u,
                    x,
                    y,
                    if self.audition.is_some() {
                        "Stop"
                    } else {
                        "Play"
                    },
                    false,
                )
                .clicked()
                {
                    preview = self.audition.take().is_none();
                }
                if icon(u, x + 28., y, "Loop", self.desk.file_loop).clicked() {
                    self.desk.file_loop = !self.desk.file_loop;
                    preview = self.audition.is_some();
                }
                let rr = rect(x + 56., y, 28., 28.);
                let col = if self.desk.file_auto { M } else { DIM };
                let c = rr.center();
                let p = u.painter();
                p.add(Shape::convex_polygon(
                    vec![
                        c + vec2(-7., -2.),
                        c + vec2(-4., -2.),
                        c + vec2(0., -6.),
                        c + vec2(0., 6.),
                        c + vec2(-4., 2.),
                        c + vec2(-7., 2.),
                    ],
                    col,
                    Stroke::NONE,
                ));
                for radius in [4., 7.] {
                    p.add(Shape::line(
                        (-5..=5)
                            .map(|i| c + Vec2::angled(i as f32 * 0.15) * radius)
                            .collect(),
                        (1.2, col),
                    ));
                }
                if hit(u, rr).on_hover_text("Auto-Play").clicked() {
                    self.desk.file_auto = !self.desk.file_auto;
                }
                if preview && let Some(doc) = self.docs.iter().chain(&self.tray).nth(self.desk.file_row.unwrap_or(self.idx))
                {
                    self.player = None;
                    self.audition = None;
                    let a = doc.snap.a.clone();
                    match Player::start(
                        a.clone(),
                        0,
                        a.len(),
                        self.desk.file_loop,
                        0,
                        &self.prefs.options,
                    ) {
                        Ok(p) => self.audition = Some(p),
                        Err(e) => self.status = e.to_string(),
                    }
                }
            }
        }
    }
    pub(super) fn rack_pane(&mut self, u: &mut Ui, r: Rect, cmd: &mut String) {
        let (dx, y, e, rh) = (r.left() - 4., r.top(), r.width() - 300., r.height());
        txt(u, rect(dx + 12., y + 32., 52., 24.), "Presets", DIM);
        let res = button(
            u,
            rect(dx + 66., y + 32., 142. + e, 24.),
            if self.prefs.rack.is_empty() {
                "(Default)"
            } else if self.desk.rack_name.is_empty() {
                "Custom"
            } else {
                &self.desk.rack_name
            },
            true,
        );
        Popup::menu(&res).show(|ui| {
            for (label, value) in [
                ("(Default)", Some(vec![])),
                ("(Last Applied Rack)", self.prefs.last_rack.clone()),
            ] {
                if ui
                    .add_enabled(value.is_some(), Button::new(label))
                    .clicked()
                {
                    self.prefs.rack = value.unwrap();
                    self.desk.rack_name = label.into();
                    self.preview = None;
                    ui.close();
                }
            }
            ui.separator();
            for (k, rack) in &self.prefs.racks {
                if ui.button(k).clicked() {
                    self.prefs.rack = rack.clone();
                    self.desk.rack_name = k.clone();
                    self.preview = None;
                    ui.close();
                }
            }
        });
        if panel_icon(u, dx + 211. + e, y + 30., "Save", false)
            .on_hover_text("Save rack preset")
            .clicked()
        {
            self.name.clear();
            self.desk.star = false;
            *cmd = "Rack presets".into();
        }
        block(u, rect(dx + 265. + e, y + 34., 1., 19.), GRID);
        if !self.prefs.rack.iter().any(|fx| !fx.empty) {
            inactive_icon(u,dx+270.+e,y+30.,"Favorite rack");
        } else if panel_icon(
            u,
            dx + 272. + e,
            y + 30.,
            "Favorite rack",
            self.prefs.favorite_racks.contains(&self.desk.rack_name),
        )
        .on_hover_text("Save current rack as a favorite preset")
        .clicked()
        {
            let key = &self.desk.rack_name;
            if self.prefs.racks.get(key) == Some(&self.prefs.rack) {
                if !self.prefs.favorite_racks.remove(key) {
                    self.prefs.favorite_racks.insert(key.clone());
                }
            } else {
                self.name.clear();
                self.desk.star = true;
                *cmd = "Rack presets".into();
            }
        }
        if self.prefs.racks.contains_key(&self.desk.rack_name) {
            if panel_icon(u, dx + 238. + e, y + 30., "Trash", false)
                .on_hover_text("Delete preset")
                .clicked()
            {
                self.popup = "Delete rack preset?".into();
            }
        } else {
            glyph(u.painter(), pos2(dx + 250. + e, y + 44.), "Trash", QUIET);
        }
        let mut rack = child(u, rect(dx + 12., y + 60., 284. + e, rh - 190.), "rack");
        let mut editor = None;
        let mut selected = None;
        let mut remove = None;
        let mut target = None;
        ScrollArea::vertical().show(&mut rack, |ui| {
            let len = self.prefs.rack.len();
            for i in 0..(len + 1).max(16) {
                let r = ui.allocate_space(vec2(284. + e, 21.)).1;
                let loaded = i < len && !self.prefs.rack[i].empty;
                let yy = r.top();
                let row = rect(dx + 12., yy, 284. + e, 20.);
                block(
                    ui,
                    row,
                    if loaded && self.desk.slot == i {
                        DARK
                    } else {
                        FIELD
                    },
                );
                mono(
                    ui,
                    rect(dx + 15., yy, 17., 20.),
                    format!("{:>2}", i + 1),
                    QUIET,
                );
                let active = i < len && self.prefs.rack[i].on && !self.desk.bypass;
                glyph(
                    ui.painter(),
                    pos2(dx + 42., yy + 10.),
                    "Power",
                    if active { M } else { QUIET },
                );
                let arrow = pos2(dx + 284. + e, yy + 10.);
                ui.painter().add(Shape::convex_polygon(
                    vec![
                        arrow + vec2(-2., -4.),
                        arrow + vec2(3., 0.),
                        arrow + vec2(-2., 4.),
                    ],
                    DIM,
                    Stroke::NONE,
                ));
                if self.desk.drag_fx.is_some() && ui.rect_contains_pointer(row) {
                    target = Some(i);
                    ui.painter()
                        .rect_stroke(row, 0., (1., M), StrokeKind::Inside);
                }
                {
                    let res =
                        hit(ui, rect(dx + 268. + e, yy, 28., 20.)).on_hover_text("Choose effect");
                    if res.clicked() {
                        self.desk.rack_search.clear();
                    }
                    Popup::menu(&res).show(|p| {
                        p.set_min_width(236.);
                        let search = p.add(
                            singleline(&mut self.desk.rack_search)
                                .desired_width(230.)
                                .hint_text("Search effects"),
                        );
                        if res.clicked() {
                            search.request_focus();
                        }
                        let query = self.desk.rack_search.trim().to_lowercase();
                        let mut groups = std::collections::BTreeMap::<String, Vec<_>>::new();
                        for path in &self.prefs.catalog {
                            if self.prefs.disabled.contains(path) {
                                continue;
                            }
                            let (vendor, kind) = self
                                .prefs
                                .groups
                                .get(path)
                                .map(|(a, b)| (a.as_str(), b.as_str()))
                                .unwrap_or_default();
                            let name = path.file_stem().unwrap_or_default().to_string_lossy();
                            if !query.is_empty()
                                && !format!("{name} {vendor} {kind}")
                                    .to_lowercase()
                                    .contains(&query)
                            {
                                continue;
                            }
                            let label = if self.prefs.options.by_type {
                                kind
                            } else {
                                vendor
                            };
                            groups
                                .entry(if label.is_empty() {
                                    "Other".into()
                                } else {
                                    label.into()
                                })
                                .or_default()
                                .push(path);
                        }
                        if self.desk.scanning.is_some() {
                            p.spinner();
                        }
                        if query.is_empty() && loaded && p.button("Remove").clicked() {
                            remove = Some(i);
                            p.close();
                        }
                        let gain = "gain".contains(&query);
                        if gain && p.button("Gain").clicked() {
                            self.desk.insert_slot = Some(i);
                            *cmd = "Add Gain".into();
                            p.close();
                        }
                        if groups.is_empty() && !gain {
                            p.weak("No matching effects");
                        }
                        if !groups.is_empty() && gain {
                            p.separator();
                        }
                        ScrollArea::vertical()
                            .id_salt(("fx-results", i, &query))
                            .max_height(310.)
                            .show(p, |p| {
                                for (label, mut paths) in groups {
                                    paths.sort_by_key(|path| {
                                        path.file_stem().unwrap_or_default().to_ascii_lowercase()
                                    });
                                    let mut list = |ui: &mut Ui| {
                                        for path in &paths {
                                            if ui
                                                .button(
                                                    path.file_stem()
                                                        .unwrap_or_default()
                                                        .to_string_lossy()
                                                        .as_ref(),
                                                )
                                                .clicked()
                                            {
                                                self.desk.insert_slot = Some(i);
                                                selected = Some((*path).clone());
                                                ui.close();
                                            }
                                        }
                                    };
                                    if query.is_empty() {
                                        p.menu_button(label, |u| {
                                            ScrollArea::vertical()
                                                .max_height(340.)
                                                .show(u, &mut list);
                                        });
                                    } else {
                                        list(p);
                                    }
                                }
                            });
                    });
                    if !loaded {
                        continue;
                    }
                }
                let f = &mut self.prefs.rack[i];
                let drag = ui.interact(
                    rect(
                        dx + 55.,
                        yy,
                        if f.path.is_some() { 211. + e } else { 58. },
                        20.,
                    ),
                    Id::new(("drag-effect", i)),
                    Sense::click_and_drag(),
                );
                if drag.drag_started() {
                    self.desk.drag_fx = Some(i);
                }
                if drag.dragged() {
                    ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
                }
                if drag.clicked() {
                    self.desk.slot = i;
                    if f.path.is_some() {
                        editor = Some(i);
                    }
                }
                drag.context_menu(|u| {
                    if u.button("Remove").clicked() {
                        remove = Some(i);
                        u.close();
                    }
                });
                if hit(ui, rect(dx + 31., yy, 22., 20.))
                    .on_hover_text("Bypass effect")
                    .clicked()
                {
                    f.on = !f.on;
                    self.preview = None;
                }
                let rr = rect(dx + 57., yy, 208. + e, 20.);
                if let Some(path) = &f.path {
                    txt(
                        ui,
                        rr,
                        if f.routing.send.is_some() {
                            format!(
                                "SC  ·  {}",
                                path.file_stem().unwrap_or_default().to_string_lossy()
                            )
                            .into()
                        } else {
                            path.file_stem().unwrap_or_default().to_string_lossy()
                        },
                        if f.on { INK } else { QUIET },
                    );
                } else {
                    txt(ui, rr, "Gain", INK);
                    if numeric(
                        ui,
                        rect(dx + 115., yy, 89., 20.),
                        DragValue::new(&mut f.gain)
                            .suffix(" dB")
                            .speed(0.1)
                            .range(-90.0..=48.),
                    )
                    .changed()
                    {
                        self.preview = None;
                    }
                }
            }
        });
        if let Some(i) = remove {
            self.prefs.rack[i] = crate::rack::Fx::vacant();
            self.preview = None;
        }
        if u.input(|i| i.pointer.any_released())
            && let Some(from) = self.desk.drag_fx.take()
            && let Some(to) = target
            && from != to
        {
            if let Err(err) = self.host.capture(&mut self.prefs.rack, true) {
                self.report = err.to_string();
                self.popup = "Operation failed".into();
                return;
            }
            let rack = &mut self.prefs.rack;
            if to >= rack.len() {
                rack.resize_with(to + 1, crate::rack::Fx::vacant);
            }
            if rack[to].empty {
                rack.swap(from, to);
            } else {
                let item = rack.remove(from);
                rack.insert(to, item);
            }
            self.desk.slot = to;
            self.preview = None;
        }
        while self.prefs.rack.last().is_some_and(|f| f.empty) {
            self.prefs.rack.pop();
        }
        if let Some(path) = selected {
            self.add_plugin(path);
        }
        if let Some(i) = editor {
            self.editor(i)
        }
        let yy = y + rh - 32.;
        block(u, rect(dx + 12., yy - 7., 284. + e, 1.), GRID);
        if icon(u, dx + 8., yy - 2., "Power", !self.desk.bypass).clicked() {
            self.desk.bypass = !self.desk.bypass;
            self.preview = None;
        }
        let mut dirty = false;
        if let Some(player) = &self.player {
            let dt = u.input(|i| i.unstable_dt);
            for (level, peak) in self.desk.rack_levels.iter_mut().zip(player.meters.peaks) {
                *level = bottom::envelope(*level, peak, dt);
            }
        } else {
            self.desk.rack_levels = [0.; 4];
        }
        for (i, (label, gain)) in [
            ("Input", &mut self.desk.input),
            ("Output", &mut self.desk.output),
        ]
        .into_iter()
        .enumerate()
        {
            let top = yy - 92. + i as f32 * 23.;
            text(
                u,
                rect(dx + 8., top, 42., 20.),
                label,
                DIM,
                11.,
                Align2::RIGHT_CENTER,
                0,
            );
            let center = pos2(dx + 79., top + 10.);
            u.painter().circle_stroke(center, 7., (1.4, QUIET));
            let dir = Vec2::angled(-std::f32::consts::FRAC_PI_2 + *gain * 0.045);
            u.painter()
                .line_segment([center + dir * 2., center + dir * 7.], (1.4, M));
            let knob = u
                .interact(
                    rect(dx + 68., top, 21., 20.),
                    Id::new(("rack-gain", i)),
                    Sense::click_and_drag(),
                )
                .on_hover_cursor(CursorIcon::ResizeHorizontal);
            if knob.dragged() {
                *gain = (*gain + knob.drag_delta().x * 0.2).clamp(-60., 24.);
                dirty = true;
            }
            if knob.double_clicked() {
                *gain = 0.;
                dirty = true;
            }
            dirty |= numeric(
                u,
                rect(dx + 90., top, 44., 20.),
                DragValue::new(gain)
                    .range(-60.0..=24.)
                    .speed(0.1)
                    .custom_formatter(|v, _| format!("{v:+.1}")),
            )
            .changed();
            let w = 144. + e;
            block(u, rect(dx + 140., top + 2., w + 10., 16.), BG);
            for c in 0..2 {
                let level = self.desk.rack_levels[i * 2 + c];
                let y = top + 3. + c as f32 * 7.;
                block(u, rect(dx + 141., y, w, 6.), FIELD);
                let extent = ((db(level) + 60.) / 60.).clamp(0., 1.);
                for (start, stop, col) in [(0., 0.7, WAVE), (0.7, 0.9, YELLOW), (0.9, 1., RED)] {
                    if extent > start {
                        block(
                            u,
                            rect(dx + 141. + start * w, y, (extent.min(stop) - start) * w, 6.),
                            col,
                        );
                    }
                }
                block(
                    u,
                    rect(dx + 143. + w, y, 6., 6.),
                    if level >= 1. { RED } else { FIELD },
                );
            }
            if i == 1 {
                for j in 0..=5 {
                    let xx = dx + 141. + w * j as f32 / 5.;
                    text(
                        u,
                        rect(xx - 11., top + 18., 22., 13.),
                        if j == 0 {
                            "dB".into()
                        } else {
                            (60 - 12 * j).to_string()
                        },
                        QUIET,
                        9.,
                        Align2::CENTER_CENTER,
                        1,
                    );
                }
            }
        }
        txt(u, rect(dx + 25., yy - 34., 65., 22.), "Mix     Dry", DIM);
        let track = rect(dx + 90., yy - 34., 134. + e, 22.);
        let resp = u.interact(track, Id::new("rack-mix"), Sense::click_and_drag());
        if (resp.clicked() || resp.dragged())
            && let Some(pt) = resp.interact_pointer_pos()
        {
            self.desk.dry = 1. - ((pt.x - track.left()) / track.width()).clamp(0., 1.);
            dirty = true;
        }
        u.painter()
            .hline(track.x_range(), track.center().y, (1.5, QUIET));
        u.painter().circle(
            track.right_center() - vec2(track.width() * self.desk.dry, 0.),
            4.,
            PANEL,
            (1.5, M),
        );
        txt(
            u,
            rect(dx + 233. + e, yy - 34., 64., 22.),
            format!("Wet  {:.0}%", 100. * (1. - self.desk.dry)),
            DIM,
        );
        if dirty {
            self.preview = None;
        }
        txt(u, rect(dx + 112. + e, yy, 52., 24.), "Process", DIM);
        let res = button(
            u,
            rect(dx + 166. + e, yy, 128., 24.),
            if self.desk.entire { "File" } else { "Range" },
            true,
        );
        Popup::menu(&res).show(|p| {
            p.selectable_value(&mut self.desk.entire, false, "Range");
            p.selectable_value(&mut self.desk.entire, true, "Entire file");
        });
        if action_button(
            u,
            rect(dx + 40., yy, 63., 24.),
            "Apply",
            self.command_available("Apply"),
        ) {
            *cmd = "Apply".into();
        }
    }
    pub(super) fn queue_pane(&mut self, u: &mut Ui, r: Rect, cmd: &mut String) {
        let (dx, y, e, end) = (r.left() - 4., r.top(), r.width() - 300., r.bottom());
        let q = usize::from(!self.batch);
        self.queue_drop(u, r, q);
        let export = if q == 0 { "Batch export" } else { "Match export" };
        let can_export = self.command_available(export);
        if panel_icon(u, dx + 8., y + 29., "Open file", false).clicked() {
            if let Some(paths) = dialog().pick_files() {
                self.load_into(paths, false, Some(q));
            }
        }
        if !self.lists[q].iter().any(|d| d.queues[q].selected) {
            inactive_icon(u, dx + 6. + PANEL_STEP, y + 29., "Trash");
        } else if panel_icon(u, dx + 8. + PANEL_STEP, y + 29., "Trash", false)
            .on_hover_text("Remove selected files from queue")
            .clicked()
        {
            self.lists[q].retain(|d| !d.queues[q].selected);
        }
        if !self.batch && !can_export {
            inactive_icon(u, dx + 8. + 2. * PANEL_STEP, y + 29., "Scan");
        } else if !self.batch
            && panel_icon(u, dx + 8. + 2. * PANEL_STEP, y + 29., "Scan", false).clicked()
        {
            *cmd = "Scan queue".into();
        }
        let sx = if self.batch { 60. } else { 84. };
        search(
            u,
            rect(dx + sx, y + 32., 300. + e - sx, 24.),
            &mut self.desk.filter[q],
        );
        let compact = end - y < 300.;
        let settings = if self.batch {
            end - 73.
        } else if compact {
            end - 114.
        } else {
            end - 174.
        };
        let rr = rect(dx + 8., y + 60., 292. + e, 24.);
        let cols = if self.batch {
            columns(u, "batch", rr, [217. + e, 75.]).to_vec()
        } else {
            columns(u, "queue", rr, [138. + e, 46., 48., 60.]).to_vec()
        };
        let cols = cols.as_slice();
        row(
            u,
            rect(dx + 8., y + 60., 292. + e, 24.),
            cols,
            if self.batch {
                &["File", "Status"]
            } else {
                &["File", "LUFS", "dBTP", "Status"]
            },
            true,
            false,
        );
        let mut table = child(
            u,
            rect(dx + 8., y + 84., 292. + e, settings - y - 85.),
            "queue",
        );
        let mut pick = None;
        if !self.lists[q].iter().any(|d| d.queues[q].present) {
            text(
                u,
                table.max_rect(),
                "Drag and drop supported media files here",
                DIM,
                11.,
                Align2::CENTER_CENTER,
                0,
            );
        }
        ScrollArea::vertical().show(&mut table, |ui| {
            for (i, d) in self.lists[q].iter_mut().enumerate() {
                if !d.queues[q].present
                    || !d
                        .name()
                        .to_lowercase()
                        .contains(&self.desk.filter[q].to_lowercase())
                {
                    continue;
                }
                let r = ui.allocate_space(vec2(292. + e, 24.)).1;
                let state = if !d.queues[q].included {
                    "Skip"
                } else if self.batch || d.stats.is_some() {
                    "Ready"
                } else {
                    "Queued"
                };
                let name = d.name();
                let l = d.stats.map_or("—".into(), |s| format!("{:.1}", s.lufs));
                let tp = d.stats.map_or("—".into(), |s| format!("{:.1}", db(s.tp)));
                let cells = if self.batch {
                    vec![name.as_str(), state]
                } else {
                    vec![name.as_str(), &l, &tp, state]
                };
                row(ui, r, cols, &cells, false, d.queues[q].selected);
                let response = hit(ui, r);
                if response.clicked() {
                    if response
                        .interact_pointer_pos()
                        .is_some_and(|p| p.x >= r.right() - cols.last().unwrap())
                    {
                        d.queues[q].included = !d.queues[q].included;
                    } else {
                        pick = Some(i);
                    }
                }
            }
            if let Some(i) = pick {
                let multi = ui.input(|v| v.modifiers.command);
                for (j, d) in self.lists[q].iter_mut().enumerate() {
                    if j == i {
                        d.queues[q].selected = !multi || !d.queues[q].selected;
                    } else if !multi {
                        d.queues[q].selected = false;
                    }
                }
            }
        });
        block(u, rect(dx + 8., settings, 292. + e, 1.), GRID);
        if self.batch {
            txt(u, rect(dx + 12., settings + 6., 60., 24.), "Preset", DIM);
            let res = button(
                u,
                rect(dx + 76., settings + 6., 220. + e, 24.),
                if self.desk.preset.is_empty() {
                    "Current settings"
                } else {
                    &self.desk.preset
                },
                true,
            );
            Popup::menu(&res).show(|p| {
                for (k, v) in &self.prefs.exports {
                    if p.button(k).clicked() {
                        self.prefs.export = v.clone();
                        self.desk.preset = k.clone();
                        p.close();
                    }
                }
                if p.add_enabled(
                    can_export,
                    Button::new(RichText::new("Manage presets…").color(if can_export {
                        INK
                    } else {
                        QUIET
                    })),
                )
                .clicked()
                {
                    *cmd = export.into();
                    p.close();
                }
            });
            if action_button(
                u,
                rect(dx + 8., end - 32., 129., 24.),
                "Export Settings…",
                can_export,
            ) || action_button(
                u,
                rect(dx + 196. + e, end - 32., 104., 24.),
                "Run Batch",
                can_export,
            ) {
                *cmd = export.into();
            }
        } else {
            let o = &mut self.prefs.export;
            if !compact {
                text(
                    u,
                    rect(dx + 12., settings + 5., 80., 24.),
                    "Match To",
                    INK,
                    11.,
                    Align2::LEFT_CENTER,
                    2,
                );
                let res = button(
                    u,
                    rect(dx + 96., settings + 5., 200. + e, 24.),
                    "ITU-R BS.1770",
                    true,
                );
                Popup::menu(&res).show(|p| {
                    for db in [-14., -16., -18., -23., -24.] {
                        if p.button(format!("ITU-R BS.1770   {db} LUFS")).clicked() {
                            o.target = db;
                            p.close();
                        }
                    }
                });
            }
            let y = settings + if compact { 1. } else { 38. };
            for (i, t) in ["Target", "Tolerance", "Max True Peak"].iter().enumerate() {
                txt(u, rect(dx + 12. + i as f32 * 97., y, 95., 20.), t, QUIET);
            }
            targets(u, o, dx + 12., y + 21.);
            check(
                u,
                rect(
                    dx + 12.,
                    end - 90. + if compact { 23. } else { 0. },
                    132.,
                    26.,
                ),
                "True peak limiter",
                &mut o.limiter,
            );
            if !compact {
                for (i, t) in ["Look-ahead", "Release"].iter().enumerate() {
                    txt(
                        u,
                        rect(dx + 144. + e + 86. * i as f32, end - 89., 80., 18.),
                        t,
                        QUIET,
                    );
                }
                numeric(
                    u,
                    rect(dx + 144. + e, end - 71., 78., 24.),
                    DragValue::new(&mut o.look).range(1.0..=100.).suffix(" ms"),
                );
                numeric(
                    u,
                    rect(dx + 230. + e, end - 71., 66., 24.),
                    DragValue::new(&mut o.release)
                        .range(10.0..=2000.)
                        .suffix(" ms"),
                );
            }
            block(u, rect(dx + 8., end - 41., 292. + e, 1.), GRID);
            if action_button(
                u,
                rect(dx + 178. + e, end - 32., 122., 24.),
                "Match Selected",
                can_export,
            ) {
                o.normalize = true;
                *cmd = export.into();
            }
        }
    }
}
pub(super) fn targets(u: &mut Ui, o: &mut Export, x: f32, y: f32) {
    for (i, (v, suf, min, max)) in [
        (&mut o.target, " LUFS", -70., 0.),
        (&mut o.tolerance, " LU", 0., 5.),
        (&mut o.ceiling, " dBTP", -30., 0.),
    ]
    .into_iter()
    .enumerate()
    {
        numeric(
            u,
            rect(x + i as f32 * 97., y, 90., 24.),
            DragValue::new(v)
                .range(min..=max)
                .suffix(suf)
                .speed(0.1)
                .custom_formatter(|v, _| {
                    if v.fract().abs() < 0.01 {
                        format!("{v:.0}")
                    } else {
                        format!("{v:.1}")
                    }
                }),
        );
    }
}

impl App {
    fn marker_list(&mut self, u: &mut Ui, area: Rect, filter: &str) {
        let mut list = child(u, area, "markers-table");
        let mut changed = false;
        ScrollArea::both()
            .auto_shrink([false, false])
            .id_salt("markers-scroll")
            .show(&mut list, |ui| {
                let width = area.width().max(635.);
                let header = ui.allocate_space(vec2(width, 24.)).1;
                let sizes = columns(
                    ui,
                    "marker-cols",
                    header,
                    [136., 86., 86., 86., 95., width - 489.],
                );
                row(
                    ui,
                    header,
                    &sizes,
                    &["Name", "Start", "End", "Duration", "Type", "Description"],
                    true,
                    false,
                );
                let Some(d) = self.docs.get_mut(self.idx) else {
                    return;
                };
                let sr = d.snap.a.sr;
                let len = d.snap.a.len();
                let mut next = d.snap.clone();
                for (i, m) in next.a.marks.iter_mut().enumerate() {
                    if !m.name.to_lowercase().contains(filter)
                        && !m.description.to_lowercase().contains(filter)
                    {
                        continue;
                    }
                    let r = ui.allocate_space(vec2(width, 24.)).1;
                    row(ui, r, &sizes, &[""; 6], false, m.start == d.pos);
                    let cell = |n: usize| {
                        rect(
                            r.left() + sizes[..n].iter().sum::<f32>(),
                            r.top(),
                            sizes[n],
                            24.,
                        )
                    };
                    glyph(
                        ui.painter(),
                        r.left_center() + vec2(11., 0.),
                        "Add marker",
                        DIM,
                    );
                    if hit(ui, rect(r.left(), r.top(), 21., 24.)).clicked() {
                        d.pos = m.start;
                        d.sel = [m.start, m.start + m.duration];
                        self.player = None;
                    }
                    let mut name = cell(0);
                    name.min.x += 21.;
                    for (field, t, id) in [
                        (name, &mut m.name, "name"),
                        (
                            cell(5).shrink2(vec2(4., 0.)),
                            &mut m.description,
                            "description",
                        ),
                    ] {
                        changed |= ui
                            .put(
                                field,
                                singleline(t)
                                    .id_salt((id, self.idx, i))
                                    .font(FontId::proportional(11.))
                                    .desired_width(field.width())
                                    .frame(Frame::NONE),
                            )
                            .changed();
                    }
                    let mut end = m.start + m.duration;
                    if time_value(
                        ui,
                        cell(1),
                        &mut m.start,
                        len - m.duration,
                        sr,
                        self.desk.samples,
                        M,
                    ) {
                        changed = true;
                        end = m.start + m.duration;
                    }
                    if time_value(ui, cell(2), &mut end, len, sr, self.desk.samples, M) {
                        m.duration = end.saturating_sub(m.start);
                        changed = true;
                    }
                    let mut seconds=m.duration as f64/sr as f64;
                    if numeric(ui,cell(3),DragValue::new(&mut seconds).speed(1.).fixed_decimals(3).suffix(" s").range(0.0..=(len-m.start) as f64/sr as f64)).changed(){
                        m.duration=((seconds*sr as f64).round() as usize).min(len-m.start);
                        changed=true;
                    }
                    let resp = button(
                        ui,
                        cell(4).shrink2(vec2(2., 1.)),
                        if m.cd { "CD Track" } else { "Cue" },
                        true,
                    );
                    Popup::menu(&resp).show(|p| {
                        for (value, label) in [(false, "Cue"), (true, "CD Track")] {
                            if p.selectable_label(m.cd == value, label).clicked() {
                                m.cd = value;
                                changed = true;
                                p.close();
                            }
                        }
                    });
                }
                if changed {
                    d.change_markers(next);
                }
            });
        if changed {
            self.changed();
        }
    }
}

fn file_cells(d:&Doc)->[String;9]{
                        let a = &d.snap.a;
                        let cells = [
                            d.name(),
                            time(a.len(), a.sr),
                            format!("{} Hz", a.sr),
                            a.ch.to_string(),
                            a.format.clone(),
                            d.path.display().to_string(),
                            d.stamp.map_or_else(
                                || "—".into(),
                                |s| format!("{:.2} MiB", s.0 as f64 / 1048576.),
                            ),
                            a.marks.len().to_string(),
                            a.len().to_string(),
                        ];
cells
}
