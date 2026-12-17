use super::*;
struct Screen {
    ctx: Context,
    app: App,
    size: Vec2,
    labels: Vec<String>,
}
impl Screen {
    fn new() -> Self {
        let ctx = Context::default();
        setup(&ctx);
        let mut app = App {
            zoom: 1.,
            ..Default::default()
        };
        let a = Audio {
            x: crate::pcm::Pcm::new(vec![0.1; 96000]),
            sr: 48000,
            ch: 2,
            ..Default::default()
        };
        app.docs.push(Doc::new("Stereo.wav".into(), a));
        let mut s = Self {
            ctx,
            app,
            size: vec2(1600., 960.),
            labels: vec![],
        };
        s.draw(vec![]);
        s.draw(vec![]);
        s
    }
    fn draw(&mut self, mut events: Vec<Event>) {
        // Las coordenadas del prototipo incluyen los 28 puntos del título.
        let native = 28. - TITLE_HEIGHT;
        for event in &mut events {
            if let Event::PointerMoved(pos) | Event::PointerButton { pos, .. } = event {
                pos.y -= if self.app.popup.is_empty() {
                    native
                } else {
                    native / 2.
                };
            }
        }
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(
                Pos2::ZERO,
                self.size - vec2(0., native),
            )),
            events,
            ..Default::default()
        };
        let output = self.ctx.run_ui(input, |u| {
            let mut cmd = String::new();
            self.app.desktop(u, &mut cmd);
            self.app.processing_overlay(u);
            if self.app.popup == "Save before closing" {
                self.app.session_prompt(u);
            } else if self.app.popup == "Plug-in manager" {
                self.app.windows(u.ctx(), &mut cmd);
            } else if self.app.popup == "Export" {
                self.app.delivery(u);
            } else if self.app.popup == "Preferences" {
                self.app.preferences(u);
            }
            if !cmd.is_empty() {
                self.app.dispatch(&cmd);
            }
        });
        self.labels = output
            .shapes
            .iter()
            .filter_map(|shape| {
                if let Shape::Text(t) = &shape.shape {
                    Some(t.galley.text().to_string())
                } else {
                    None
                }
            })
            .collect();
    }
    fn point(&mut self, x: f32, y: f32, pressed: bool) {
        let pos = pos2(x, y);
        self.draw(vec![
            Event::PointerMoved(pos),
            Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            },
        ]);
    }
    fn click(&mut self, x: f32, y: f32) {
        self.draw(vec![]);
        self.point(x, y, true);
        self.point(x, y, false);
    }
}
#[test]
fn tools_and_docks() {
    let mut s = Screen::new();
    s.click(21.,70.);
    assert_eq!(s.app.popup,"New Audio File");
    s.app.popup.clear();
    s.click(1221., 70.);
    assert!(s.app.desk.no_levels);
    s.click(1550., 70.);
    assert!(s.app.desk.right);
    s.click(1494., 106.);
    assert_eq!(s.app.desk.page, 2);
    s.click(38., 580.);
    assert!(s.app.batch);
    for size in [vec2(1060., 720.), vec2(1280., 800.), vec2(1920., 1080.)] {
        s.size = size;
        s.app.desk.compare = true;
        s.draw(vec![]);
        s.app.desk.freq = true;
        s.draw(vec![]);
    }
}
#[test]
fn drag_and_gain() {
    let mut s = Screen::new();
    s.point(510., 365., true);
    s.draw(vec![Event::PointerMoved(pos2(870., 365.))]);
    s.point(870., 365., false);
    let [a, b] = s.app.docs[0].sel;
    assert!(b > a && a > 0);
    s.click(1578., 635.);
    assert_eq!(s.app.docs[0].mask, [true, false]);
    s.point(637., 235., true);
    s.draw(vec![Event::PointerMoved(pos2(671., 235.))]);
    s.point(671., 235., false);
    for _ in 0..500 {
        if s.app.job.is_none() {
            break;
        }
        std::thread::sleep(Duration::from_millis(2));
        s.app.poll().unwrap();
    }
    let v = &s.app.docs[0].snap.a.x;
    assert!(v[2 * a] > 0.1);
    assert_eq!(v[2 * a + 1], 0.1);
}
#[test]
fn empty_editor_cannot_export() {
    let mut s = Screen::new();
    s.app.docs.clear();
    s.draw(vec![]);
    s.click(82., 70.);
    for cmd in [
        "Export",
        "Batch export",
        "Save selection as",
        "Save",
        "Save as",
        "Save all",
    ] {
        assert!(!s.app.command_available(cmd));
        s.app.dispatch(cmd);
        assert!(s.app.popup.is_empty());
    }
}
#[test]
fn close_title_button_cancels() {
    let mut s = Screen::new();
    s.app.docs[0].dirty = true;
    s.app.begin_close(true, false);
    s.draw(vec![]);
    s.click(
        if cfg!(target_os = "macos") {
            630.
        } else {
            964.
        },
        430.,
    );
    assert!(s.app.popup.is_empty() && s.app.closing.is_none());
    assert!(s.app.docs[0].dirty);
}
#[test]
fn export_flow() {
    let mut s = Screen::new();
    s.click(82., 70.);
    assert_eq!(s.app.popup, "Export");
    s.click(1001., 570.);
    assert_eq!(s.app.desk.dialog, "Sample Type");
    s.click(846., 575.);
    assert!(s.app.desk.dialog.is_empty());
    s.click(996., 603.);
    assert_eq!(s.app.desk.dialog, "Format Settings");
    s.click(936., 531.);
    assert!(s.app.desk.dialog.is_empty());
    s.click(if cfg!(target_os = "macos") { 918. } else { 1008. }, 660.);
    assert!(s.app.popup.is_empty());
}

