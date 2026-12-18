use super::*;
pub(super) fn flag(p: &Painter, x: f32, y: f32, c: Color32) {
    marker(p, x, y, 1., c);
}
pub(super) fn marker(p: &Painter, x: f32, y: f32, scale: f32, c: Color32) {
    p.add(Shape::convex_polygon(
        [(0., 0.), (12., 0.), (12., 8.), (6., 15.), (0., 8.)]
            .map(|(a, b)| pos2(x + (a - 6.) * scale, y + b * scale))
            .to_vec(),
        c,
        Stroke::NONE,
    ));
}
// Keep the document and undo history untouched until Stop.
pub(super) fn take_view([left, right]: [usize; 2], len: usize, head: usize) -> [usize; 2] {
    let span = (right - left).max(1).min(len);
    let start = if head < left {
        head.saturating_sub(span / 10)
    } else {
        left.max(head.saturating_sub(span - span / 10))
    };
    let start = start.min(len - span);
    [start, start + span]
}

struct LiveTake<'a> {
    input: &'a crate::capture::Capture,
    start: usize,
    end: usize,
    frames: usize,
}

impl LiveTake<'_> {
    fn bounds(&self, d: &Doc, c: usize, i: usize, e: usize) -> (f32, f32) {
        if self.start == self.end || e <= self.start || i >= self.end {
            return d.minmax(c, i, e);
        }
        let source = |t: usize| {
            (t.saturating_sub(self.start) as u64 * self.input.sr as u64
                / d.snap.a.sr as u64) as usize
        };
        let first = source(i).min(self.frames - 1);
        let last = source(e.min(self.end)).clamp(first + 1, self.frames);
        let (mut lo, mut hi) = self.input.bounds(c, first, last);
        // A pixel can straddle either punch boundary.
        for (l, r) in [(i, self.start), (self.end, e)] {
            if l < r {
                let (a, b) = d.minmax(c, l, r);
                lo = lo.min(a);
                hi = hi.max(b);
            }
        }
        (lo, hi)
    }
}

