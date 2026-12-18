use super::*;
use Pane::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub(super) enum Pane {
    Files,
    Markers,
    Rack,
    Batch,
    Loudness,
    Properties,
    History,
    Diagnostics,
    Comparison,
    Levels,
    Selection,
}
impl Pane {
    fn title(self) -> &'static str {
        match self {
            Files => "Files",
            Markers => "Markers",
            Rack => "Effects Rack",
            Batch => "Batch",
            Loudness => "Match Loudness",
            Properties => "Properties",
            History => "History",
            Diagnostics => "Diagnostics",
            Comparison => "Loudness report",
            Levels => "Levels",
            Selection => "Selection / View",
        }
    }
    fn min_height(self) -> f32 {
        match self {
            Files | Markers => 134.,
            Rack | Batch | Loudness => 228.,
            Properties | Diagnostics => 376.,
            History => 164.,
            Comparison => 196.,
            Levels | Selection => 104.,
        }
    }
}
// Los primeros nueve índices se mantienen para los espacios guardados.
const LEFT: [usize; 11] = [0, 1, 2, 9, 10, 11, 12, 13, 14, 15, 16];
const RIGHT: [usize; 11] = [3, 7, 8, 17, 18, 19, 20, 21, 22, 23, 24];
const FOOTER: [usize; 11] = [5, 6, 25, 26, 27, 28, 29, 30, 31, 32, 33];
const SLOTS: usize = 34;
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub(super) struct Docks {
    groups: Vec<Vec<Pane>>,
    #[serde(default)]
    order: Vec<usize>,
    active: Vec<Option<Pane>>,
    #[serde(default)]
    heights: Vec<f32>,
    #[serde(default)]
    hidden: Vec<Pane>,
    #[serde(default)]
    mirrored: bool,
    #[serde(default)]
    footer_top: bool,
}
impl Default for Docks {
    fn default() -> Self {
        Self {
            groups: vec![
                vec![Files, Markers],
                vec![Rack],
                vec![Batch, Loudness],
                vec![Properties, History, Diagnostics],
                vec![Comparison],
                vec![Levels],
                vec![Selection],
                vec![],
                vec![],
            ],
            order: Vec::new(),
            active: vec![None; SLOTS],
            heights: vec![0.; SLOTS],
            hidden: Vec::new(),
            mirrored: false,
            footer_top: false,
        }
        .checked()
    }
}
impl Docks {
    pub fn checked(mut self) -> Self {
        self.groups.resize_with(SLOTS, Vec::new);
        self.active.resize(SLOTS, None);
        self.heights.resize(SLOTS, 0.);
        let mut seen_ids = [false; SLOTS];
        self.order
            .retain(|&i| i < SLOTS && !std::mem::replace(&mut seen_ids[i], true));
        for id in 0..SLOTS {
            if !seen_ids[id] {
                self.order.push(id);
            }
        }
        let seen: std::collections::HashSet<_> = self.groups.iter().flatten().collect();
        if seen.len() != 11 || self.groups.iter().map(Vec::len).sum::<usize>() != 11 {
            return Self::default();
        }
        for (i, g) in self.groups.iter().enumerate() {
            if self.active[i].is_some_and(|p| !g.contains(&p)) {
                self.active[i] = None;
            }
        }
        self
    }
    pub(super) fn slot(&self, p: Pane) -> usize {
        self.groups.iter().position(|g| g.contains(&p)).unwrap()
    }
    fn ordered(&self, mut ids: [usize; 11]) -> [usize; 11] {
        let mut rank = [0; SLOTS];
        for (i, &id) in self.order.iter().enumerate() {
            rank[id] = i;
        }
        ids.sort_unstable_by_key(|&id| rank[id]);
        ids
    }
    pub(super) fn insert(&mut self, pane: Pane, anchor: usize, after: bool) -> usize {
        let ids = if LEFT.contains(&anchor) {
            LEFT
        } else if RIGHT.contains(&anchor) {
            RIGHT
        } else {
            FOOTER
        };
        let src = self.slot(pane);
        let slot = if ids.contains(&src) && self.groups[src].len() == 1 {
            src
        } else {
            // Cada región tiene sitio para las once pestañas independientes.
            ids.into_iter()
                .find(|&id| self.groups[id].is_empty())
                .unwrap()
        };
        if slot != anchor {
            self.order.retain(|&id| id != slot);
            let at = self.order.iter().position(|&id| id == anchor).unwrap();
            self.order.insert(at + usize::from(after), slot);
            if src != slot {
                self.heights[slot] = 0.;
                self.place(pane, slot, None);
            }
        }
        slot
    }
    fn select(&mut self, p: Pane) {
        let i = self.slot(p);
        self.active[i] = Some(p);
    }
    pub(super) fn place(&mut self, p: Pane, to: usize, before: Option<Pane>) {
        let src = self.slot(p);
        if before == Some(p) {
            return;
        }
        self.groups[src].retain(|v| *v != p);
        if self.active[src] == Some(p) {
            self.active[src] = None;
        }
        let group = &mut self.groups[to];
        let index = before
            .and_then(|t| group.iter().position(|&n| n == t))
            .unwrap_or(group.len());
        group.insert(index, p);
        self.active[to] = Some(p);
    }
}
impl App {
    fn visible(&self, p: Pane) -> bool {
        let d = &self.desk;
        if d.docks.hidden.contains(&p) {
            return false;
        }
        match p {
            Files | Markers => !d.no_files,
            Rack => true,
            Batch | Loudness => !d.no_queue,
            Properties | History | Diagnostics => d.right,
            Comparison => d.compare,
            Levels => !d.no_levels,
            Selection => !d.no_sel,
        }
    }
    fn active_tab(&self, id: usize, panes: &[Pane]) -> Pane {
        if id == 1
            && self.desk.tray != 0
            && panes.contains(&Rack)
            && panes.contains(&Batch)
            && self.desk.docks.slot(Batch) == 2
        {
            return self.desk.docks.active[2]
                .filter(|p| panes.contains(p))
                .unwrap_or(Batch);
        }
        self.desk.docks.active[id]
            .filter(|p| panes.contains(p))
            .unwrap_or(panes[0])
    }
    fn pick_tab(&mut self, p: Pane) {
        self.desk.docks.select(p);
        match p {
            Files | Markers => self.markers = p == Markers,
            Batch | Loudness => {
                self.batch = p == Batch;
                self.desk.tray = 1;
            }
            Rack => self.desk.tray = 0,
            Properties | History | Diagnostics => {
                self.desk.page = match p {
                    History => 1,
                    Diagnostics => 2,
                    _ => 0,
                }
            }
            _ => {}
        }
    }
    pub(super) fn focus_panel(&mut self, cmd: &str) {
        let p = match cmd {
            "Files" => Files,
            "Markers" => Markers,
            "Effects rack" => Rack,
            "Batch process" => Batch,
            "Loudness queue" => Loudness,
            "Properties" => Properties,
            "History" => History,
            "Diagnostics panel" => Diagnostics,
            "Match Loudness" => Comparison,
            "Levels" => Levels,
            "Selection / View" => Selection,
            _ => return,
        };
        self.desk.focus = Some(p);
        self.desk.docks.hidden.retain(|&v| v != p);
        self.pick_tab(p);
        if LEFT.contains(&self.desk.docks.slot(p)) {
            self.desk.no_left = false;
        }
    }
    fn paint_pane(&mut self, u: &mut Ui, p: Pane, r: Rect, cmd: &mut String) {
        match p {
            Files | Markers => {
                self.desk.files_visible |= p == Files;
                self.markers = p == Markers;
                self.files_pane(u, r, cmd);
            }
            Rack => self.rack_pane(u, r, cmd),
            Batch | Loudness => {
                self.batch = p == Batch;
                self.queue_pane(u, r, cmd);
            }
            Properties | History | Diagnostics => {
                self.desk.page = match p {
                    History => 1,
                    Diagnostics => 2,
                    _ => 0,
                };
                self.inspector(u, r, cmd);
            }
            Comparison => self.comparison(u, r, cmd),
            Levels => self.levels_pane(u, r),
            Selection => self.selection_pane(u, r),
        }
    }
    fn dock_group(
        &mut self,
        u: &mut Ui,
        id: usize,
        r: Rect,
        tabs: &[Pane],
        cmd: &mut String,
        targets: &mut Vec<(Rect, usize, Option<Pane>)>,
    ) {
        let mut p = self.active_tab(id, tabs);
        fill(u, r, PANEL);
        targets.push((r, id, None));
        let mut head = child(
            u,
            rect(r.left(), r.top(), r.width() - 32., 28.),
            &format!("dock-{id}"),
        );
        let mut clicked = None;
        ScrollArea::horizontal().show(&mut head, |ui| {
            let mut x = ui.cursor().min.x;
            for &t in tabs {
                let label = if t == Loudness && tabs.len() >= 3 {
                    "Loudness"
                } else {
                    t.title()
                };
                let width = match t {
                    Files => 66.,
                    Markers => 76.,
                    Rack => 104.,
                    Batch => 56.,
                    Properties => 88.,
                    History => 75.,
                    Diagnostics => 99.,
                    _ => label.len() as f32 * 6.3 + 20.,
                };
                let b = rect(x, r.top(), width, 28.);
                let res = ui
                    .interact(b, Id::new(("dock-tab", t)), Sense::click_and_drag())
                    .on_hover_cursor(CursorIcon::Grab);
                if matches!(t, Batch | Loudness)
                    && DragAndDrop::has_payload_of_type::<usize>(ui.ctx())
                    && ui.input(|i| i.pointer.hover_pos().is_some_and(|p| b.contains(p)))
                {
                    clicked = Some(t);
                }
                if res.clicked() {
                    clicked = Some(t);
                }
                if res.double_clicked() && t == Loudness {
                    self.desk.compare = !self.desk.compare;
                }
                if res.drag_started() {
                    self.desk.dragging = Some(t);
                }
                if t == p {
                    block(ui, b, RAISED);
                } else if res.hovered() {
                    block(ui, b, GRID);
                }
                if t == p
                    && !head_rect(r).contains(b.center())
                    && !ui.input(|i| {
                        i.pointer
                            .hover_pos()
                            .is_some_and(|pt| head_rect(r).contains(pt))
                    })
                {
                    ui.scroll_to_rect(b, Some(Align::Center));
                }
                txt(
                    ui,
                    b.shrink2(vec2(8., 0.)),
                    label,
                    if t == p { SEL } else { DIM },
                );
                if t == p {
                    block(ui, rect(x + 8., b.bottom() - 2., width - 16., 2.), WAVE);
                }
                targets.push((b.intersect(head_rect(r)), id, Some(t)));
                x += width;
            }
            ui.set_min_width(x - ui.cursor().min.x);
        });
        if let Some(t) = clicked {
            p = t;
            self.desk.focus = Some(t);
            self.pick_tab(t);
        }
        self.panel_focus(u, r, Some(p));
        if matches!(p, Batch | Loudness | Comparison) {
            self.desk.drop_zones.push((r, usize::from(p != Batch)));
        }
        if close_panel(u, r.right() - 30., r.top()) {
            self.desk.focus = None;
            let split = match p {
                Files | Markers => self.desk.docks.slot(Files) != self.desk.docks.slot(Markers),
                Batch | Loudness => self.desk.docks.slot(Batch) != self.desk.docks.slot(Loudness),
                Properties | History | Diagnostics => [Properties, History, Diagnostics]
                    .iter()
                    .any(|&t| self.desk.docks.slot(t) != id),
                _ => false,
            };
            match p {
                Rack => self.desk.docks.hidden.push(Rack),
                _ if split => self.desk.docks.hidden.push(p),
                Files | Markers => self.desk.no_files = true,
                Loudness | Batch => {
                    self.desk.no_queue = true;
                    self.desk.tray = 0;
                }
                Comparison => self.desk.compare = false,
                Levels => self.desk.no_levels = true,
                Selection => self.desk.no_sel = true,
                _ => self.desk.right = false,
            }
        }
        let mut pane = child(u, r, p.title());
        pane.set_clip_rect(r.intersect(u.clip_rect()));
        let min = vec2(if p == Comparison { 440. } else { 300. }, p.min_height());
        if r.width() < min.x || r.height() < min.y {
            let mut body = child(u, r.with_min_y(r.top() + 28.), p.title());
            ScrollArea::both().auto_shrink([false, false]).show(&mut body, |ui| {
                let size = r.size().max(min);
                let start = ui.cursor().min - vec2(0., 28.);
                ui.set_min_size(size - vec2(0., 28.));
                self.paint_pane(ui, p, Rect::from_min_size(start, size), cmd);
            });
        } else {
            self.paint_pane(&mut pane, p, r, cmd);
        }
        if self.desk.focus == Some(p) {
            u.painter().rect_stroke(r, 0., (1., M), StrokeKind::Inside);
        }
    }
    pub(super) fn panels(&mut self, u: &mut Ui, w: f32, h: f32, cmd: &mut String) {
        self.desk.files_visible = false;
        let mut groups = self.desk.docks.groups.clone();
        for (i, g) in groups.iter_mut().enumerate() {
            g.retain(|&p| {
                !self.desk.full_editor
                    && !(self.desk.no_left && LEFT.contains(&i))
                    && self.visible(p)
            });
        }
        let avail = h - CONTENT_TOP - 29.;
        if (self.desk.stack || avail < 636.)
            && groups[1].contains(&Rack)
            && groups[2].contains(&Batch)
        {
            let queue = std::mem::take(&mut groups[2]);
            groups[1].extend(queue);
        }
        let left = LEFT.iter().any(|&i| !groups[i].is_empty());
        let right = RIGHT.iter().any(|&i| !groups[i].is_empty());
        let max = (w - 450.).max(600.);
        let lw = if left {
            (300. + self.desk.left_width).clamp(300., max - if right { 300. } else { 0. })
        } else {
            0.
        };
        let rw = if right {
            (300. + self.desk.inspect_width).clamp(300., max - lw)
        } else {
            0.
        };
        let mirror = self.desk.docks.mirrored;
        let x = if mirror {
            if right { rw + 8. } else { 4. }
        } else if left {
            lw + 8.
        } else {
            4.
        };
        let width = w - 8. - if left { lw + 4. } else { 0. } - if right { rw + 4. } else { 0. };
        let footer_ids: Vec<_> = self
            .desk
            .docks
            .ordered(FOOTER)
            .into_iter()
            .filter(|&i| !groups[i].is_empty())
            .collect();
        let editor_min = if self.desk.freq { 360. } else { 300. };
        let foot = if footer_ids.is_empty() {
            0.
        } else {
            footer_ids
                .iter()
                .map(|&i| self.active_tab(i, &groups[i]).min_height())
                .fold(104., f32::max)
                .min(228.)
                .min((avail - editor_min).max(48.))
                + 4.
        };
        let top = CONTENT_TOP + if self.desk.docks.footer_top { foot } else { 0. };
        let end = h - 25. - if self.desk.docks.footer_top { 0. } else { foot };
        let room = end - top - editor_min;
        let extra = if groups[4].is_empty() || room < 64. {
            0.
        } else {
            (self.active_tab(4, &groups[4]).min_height().min(228.) + 4.).min(room)
        };
        let above = self.desk.docks.footer_top;
        let mut targets = Vec::new();
        for (ids, wide, lhs) in [(LEFT, lw, true), (RIGHT, rw, false)] {
            if wide == 0. {
                continue;
            }
            let on_left = lhs != mirror;
            let xx = if on_left { 4. } else { w - wide - 4. };
            let mut yy = if lhs { CONTENT_TOP } else { top };
            let stop = if lhs { h - 25. } else { end };
            if let Some(delta) = layout::splitter(
                u,
                if lhs { "left-width" } else { "right-width" },
                rect(if on_left { xx + wide } else { xx - 4. }, yy, 4., stop - yy),
                false,
            ) {
                let value =
                    (wide - 300. + if on_left { delta } else { -delta }).clamp(0., max - 300.);
                if lhs {
                    self.desk.left_width = value;
                } else {
                    self.desk.inspect_width = value;
                }
            }
            let rows: Vec<_> = self
                .desk
                .docks
                .ordered(ids)
                .into_iter()
                .filter(|&i| !groups[i].is_empty())
                .collect();
            for (k, &id) in rows.iter().enumerate() {
                let rest = rows.len() - k - 1;
                let free = stop - yy - rest as f32 * 4.;
                let height = if rest == 0 {
                    free
                } else {
                    let pref = match id {
                        0 => {
                            if self.desk.files_h > 0. {
                                self.desk.files_h
                            } else {
                                avail * 0.2464
                            }
                        }
                        1 => {
                            if self.desk.rack_h > 0. {
                                self.desk.rack_h
                            } else {
                                avail * 0.319
                            }
                        }
                        _ => {
                            if self.desk.docks.heights[id] > 0. {
                                self.desk.docks.heights[id]
                            } else {
                                free / (rest + 1) as f32
                            }
                        }
                    };
                    let reserve = rows[k + 1..]
                        .iter()
                        .map(|&n| self.active_tab(n, &groups[n]).min_height())
                        .sum::<f32>();
                    let lower = self
                        .active_tab(id, &groups[id])
                        .min_height()
                        .min(free / (rest + 1) as f32);
                    let upper = if free - reserve >= lower {
                        free - reserve
                    } else {
                        free - 76_f32.min(free / (rest + 1) as f32) * rest as f32
                    };
                    pref.clamp(lower, upper.max(lower))
                };
                self.dock_group(
                    u,
                    id,
                    rect(xx, yy, wide, height),
                    &groups[id],
                    cmd,
                    &mut targets,
                );
                yy += height;
                if rest > 0
                    && let Some(delta) = layout::splitter(
                        u,
                        &format!("dock-height-{id}"),
                        rect(xx, yy, wide, 4.),
                        true,
                    )
                {
                    if id == 0 {
                        self.desk.files_h = (height + delta).max(104.);
                    } else if id == 1 {
                        self.desk.rack_h = (height + delta).max(120.);
                    } else {
                        self.desk.docks.heights[id] = (height + delta).max(76.);
                    }
                }
                yy += 4.;
            }
        }
        let area = rect(
            x,
            top + if above { extra } else { 0. },
            width,
            end - top - extra,
        );
        self.desk.editor_area = Some(area);
        self.panel_focus(u, area, None);
        if self.desk.capture.is_none() || self.desk.record_at.is_some() {
            self.wave(u, area, cmd);
        }
        if self.desk.focus.is_none() {
            u.painter()
                .rect_stroke(area, 0., (1., M), StrokeKind::Inside);
        }
        if self.desk.freq {
            self.frequency(u, area);
        }
        if extra > 32. {
            self.dock_group(
                u,
                4,
                rect(
                    x,
                    if above { top } else { end - extra + 4. },
                    width,
                    extra - 4.,
                ),
                &groups[4],
                cmd,
                &mut targets,
            );
        }
        self.update_meters(u);
        let fw = width + if right { rw + 4. } else { 0. };
        let mut fx = if mirror { 4. } else { x };
        let fy = if self.desk.docks.footer_top {
            CONTENT_TOP
        } else {
            end + 4.
        };
        for &id in &footer_ids {
            let len = if footer_ids.len() > 2 || !footer_ids.iter().all(|i| matches!(i, 5 | 6)) {
                (fw + 4.) / footer_ids.len() as f32 - 4.
            } else if footer_ids.len() == 1 {
                fw
            } else if id == 5 {
                fw - 304.
            } else {
                300.
            };
            self.dock_group(
                u,
                id,
                rect(fx, fy, len, foot - 4.),
                &groups[id],
                cmd,
                &mut targets,
            );
            fx += len + 4.;
        }
        self.drop_panel(u, area, &targets);
        if !self.desk.full_editor {
            let handle = rect(area.right() - 28., area.top(), 28., 28.);
            let drag = u
                .interact(handle, Id::new("editor-position"), Sense::drag())
                .on_hover_cursor(CursorIcon::Grab)
                .on_hover_text("Drag to move the editor left, right, above or below the panels");
            for x in [-3., 3.] {
                for y in [-5., 0., 5.] {
                    u.painter().circle_filled(
                        handle.center() + vec2(x, y),
                        1.2,
                        if drag.hovered() { M } else { DIM },
                    );
                }
            }
            if (drag.dragged() || drag.drag_stopped())
                && let Some(pt) = drag.interact_pointer_pos()
            {
                let v = pt - area.center();
                let horizontal = v.x.abs() / area.width() > v.y.abs() / area.height();
                let guide = if horizontal {
                    rect(
                        if v.x < 0. { 4. } else { w - 100. },
                        CONTENT_TOP,
                        96.,
                        avail,
                    )
                } else {
                    rect(x, if v.y < 0. { CONTENT_TOP } else { h - 121. }, width, 96.)
                };
                u.painter()
                    .rect_filled(guide, 3., WAVE.gamma_multiply(0.24));
                if drag.drag_stopped() {
                    if horizontal {
                        self.desk.docks.mirrored = if left && right {
                            !mirror
                        } else {
                            (v.x < 0.) == left
                        };
                    } else {
                        self.desk.docks.footer_top = v.y > 0.;
                    }
                }
            }
        }
    }
}
fn head_rect(r: Rect) -> Rect {
    rect(r.left(), r.top(), r.width() - 32., 28.)
}