#[test]
fn preferences_cancel_and_layout_roundtrip() {
    let mut screen = Screen::new();
    screen.size = vec2(1060., 720.);
    screen.app.dispatch("Preferences");
    screen.app.desk.draft.zoom = 75.;
    for i in 0..options::PAGES.len() {
        screen.click(210., 156. + i as f32 * 30.);
        assert_eq!(screen.app.desk.pref_page, i);
    }
    screen.app.desk.draft.cache.secondary = Some(std::env::temp_dir());
    screen.click(if cfg!(target_os = "macos") { 888. } else { 804. }, 602.);
    assert!(!screen.app.desk.cache_error.is_empty());
    assert_eq!(screen.app.desk.pref_page, options::CACHE_PAGE);
    screen.click(if cfg!(target_os = "macos") { 804. } else { 888. }, 602.);
    assert_eq!(screen.app.prefs.options.cache.secondary, None);
    assert_eq!(screen.app.popup, "");
    assert_eq!(screen.app.prefs.options.zoom, 33.);
    screen.app.desk.left_width = 67.;
    screen.app.desk.right = true;
    screen.app.desk.amplitude = 2;
    screen.app.desk.stack = true;
    let snapshot = serde_json::to_vec(&screen.app.workspace()).unwrap();
    screen.app.dispatch("Reset workspace");
    assert!(!screen.app.desk.right);
    screen
        .app
        .restore(serde_json::from_slice(&snapshot).unwrap());
    assert!(screen.app.desk.right && screen.app.desk.stack);
    assert_eq!(screen.app.desk.left_width, 67.);
    assert_eq!(screen.app.desk.amplitude, 2);
}
#[test]
fn time_density_and_snap() {
    let mut scale = Scale::default();
    let mut view = [400, 20400];
    for (width, expected) in [
        (400., [400, 20400]),
        (800., [400, 40400]),
        (1200., [0, 48000]),
        (400., [400, 20400]),
    ] {
        scale.resize(&mut view, 48000, width);
        assert_eq!(view, expected);
    }
    for (seconds, width) in [(20.803, 385.), (78.392, 1448.)] {
        assert_eq!(
            ruler::steps((seconds * 48000.) as usize, width, 48000, false),
            (240000, 48000)
        );
    }
    assert_eq!(ruler::steps(1, 300., 48000, false), (1, 1));
    assert_eq!(ruler::stamp(240000, 48000, 240000, false), "0:05.0");
    let mut s = Screen::new();
    let d = &mut s.app.docs[0];
    d.snap.a.marks.push(Marker::cue(488, "Cue".into()));
    assert_eq!(ruler::snap(490, &d.snap.a, 0, 100, 20, 3), 488);
    assert_eq!(ruler::snap(490, &d.snap.a, 1, 100, 20, 3), 500);
    d.sel = [10, 1234];
    s.app.dispatch("Copy to new");
    assert_eq!(s.app.docs[1].snap.a.len(), 1224);
    assert_eq!(s.app.docs[1].snap.a.marks[0].start, 478);
}

#[test]
fn menus_and_holds() {
    let mut s = Screen::new();
    s.click(22., 40.);
    assert!(Popup::is_id_open(&s.ctx, Id::new(("main-menu", "File"))));
    s.draw(vec![Event::PointerMoved(pos2(68., 40.))]);
    assert!(Popup::is_id_open(&s.ctx, Id::new(("main-menu", "Edit"))));
    Popup::close_all(&s.ctx);
    s.app.desk.freq = true;
    s.draw(vec![]);
    s.click(756., 179.);
    assert!(!s.app.desk.holds[0].is_empty());
    s.click(756., 179.);
    assert!(s.app.desk.holds[0].is_empty());
    let mut v = [0, 100];
    editor::follow(&mut v, 500, 95, false);
    assert_eq!(v, [85, 185]);
    editor::follow(&mut v, 500, 300, true);
    assert_eq!(v, [250, 350]);
}

