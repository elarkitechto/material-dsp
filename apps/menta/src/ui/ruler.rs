use super::*;
/// Keep the visible start and the time per logical pixel when resizing a zoomed document.
/// Retain the original density even when a large window temporarily fits the entire file.
#[derive(Default)]
pub(crate) struct Scale {
    previous: [usize; 2],
    width: f32,
    start: usize,
    density: f64,
}
impl Scale {
    pub fn resize(&mut self, view: &mut [usize; 2], n: usize, width: f32) {
        if self.width == 0. || *view != self.previous {
            self.start = view[0];
            self.density = if *view == [0, n] {
                0.
            } else {
                (view[1] - view[0]) as f64 / self.width.max(1.) as f64
            };
            if self.width == 0. && self.density != 0. {
                self.density = (view[1] - view[0]) as f64 / width.max(1.) as f64;
            }
        }
        if self.density > 0. && width != self.width {
            let span = ((width as f64 * self.density).round() as usize).clamp(1, n);
            let s = self.start.min(n - span);
            *view = [s, s + span];
        }
        self.previous = *view;
        self.width = width;
    }
}
pub(super) fn steps(span: usize, width: f32, sr: u32, samples: bool) -> (usize, usize) {
    let target = span as f64 * if samples { 92. } else { 76. } / width.max(1.) as f64;
    let rate = sr as f64;
    let major = if samples || target < rate {
        let base = if samples { 1. } else { rate };
        let scale = base * 10f64.powf((target / base).log10().floor());
        ([1., 2., 5., 10.]
            .into_iter()
            .map(|v| v * scale)
            .find(|v| *v >= target - 1e-8)
            .unwrap_or(scale * 10.))
        .round()
        .max(1.) as usize
    } else {
        let sec = [
            1, 2, 5, 10, 15, 30, 60, 120, 300, 600, 900, 1800, 3600, 7200, 14400, 28800, 86400,
        ]
        .into_iter()
        .find(|v| *v as f64 * rate >= target)
        .unwrap_or(86400);
        sec * sr as usize
    };
    let count = if major % 5 == 0 {
        5
    } else if major % 2 == 0 {
        2
    } else {
        1
    };
    (major, major / count)
}
pub(super) fn stamp(i: usize, sr: u32, major: usize, samples: bool) -> String {
    if samples || major * 1000 < sr as usize {
        return i.to_string();
    }
    let sec = i as f64 / sr as f64;
    let minutes = i / sr as usize / 60;
    let prefix = if minutes >= 60 {
        format!("{}:{:02}", minutes / 60, minutes % 60)
    } else {
        minutes.to_string()
    };
    let frac = if major * 10 >= sr as usize {
        1
    } else if major * 100 >= sr as usize {
        2
    } else {
        3
    };
    format!("{prefix}:{:0width$.frac$}", sec % 60., width = 3 + frac)
}
// Un límite común por frame. El primer canal determina el cruce.
pub(super) fn crossing(a: &Audio, at: usize, right: bool, limit: usize) -> Option<usize> {
    let n = a.len();
    let max = if right { n.saturating_sub(at) } else { at };
    (0..=max.min(limit)).find_map(|delta| {
        let i = if right { at + delta } else { at - delta };
        if i == n {
            return None;
        }
        let v = a.x.sample(i * a.ch);
        (v == 0. || (i > 0 && v * a.x.sample((i - 1) * a.ch) < 0.)).then_some(i)
    })
}
pub(super) fn snap(
    i: usize,
    d: &Audio,
    mode: usize,
    major: usize,
    minor: usize,
    radius: usize,
) -> usize {
    let n = d.len();
    match mode {
        0 => d
            .marks
            .iter()
            .flat_map(|m| [m.start, m.start + m.duration])
            .filter(|&m| m.abs_diff(i) <= radius)
            .min_by_key(|&m| m.abs_diff(i))
            .unwrap_or(i),
        1 | 2 => {
            let step = if mode == 1 { major } else { minor };
            ((i + step / 2) / step * step).min(n)
        }
        4 => [false, true]
            .into_iter()
            .filter_map(|right| crossing(d, i, right, radius))
            .min_by_key(|p| p.abs_diff(i))
            .unwrap_or(i),
        5 => ((i as f64 * 30. / d.sr as f64).round() * d.sr as f64 / 30.)
            .round()
            .min(n as f64) as usize,
        _ => i,
    }
}
/// Return the new start when moving a marker, or the new end when resizing.
/// Compare both edges of a moving range without changing its duration.
pub(super) fn marker_snap(
    audio: &Audio,
    index: usize,
    proposed: usize,
    resize: bool,
    mode: usize,
    ticks: (usize, usize),
    radius: usize,
) -> usize {
    let marker = &audio.marks[index];
    let n = audio.len();
    let (min, length) = if resize {
        (marker.start.saturating_add(1).min(n), 0)
    } else {
        (0, marker.duration.min(n))
    };
    let max = n - length;
    let proposed = proposed.clamp(min, max);
    if mode != 0 {
        return snap(proposed, audio, mode, ticks.0, ticks.1, radius).clamp(min, max);
    }
    audio.marks.iter().enumerate()
        .filter(|(i, _)| *i != index)
        .flat_map(|(_, m)| [m.start, m.start + m.duration])
        .chain([0, n])
        .flat_map(|edge| [Some(edge), edge.checked_sub(length)])
        .flatten()
        .filter(|&start| (min..=max).contains(&start) && start.abs_diff(proposed) <= radius)
        .min_by_key(|&start| start.abs_diff(proposed))
        .unwrap_or(proposed)
}

