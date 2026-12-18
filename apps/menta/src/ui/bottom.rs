use super::*;
// A fast attack and a constant fall in dB per second, independent of UI refresh.
pub(super) fn envelope(previous: f32, peak: f32, seconds: f32) -> f32 {
    let level = peak.max(previous * amp(-22. * seconds));
    if level < 0.001 { 0. } else { level }
}
#[test]
fn meter_decay() {
    let run = |hz: usize| (0..hz).fold(1., |v, _| envelope(v, 0., 1. / hz as f32));
    assert!((run(30) - run(144)).abs() < 0.0001);
    assert_eq!(envelope(0., 1., 0.01), 1.);
    assert_eq!(envelope(1., 0., 3.), 0.);
}
impl App {
    pub(super) fn update_meters(&mut self, u: &Ui) {
        let mut now = self.desk.capture.as_mut().map_or([0.; 2], |c| c.update());
        if let Some(player) = &self.player {
            let i = player.cursor.load(Ordering::Relaxed);
            for c in 0..2 {
                now[c] = player.meters.peaks[c + 2];
                self.hold[c] = self.hold[c].max(now[c]);
                self.clips[c] += player.meters.clips[c] as usize;
            }
            self.last = i;

            if let Some(d) = self.docs.get_mut(self.idx) {
                d.pos = (i + player.offset).min(d.snap.a.len());
            }
            if i >= player.end {
                self.player = None;
            }
        }

        let dt = u.input(|i| i.unstable_dt).max(0.);
        for c in 0..2 {
            now[c] = envelope(self.desk.meter[c], now[c], dt);
        }
        self.desk.meter = now;
        if now.iter().any(|v| *v > 0.) {
            u.ctx()
                .request_repaint_after(std::time::Duration::from_millis(16));
        }
    }
    pub(super) fn levels_pane(&mut self, u: &mut Ui, r: Rect) {
        let (x, y, width) = (r.left(), r.top(), r.width());
        let now = self.desk.meter;
        let dbx = |v: f32| x + 12. + (width - 40.) * ((v + 60.) / 60.).clamp(0., 1.);
        for c in 0..2 {
            let yy = y + 35. + 20. * c as f32;
            let rr = rect(x + 12., yy, width - 40., 19.);
            block(u, rr, BG);
            let mut from = -60.;
            for (limit, color) in [
                (self.prefs.options.yellow, WAVE),
                (self.prefs.options.red, YELLOW),
                (0., RED),
            ] {
                let length = dbx(limit.min(db(now[c]))) - dbx(from);
                if length > 0. {
                    block(u, rect(dbx(from), yy, length, 19.), color);
                }
                from = limit;
            }
            if self.hold[c] > 0. {
                block(u, rect(dbx(db(self.hold[c])), yy, 1.5, 19.), YELLOW);
            }
            let light = rect(rr.right() + 3., yy, 10., 19.);
            block(u, light, if self.clips[c] > 0 { RED } else { BG });
            if hit(u, rr.union(light))
                .on_hover_text("Reset all indicators")
                .clicked()
            {
                self.hold.fill(0.);
                self.clips.fill(0);
                self.desk.meter.fill(0.);
                if let Some(player) = &self.player {
                    player.controls.meters();
                }
            }
        }
        let pitch = (width - 40.) / 60.;
        let labels = [1, 2, 3, 5, 6, 10, 15, 20, 30, 60]
            .into_iter()
            .find(|d| pitch * (*d as f32) >= 22.)
            .unwrap_or(60);
        let subdivisions = if pitch >= 15. {
            5
        } else if pitch >= 7. {
            2
        } else {
            1
        };
        let px = 1. / u.ctx().pixels_per_point();
        for i in 0..=60 * subdivisions {
            let xx = dbx(i as f32 / subdivisions as f32 - 60.);
            let major = i % (labels * subdivisions) == 0;
            let len = if major {
                6.
            } else if i % subdivisions == 0 {
                4.
            } else {
                2.5
            };
            let x = (xx / px).floor() * px + px / 2.;
            u.painter().vline(
                x,
                y + 75.0..=y + 75.0 + len,
                Stroke::new(px, if major { DIM } else { QUIET }),
            );
            if major {
                let label = if i == 0 {
                    "dB".into()
                } else {
                    format!("{}", i / subdivisions - 60)
                };
                text(
                    u,
                    rect(xx - 12., y + 81., 24., 16.),
                    label,
                    DIM,
                    10.,
                    Align2::CENTER_CENTER,
                    1,
                );
            }
        }
    }
    pub(super) fn selection_pane(&mut self, u: &mut Ui, r: Rect) {
        let (x, y) = (r.left(), r.top());
        for (i, t) in ["Start", "End", "Duration"].iter().enumerate() {
            text(
                u,
                rect(x + 72. + 74. * i as f32, y + 30., 68., 17.),
                t,
                QUIET,
                11.,
                Align2::RIGHT_CENTER,
                0,
            );
        }
        for (i, title) in ["Selection", "View"].iter().enumerate() {
            let yy = y + 50. + 22. * i as f32;
            txt(u, rect(x + 8., yy, 72., 22.), title, DIM);
            if let Some(d) = self.docs.get_mut(self.idx) {
                let n = d.snap.a.len();
                let range = if i == 0 { &mut d.sel } else { &mut d.view };
                let [l, h] = *range;
                for (j, mut t) in [l, h, h - l].into_iter().enumerate() {
                    let rr = rect(x + 72. + 74. * j as f32, yy, 68., 22.);
                    if selection_time_value(
                        u,
                        rr,
                        &mut t,
                        n,
                        d.snap.a.sr,
                        self.desk.samples,
                        if i == 0 { M } else { INK },
                    ) {
                        *range = match j {
                            0 => {
                                let start = t.min(n.saturating_sub(i));
                                [start, h.max(start + i).min(n)]
                            }
                            1 => [l, t.max(l + i).min(n)],
                            _ => [l, (l + t.max(i)).min(n)],
                        };
                        if i == 0 {
                            d.pos = range[0];
                            self.player = None;
                        } else {
                            d.scale = Default::default();
                        }
                    }
                }
            }
        }
    }
}