#[test]
fn playback_refreshes_spectrum_and_scrolls() -> anyhow::Result<()> {
    let _output = crate::doc::TestPlayback::install();
    let mut screen = Screen::new();
    let mut audio = screen.app.docs[0].snap.a.clone();
    audio.gain(0.);
    let mut player = Player::start(audio.clone(), 0, audio.len(), true, 0, &Default::default())?;
    // Feed a steady tone to the visualizer and advance the playback cursor.
    player.source.x =
        crate::pcm::Pcm::new((0..96000).map(|i| ((i / 2) as f32 * 0.13).sin()).collect());
    screen.app.docs[0].view = [0, 500];
    screen.app.desk.follow = true;
    screen.app.desk.freq = true;
    player.cursor.store(4000, std::sync::atomic::Ordering::Relaxed);
    screen.app.player = Some(player);
    screen.draw(vec![]);
    assert!(screen.app.docs[0].view[0] > 0);
    assert!(screen.app.spectrum.iter().any(|v| *v > -6.));
    screen.app.player.as_mut().unwrap().source = audio;
    screen.draw(vec![]);
    assert!(screen.app.spectrum.iter().all(|v| *v < -100.));
    Ok(())
}

#[test]
fn rack_slots_and_blend() {
    let mut s = Screen::new();
    s.app.desk.insert_slot = Some(4);
    s.app.dispatch("Add Gain");
    assert_eq!(s.app.prefs.rack.len(), 5);
    assert!(s.app.prefs.rack[..4].iter().all(|f| f.empty && !f.on));
    s.app.prefs.rack[4].gain = 6.;
    let a = s.app.docs[0].snap.a.clone();
    for dry in [0., 0.5, 1.] {
        let b = crate::rack::mixed(a.clone(), &s.app.prefs.rack, false, dry).unwrap();
        assert!((b.x[0] - 0.1 * (dry + (1. - dry) * amp(6.))).abs() < 1e-6);
    }
    s.app.prefs.options.by_type = true;
    s.app.prefs.catalog.push("Dummy.vst3".into());
    s.app
        .prefs
        .groups
        .insert("Dummy.vst3".into(), ("Vendor".into(), "EQ".into()));
    s.draw(vec![]);
    s.click(180., 379.);
    s.draw(vec![]);
    assert!(!s.labels.iter().any(|t| t == "EQ"));
    s.click(284., 379.);
    for _ in 0..5 {
        s.draw(vec![]);
    }
    assert!(s.labels.iter().any(|t| t == "EQ"), "{:?}", s.labels);
}

#[test]
fn ruler_move_and_rack_drag() {
    let mut s = Screen::new();
    for (start, end) in [(510., 810.), (660., 760.)] {
        s.point(start, 194., true);
        s.draw(vec![Event::PointerMoved(pos2(end, 194.))]);
        s.point(end, 194., false);
        let [a, b] = s.app.docs[0].sel;
        assert!(b > a);
        if start > 600. {
            assert!(a > 10000);
        }
    }
    s.app.dispatch("Add Gain");
    s.app.dispatch("Add Gain");
    s.app.prefs.rack[0].gain = 4.;
    s.draw(vec![]);
    s.point(77., 367., true);
    s.draw(vec![Event::PointerMoved(pos2(77., 388.))]);
    s.point(77., 388., false);
    assert_eq!(s.app.prefs.rack[1].gain, 4.);
}

#[test]
fn find_inline() {
    let mut s = Screen::new();
    s.click(1380., 70.);
    s.draw(vec![Event::Text("Normalize peak".into())]);
    s.draw(vec![]);
    assert!(s.app.popup.is_empty());
    assert!(s.labels.iter().any(|t| t == "Normalize peak"));
    s.click(1350., 98.);
    assert_eq!(s.app.popup, "Normalize peak");
}

#[test]
fn close_and_restore_panel_groups() {
    let mut s = Screen::new();
    s.click(1584., 842.);
    assert!(s.app.desk.no_sel && s.app.popup.is_empty());
    s.app.dispatch("Selection / View");
    assert!(!s.app.desk.no_sel);
    s.click(288., 106.);
    assert!(s.app.desk.no_files && !s.app.desk.no_left);
    s.app.dispatch("Files");
    assert!(!s.app.desk.no_files);
}

