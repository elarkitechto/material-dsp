use super::*;
impl App {
    pub(super) fn inspector(&mut self, u: &mut Ui, r: Rect, cmd: &mut String) {
        let (x, y, e, bottom) = (r.left(), r.top(), r.width() - 300., r.bottom());
        let Some(d) = self.docs.get_mut(self.idx) else {
            return;
        };
        let a = &d.snap.a;
        match self.desk.page {
            0 => {
                text(
                    u,
                    rect(x + 8., y + 32., 282. + e, 24.),
                    d.name(),
                    INK,
                    11.,
                    Align2::LEFT_CENTER,
                    2,
                );
                txt(
                    u,
                    rect(x + 8., y + 56., 282. + e, 20.),
                    format!(
                        "{} kHz · {} · {}",
                        a.sr as f32 / 1000.,
                        chrome::format_name(a),
                        if a.ch == 2 { "Stereo" } else { "Mono" }
                    ),
                    DIM,
                );
                mono(
                    u,
                    rect(x + 8., y + 76., 282. + e, 20.),
                    time(a.len(), a.sr),
                    QUIET,
                );
                let cols = columns(
                    u,
                    "props",
                    rect(x + 4., y + 106., 292. + e, 24.),
                    [156. + e, 67., 69.],
                );
                row(
                    u,
                    rect(x + 4., y + 106., 292. + e, 24.),
                    &cols,
                    &["Measurement", "Source", "Post FX"],
                    true,
                    false,
                );
                for (i, name) in [
                    "Integrated (LUFS)",
                    "True peak (dBTP)",
                    "Range (LU)",
                    "Total RMS (dBFS)",
                    "Sample peak (dBFS)",
                    "Clipped samples",
                    "DC offset (%)",
                    "Crest factor (dB)",
                ]
                .iter()
                .enumerate()
                {
                    let fmt = |s: Option<Stats>| {
                        s.map_or("—".into(), |s| match i {
                            0 => format!("{:.1}", s.lufs),
                            1 => format!("{:.1}", db(s.tp)),
                            2 => format!("{:.1}", s.lra),
                            3 => format!("{:.1}", db(s.rms)),
                            4 => format!("{:.1}", db(s.peak)),
                            5 => s.clips.to_string(),
                            6 => format!("{:.3}", 100. * s.dc[0]),
                            _ => format!("{:.1}", db(s.peak) - db(s.rms)),
                        })
                    };
                    row(
                        u,
                        rect(x + 4., y + 130. + 24. * i as f32, 292. + e, 24.),
                        &cols,
                        &[name, &fmt(d.stats), &fmt(self.desk.post)],
                        false,
                        false,
                    );
                }
                if button(u, rect(x + 4., bottom - 32., 101., 24.), "Metadata…", false).clicked()
                {
                    *cmd = "Metadata".into();
                }
                if button(u, rect(x + 109., bottom - 32., 58., 24.), "Scan", false).clicked() {
                    let audio = a.clone();
                    let dry_mix = self.desk.dry;
                    let rack = self.desk.chain(&self.prefs.rack);
                    let tail = self.prefs.tail;
                    self.cancellable_work("Measuring source and rack…", move || {
                        let source = { let _pass = crate::progress::part(0, 1, 3); audio.stats()? };
                        let wet = {
                            let _pass = crate::progress::part(1, 1, 3);
                            crate::rack::mixed(audio, &rack, tail, dry_mix)?
                        };
                        let _pass = crate::progress::part(2, 1, 3);
                        Ok(Done::Properties(source, wet.stats()?))
                    });
                }
                if button(
                    u,
                    rect(x + 171., bottom - 32., 125., 24.),
                    "Match Loudness…",
                    false,
                )
                .clicked()
                {
                    self.desk.compare = true;
                }
            }
            1 => {
                if panel_icon(u, x + 4., y + 29., "Undo", false).clicked() {
                    *cmd = "Undo".into();
                }
                if panel_icon(u, x + 4. + PANEL_STEP, y + 29., "Redo", false).clicked() {
                    *cmd = "Redo".into();
                }
                if button(u, rect(x + 83., y + 29., 95., 24.), "Disk usage", false).clicked() {
                    *cmd = "History storage".into();
                }
                if button(
                    u,
                    rect(x + 182., y + 29., 108., 24.),
                    "Clear history",
                    false,
                )
                .clicked()
                {
                    *cmd = "Clear history?".into();
                }
                row(
                    u,
                    rect(x + 4., y + 60., 292. + e, 24.),
                    &[292. + e],
                    &["State"],
                    true,
                    false,
                );
                let mut list = child(
                    u,
                    rect(x + 4., y + 84., 292. + e, r.height() - 92.),
                    "history",
                );
                let mut to = None;
                ScrollArea::vertical().show(&mut list, |ui| {
                    for i in 0..=d.past.len() + d.future.len() {
                        let rr = ui.allocate_space(vec2(292. + e, 24.)).1;
                        let label = if i == 0 {
                            "Initial state".into()
                        } else {
                            format!("Edit {i}")
                        };
                        row(ui, rr, &[292. + e], &[&label], false, i == d.past.len());
                        if hit(ui, rr).clicked() {
                            to = Some(i);
                        }
                    }
                });
                if let Some(i) = to {
                    match d.goto_history(i) {
                        Ok(()) => self.changed(),
                        Err(e) => self.status = e.to_string(),
                    }
                }
            }
            _ => {
                for (j, (name, value)) in [
                    (
                        "Effect",
                        if self.desk.dc {
                            "DC Offset"
                        } else {
                            "Clipping"
                        },
                    ),
                    ("Preset", "Default"),
                ]
                .into_iter()
                .enumerate()
                {
                    let yy = y + 30. + 28. * j as f32;
                    txt(u, rect(x + 8., yy, 54., 24.), name, DIM);
                    let res = button(u, rect(x + 66., yy, 226. + e, 24.), value, true);
                    Popup::menu(&res).show(|p| {
                        if j == 0 {
                            for (v, t) in [(false, "Clipping"), (true, "DC Offset")] {
                                if p.button(t).clicked() {
                                    self.desk.dc = v;
                                    self.desk.findings.clear();
                                    p.close();
                                }
                            }
                        } else {
                            p.label("Default");
                        }
                    });
                }
                if button(u, rect(x + 8., y + 90., 80., 24.), "Scan", false).clicked() {
                    let a = a.clone();
                    let dc = self.desk.dc;
                    self.cancellable_work("Scanning samples…", move || {
                        let mut found = vec![];
                        let stats = { let _pass = crate::progress::part(0, 1, 2); a.stats()? };
                        let _scan = crate::progress::part(1, 1, 2);
                        for c in 0..a.ch {
                            if dc {
                                if stats.dc[c].abs() > 0.00001 {
                                    found.push((0, a.len(), c));
                                }
                                continue;
                            }
                            let mut start = None;
                            for i in 0..=a.len() {
                                if i % 32768 == 0 {
                                    crate::progress::report(c * a.len() + i, a.x.len())?;
                                }
                                if i < a.len() && a.x.sample(i * a.ch + c).abs() >= 1. {
                                    start.get_or_insert(i);
                                } else if let Some(begin) = start.take() {
                                    found.push((begin, i, c));
                                    if found.len() >= 10000 {
                                        break;
                                    }
                                }
                            }
                        }
                        found.sort();
                        Ok(Done::Findings(stats, found))
                    });
                }
                if button(u, rect(x + 92., y + 90., 80., 24.), "Select all", false).clicked() {
                    *cmd = "Select all".into();
                }
                if button(
                    u,
                    rect(x + 176. + e, y + 90., 116., 24.),
                    if self.desk.dc {
                        "Remove DC"
                    } else {
                        "Normalize peak"
                    },
                    false,
                )
                .clicked()
                {
                    *cmd = if self.desk.dc {
                        "Remove DC"
                    } else {
                        "Normalize peak"
                    }
                    .into();
                }
                let cols = columns(
                    u,
                    "diagnostics",
                    rect(x + 4., y + 124., 292. + e, 24.),
                    [99., 101., 92.],
                );
                row(
                    u,
                    rect(x + 4., y + 124., 292. + e, 24.),
                    &cols,
                    &["Start", "Duration", "Channel"],
                    true,
                    false,
                );
                let mut list = child(
                    u,
                    rect(x + 4., y + 148., 292. + e, r.height() - 154.),
                    "results",
                );
                ScrollArea::vertical().show_rows(
                    &mut list,
                    24.,
                    self.desk.findings.len(),
                    |ui, range| {
                        for i in range {
                            let (l, h, c) = self.desk.findings[i];
                            let rr = ui.allocate_space(vec2(292. + e, 24.)).1;
                            let Some(d) = self.docs.get_mut(self.idx) else {
                                return;
                            };
                            let sr = d.snap.a.sr;
                            row(
                                ui,
                                rr,
                                &cols,
                                &[&time(l, sr), &format!("{} smp", h - l), ["L", "R"][c]],
                                false,
                                d.sel == [l, h],
                            );
                            if hit(ui, rr).clicked() && h <= d.snap.a.len() {
                                d.pos = l;
                                d.sel = [l, h];
                                if d.snap.a.ch == 2 {
                                    d.mask = [c == 0, c == 1];
                                }
                            }
                        }
                    },
                );
            }
        }
    }
    pub(super) fn comparison(&mut self, u: &mut Ui, r: Rect, cmd: &mut String) {
        let q = 1;
        self.queue_drop(u, r, q);
        let export = "Match export";
        let can_export = self.command_available(export);
        let x = r.left();
        let y = r.top();
        if panel_icon(u, x + 4., y + 30., "Open file", false).clicked() {
            *cmd = "Open".into();
        }
        if !self.docs.iter().any(|d| d.queues[q].selected) {
            inactive_icon(u, x + 2. + PANEL_STEP, y + 30., "Trash");
        } else if panel_icon(u, x + 4. + PANEL_STEP, y + 30., "Trash", false)
            .on_hover_text("Remove selected files from queue")
            .clicked()
        {
            for d in &mut self.docs {
                if d.queues[q].selected {
                    d.queues[q].included = false;
                    d.queues[q].present = false;
                    d.queues[q].selected = false;
                }
            }
        }
        if action_button(u, rect(x + 56., y + 32., 62., 24.), "Scan", can_export) {
            *cmd = "Scan queue".into();
        }
        txt(
            u,
            rect(x + 128., y + 32., 350., 24.),
            format!(
                "{} files   •   {} scanned",
                self.docs.iter().filter(|d| d.queues[q].present).count(),
                self.docs
                    .iter()
                    .filter(|d| d.queues[q].present && d.stats.is_some())
                    .count()
            ),
            DIM,
        );
        let mut list = child(u, rect(x + 4., y + 60., r.width() - 8., 108.), "compare");
        let o = &mut self.prefs.export;
        let mut pick = None;
        ScrollArea::both().auto_shrink([false, false]).show(&mut list, |ui| {
            let rr = ui.allocate_space(vec2(1280., 24.)).1;
            let cols = columns(
                ui,
                "comparison",
                rr,
                [226., 106., 150., 100., 146., 130., 122., 120., 180.],
            );
            row(
                ui,
                rr,
                &cols,
                &[
                    "File",
                    "Status",
                    "Integrated (LUFS)",
                    "Range (LU)",
                    "True peak (dBTP)",
                    "RMS (dBFS)",
                    "Peak (dBFS)",
                    "Clipped (%)",
                    "Target gain (dB)",
                ],
                true,
                false,
            );
            for (i, d) in self.docs.iter_mut().enumerate() {
                if !d.queues[q].present {
                    continue;
                }
                let rr = ui.allocate_space(vec2(1280., 24.)).1;
                let mut values = vec![
                    d.name(),
                    if !d.queues[q].included {
                        "Skipped"
                    } else if d.stats.is_some() {
                        "Scanned"
                    } else {
                        "Queued"
                    }
                    .into(),
                ];
                if let Some(s) = d.stats {
                    for v in [
                        s.lufs,
                        s.lra,
                        db(s.tp),
                        db(s.rms),
                        db(s.peak),
                        s.clips as f32 * 100. / d.snap.a.x.len() as f32,
                        o.target - s.lufs,
                    ] {
                        values.push(format!("{v:.2}"));
                    }
                } else {
                    values.resize(9, "—".into());
                }
                row(
                    ui,
                    rr,
                    &cols,
                    &values.iter().map(String::as_str).collect::<Vec<_>>(),
                    false,
                    d.queues[q].selected,
                );
                let response = hit(ui, rr);
                if response.clicked() {
                    if response.interact_pointer_pos().is_some_and(|p| {
                        p.x >= rr.left() + cols[0] && p.x < rr.left() + cols[0] + cols[1]
                    }) {
                        d.queues[q].included = !d.queues[q].included;
                    } else {
                        pick = Some(i);
                    }
                }
            }
            if let Some(i) = pick {
                let multi = ui.input(|v| v.modifiers.command);
                for (j, d) in self.docs.iter_mut().enumerate() {
                    if j == i {
                        d.queues[q].selected = !multi || !d.queues[q].selected;
                    } else if !multi {
                        d.queues[q].selected = false;
                    }
                }
            }
        });
        let yy = r.bottom() - 26.;
        if r.width() >= 720. {
            txt(u, rect(x + 8., yy, 134., 24.), "ITU-R BS.1770", DIM);
            side::targets(u, o, x + 146., yy);
            check(
                u,
                rect(x + 445., yy, 140., 24.),
                "True peak limiter",
                &mut o.limiter,
            );
        } else {
            side::targets(u, o, x + 6., yy);
        }
        if r.width() > 1030. {
            txt(u, rect(x + 604., yy, 90., 24.), "Look-ahead", QUIET);
            numeric(
                u,
                rect(x + 690., yy, 68., 24.),
                DragValue::new(&mut o.look).suffix(" ms").range(1.0..=100.),
            );
            txt(u, rect(x + 765., yy, 60., 24.), "Release", QUIET);
            numeric(
                u,
                rect(x + 823., yy, 70., 24.),
                DragValue::new(&mut o.release)
                    .suffix(" ms")
                    .range(10.0..=2000.),
            );
        }
        if action_button(
            u,
            rect(r.right() - 128., yy, 124., 24.),
            "Match selected",
            can_export,
        ) {
            o.normalize = true;
            *cmd = export.into();
        }
    }
    pub(super) fn frequency(&mut self, u: &mut Ui, r: Rect) {
        let Some(doc) = self.docs.get(self.idx) else {
            return;
        };
        let x = r.left() + 8.;
        let y = r.top() + 68.;
        let w = r.width() - 16.;
        let d = &mut self.desk;
        let n = if d.fft == 0 { 2048 } else { d.fft };
        let live = self.player.is_some();
        let (a, [l, h]) = if let Some(player) = &self.player {
            let end = player.cursor.load(Ordering::Relaxed).min(player.end).max(1);
            (&player.source, [end.saturating_sub(n), end])
        } else {
            (&doc.snap.a, doc.range())
        };
        let sr = a.sr as f32;
        let narrow = w < 524.;
        if !narrow {
            txt(u, rect(x + 8., y + 7., 42., 24.), "Scale", QUIET);
        }
        for (dx, width, t, v) in [
            (50., 112., ["Logarithmic", "Linear"], &mut d.linear),
            (174., 104., ["Average", "Peak"], &mut d.peak),
            (290., 78., ["Area", "Line"], &mut d.line),
        ] {
            let res = button(
                u,
                rect(x + dx - if narrow { 46. } else { 0. }, y + 7., width, 24.),
                t[*v as usize],
                true,
            );
            Popup::menu(&res).show(|ui| {
                for (i, t) in t.iter().enumerate() {
                    if ui.button(*t).clicked() {
                        *v = i == 1;
                        self.spectrum.clear();
                        ui.close();
                    }
                }
            });
        }
        let btn = button(
            u,
            if narrow {
                rect(x + w - 65., y + 7., 60., 24.)
            } else {
                rect(x + w - 146., y + 7., 134., 24.)
            },
            if narrow { "Scan" } else { "Scan Selection" },
            false,
        );
        if live || self.spectrum.is_empty() || btn.clicked() {
            use rustfft::{FftPlanner, num_complex::Complex32};
            if d.plan.as_ref().is_none_or(|f| f.len() != n) {
                d.plan = Some(FftPlanner::<f32>::new().plan_fft_forward(n));
            }
            let fft = d.plan.as_ref().unwrap();
            let mut data = vec![Complex32::default(); n];
            let mut bins = vec![0f32; n / 2 + 1];
            let mut blocks = 0;
            let stride = if live { n } else { (n / 2).max((h - l) / 512) };
            for start in (l..h).step_by(stride) {
                for c in 0..a.ch {
                    if !doc.mask[c] {
                        continue;
                    }
                    data.fill(Complex32::default());
                    for (i, b) in data.iter_mut().take(h - start).enumerate() {
                        let phase = i as f32 * std::f32::consts::TAU / n as f32;
                        let window = if d.rect_window { 1. } else { 1. - phase.cos() };
                        b.re = a.x.sample((start + i) * a.ch + c) * window;
                    }
                    fft.process(&mut data);
                    blocks += 1;
                    for (b, v) in bins.iter_mut().zip(&data) {
                        let p = v.norm_sqr();
                        if d.peak { *b = b.max(p) } else { *b += p }
                    }
                }
            }
            self.spectrum = bins
                .into_iter()
                .map(|p| {
                    db((p / if d.peak { 1. } else { blocks.max(1) as f32 }).sqrt() * 2. / n as f32)
                })
                .collect();
        }
        let colors = [
            0xef747c, 0xec9d5e, 0xe5d360, 0xa5d85a, 0x63c795, 0x5ccdd5, 0x72a6f0, 0xcc8de5,
        ]
        .map(|v| Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8));
        d.holds.resize_with(8, Vec::new);
        let (hx, hy, extra) = if w > 780. {
            (x + 390., y + 7., 0.)
        } else {
            (x + 8., y + 35., 28.)
        };
        txt(u, rect(hx, hy, 36., 24.), "Hold", QUIET);
        for (i, c) in colors.iter().enumerate() {
            let b = rect(hx + 40. + i as f32 * 24., hy + 2., 20., 20.);
            let res = hit(u, b).on_hover_text("Capture / clear trace");
            if res.clicked() {
                if d.holds[i].is_empty() {
                    d.holds[i] = self.spectrum.clone();
                    d.hold_rates[i] = a.sr;
                } else {
                    d.holds[i].clear();
                }
            }
            let active = !d.holds[i].is_empty();
            u.painter().rect(
                b.shrink(1.),
                3.,
                if active { *c } else { FIELD },
                (1.5, *c),
                StrokeKind::Inside,
            );
            if active {
                glyph(u.painter(), b.center(), "Check", BG);
            }
        }
        let graph = rect(x, y + 38. + extra, w, r.bottom() - y - 164. - extra);
        if graph.height() < 42. || graph.width() < 90. {
            return;
        }
        let plot = rect(
            graph.left(),
            graph.top(),
            graph.width() - 50.,
            graph.height() - 26.,
        );
        block(u, graph, FIELD);
        block(u, plot, BG);
        block(u, rect(plot.right(), graph.top(), 2., graph.height()), BASE);
        block(
            u,
            rect(graph.left(), plot.bottom(), graph.width(), 2.),
            BASE,
        );
        text(
            u,
            rect(plot.right() + 2., plot.bottom() + 2., 48., 24.),
            "Hz",
            DIM,
            10.,
            Align2::CENTER_CENTER,
            1,
        );
        let max = (sr / 2.).min(20000.);
        let freq = |hz: f32| {
            plot.left()
                + plot.width()
                    * if d.linear {
                        hz / max
                    } else {
                        (hz / 20.).log10() / (max / 20.).log10()
                    }
        };
        let level = |v: f32| plot.top() - v.clamp(-100., 0.) * plot.height() / 100.;
        let p = u.painter().clone();
        let step = if plot.height() < 190. { 20 } else { 10 };
        for i in (0..=100).step_by(if plot.height() < 240. { 5 } else { 2 }) {
            let yy = level(-(i as f32)).round();
            let major = i % step == 0;
            block(
                u,
                rect(plot.right() + 2., yy, if major { 6. } else { 3. }, 1.),
                if major { QUIET } else { GRID },
            );
            if major {
                if i > 0 && i < 100 {
                    p.hline(plot.x_range(), yy, (1., GRID));
                }
                let center = yy.clamp(plot.top() + 7., plot.bottom() - 7.);
                let label = if i == 0 {
                    "0 dB".into()
                } else {
                    format!("-{i}")
                };
                text(
                    u,
                    rect(plot.right() + 12., center - 7., 36., 14.),
                    label,
                    DIM,
                    10.,
                    Align2::LEFT_CENTER,
                    1,
                );
            }
        }
        let mut ticks = vec![];
        if d.linear {
            let parts = if plot.width() > 810. { 10 } else { 5 };
            for i in 0..=parts * 5 {
                ticks.push((max * i as f32 / (parts * 5) as f32, i % 5 == 0));
            }
        } else {
            for decade in [10., 100., 1000., 10000.] {
                for m in 1..10 {
                    let f = decade * m as f32;
                    if f >= 20. && f < max {
                        ticks.push((f, m == 1 || m == 2 || m == 5));
                    }
                }
            }
            ticks.push((max, true));
        }
        let mut last = plot.left() - 60.;
        for (f, major) in ticks {
            let xx = freq(f).round();
            let label_x = xx.clamp(plot.left() + 18., plot.right() - 18.);
            let show = major
                && (f == max || (label_x - last >= 43. && plot.right() - 18. - label_x >= 43.));
            block(
                u,
                rect(xx, plot.bottom() + 2., 1., if show { 6. } else { 3. }),
                if show { QUIET } else { GRID },
            );
            if !show {
                continue;
            }
            last = label_x;
            if xx > plot.left() + 1. && xx < plot.right() - 1. {
                p.vline(xx, plot.y_range(), (1., GRID));
            }
            let label = if f >= 1000. && f % 1000. == 0. {
                format!("{}k", f / 1000.)
            } else {
                format!("{f:.0}")
            };
            text(
                u,
                rect(label_x - 21., plot.bottom() + 8., 42., 16.),
                label,
                DIM,
                10.,
                Align2::CENTER_CENTER,
                1,
            );
        }
        let q = p.with_clip_rect(plot);
        for (j, values) in std::iter::once(&self.spectrum)
            .chain(d.holds.iter())
            .enumerate()
        {
            if values.len() < 2 {
                continue;
            }
            let mut points: Vec<_> = values
                .iter()
                .enumerate()
                .skip(1)
                .map(|(i, &v)| {
                    pos2(
                        freq(
                            i as f32
                                * if j == 0 {
                                    sr
                                } else {
                                    d.hold_rates[j - 1] as f32
                                }
                                / (2. * (values.len() - 1) as f32),
                        ),
                        level(v),
                    )
                })
                .collect();
            if points[0].x > plot.left() {
                points.insert(0, pos2(plot.left(), points[0].y));
            }
            if !d.line && j == 0 {
                let mut mesh = Mesh::default();
                for pt in &points {
                    let i = mesh.vertices.len() as u32;
                    mesh.colored_vertex(*pt, DARK);
                    mesh.colored_vertex(pos2(pt.x, plot.bottom()), DARK);
                    if i > 0 {
                        mesh.add_triangle(i - 2, i - 1, i);
                        mesh.add_triangle(i - 1, i, i + 1);
                    }
                }
                q.add(Shape::mesh(mesh));
            }
            q.add(Shape::line(
                points,
                (1.2, if j == 0 { WAVE } else { colors[j - 1] }),
            ));
        }
        let by = graph.bottom() + 12.;
        txt(u, rect(x + 8., by, 120., 24.), "Advanced", INK);
        txt(u, rect(x + 8., by + 28., 32., 24.), "FFT", QUIET);
        let res = button(u, rect(x + 40., by + 28., 80., 24.), &n.to_string(), true);
        Popup::menu(&res).show(|ui| {
            for v in [512, 1024, 2048, 4096, 8192, 16384, 32768] {
                if ui.button(v.to_string()).clicked() {
                    d.fft = v;
                    self.spectrum.clear();
                    ui.close();
                }
            }
        });
        txt(u, rect(x + 132., by + 28., 60., 24.), "Window", QUIET);
        if button(
            u,
            rect(x + 192., by + 28., 120., 24.),
            if d.rect_window { "Rectangular" } else { "Hann" },
            true,
        )
        .clicked()
        {
            d.rect_window = !d.rect_window;
            self.spectrum.clear();
        }
        if w >= 510. {
            txt(
                u,
                rect(x + 338., by + 28., 164., 24.),
                "0 dB reference     0 dBFS",
                DIM,
            );
        }
        if let Some((i, v)) = self
            .spectrum
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(b.1))
        {
            mono(
                u,
                if w < 750. {
                    rect(x + 120., by, 260., 24.)
                } else {
                    rect(x + 510., by + 28., 240., 24.)
                },
                format!("Peak   {:.1} Hz   {:.1} dB", i as f32 * sr / n as f32, v),
                M,
            );
        }
    }
}