impl App {
    fn drop_panel(&mut self, u: &mut Ui, area: Rect, targets: &[(Rect, usize, Option<Pane>)]) {
        let Some(p) = self.desk.dragging else { return };
        let (point, release, cancel) = u.input(|i| {
            (
                i.pointer.interact_pos(),
                !i.pointer.primary_down(),
                i.key_pressed(Key::Escape),
            )
        });
        if release || cancel {
            self.desk.dragging = None;
        }
        if cancel || !u.is_enabled() {
            return;
        }
        let Some(pt) = point else { return };
        u.ctx().set_cursor_icon(CursorIcon::Grabbing);
        let mirror = self.desk.docks.mirrored;
        let mut dock_top = None;
        // La guía cruza también los cuatro puntos del separador entre grupos.
        let insertion = targets
            .iter()
            .filter(|(_, id, tab)| tab.is_none() && *id != 4)
            .find_map(|&(r, id, _)| {
                let horizontal = FOOTER.contains(&id);
                let (pos, min, max) = if horizontal {
                    if !r.y_range().contains(pt.y) {
                        return None;
                    }
                    (pt.x, r.left(), r.right())
                } else {
                    if !r.x_range().contains(pt.x) {
                        return None;
                    }
                    (pt.y, r.top(), r.bottom())
                };
                let after = pos >= max - 10. && pos <= max + 2.;
                if !after && !(pos >= min - 2. && pos <= min + 6.) {
                    return None;
                }
                let edge = if after { max - 2. } else { min + 2. };
                let mark = if horizontal {
                    rect(edge - 2., r.top(), 4., r.height())
                } else {
                    rect(r.left(), edge - 2., r.width(), 4.)
                };
                Some((mark, id, after))
            });
        let (r, id, before) = if let Some((mark, id, _)) = insertion {
            (mark, id, None)
        } else if area.contains(pt) {
            let vertical = pt.y < area.top() + area.height() * 0.25
                || pt.y > area.bottom() - area.height() * 0.25;
            if vertical {
                let top = pt.y < area.center().y;
                dock_top = Some(top);
                (
                    rect(
                        area.left(),
                        if top { area.top() } else { area.bottom() - 72. },
                        area.width(),
                        72.,
                    ),
                    if !targets.iter().any(|t| t.1 == 4) {
                        4
                    } else {
                        5
                    },
                    None,
                )
            } else {
                let lhs = pt.x < area.center().x;
                let ids = if lhs != mirror { LEFT } else { RIGHT };
                let n = ids
                    .into_iter()
                    .find(|&i| !targets.iter().any(|t| t.1 == i))
                    .unwrap_or(ids[0]);
                (
                    rect(
                        if lhs {
                            area.left()
                        } else {
                            area.right() - 110.
                        },
                        area.top(),
                        110.,
                        area.height(),
                    ),
                    n,
                    None,
                )
            }
        } else if let Some(&(r, id, t)) = targets.iter().rev().find(|(r, _, _)| r.contains(pt)) {
            (
                if t.is_some() {
                    r.with_max_x(r.left() + 4.)
                } else {
                    r
                },
                id,
                t,
            )
        } else {
            return;
        };
        let src = self.desk.docks.slot(p);
        let swap = insertion.is_none()
            && before.is_none()
            && src != id
            && !area.contains(pt)
            && (pt.y > r.bottom() - 26. || pt.x > r.right() - 24.);
        let mark = if swap {
            r.with_min_y(r.bottom() - 24.)
        } else {
            r
        };
        u.painter().rect_filled(mark, 3., WAVE.gamma_multiply(0.20));
        u.painter()
            .rect_stroke(mark, 3., Stroke::new(2., WAVE), StrokeKind::Inside);
        let tip = Rect::from_min_size(
            pos2(
                (pt.x + 10.).min(u.max_rect().right() - 156.),
                (pt.y + 12.).min(u.max_rect().bottom() - 28.),
            ),
            vec2(152., 24.),
        );
        fill(u, tip, DARK);
        txt(
            u,
            tip.shrink2(vec2(6., 0.)),
            format!(
                "{}  {}",
                if insertion.is_some() {
                    "Insert"
                } else if swap {
                    "Swap"
                } else {
                    "Dock"
                },
                p.title()
            ),
            SEL,
        );
        if release {
            let d = &mut self.desk;
            if let Some(top) = dock_top {
                d.docks.footer_top = top;
            }
            if let Some((_, anchor, after)) = insertion {
                d.docks.insert(p, anchor, after);
                d.stack = false;
            } else if swap {
                d.docks.groups.swap(src, id);
                d.docks.active.swap(src, id);
            } else {
                d.docks.place(p, id, before);
            }
            if LEFT.contains(&id) {
                d.no_left = false;
            }
            if id == 1 || id == 2 {
                d.stack = false;
            }
            if matches!(p, Properties | History | Diagnostics) {
                d.right = true;
            }
            d.tray = 0;
            self.pick_tab(p);
            u.ctx().request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn insert_between_neighbors_and_restore_legacy_layout() {
        let mut layout = Docks::default();
        let mut legacy = serde_json::to_value(&layout).unwrap();
        legacy.as_object_mut().unwrap().remove("order");
        for field in ["groups", "active", "heights"] {
            legacy[field].as_array_mut().unwrap().truncate(9);
        }
        assert_eq!(
            serde_json::from_value::<Docks>(legacy).unwrap().checked(),
            layout
        );
        let inserted = layout.insert(Markers, 1, false);
        assert_eq!(layout.ordered(LEFT)[..4], [0, inserted, 1, 2]);
        layout.insert(Markers, 2, true);
        assert_eq!(layout.ordered(LEFT)[..4], [0, 1, 2, inserted]);
        let foot = layout.insert(Markers, 5, true);
        assert_eq!(layout.ordered(FOOTER)[..3], [5, foot, 6]);
        let right = layout.insert(Markers, 3, false);
        assert_eq!(layout.ordered(RIGHT)[..2], [right, 3]);
        assert_eq!(layout.clone().checked(), layout);
    }
}

impl App {
    fn panel_focus(&mut self, u: &Ui, r: Rect, pane: Option<Pane>) {
        if u.is_enabled() && u.rect_contains_pointer(r) && u.input(|i| i.pointer.any_pressed()) {
            self.desk.focus = pane;
        }
    }

    pub(crate) fn can_delete(&self) -> bool {
        let doc = self.docs.get(self.idx);
        match self.desk.focus {
            Some(Files) => self.desk.file_row.unwrap_or(self.idx)<self.docs.len()+self.tray.len(),
            Some(Markers) => self.command_available("Delete marker"),
            Some(p @ (Batch | Loudness | Comparison)) => {
                let q = usize::from(p != Batch);
                self.lists[q].iter().any(|d| d.queues[q].selected)
            }
            Some(_) => false,
            None => {
                doc.is_some_and(|d| d.sel[0] < d.sel[1] && d.sel[1] - d.sel[0] < d.snap.a.len())
            }
        }
    }

    pub(super) fn delete_in_panel(&mut self) {
        if self.job.is_some() {
            return;
        }
        match self.desk.focus {
            Some(Files) => {
                let row=self.desk.file_row.unwrap_or(self.idx);
                if row>=self.docs.len(){
                    if row-self.docs.len()<self.tray.len(){self.tray.remove(row-self.docs.len());}
                    self.desk.file_row=None;
                    self.audition=None;
                    return;
                }
                self.switch(row);
                self.begin_close(false, false);
            }
            Some(Markers) => self.dispatch("Delete marker"),
            Some(p @ (Batch | Loudness | Comparison)) => {
                let q = usize::from(p != Batch);
                self.lists[q].retain(|d| !d.queues[q].selected);
            }
            _ => {}
        }
    }
}