#[test]
fn corner_fades_and_marker_drag() {
    let mut s = Screen::new();
    s.point(327., 221., true);
    s.draw(vec![Event::PointerMoved(pos2(516., 221.))]);
    s.point(516., 221., false);
    assert_eq!(s.app.docs[0].snap.a.x[0], 0.);
    assert_eq!(s.app.docs[0].snap.a.x[90000], 0.1);
    s.point(1511., 221., true);
    s.draw(vec![Event::PointerMoved(pos2(1210., 221.))]);
    s.point(1210., 221., false);
    assert_eq!(*s.app.docs[0].snap.a.x.last().unwrap(), 0.);
    s.app.docs[0].undo(false).unwrap();
    assert_eq!(*s.app.docs[0].snap.a.x.last().unwrap(), 0.1);
    s.app.docs[0].snap.a.marks.push(Marker {
        start: 12000,
        duration: 1234,
        ..Default::default()
    });
    s.draw(vec![]);
    s.point(616., 169., true);
    s.draw(vec![Event::PointerMoved(pos2(835., 169.))]);
    s.point(835., 169., false);
    let m = &s.app.docs[0].snap.a.marks[0];
    assert!(m.start > 12000);
    assert_eq!(m.duration, 1234);
}

#[test]
fn file_selection_and_preview() {
    let mut s = Screen::new();
    let mut a = s.app.docs[0].snap.a.clone();
    a.gain(0.);
    s.app.docs.push(Doc::new("Second.wav".into(), a));
    s.draw(vec![]);
    s.click(88., 211.);
    assert_eq!(s.app.desk.file_row, Some(1));
    assert_eq!(s.app.idx, 0);
    s.click(88., 211.);
    assert_eq!(s.app.idx, 1);
}

#[test]
fn footer_previews_without_changing_waveform() {
    let _output = crate::doc::TestPlayback::install();
    let mut s = Screen::new();
    let mut a = s.app.docs[0].snap.a.clone();
    a.gain(0.);
    s.app.docs.push(Doc::new("Silent.wav".into(), a));
    s.draw(vec![]);
    s.click(88., 211.);
    s.click(126., 284.);
    assert!(s.app.audition.is_some(), "{}", s.app.status);
    assert!(s.app.player.is_none());
    assert_eq!(s.app.idx, 0);
    assert_eq!(s.app.audition.as_ref().unwrap().source.x[0], 0.);
    s.app.dispatch("Stop");
    assert!(s.app.audition.is_none());
}

#[test]
fn overview_and_ruler_drag() {
    let mut s = Screen::new();
    let d = &mut s.app.docs[0];
    d.view = [12000, 36000];
    d.sel = [18000, 26000];
    d.pos = 18000;
    s.draw(vec![]);
    s.point(690., 137., true);
    s.draw(vec![Event::PointerMoved(pos2(790., 137.))]);
    s.point(790., 137., false);
    let d = &s.app.docs[0];
    assert_eq!(d.sel, [18000, 26000]);
    assert!((15500..16500).contains(&d.view[0]), "{:?}", d.view);
    let d = &mut s.app.docs[0];
    d.sel = [20000; 2];
    d.pos = 20000;
    s.draw(vec![]);
    let d = &s.app.docs[0];
    let xx = 316. + (20000 - d.view[0]) as f32 * 1198. / 24000.;
    s.point(xx, 203., true);
    s.draw(vec![Event::PointerMoved(pos2(xx + 100., 203.))]);
    s.point(xx + 100., 203., false);
    let d = &s.app.docs[0];
    assert!(d.pos > 21000);
    assert_eq!(d.sel, [d.pos; 2]);
    let before = d.view;
    let selected = d.sel;
    s.point(915., 182., true);
    s.draw(vec![Event::PointerMoved(pos2(1015., 182.))]);
    s.point(1015., 182., false);
    let d = &s.app.docs[0];
    assert_eq!(d.sel, selected);
    assert!(d.view[0] < before[0]);
}

#[test]
fn either_clip_light_clears_both_channels() {
    let mut s = Screen::new();
    for y in [874., 894.] {
        s.app.clips = [4, 7];
        s.app.hold = [1., 1.];
        s.click(1271., y);
        assert_eq!(s.app.clips, [0, 0]);
        assert_eq!(s.app.hold, [0., 0.]);
    }
    s.size = vec2(2194., 1186.);
    s.draw(vec![]);
    assert!(s.labels.iter().any(|t| t == "-59"));
}