fn draw_signal(
    p: &Painter,
    d: &Doc,
    c: usize,
    r: Rect,
    [l, h]: [usize; 2],
    zoom: f32,
    nav: bool,
    wave: Color32,
    gain: f32,
    fade: Option<Fade>,
    live: Option<&LiveTake>,
) {
    let q = p.with_clip_rect(r);
    let width = r.width().ceil() as usize;
    let n = h - l;
    let [begin, end] = d.range();
    let scale = amp(gain);
    let y = |v: f32, i: usize| {
        let v = if d.mask[c] && i >= begin && i < end {
            v * scale
        } else {
            v
        };
        let v = if d.mask[c] {
            v * fade.map_or(1., |f| f.gain(i))
        } else {
            v
        };
        r.center().y - v * zoom * r.height() * 0.5
    };
    let color = |i| {
        if nav && !(d.mask[c] && i >= d.sel[0] && i < d.sel[1]) {
            wave
        } else if !d.mask[c] {
            wave.gamma_multiply(0.26)
        } else if i >= d.sel[0] && i < d.sel[1] {
            Color32::from_rgb(49, 88, 76)
        } else {
            wave
        }
    };
    if n < width {
        let mut prev = None;
        let end = live.map_or(h, |t| h.min(t.end.max(d.snap.a.len())));
        for i in l..end {
            let pt = pos2(
                r.left() + (i - l) as f32 * r.width() / n as f32,
                y(match live {
                    Some(t) if (t.start..t.end).contains(&i) => t.bounds(d, c, i, i + 1).0,
                    _ => d.snap.a.x.sample(i * d.snap.a.ch + c),
                }, i),
            );
            if let Some(last) = prev {
                q.line_segment([last, pt], (1.35, color(i)));
            }
            prev = Some(pt);
            if n * 6 < width {
                q.circle_filled(pt, 2.5, color(i));
            }
        }
        return;
    }
    let mut mesh = Mesh::default();
    for j in 0..=width {
        let i = l + j.min(width - 1) * n / width;
        let mut e = l + (j + 1).min(width) * n / width;
        if let Some(t) = live {
            let end = t.end.max(d.snap.a.len());
            if i >= end {
                break;
            }
            e = e.min(end);
        }
        let (lo, hi) = live.map_or_else(|| d.minmax(c, i, e), |t| t.bounds(d, c, i, e));
        let x = r.left() + j as f32;
        let idx = mesh.vertices.len() as u32;
        let col = color(i);
        mesh.colored_vertex(pos2(x, y(hi, i) - 0.35), col);
        mesh.colored_vertex(pos2(x, y(lo, i) + 0.35), col);
        if j > 0 {
            mesh.add_triangle(idx - 2, idx - 1, idx);
            mesh.add_triangle(idx, idx - 1, idx + 1);
        }
    }
    q.add(Shape::mesh(mesh));
}
impl App {
    pub(super) fn wave(&mut self, u: &mut Ui, r: Rect, cmd: &mut String) {
        fill(u, r, PANEL);
        let left = r.left();
        let top = r.top();
        let w = r.width();
        let mut tabs = child(u, rect(left, top, w - 68., 28.), "tabs");
        let mut select = None;
        ScrollArea::horizontal().show(&mut tabs, |ui| {
            ui.horizontal(|ui| {
                for (i, d) in self.docs.iter().enumerate() {
                    if i != self.idx && !self.desk.all_tabs && !self.desk.no_left {
                        continue;
                    }
                    let width = (d.name().len() as f32 * 6.4 + 52.).clamp(174., 220.);
                    let tr = ui.allocate_space(vec2(width, 28.)).1;
                    let caption = if i == self.idx {
                        let mut v = d.name();
                        if v.chars().count() > ((width - 60.) / 6.4) as usize {
                            v = v
                                .chars()
                                .take(((width - 66.) / 6.4) as usize)
                                .collect::<String>()
                                + "…";
                        }
                        v
                    } else {
                        d.name()
                    };
                    if tab(ui, tr, &caption, i == self.idx)
                        .on_hover_text(d.name())
                        .clicked()
                    {
                        select = Some(i);
                    }
                    if i == self.idx {
                        let cr = rect(tr.right() - 40., top, 24., 26.);
                        glyph(ui.painter(), cr.center(), "Small close", DIM);
                        if hit(ui, cr).clicked() {
                            *cmd = "Close".into();
                        }
                    }
                }
            });
        });
        if let Some(i) = select {
            self.switch(i)
        }
        if self.desk.freq && close_panel(u, r.right() - 60., top) {
            *cmd = "Frequency analysis".into();
        }
        let nav = rect(left + 8., top + 32., w - 90., 32.);
        fill(u, nav, BG);
        if self.docs.is_empty() {
            inactive_icon(u, r.right() - 36., top + 34., "Fit all");
        } else if icon(u, r.right() - 36., top + 34., "Fit all", false).clicked() {
            *cmd = "Fit".into();
        }
        let o = &self.prefs.options;
        let wave = WAVE;
        let y = r.bottom() - 40.;
        let body = rect(left + 8., top + 118., w - 90., y - top - 118.);
        block(
            u,
            rect(left + 8., body.top(), body.width() + 10., body.height()),
            BG,
        );
        let tx = if w < 700. { left + 225. } else { r.center().x };
        for (name, offset) in [
            ("Back", -112.),
            ("Forward", -80.),
            ("Loop", -48.),
            ("Stop", -16.),
            ("Pause", 16.),
            ("Play", 48.),
            ("Record", 80.),
        ] {
            if self.desk.capture.is_some() && matches!(name, "Pause" | "Stop" | "Record") {
                continue;
            }
            if self.desk.capture.is_some() || !self.command_available(name) {
                inactive_icon(
                    u,
                    tx + offset * if w < 700. { 0.88 } else { 1. },
                    y + 6.,
                    name,
                );
                continue;
            }
            let res = icon(
                u,
                tx + offset * if w < 700. { 0.88 } else { 1. },
                y + 6.,
                name,
                (name == "Loop" && self.repeat) || (name == "Play" && self.player.is_some()),
            );
            if res.clicked() {
                match name {
                    "Loop" => self.repeat = !self.repeat,
                    "Pause" => self.player = None,
                    "Play" if self.player.is_some() => {}
                    "Back" | "Forward" => {
                        if let Some(d) = self.docs.get_mut(self.idx) {
                            self.player = None;
                            d.pos = if name == "Back" { 0 } else { d.snap.a.len() };
                            d.sel = [d.pos; 2];
                        }
                    }
                    _ => *cmd = name.into(),
                }
            }
        }
        for (name, dx) in [
            ("Vertical zoom in", 208.),
            ("Vertical zoom out", 178.),
            ("Zoom in", 141.),
            ("Zoom out", 111.),
            ("Fit all", 74.),
        ] {
            if dx > w - 345. {
                continue;
            }
            if self.docs.is_empty() {
                inactive_icon(u, r.right() - dx, y + 6., name);
                continue;
            }
            if icon(u, r.right() - dx, y + 6., name, false).clicked() {
                match name {
                    "Vertical zoom in" => self.zoom = (self.zoom * 2.).min(2048.),
                    "Vertical zoom out" => self.zoom = (self.zoom * 0.5).max(0.125),
                    "Fit all" => *cmd = "Fit".into(),
                    _ => *cmd = name.into(),
                }
            }
        }
        for dx in [146., 81.] {
            if dx > w - 345. {
                continue;
            }
            block(u, rect(r.right() - dx, y + 11., 1., 18.), GRID);
        }
        let live = self.desk.record_at.zip(self.desk.capture.as_ref()).map(|(start, input)| {
            let frames = input.frames();
            let end = start + (frames as f64 * self.desk.new_rate as f64 / input.sr as f64).round() as usize;
            LiveTake { input, start, end, frames }
        });
        if let Some(t) = &live {
            u.painter().text(pos2(left + 10., y + 20.), Align2::LEFT_CENTER,
                if self.desk.samples { t.end.to_string() } else { time(t.end, self.desk.new_rate) },
                FontId::monospace(16.), M);
        } else if let Some(d) = self.docs.get_mut(self.idx) {
            let tr = rect(left + 10., y + 6., 104., 28.);
            let mut clock = child(u, tr, "transport-clock");
            clock.style_mut().override_font_id = Some(FontId::monospace(16.));
            if time_value(
                &mut clock,
                tr,
                &mut d.pos,
                d.snap.a.len(),
                d.snap.a.sr,
                self.desk.samples,
                M,
            ) {
                self.player = None;
                d.sel = [d.pos; 2];
            }
        } else {
            let tr = rect(left + 10., y + 6., 104., 28.);
            let mut clock = child(u, tr, "transport-clock");
            clock.style_mut().override_font_id = Some(FontId::monospace(16.));
            time_value(&mut clock, tr, &mut 0, 0, 48000, self.desk.samples, M);
        }
        let Some(d) = self.docs.get_mut(self.idx) else {
            let r = Rect::from_center_size(body.center(), vec2(162., 32.));
            if button(u, r, "Open or drop audio files", false).clicked() {
                *cmd = "Open".into();
            }
            return;
        };
        if live.is_none() {
            d.scale.resize(&mut d.view, d.snap.a.len(), body.width());
        }
        let a = &d.snap.a;
        // Reserve visible space ahead of the head without writing silence.
        let n = live.as_ref().map_or(a.len(), |t| {
            a.len().max(t.end + (d.view[1] - d.view[0]) / 10)
        });
        let k = a.ch;
        let sr = a.sr;
        if let Some(player) = &self.player {
            d.pos = (player.cursor.load(Ordering::Relaxed) + player.offset).min(n);
            if self.desk.follow {
                follow(&mut d.view, n, d.pos, o.centered);
            }
        }
        let [l, h] = live.as_ref().map_or(d.view, |t| take_view(d.view, n, t.end));
        let span = h - l;
        let (major, minor) = ruler::steps(span, body.width(), sr, self.desk.samples);
        let inner = nav.shrink2(vec2(0., 1.));
        let navx = |i: usize| inner.left() + inner.width() * i as f32 / n as f32;
        for c in 0..k {
            let height = inner.height() / k as f32;
            if d.mask[c] && d.sel[0] < d.sel[1] {
                let start = navx(d.sel[0]);
                let width = (navx(d.sel[1]) - start).max(1.);
                block(
                    u,
                    rect(
                        start.min(inner.right() - 1.),
                        inner.top() + height * c as f32,
                        width,
                        height - 1.,
                    ),
                    SEL,
                );
            }
            draw_signal(
                u.painter(),
                d,
                c,
                rect(
                    inner.left(),
                    inner.top() + height * c as f32,
                    inner.width(),
                    height - 1.,
                ),
                [0, n],
                1.,
                true,
                wave,
                self.desk.gain,
                None,
                live.as_ref(),
            );
        }
        u.painter().vline(navx(live.as_ref().map_or(d.pos, |t| t.end)), inner.y_range(), (1., RED));
        let visible = Rect::from_x_y_ranges(navx(l)..=navx(h), nav.y_range());
        u.painter()
            .rect_filled(visible, 0., Color32::from_white_alpha(22));
        u.painter()
            .rect_stroke(visible, 0., (1., M), StrokeKind::Inside);
        let res = u.interact(nav, Id::new("navigator"), Sense::click_and_drag());
        if (res.clicked() || res.dragged())
            && let Some(pt) = res.interact_pointer_pos()
        {
            let i = ((pt.x - inner.left()) / inner.width() * n as f32) as usize;
            let key = res.id.with("offset");
            if res.drag_started() {
                let origin = u.input(|i| i.pointer.press_origin()).unwrap_or(pt);
                let grab = if visible.contains(origin) {
                    (((origin.x - navx(l)) / inner.width()) * n as f32).round() as usize
                } else {
                    span / 2
                };
                u.data_mut(|d| d.insert_temp(key, grab));
            }
            let offset = if res.clicked() {
                span / 2
            } else {
                u.data(|d| d.get_temp(key)).unwrap_or(span / 2)
            };
            let start = i.saturating_sub(offset).min(n - span);
            d.view = [start, start + span];
        }
        for (i, x) in [navx(l), navx(h)].into_iter().enumerate() {
            let rr = rect(x - 6., nav.top() + 1., 12., 30.);
            fill(u, rr, RAISED);
            for dx in [-2., 1.] {
                block(u, rect(x + dx, rr.top() + 5., 1., 20.), QUIET);
            }
            let grip = u
                .interact(rr, Id::new(("grip", i)), Sense::drag())
                .on_hover_cursor(CursorIcon::ResizeHorizontal);
            if grip.dragged()
                && let Some(p) = grip.interact_pointer_pos()
            {
                let val = ((p.x - inner.left()) / inner.width() * n as f32).round() as usize;
                d.view[i] = if i == 0 {
                    val.min(h - 1)
                } else {
                    val.clamp(l + 1, n)
                };
            }
        }
        if self.desk.freq {
            block(
                u,
                rect(left + 8., top + 68., w - 16., r.height() - 108.),
                PANEL,
            );
            return;
        }
        let x = |i: usize| body.left() + (i as f64 - l as f64) as f32 / span as f32 * body.width();
        let f = |x: f32| ((x - body.left()) / body.width()).clamp(0., 1.);
        let pos = |x: f32| (l + (f(x) * span as f32).round() as usize).min(h);
        let ruler = rect(left + 8., top + 86., w - 16., 32.);
        fill(u, ruler, FIELD);
        fill(
            u,
            Rect::from_min_max(body.right_top(), pos2(ruler.right(), body.bottom())),
            FIELD,
        );
        block(u, rect(body.right(), body.top(), 2., body.height()), BASE);
        let timeline = rect(body.left(), ruler.top(), body.width(), body.height() + 32.);
        let p = u.painter().with_clip_rect(timeline);
        let response = u
            .interact(body, Id::new("wave"), Sense::click_and_drag())
            .on_hover_cursor(CursorIcon::Text);
        if let Some(pt) = response.interact_pointer_pos() {
            let snap = |i: usize| {
                if self.desk.snap {
                    ruler::snap(
                        i,
                        a,
                        self.desk.snap_mode,
                        major,
                        minor,
                        (span as f32 * 6. / body.width()).ceil() as usize,
                    )
                } else {
                    i
                }
            };
            if response.clicked_by(PointerButton::Primary) {
                let next = snap(pos(pt.x));
                d.sel = if u.input(|i| i.modifiers.shift) {
                    [next.min(d.pos), next.max(d.pos)]
                } else {
                    [next; 2]
                };
                d.pos = d.sel[0];
                self.player = None;
            }
            if response.double_clicked() {
                d.sel = [0, n];
                d.pos = 0;
            }
            if response.drag_started() {
                self.anchor = snap(pos(u.input(|i| i.pointer.press_origin()).unwrap_or(pt).x));
                self.player = None;
            }
            if response.dragged_by(PointerButton::Primary) {
                {
                    let b = snap(pos(pt.x));
                    d.sel = [self.anchor.min(b), self.anchor.max(b)];
                    d.pos = d.sel[0];
                }
            }
        }
        response.context_menu(|ui| {
            for name in [
                "Cut",
                "Copy",
                "Paste",
                "Crop",
                "Delete",
                "Insert silence",
                "Gain",
                "Normalize peak",
                "Fade in",
                "Fade out",
                "Add marker",
                "Zoom selection",
                "Fit",
            ] {
                if ui.button(name).clicked() {
                    *cmd = name.into();
                    ui.close();
                }
            }
        });
        let pan = rect(body.center().x - 16., ruler.top() + 1., 32., 8.);
        let head_rect = rect(x(d.pos) - 7., body.top() - 16., 14., 16.).intersect(ruler);
        let bar = u
            .interact(
                rect(body.left(), ruler.top(), body.width(), 32.),
                Id::new("time-ruler"),
                Sense::click_and_drag(),
            )
            .on_hover_cursor(CursorIcon::Default);
        if bar.hovered()
            && d.sel[0] != d.sel[1]
            && u.input(|i| {
                i.pointer
                    .hover_pos()
                    .is_some_and(|pt| d.sel.iter().any(|&v| (pt.x - x(v)).abs() < 5.))
            })
        {
            u.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
        }
        if bar.clicked()
            && let Some(pt) = bar.interact_pointer_pos()
        {
            let at = pos(pt.x);
            d.pos = if self.desk.snap {
                ruler::snap(at, a, self.desk.snap_mode, major, minor, (span as f32 * 6. / body.width()).ceil() as usize)
            } else { at };
            if d.sel[0]==d.sel[1] { d.sel = [d.pos; 2]; }
            self.player = None;
        }
        if bar.drag_started_by(PointerButton::Primary)
            && let Some(pt) = u.input(|i| i.pointer.press_origin())
        {
            let [a, b] = d.sel;
            let mode = if span < n && pan.contains(pt) {
                4
            } else if head_rect.contains(pt)
                && (a == b || (pt.x - x(a)).abs() > 5. && (pt.x - x(b)).abs() > 5.)
            {
                5
            } else if a == b {
                0
            } else if (pt.x - x(a)).abs() < 5. {
                1
            } else if (pt.x - x(b)).abs() < 5. {
                2
            } else if pt.x > x(a) && pt.x < x(b) {
                3
            } else {
                0
            };
            self.desk.ruler_origin = Some((if mode == 4 { l } else { pos(pt.x) }, d.sel, mode));
            self.player = None;
        }
        if bar.dragged_by(PointerButton::Primary)
            && let Some((anchor, [a, b], mode)) = self.desk.ruler_origin
            && let Some(pt) = bar.interact_pointer_pos()
        {
            let snap = |i| {
                if self.desk.snap {
                    ruler::snap(
                        i,
                        &d.snap.a,
                        self.desk.snap_mode,
                        major,
                        minor,
                        (span as f32 * 6. / body.width()).ceil() as usize,
                    )
                } else {
                    i
                }
            };
            let next = pos(pt.x);
            if mode == 5 {
                d.pos = snap(next);
                if a == b {
                    if d.sel[0]==d.sel[1] { d.sel = [d.pos; 2]; }
                }
                u.ctx().set_cursor_icon(CursorIcon::Grabbing);
            } else if mode == 4 {
                u.ctx().set_cursor_icon(CursorIcon::Grabbing);
                let start = (anchor as f64
                    - (pt.x - u.input(|i| i.pointer.press_origin()).unwrap_or(pt).x) as f64
                        * span as f64
                        / body.width() as f64)
                    .round()
                    .clamp(0., (n - span) as f64) as usize;
                d.view = [start, start + span];
            } else {
                d.sel = match mode {
                    1 => [snap(next), b],
                    2 => [a, snap(next)],
                    3 => {
                        u.ctx().set_cursor_icon(CursorIcon::Grabbing);
                        let start = snap((a + next).saturating_sub(anchor)).min(n - (b - a));
                        [start, start + (b - a)]
                    }
                    _ => [snap(anchor), snap(next)],
                };
                d.sel.sort();
                d.pos = d.sel[0];
            }
        }
        if bar.drag_stopped() {
            self.desk.ruler_origin = None;
        }
        if response.hovered() || bar.hovered() {
            let (delta, ctrl) = u.input(|i| (i.smooth_scroll_delta.y, i.modifiers.command));
            if delta.abs() > 0.01 {
                let anchor = if o.at_head ^ ctrl {
                    f(x(d.pos))
                } else {
                    u.ctx().pointer_hover_pos().map_or(0.5, |pt| f(pt.x))
                };
                zoom(d, (1. - o.zoom / 100.).powf(delta / 50.), anchor);
            }
        }
        let sel = Rect::from_x_y_ranges(x(d.sel[0])..=x(d.sel[1]), timeline.y_range())
            .intersect(timeline);
        if sel.is_positive() {
            p.rect_filled(sel.intersect(ruler), 0., Color32::from_rgb(43, 56, 52));
            for c in 0..k {
                if d.mask[c] {
                    let ch = body.height() / k as f32;
                    p.rect_filled(
                        sel.intersect(rect(
                            body.left(),
                            body.top() + c as f32 * ch,
                            body.width(),
                            ch,
                        )),
                        0.,
                        SEL,
                    );
                }
            }
        }
        for j in (l.div_ceil(minor) * minor..h).step_by(minor) {
            let xx = x(j).round();
            let full = j % major == 0;
            p.vline(
                xx,
                body.top() - if full { 8. } else { 4. }..=body.top(),
                (1., QUIET),
            );
            if full {
                p.vline(
                    xx,
                    body.y_range(),
                    (1. / u.ctx().pixels_per_point(), WAVE_GRID),
                );
                let label = ruler::stamp(j, sr, major, self.desk.samples);
                let half = label.len() as f32 * 3.2;
                if xx - half > body.left() + 24. && xx + half < body.right() {
                    text(
                        u,
                        rect(xx - 45., ruler.top(), 90., 24.),
                        label,
                        QUIET,
                        10.,
                        Align2::CENTER_CENTER,
                        1,
                    );
                }
            }
        }
        let units = rect(left + 8., ruler.top(), 32., 24.);
        block(u, units, FIELD);
        text(
            u,
            units,
            if self.desk.samples { "smpl" } else { "hms" },
            DIM,
            10.,
            Align2::CENTER_CENTER,
            0,
        );
        if hit(u, units).clicked() {
            self.desk.samples = !self.desk.samples;
        }
        if icon(u, r.right() - 74., ruler.top() + 2., "Snap", self.desk.snap).clicked() {
            self.desk.snap = !self.desk.snap;
        }
        if icon(
            u,
            r.right() - 42.,
            ruler.top() + 2.,
            "Auto-scroll",
            self.desk.follow,
        )
        .clicked()
        {
            self.desk.follow = !self.desk.follow;
        }
        let handles = [
            (false, rect(body.left() + 4., body.top() + 4., 14., 14.)),
            (true, rect(body.right() - 18., body.top() + 4., 14., 14.)),
        ];
        let mut fade = None;
        let mut commit_fade = false;
        if o.fades {
            for (out, handle) in handles {
                if (out && h != n) || (!out && l != 0) {
                    continue;
                }
                let resp = u
                    .interact(handle.expand(2.), Id::new(("fade", out)), Sense::drag())
                    .on_hover_cursor(CursorIcon::ResizeHorizontal)
                    .on_hover_text(if out { "Fade out" } else { "Fade in" });
                if resp.drag_started() {
                    let y = u.input(|i| i.pointer.press_origin()).unwrap_or(handle.center()).y;
                    u.data_mut(|data| data.insert_temp(resp.id.with("origin"), y));
                }
                if resp.dragged() || resp.drag_stopped() {
                    let origin = u.data(|data| data.get_temp::<f32>(resp.id.with("origin"))).unwrap_or(handle.center().y);
                    self.player = None;
                    if let Some(pt) = u.input(|i| i.pointer.latest_pos()) {
                        let at = pos(pt.x);
                        let (start, end) = if out { (at, n) } else { (0, at) };
                        if end > start + 1 {
                            fade = Some(Fade {
                                start,
                                end,
                                out,
                                curve: fade_bend(pt.y - origin),
                                cosine: o.cosine,
                            });
                            commit_fade = resp.drag_stopped();
                        }
                    }
                }
            }
        }
        for c in 0..k {
            let ch = body.height() / k as f32;
            let top = body.top() + c as f32 * ch;
            let mid = top + ch / 2.;
            let right = body.right() + 2.;
            let channel = rect(body.left(), top, body.width(), ch);
            ruler::amplitude(u, channel, c, d, &mut self.zoom, &mut self.desk.amplitude);
            draw_signal(
                &p,
                d,
                c,
                channel,
                [l, h],
                self.zoom,
                false,
                wave,
                self.desk.gain,
                fade,
                live.as_ref(),
            );
            if c > 0 {
                u.painter().hline(
                    left + 8. ..=r.right() - 8.,
                    top,
                    (1.5, Color32::from_rgb(94, 129, 117)),
                );
            }
            if k == 2 {
                let key = rect(right + 50., mid - 8., 20., 16.);
                u.painter()
                    .rect(key, 2., FIELD, (1., GRID), StrokeKind::Inside);
                text(
                    u,
                    key,
                    ["L", "R"][c],
                    if d.mask[c] { INK } else { QUIET },
                    11.,
                    Align2::CENTER_CENTER,
                    0,
                );
                if hit(u, key).clicked() {
                    d.mask[c] = !d.mask[c];
                    if !d.mask[1 - c] {
                        d.mask[1 - c] = true;
                    }
                }
            }
        }
        let marker_radius = (span as f32 * 6. / body.width()).ceil() as usize;
        let starts: std::collections::HashSet<_> =
            d.snap.a.marks.iter().map(|m| m.start).collect();
        let ends: std::collections::HashSet<_> = d.snap.a.marks.iter()
            .filter(|m| m.duration > 0).map(|m| m.start + m.duration).collect();
        let mut resize_marker = None;
        let mut move_marker = None;
        let mut action = None;
        for (index, m) in d.snap.a.marks.iter().enumerate() {
            let mut at = m.start;
            let drag_frame = |response: &Response, edge: f32, resize: bool| {
                let offset = response.id.with("offset");
                if response.drag_started() {
                    let delta = u.input(|i| i.pointer.press_origin()).map_or(0., |p| p.x - edge);
                    u.data_mut(|data| data.insert_temp(offset, delta));
                }
                let pointer = u.input(|i| i.pointer.latest_pos())?;
                let frame = pos(pointer.x - u.data(|data| data.get_temp::<f32>(offset)).unwrap_or(0.));
                Some(if self.desk.snap {
                    ruler::marker_snap(&d.snap.a, index, frame, resize, self.desk.snap_mode,
                        (major, minor), marker_radius)
                } else if resize {
                    frame.clamp((m.start + 1).min(n), n)
                } else {
                    frame.min(n - m.duration)
                })
            };
            if at >= l && at <= h {
                let before = if ends.contains(&at) { 0. } else { 7. };
                let after = if m.duration > 0 {
                    ((x(at + m.duration) - x(at)) * 0.5).min(8.)
                } else {
                    8.
                };
                let response = u
                    .interact(
                        rect(x(at) - before, top + 68., before + after, 18.),
                        Id::new(("marker-drag", self.idx, index)),
                        Sense::click_and_drag(),
                    )
                    .on_hover_cursor(CursorIcon::PointingHand);
                response.context_menu(|ui| {
                    for label in [
                        "Rename marker",
                        "Delete marker",
                        if m.duration > 0 {
                            "Convert to Point"
                        } else {
                            "Convert to Cue Range"
                        },
                    ] {
                        if ui
                            .add_enabled(
                                label != "Convert to Cue Range" || at < n,
                                Button::new(label),
                            )
                            .clicked()
                        {
                            action = Some((index, label));
                            ui.close();
                        }
                    }
                });
                if response.dragged() {
                    u.ctx().set_cursor_icon(CursorIcon::Grabbing);
                }
                if response.dragged() || response.drag_stopped() {
                    if let Some(frame) = drag_frame(&response, x(m.start), false) {
                        at = frame;
                    }
                    if response.drag_stopped() && at != m.start {
                        move_marker = Some((index, at));
                    }
                }
                if response.clicked() {
                    d.pos = at;
                    d.sel = [at, at + m.duration];
                    self.player = None;
                }
            }
            if m.duration>0 {
                let mut end=at+m.duration;
                if end>=l && end<=h {
                    let edge=x(end);
                    let left=(edge-7.).max((edge+x(at))*0.5);
                    // At a shared cut the left half resizes the previous track;
                    // the right half remains available to move the next track.
                    let right = if starts.contains(&end) {edge} else {edge+8.};
                    let resize=u.interact(rect(left,top+68.,right-left,17.),
                        Id::new(("marker-end",self.idx,index)),Sense::click_and_drag())
                        .on_hover_cursor(CursorIcon::ResizeHorizontal);
                    if resize.dragged() || resize.drag_stopped() {
                        if let Some(frame) = drag_frame(&resize, edge, true) {
                            end = frame;
                        }
                        if resize.drag_stopped() && end!=at+m.duration {
                            resize_marker=Some((index,end));
                        }
                    }
                }
                if end>=l && at<=h {
                    let left=x(at.max(l));
                    let right=x(end.min(h));
                    let band=rect(left,top+68.,(right-left).max(1.),17.);
                    fill(u,band,RAISED);
                    u.painter().hline(band.x_range(),band.top()+1.,(2.,QUIET));
                    for (edge,dir) in [(left,1.),(right,-1.)] {
                        let mid=band.center().y;
                        u.painter().add(Shape::convex_polygon(vec![pos2(edge,mid),pos2(edge+dir*5.,mid-5.),pos2(edge+dir*5.,mid+5.)],DIM,Stroke::NONE));
                        if o.guides {
                            p.extend(Shape::dashed_line(&[pos2(edge,ruler.top()),pos2(edge,body.bottom())],(1.,DIM),2.,3.));
                        }
                    }
                    if band.width()>18. {txt(u,band.shrink2(vec2(8.,0.)),&m.name,INK);}
                    if band.width()>16. && hit(u,band.shrink2(vec2(8.,0.))).clicked(){d.pos=at;d.sel=[at,end];self.player=None;}
                }
                continue;
            }
            let i = &at;
            let t = &m.name;
            if *i >= l && *i <= h {
                let xx = x(*i);
                flag(u.painter(), xx, top + 70., QUIET);
                txt(
                    u,
                    rect(xx + 9., top + 68., (r.right() - xx - 10.).min(120.), 18.),
                    t,
                    DIM,
                );
                if o.guides {
                    p.extend(Shape::dashed_line(
                        &[pos2(xx, ruler.top()), pos2(xx, body.bottom())],
                        (1., QUIET),
                        2.,
                        3.,
                    ));
                }
            }
        }
        if d.sel[0] < d.sel[1] {
            for i in d.sel {
                let edge = x(i);
                p.vline(edge, ruler.y_range(), (2.5, DIM));
                if (edge - x(d.pos)).abs() > 6.
                    && self.player.as_ref().is_none_or(|p| p.origin != i)
                {
                    p.rect_filled(rect(edge - 2., ruler.top() + 1., 4., 6.), 0., DIM);
                }
            }
            let selected = sel.intersect(ruler);
            if selected.width() > 32. {
                let mut cx = selected.center().x;
                if (cx - x(d.pos)).abs() < 14. {
                    cx += 12.;
                }
                let handle = rect(cx - 9., ruler.bottom() - 13., 18., 12.);
                p.rect_filled(handle, 1., RAISED);
                for dx in [-4., -1., 2.] {
                    p.rect_filled(rect(cx + dx, ruler.bottom() - 11., 1.5, 8.), 0., DIM);
                }
                if bar.hovered()
                    && u.input(|i| i.pointer.hover_pos().is_some_and(|pt| handle.contains(pt)))
                {
                    u.ctx().set_cursor_icon(CursorIcon::Grab);
                }
            }
        }
        if span < n {
            for row in 0..2 {
                for i in 0..8 {
                    p.rect_filled(
                        rect(
                            pan.left() + 4. + i as f32 * 3.,
                            pan.top() + row as f32 * 3.,
                            1.5,
                            1.5,
                        ),
                        0.,
                        DIM,
                    );
                }
            }
        }
        if let Some(player) = &self.player
            && (l..h).contains(&player.origin)
        {
            let origin = x(player.origin);
            flag(&p, origin, body.top() - 15., YELLOW.gamma_multiply(0.48));
            p.extend(Shape::dashed_line(
                &[pos2(origin, body.top()), pos2(origin, body.bottom())],
                (1., RED.gamma_multiply(0.68)),
                3.,
                3.,
            ));
        }
        let xx = x(live.as_ref().map_or(d.pos, |t| t.end));
        let recording = live.is_some();
        if !recording {
            bar.context_menu(|ui| ruler::time_menu(ui, &mut self.desk, cmd, true));
        }
        p.vline(xx, body.y_range(), (1., RED));
        flag(&p, xx, body.top() - 15., YELLOW);
        if let Some((index, label)) = action {
            self.marker_action(index, label);
            return;
        }
        if let Some((index,end))=resize_marker {
            let mut next=d.snap.clone();
            let start=next.a.marks[index].start;
            next.a.marks[index].duration=end-start;
            d.change_markers(next);
            d.sel=[start,end];
            self.changed();
            return;
        }
        if let Some((index, at)) = move_marker {
            let mut next = d.snap.clone();
            let duration = next.a.marks[index].duration;
            next.a.marks[index].start = at;
            next.a.marks.sort_by_key(|m| m.start);
            d.change_markers(next);
            d.pos = at;
            d.sel = [at, at + duration];
            self.changed();
            return;
        }
        if let Some(f) = fade {
            let points = (0..=80)
                .map(|j| {
                    let i = f.start + (f.end - f.start - 1) * j / 80;
                    pos2(x(i), body.bottom() - body.height() * f.gain(i))
                })
                .collect();
            p.add(Shape::line(points, (1.5, YELLOW)));
            if commit_fade {
                if let Err(e) = d.apply_fade(f) {
                    self.status = e.to_string();
                    return;
                }
                if self.recording_favorite {
                    self.take.push(FavoriteStep::Edge((f.end-f.start) as f64/d.snap.a.sr as f64,f.out,f.curve,f.cosine));
                }
                self.changed();
                return;
            }
        }
        if o.fades {
            for (out, handle) in handles {
                if (out && h != n) || (!out && l != 0) {
                    continue;
                }
                p.rect(handle, 1., FIELD, (1., DIM), StrokeKind::Inside);
                let a = handle.shrink(2.);
                p.add(Shape::convex_polygon(
                    if out {
                        vec![a.left_top(), a.right_top(), a.right_bottom()]
                    } else {
                        vec![a.left_top(), a.right_top(), a.left_bottom()]
                    },
                    DIM,
                    Stroke::NONE,
                ));
            }
        }
        if recording || !o.show_hud
            || o.ranges_only && d.sel[0] == d.sel[1]
            || body.height() < 31.
            || body.width() < 155.
        {
            return;
        }
        let hud = rect(
            (left + 290. + self.desk.hud.x).clamp(body.left(), body.right() - 106.),
            (body.top() + 10. + self.desk.hud.y).clamp(body.top(), body.bottom() - 26.),
            106.,
            26.,
        );
        u.painter().rect(
            hud,
            2.,
            Color32::from_rgba_unmultiplied(33, 35, 36, 235),
            (1., GRID),
            StrokeKind::Inside,
        );
        let grip = rect(hud.left(), hud.top(), 10., 26.);
        fill(u, grip, RAISED);
        for j in 0..3 {
            block(
                u,
                rect(grip.left() + 4., grip.top() + 8. + j as f32 * 4., 2., 2.),
                QUIET,
            );
        }
        let mover = u
            .interact(grip, Id::new("gain-grip"), Sense::drag())
            .on_hover_cursor(CursorIcon::Grab);
        if mover.dragged() && !mover.drag_started() {
            u.ctx().set_cursor_icon(CursorIcon::Grabbing);
            self.desk.hud += mover.drag_delta();
        }
        for j in 0..5 {
            let h = 3. + j as f32 * 2.;
            block(
                u,
                rect(
                    hud.left() + 13. + j as f32 * 2.6,
                    hud.top() + 18. - h,
                    1.6,
                    h,
                ),
                DIM,
            );
        }
        let center = hud.left_center() + vec2(39., 0.);
        u.painter().circle_stroke(center, 8., (1.4, DIM));
        let dir = Vec2::angled(self.desk.gain * 0.09 - std::f32::consts::FRAC_PI_2);
        u.painter()
            .line_segment([center + dir * 2., center + dir * 8.], (1.5, INK));
        let mut value = self.desk.gain;
        let edited = numeric(
            u,
            rect(hud.left() + 50., hud.top() + 2., 54., 22.),
            DragValue::new(&mut value)
                .range(-90.0..=36.)
                .speed(0.1)
                .suffix(" dB")
                .custom_formatter(|v, _| format!("{v:+.1}")),
        );
        if edited.changed() {
            self.desk.gain = value;
        }
        let gain = u
            .interact(
                rect(hud.left() + 10., hud.top(), 40., 26.),
                Id::new("gain-hud"),
                Sense::drag(),
            )
            .on_hover_cursor(CursorIcon::ResizeHorizontal);
        if gain.dragged() && !gain.drag_started() {
            self.desk.gain = (self.desk.gain + gain.drag_delta().x * 0.1).clamp(-90., 36.);
        }
        if gain.drag_stopped() || edited.drag_stopped() || edited.changed() && !edited.dragged() {
            self.value = self.desk.gain;
            self.desk.gain = 0.;
            *cmd = "Do Gain".into();
        }
    }
}