pub(super) fn snapping(u: &mut Ui, desk: &mut Desk) {
    u.menu_button("Snapping", |p| {
        super::chrome::menu_style(p);
        p.checkbox(&mut desk.snap, "Enabled");
        for (i, t) in [
            "Snap to Markers",
            "Snap to Ruler (Coarse)",
            "Snap to Ruler (Fine)",
            "Snap to Samples",
            "Snap to Zero Crossings",
            "Snap to Frames (30 fps)",
        ]
        .iter()
        .enumerate()
        {
            if p.selectable_value(&mut desk.snap_mode, i, *t).clicked() {
                desk.snap = true;
            }
        }
    });
}
pub(super) fn time_menu(u: &mut Ui, desk: &mut Desk, cmd: &mut String, enabled: bool) {
    u.menu_button("Time Display", |p| {
        super::chrome::menu_style(p);
        p.selectable_value(&mut desk.samples, false, "Decimal (mm:ss.ddd)");
        p.selectable_value(&mut desk.samples, true, "Samples");
    });
    snapping(u, desk);
    u.add_enabled_ui(enabled, |u| {
        u.menu_button("Zooming", |p| {
        super::chrome::menu_style(p);
            for t in [
                "Zoom in",
                "Zoom out",
                "Reset time zoom",
                "Zoom selection",
                "Zoom in at In Point",
                "Zoom in at Out Point",
            ] {
                if p.button(t).clicked() {
                    *cmd = t.into();
                    p.close();
                }
            }
        });
        if u.button("Clear selection").clicked() {
            *cmd = "Clear selection".into();
            u.close();
        }
    });
}
pub(super) fn amplitude(
    u: &mut Ui,
    channel: Rect,
    c: usize,
    d: &mut Doc,
    zoom: &mut f32,
    mode: &mut usize,
) {
    let x = channel.right() + 2.;
    let top = channel.top();
    let mid = channel.center().y;
    let half = channel.height() / 2.;
    let labels = [
        "Decibels",
        "Percentage",
        "Sample Values",
        "Normalized Values",
    ];
    let area = rect(x, top, 48., channel.height());
    let resp = u
        .interact(area, Id::new(("amplitude", c)), Sense::click_and_drag())
        .on_hover_cursor(CursorIcon::ResizeVertical);
    if resp.double_clicked() {
        *zoom = 1.;
    }
    if resp.dragged() {
        *zoom = (*zoom * (-resp.drag_delta().y * 0.015).exp()).clamp(0.125, 2048.);
    }
    if resp.hovered() {
        let dy = u.input(|i| i.smooth_scroll_delta.y);
        *zoom = (*zoom * (dy * 0.01).exp()).clamp(0.125, 2048.);
    }
    resp.context_menu(|p| {
        for (t, f) in [
            ("Zoom in (Amplitude)", 2.),
            ("Zoom out (Amplitude)", 0.5),
            ("Reset amplitude", 0.),
        ] {
            if p.button(t).clicked() {
                *zoom = if f == 0. {
                    1.
                } else {
                    (*zoom * f).clamp(0.125, 2048.)
                };
                p.close();
            }
        }
        if d.snap.a.ch == 2 {
            p.separator();
            if p.checkbox(&mut d.mask[c], "Enable channel").changed() && !d.mask[c] {
                d.mask[1 - c] = true;
            }
            if p.button("Enable all channels").clicked() {
                d.mask = [true; 2];
            }
        }
        p.separator();
        for (i, t) in labels.iter().enumerate() {
            if p.selectable_value(mode, i, *t).clicked() {
                p.close();
            }
        }
    });
    let unit = ["dB", "%", "PCM", "±1"][*mode];
    text(
        u,
        rect(x + 6., top, 40., 12.),
        unit,
        QUIET,
        10.,
        Align2::LEFT_CENTER,
        1,
    );
    let divisions = if *mode == 0 { 24 } else { 20 };
    let mut last = top + 6.;
    for i in 1..=divisions {
        let dist = half
            * if *mode == 0 {
                amp(-(i as f32))
            } else {
                1. - i as f32 / 21.
            };
        let yy = (mid - dist).round();
        let major = if *mode == 0 {
            matches!(i, 1 | 3 | 6 | 9 | 12 | 15 | 21)
        } else {
            matches!(i, 1 | 5 | 9 | 13 | 17)
        };
        let shown = major && yy - last >= 11. && mid - yy >= 11.;
        for sign in [-1., 1.] {
            let at = (mid + sign * dist).round();
            block(
                u,
                rect(x, at, if shown { 5. } else { 3. }, 1.),
                if shown { QUIET } else { GRID },
            );
            if shown {
                let v = -sign * dist / half / *zoom;
                let value = match *mode {
                    0 => format!("{:.0}", db(v.abs())),
                    1 => format!("{:.1}", 100. * v),
                    2 => format!(
                        "{:.0}",
                        v * match d.snap.a.format.as_str() {
                            "pcm_s16le" | "pcm_s16be" => 32768.,
                            "pcm_s24le" | "pcm_s24be" => 8388608.,
                            "pcm_s32le" | "pcm_s32be" => 2147483648.,
                            "pcm_u8" | "pcm_s8" => 128.,
                            _ => 1.,
                        }
                    ),
                    _ => format!("{v:.3}"),
                };
                u.painter().hline(
                    channel.x_range(),
                    at,
                    (1. / u.ctx().pixels_per_point(), WAVE_GRID),
                );
                text(
                    u,
                    rect(x + 6., at - 6., 43., 12.),
                    &value,
                    DIM,
                    if value.len() > 7 { 7. } else { 10. },
                    Align2::LEFT_CENTER,
                    1,
                );
            }
        }
        if shown {
            last = yy;
        }
    }
    u.painter().hline(channel.x_range(), mid, (1., DARK));
    text(
        u,
        rect(x + 6., mid - 6., 36., 12.),
        if *mode == 0 { "−∞" } else { "0" },
        DIM,
        10.,
        Align2::LEFT_CENTER,
        1,
    );
}