#[test]
fn rack_search_filters_by_vendor_and_hides_disabled() {
    let mut s = Screen::new();
    for name in ["One", "Two"] {
        let path = std::path::PathBuf::from(format!("{name}.vst3"));
        s.app.prefs.catalog.push(path.clone());
        s.app
            .prefs
            .groups
            .insert(path, ("TestVendor".into(), "EQ".into()));
    }
    s.app.prefs.disabled.insert("Two.vst3".into());
    s.click(284., 372.);
    s.app.desk.rack_search = "testvendor".into();
    for _ in 0..4 {
        s.draw(vec![]);
    }
    assert!(s.labels.iter().any(|t| t == "One"));
    assert!(
        !s.labels
            .iter()
            .any(|t| matches!(t.as_str(), "Two" | "Add VST3" | "Plug-in manager"))
    );
}

#[test]
fn window_title_and_close_button() {
    let mut s = Screen::new();
    s.app.popup = "Plug-in manager".into();
    for _ in 0..4 {
        s.draw(vec![]);
    }
    assert!(s.labels.contains(&s.app.popup));
    let window = s
        .ctx
        .memory(|m| m.area_rect(Id::new("Plug-in manager")))
        .unwrap();
    // `window` is in egui coordinates, while click() accepts prototype coordinates.
    let popup_offset = (28. - TITLE_HEIGHT) / 2.;
    let close_x = if cfg!(target_os = "macos") {
        window.left() + 22.
    } else {
        window.right() - 29.
    };
    s.click(close_x, window.top() + 19. + popup_offset);
    assert!(s.app.popup.is_empty());
}

#[test]
fn exit_prompts_for_unsaved_audio_and_cancels() {
    let mut s = Screen::new();
    s.app.docs[0].dirty = true;
    s.app.dispatch("Exit");
    s.draw(vec![]);
    for expected in ["Unsaved changes", "Save changes to", "Stereo.wav"] {
        assert!(s.labels.iter().any(|l| l.contains(expected)));
    }
    assert!(s.labels.iter().any(|l| l == "Cancel"));
    assert!(s.app.docs[0].dirty && !s.app.quit);
    s.click(if cfg!(target_os = "macos") { 732. } else { 912. }, 520.);
    assert!(s.app.popup.is_empty() && s.app.docs[0].dirty);
}

#[test]
fn save_all_actions_are_ordered_and_cancel_preserves_both_files() {
    let mut s = Screen::new();
    let audio = s.app.docs[0].snap.a.clone();
    s.app.docs.push(Doc::new("Second.wav".into(), audio));
    for doc in &mut s.app.docs {
        doc.dirty = true;
    }
    s.app.begin_close(true, false);
    s.draw(vec![]);
    let mut actions = ["Save", "Save all", "Discard", "Discard all", "Cancel"];
    if cfg!(target_os = "macos") { actions.reverse(); }
    let labels: Vec<_> = s.labels.iter().map(String::as_str).filter(|l| actions.contains(l)).collect();
    assert_eq!(labels, actions);
    s.click(if cfg!(target_os = "macos") { 620. } else { 980. }, 520.);
    assert!(s.app.closing.is_none() && s.app.docs.iter().all(|d| d.dirty));
}

#[test]
fn move_marker_tab_and_restore_layout() {
    let mut s = Screen::new();
    assert!(s.app.batch && !s.app.markers);
    s.point(102., 106., true);
    s.draw(vec![Event::PointerMoved(pos2(1470., 370.))]);
    assert_eq!(s.app.desk.dragging, Some(docks::Pane::Markers));
    s.point(1470., 370., false);
    s.draw(vec![]);
    assert_eq!(s.app.desk.docks.slot(docks::Pane::Markers), 3);
    s.click(1580., 106.);
    assert!(!s.app.desk.no_files);
    s.app.dispatch("Markers");
    s.draw(vec![]);
    assert!(s.labels.iter().any(|t| t == "Markers"));
    let layout = s.app.workspace();
    s.app.dispatch("Reset workspace");
    assert_eq!(s.app.desk.docks.slot(docks::Pane::Markers), 0);
    s.app
        .restore(serde_json::from_slice(&serde_json::to_vec(&layout).unwrap()).unwrap());
    assert!(s.app.workspace() == layout);
    for size in [vec2(1060., 720.), vec2(1600., 960.)] {
        s.size = size;
        s.draw(vec![]);
    }
}
#[test]
fn no_audio_actions_are_inert() {
    let mut s = Screen::new();
    s.app.docs.clear();
    s.draw(vec![]);
    s.click(68., 550.);
    s.click(1150., 70.);
    for c in [
        "Apply",
        "Preview",
        "A/B",
        "Run",
        "Scan queue",
        "Analyze",
        "Gain",
        "Play",
        "Stop",
        "Fit",
        "Zoom in",
        "Metadata",
        "Cut",
        "Add marker",
        "Convert sample type",
        "Close",
        "Close all",
    ] {
        assert!(!s.app.command_available(c), "{c}");
        s.app.dispatch(c);
        assert!(s.app.popup.is_empty() && s.app.status.is_empty(), "{c}");
    }
}