pub(super) fn follow(view: &mut [usize; 2], n: usize, pos: usize, center: bool) {
    let len = view[1] - view[0];
    let margin = len / 10;
    if center || pos >= view[1] - margin || pos < view[0] {
        let start = pos
            .saturating_sub(if center { len / 2 } else { margin })
            .min(n - len);
        *view = [start, start + len];
    }
}

pub(super) fn fade_bend(dy: f32) -> f32 {
    let bend = 1. + (dy.abs() / if dy < 0. { 14. } else { 36. }).ln_1p();
    if dy < 0. { bend.recip() } else { bend }
}

impl App {
    pub(super) fn recording_editor(&mut self, u: &mut Ui, r: Rect, cmd: &mut String) {
        if self.desk.record_at.is_some() {
            let paused = self.desk.capture.as_ref().unwrap().paused.load(Ordering::Relaxed);
            let compact = r.width() < 700.;
            let tx = if compact { r.left() + 225. } else { r.center().x };
            for (name, offset) in [("Stop", -16.), ("Pause", 16.), ("Record", 80.)] {
                let x = tx + offset * if compact { 0.88 } else { 1. };
                if icon(u, x, r.bottom() - 34., name, name == "Record" || (name == "Pause" && paused)).clicked() {
                    *cmd = if name == "Pause" { "Pause" } else { "Stop" }.into();
                }
            }
            return;
        }
        let c = self.desk.capture.as_mut().unwrap();

        let n = c.frames();
        let sr = c.sr as usize;
        let page = 10 * sr;
        let start = n.saturating_sub(1) / page * page;
        block(u, r, PANEL);
        txt(
            u,
            rect(r.left() + 10., r.top(), r.width() - 20., 24.),
            &format!("Editor: {} *", self.name),
            M,
        );
        let body = r.shrink2(vec2(10., 48.));
        block(u, body, Color32::BLACK);
        let x =
            |i: usize| body.left() + body.width() * i.saturating_sub(start) as f32 / page as f32;
        for j in 0..10 {
            let i = start + j * sr;
            txt(
                u,
                rect(x(i), body.top() - 22., 65., 20.),
                &time(i, c.sr),
                DIM,
            );
            block(u, rect(x(i), body.top(), 1., body.height()), GRID);
        }
        let channels = self.desk.new_channels;
        let h = body.height() / channels as f32;
        for ch in 0..channels {
            let mid = body.top() + h * (ch as f32 + 0.5);
            block(u, rect(body.left(), mid, body.width(), 1.), GRID);
            for (i, p) in c.peaks.iter().enumerate().skip(start / 256) {
                let (low, high) = p[ch.min(c.ch - 1)];
                let top = mid - high.min(1.) * h * 0.5;
                let bottom = mid - low.max(-1.) * h * 0.5;
                block(
                    u,
                    rect(
                        x(i * 256),
                        top,
                        (body.width() * 256. / page as f32).max(1.),
                        (bottom - top).max(1.),
                    ),
                    WAVE,
                );
            }
        }
        block(u, rect(x(n), body.top(), 1., body.height()), RED);
        let y = r.bottom() - 34.;
        u.painter().text(
            pos2(body.left(), y + 14.),
            Align2::LEFT_CENTER,
            time(n, c.sr),
            FontId::monospace(16.),
            M,
        );
        u.painter().rect_stroke(r, 0., (1., M), StrokeKind::Inside);
        for (name, dx) in [
            ("Back", -112.),
            ("Forward", -80.),
            ("Loop", -48.),
            ("Stop", -16.),
            ("Pause", 16.),
            ("Play", 48.),
            ("Record", 80.),
        ] {
            if matches!(name, "Back" | "Forward" | "Play" | "Loop") {
                inactive_icon(u, r.center().x + dx, y, name);
                continue;
            }
            if icon(
                u,
                r.center().x + dx,
                y,
                name,
                name == "Record" || (name == "Pause" && c.paused.load(Ordering::Relaxed)),
            )
            .clicked()
            {
                *cmd = if name == "Pause" { "Pause" } else { "Stop" }.into();
            }
        }
    }
}
