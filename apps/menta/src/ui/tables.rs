use super::*;
use std::cmp::Ordering;

#[derive(Clone, Copy, Default)]
pub(super) struct Sort {
    column: Option<usize>,
    descending: bool,
}

impl Sort {
    pub fn indices(
        self,
        len: usize,
        compare: impl Fn(usize, usize, usize) -> Ordering,
    ) -> Vec<usize> {
        let mut order: Vec<_> = (0..len).collect();
        if let Some(c) = self.column {
            order.sort_by(|&a, &b| {
                if self.descending {
                    compare(c, b, a)
                } else {
                    compare(c, a, b)
                }
            });
        }
        order
    }
    pub fn files(self, docs: &[&Doc]) -> Vec<usize> {
        self.indices(docs.len(), |c, i, j| {
            let (a, b) = (docs[i], docs[j]);
            let (x, y) = (&a.snap.a, &b.snap.a);
            match c {
                0 => alpha(&a.name(), &b.name()),
                1 => (x.len() as u128 * y.sr as u128).cmp(&(y.len() as u128 * x.sr as u128)),
                2 => x.sr.cmp(&y.sr),
                3 => x.ch.cmp(&y.ch),
                4 => alpha(&x.format, &y.format),
                5 => alpha(&a.path.to_string_lossy(), &b.path.to_string_lossy()),
                6 => a.stamp.map(|s| s.0).cmp(&b.stamp.map(|s| s.0)),
                7 => x.marks.len().cmp(&y.marks.len()),
                _ => x.len().cmp(&y.len()),
            }
        })
    }
}
pub(super) fn alpha(a: &str, b: &str) -> Ordering {
    a.to_lowercase().cmp(&b.to_lowercase())
}

// Keep column indices stable even when a field is hidden. Only the displayed order changes.
pub(super) fn header(
    u: &mut Ui,
    hidden: &mut Vec<String>,
    id: &str,
    fixed: Option<Rect>,
    labels: &[&str],
    defaults: &[f32],
) -> (Vec<f32>, Sort) {
    let base = Id::new(("table-header", id));
    let tag = |i: usize| {
        if id == "files" {
            labels[i].to_owned()
        } else {
            format!("{id}:{}", labels[i])
        }
    };
    let visible: Vec<_> = (0..labels.len())
        .filter(|&i| i == 0 || !hidden.contains(&tag(i)))
        .collect();
    let mut sort = u.data(|d| d.get_temp::<Sort>(base)).unwrap_or_default();
    if sort.column.is_some_and(|c| !visible.contains(&c)) {
        sort = Sort::default();
    }
    let key = base.with(&visible);
    let mut widths = vec![0.; labels.len()];
    for &i in &visible {
        widths[i] = defaults[i];
    }
    if let Some(r) = fixed {
        widths[0] += r.width() - widths.iter().sum::<f32>();
    }
    if let Some(saved) = u.data(|d| d.get_temp::<Vec<f32>>(key)) {
        widths = saved;
        if let Some(r) = fixed {
            widths[0] += r.width() - widths.iter().sum::<f32>();
            if widths[0] < 36. {
                for &i in &visible {
                    widths[i] = defaults[i];
                }
                widths[0] += r.width() - widths.iter().sum::<f32>();
            }
        }
    }
    let r = fixed.unwrap_or_else(|| u.allocate_space(vec2(widths.iter().sum(), 24.)).1);
    let measure = Id::new(("measure-table", r.left().round() as i32, widths.len()));
    let measured = u.data(|d| d.get_temp::<Vec<f32>>(measure));
    let mut x = r.left();
    let mut next = widths.clone();
    for (slot, &i) in visible.iter().enumerate() {
        let width = widths[i];
        let cell = rect(x, r.top(), width, 24.);
        let res = u
            .interact(
                cell.shrink2(vec2(3., 0.)),
                base.with(("label", i)),
                Sense::click(),
            )
            .on_hover_cursor(CursorIcon::PointingHand);
        if res.clicked() {
            sort = Sort {
                column: Some(i),
                descending: sort.column == Some(i) && !sort.descending,
            };
        }
        res.context_menu(|p| {
            super::chrome::menu_style(p);
            for (j, label) in labels.iter().enumerate() {
                let mut checked = visible.contains(&j);
                if p.add_enabled(j != 0, Checkbox::new(&mut checked, *label))
                    .changed()
                {
                    let name = tag(j);
                    hidden.retain(|v| v != &name);
                    if !checked {
                        hidden.push(name);
                    }
                }
            }
        });
        let active = sort.column == Some(i);
        block(u, cell, if res.hovered() { FIELD } else { RAISED });
        let color = if active { M } else { DIM };
        let room = width - if active { 21. } else { 9. };
        text(
            u,
            rect(x + 6., r.top(), room.max(1.), 24.),
            labels[i],
            color,
            11.,
            Align2::LEFT_CENTER,
            0,
        );
        if active {
            let c = pos2(cell.right() - 9., cell.center().y);
            let dy = if sort.descending { 3.5 } else { -3.5 };
            u.painter()
                .line_segment([c - vec2(0., dy), c + vec2(0., dy)], (1.3, color));
            u.painter().add(Shape::line(
                vec![c - vec2(3., 0.), c + vec2(0., dy), c + vec2(3., 0.)],
                (1.3, color),
            ));
        }
        x += width;
        let neighbor = visible.get(slot + 1).copied();
        if neighbor.is_none() && fixed.is_some() {
            continue;
        }
        block(u, rect(x - 1., r.top() + 4., 1., 16.), GRID);
        let grip = u
            .interact(
                rect(x - 3., r.top(), 6., 24.),
                key.with(i),
                Sense::click_and_drag(),
            )
            .on_hover_cursor(CursorIcon::ResizeHorizontal);
        if grip.dragged() || grip.double_clicked() {
            let target = if grip.double_clicked() {
                let body = measured.as_ref().map_or(0., |v| v[i]);
                (cell_width(u, labels[i]) + 8.).max(body)
            } else {
                width + grip.drag_delta().x
            };
            let max = neighbor
                .filter(|_| fixed.is_some())
                .map_or(1400., |j| width + widths[j] - 36.);
            next[i] = target.clamp(36., max.max(36.));
            if let Some(j) = neighbor.filter(|_| fixed.is_some()) {
                next[j] += width - next[i];
            }
        }
    }
    u.data_mut(|d| {
        d.insert_temp(measure, vec![0f32; labels.len()]);
        d.insert_temp(key, next);
        d.insert_temp(base, sort);
    });
    (widths, sort)
}