#[test]
fn every_dock_accepts_every_panel() {
    use docks::Pane::*;
    let mut s = Screen::new();
    s.size = vec2(1060., 720.);
    for pane in [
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
    ] {
        for zone in 0..9 {
            s.app.restore(Workspace::default());
            s.app.desk.right = true;
            s.app.desk.compare = true;
            s.app.desk.docks.place(pane, zone, None);
            s.draw(vec![]);
            s.app.desk.freq = true;
            s.draw(vec![]);
            assert_eq!(s.app.desk.docks.slot(pane), zone);
        }
    }
}
#[test]
fn marker_names_match_preview() {
    let mut s = Screen::new();
    s.app.prefs.options.range_marker = "Verse".to_owned();
    s.app.dispatch("Add marker");
    s.app.docs[0].sel = [128, 1024];
    s.app.dispatch("Add marker");
    let m = &s.app.docs[0].snap.a.marks;
    assert_eq!(m.len(), 2);
    assert_eq!(m[1].duration, 896);
    assert_eq!(m[1].name, "Verse 2");
    assert_eq!(s.app.prefs.options.cue_name(true, 2), "Verse 2");
}

#[test]
fn reordering_panels_and_cancelling_drag() {
    use docks::Pane::*;
    let mut s = Screen::new();
    s.point(102., 106., true);
    s.draw(vec![Event::PointerMoved(pos2(26., 106.))]);
    s.point(26., 106., false);
    s.draw(vec![]);
    assert!(s.app.markers);
    let before = s.app.workspace();
    s.point(25., 106., true);
    s.draw(vec![Event::PointerMoved(pos2(1470., 370.))]);
    s.draw(vec![Event::Key {
        key: Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }]);
    s.point(1470., 370., false);
    assert!(s.app.workspace() == before);
    assert_eq!(s.app.desk.docks.slot(Markers), 0);
}

#[test]
fn memory_slider_changes_only_the_draft_until_accepted() {
    let mut s = Screen::new();
    s.size = vec2(1060., 720.);
    s.app.dispatch("Preferences");
    s.app.desk.pref_page = 8;
    s.click(334., 211.);
    assert!(s.app.desk.draft.ram_limit_mib.is_some());
    s.click(453., 240.);
    assert_eq!(s.app.desk.draft.ram_limit_mib, Some(0));
    let saved = serde_json::to_vec(&s.app.desk.draft).unwrap();
    assert_eq!(
        serde_json::from_slice::<Options>(&saved)
            .unwrap()
            .ram_limit_mib,
        Some(0)
    );
    s.click(if cfg!(target_os = "macos") { 804. } else { 888. }, 602.);
    assert_eq!(s.app.prefs.options.ram_limit_mib, None);
}

#[test]
fn insert_marker_group_between_files_and_rack() {
    use docks::Pane::*;
    let mut s = Screen::new();
    let baseline = s.app.workspace();
    s.point(102., 106., true);
    s.draw(vec![Event::PointerMoved(pos2(120., 302.))]);
    s.point(120., 302., false);
    s.draw(vec![]);
    let inserted = s.app.workspace();
    assert_ne!(s.app.desk.docks.slot(Markers), s.app.desk.docks.slot(Files));
    assert_ne!(s.app.desk.docks.slot(Markers), s.app.desk.docks.slot(Rack));
    let bytes = serde_json::to_vec(&inserted).unwrap();
    s.app.restore(baseline);
    s.app.restore(serde_json::from_slice(&bytes).unwrap());
    assert!(s.app.workspace() == inserted);
}

#[test]
fn fade_drag_is_logarithmic_and_survives_release() {
    let bend = editor::fade_bend;
    assert_eq!(bend(0.), 1.);
    assert!(bend(170.) - bend(85.) < bend(85.) - 1.);
    assert!(bend(-30.) < 1. / bend(30.));
    for (start,end,frame) in [(327.,516.,3600),(1511.,1210.,42000)] {
        let mut s = Screen::new();
        s.point(start,221.,true);
        s.draw(vec![Event::PointerMoved(pos2(end,306.))]);
        s.point(end,306.,false);
        let bent = s.app.docs[0].snap.a.x[frame*2];
        let mut t = Screen::new();
        t.point(start,221.,true);
        t.draw(vec![Event::PointerMoved(pos2(end,221.))]);
        t.point(end,221.,false);
        let linear = t.app.docs[0].snap.a.x[frame*2];
        assert!(bent > 0. && bent < linear && linear < 0.1, "{bent} {linear}");
        assert!((bent - 0.1 * (linear/0.1).powf(bend(85.))).abs() < 1e-5);
    }
}

#[test]
fn processing_can_cancel_without_committing_the_worker_result() {
    let mut s = Screen::new();
    let mut replacement = s.app.docs[0].snap.clone();
    replacement.a.marks.push(Marker::cue(0, "Pending".into()));
    let (ready, started) = std::sync::mpsc::channel();
    let (release, wait) = std::sync::mpsc::channel();
    s.app.cancellable_work("Applying Effects Rack…", move || {
        crate::progress::report(1, 4)?;
        ready.send(())?;
        wait.recv_timeout(Duration::from_secs(5))?;
        Ok(Done::Applied(replacement, true))
    });
    started.recv_timeout(Duration::from_secs(5)).unwrap();
    s.draw(vec![]);
    assert!(!s.labels.iter().any(|t| t == "25%"));
    s.app.progress.as_mut().unwrap().started -= Duration::from_secs(2);
    s.draw(vec![]);
    assert!(s.labels.iter().any(|t| t == "25%"));
    assert!(s.labels.iter().any(|t| t.starts_with("Time remaining")));
    let center = s.app.desk.editor_area.unwrap().center();
    s.click(center.x + 110., center.y - 14. + 28. - TITLE_HEIGHT);
    assert!(s.app.progress.as_ref().unwrap().cancelled());
    release.send(()).unwrap();
    let limit = std::time::Instant::now() + Duration::from_secs(5);
    while s.app.job.is_some() {
        s.app.poll().unwrap();
        assert!(std::time::Instant::now() < limit);
        std::thread::yield_now();
    }
    assert!(s.app.progress.is_none());
    assert!(s.app.docs[0].snap.a.marks.is_empty());
    assert!(!s.app.docs[0].dirty);
}

#[test]
fn save_keyboard_focus_follows_visual_order() {
    let mut s = Screen::new();
    s.app.docs[0].dirty = true;
    s.app.begin_close(true, false);
    s.draw(vec![]);
    let toward_cancel = if cfg!(target_os = "macos") { Key::ArrowLeft } else { Key::ArrowRight };
    for key in [toward_cancel, toward_cancel, Key::Enter] {
        s.draw(vec![Event::Key {
            key, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE,
        }]);
    }
    assert!(s.app.popup.is_empty() && s.app.closing.is_none());
    assert!(s.app.docs[0].dirty);
}

#[test]
fn processing_lists_require_an_explicit_drop() {
    let mut s = Screen::new();
    assert!(!s.app.command_available("Batch export"));
    assert!(!s.app.command_available("Scan queue"));
    s.app.dispatch("Batch process");
    s.draw(vec![]);
    s.point(51., 190., true);
    s.draw(vec![Event::PointerMoved(pos2(58., 210.))]);
    s.draw(vec![Event::PointerMoved(pos2(90., 670.))]);
    s.point(90., 670., false);
    assert!(s.app.command_available("Batch export"));
    assert!(!s.app.command_available("Scan queue"));
    s.app.dispatch("Loudness queue");
    s.draw(vec![]);
    s.point(51., 190., true);
    s.draw(vec![Event::PointerMoved(pos2(58., 210.))]);
    s.draw(vec![Event::PointerMoved(pos2(90., 670.))]);
    s.point(90., 670., false);
    assert!(s.app.command_available("Scan queue"));
    assert!(s.app.command_available("Batch export"));
}
#[test]
fn marker_during_playback_keeps_stream() {
    let mut s = Screen::new();
    let doc = &mut s.app.docs[0];
    doc.sel = [10, 500];
    doc.pos = 250;
    s.app.player = Some(Player {
        meters: Default::default(),
        _stream: Box::new(()),
        controls: Default::default(),
        rack: false,
        origin: 10,
        cursor: std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(250)),
        end: 500,
        source: doc.snap.a.clone(),
        offset: 0,
    });
    s.app.dispatch("Add marker");
    assert!(s.app.player.is_some());
    let m = &s.app.docs[0].snap.a.marks[0];
    assert_eq!((m.start, m.duration), (250, 0));
    s.app.marker_action(0, "Convert to Cue Range");
    assert_eq!(s.app.docs[0].snap.a.marks[0].duration, 250);
    s.app.marker_action(0, "Convert to Point");
    assert_eq!(s.app.docs[0].snap.a.marks[0].duration, 0);
    s.app.dispatch("Delete marker");
    assert!(s.app.docs[0].snap.a.marks.is_empty());
}
#[test]
fn zero_crossing_keeps_frame_alignment() {
    let mut s = Screen::new();
    let doc = &mut s.app.docs[0];
    doc.snap.a.x = crate::pcm::Pcm::new(vec![-1., 1., 1., 1., 1., -1., 1., 1., -1., 1.]);
    doc.sel = [2, 3];
    s.app.dispatch("Adjust Selection Outward");
    assert_eq!(s.app.docs[0].sel, [1, 4]);
}

#[test]
fn independent_queues_without_editor() {
    let mut s = Screen::new();
    let a = s.app.docs.pop().unwrap().snap.a;
    for q in 0..2 {
        s.app.enqueue(q, Doc::new("source.wav".into(), a.clone()));
        s.app.dispatch(["Batch export", "Match export"][q]);
        assert_eq!(s.app.popup, "Export");
        s.draw(vec![]);
        s.app.popup.clear();
    }
    s.app.dispatch("Batch process");
    s.app.lists[0][0].queues[0].selected = true;
    s.app.dispatch("Delete");
    assert!(s.app.lists[0].is_empty());
    assert!(s.app.command_available("Scan queue"));
    assert!(s.app.docs.is_empty());
}

#[test]
fn files_delete_preserves_waveform_selection() {
    let mut s = Screen::new();
    s.app.docs[0].sel = [100, 200];
    s.app.docs[0].dirty = true;
    s.click(70., 200.);
    assert!(s.app.desk.focus == Some(docks::Pane::Files));
    s.app.dispatch("Delete");
    assert!(s.app.closing.is_some());
    assert_eq!(s.app.docs[0].sel, [100, 200]);
    assert_eq!(s.app.docs[0].snap.a.len(), 48000);
}

#[test]
#[ignore = "requires a microphone and records a short in-memory take"]
fn live_input_transport() {
    let mut s = Screen::new();
    s.app.docs.clear();
    s.app.dispatch("Record");
    assert_eq!(s.app.popup, "Record Audio File");
    s.app.popup.clear();
    s.app.desk.capture = Some(crate::capture::Capture::start("","",[0,1],1).unwrap());
    for _ in 0..10 {
        std::thread::sleep(Duration::from_millis(100));
        s.draw(vec![]);
    }
    assert!(!s.app.desk.capture.as_ref().unwrap().peaks.is_empty());
    s.app.capture_command("Pause", false, false);
    std::thread::sleep(Duration::from_millis(100));
    let n = s.app.desk.capture.as_ref().unwrap().frames();
    std::thread::sleep(Duration::from_millis(150));
    assert_eq!(s.app.desk.capture.as_ref().unwrap().frames(), n);
    s.app.capture_command("Pause", false, false);
    std::thread::sleep(Duration::from_millis(200));
    assert!(s.app.desk.capture.as_ref().unwrap().frames() > n);
    s.app.capture_command("Stop", false, false);
    let doc = &s.app.docs[0];
    assert_eq!(doc.sel, [0, doc.snap.a.len()]);
    assert_eq!(doc.pos, doc.sel[1]);
    assert_eq!(doc.snap.a.format, "pcm_s24le");
    assert_eq!((doc.snap.a.sr, doc.snap.a.ch), (48000, 1));
}

#[test]
fn rack_save_and_favorite_controls() {
    let mut s = Screen::new();
    s.app.dispatch("Add Gain");
    s.click(223., 350.);
    assert_eq!(s.app.popup, "Rack presets");
    assert!(!s.app.desk.star);
    s.app.popup.clear();
    s.app.desk.rack_name = "Test".into();
    s.app
        .prefs
        .racks
        .insert("Test".into(), s.app.prefs.rack.clone());
    s.draw(vec![]);
    s.click(284., 350.);
    assert!(s.app.prefs.favorite_racks.contains("Test"));
    s.click(250., 350.);
    assert_eq!(s.app.popup, "Delete rack preset?");
}

#[test]
#[ignore = "requires a microphone, records into a disposable waveform"]
fn live_input_overwrite() {
    let mut s=Screen::new();
    s.app.docs[0].pos=12000;
    s.app.dispatch("Record");
    assert!(s.app.popup.is_empty(),"{}",s.app.report);
    std::thread::sleep(Duration::from_millis(400));
    s.draw(vec![]);
    s.app.capture_command("Stop",false,false);
    assert_eq!(s.app.docs.len(),1);
    let doc=&mut s.app.docs[0];
    assert_eq!(doc.sel[0],12000);
    assert!(doc.sel[1]>12000);
    assert_eq!(doc.snap.a.x[23999],0.1);
    doc.undo(false).unwrap();
    assert_eq!(doc.snap.a.len(),48000);
    assert_eq!(doc.snap.a.x[24000],0.1);
}

#[test]
fn ruler_click_preserves_region(){
    let mut s=Screen::new();
    s.app.docs[0].sel=[4000,10000];
    s.click(810.,194.);
    assert_eq!(s.app.docs[0].sel,[4000,10000]);
    assert!(s.app.docs[0].pos>10000);
}
