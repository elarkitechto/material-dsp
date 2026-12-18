use super::*;
#[derive(Default)]
pub struct Desk {
    pub update_check: Option<std::sync::mpsc::Receiver<String>>,
    pub update_status: String,
    pub(super) focus: Option<super::docks::Pane>,
    pub(super) drop_zones: Vec<(Rect, usize)>,
    pub record_bits: u32,
    pub star: bool,
    pub export_queue: usize,
    pub batch_recipe: String,
    pub clear_cache: bool,
    pub manage_recovery: bool,
    pub marker_edit: Option<usize>,
    pub new_rate: u32,
    pub new_channels: usize,
    pub seconds: f32,
    pub tone: f32,
    pub capture: Option<crate::capture::Capture>,
    #[cfg(target_os = "macos")]
    pub(super) control_click: bool,
    pub(super) editor_area: Option<Rect>,
    pub(super) docks: super::docks::Docks,
    pub(super) dragging: Option<super::docks::Pane>,
    pub hardware: Option<Result<crate::output::Capabilities, String>>,
    pub hardware_error: String,
    pub classes: Vec<String>,
    pub scanning: Option<actions::Scan>,
    pub find: bool,
    pub drag_fx: Option<usize>,
    pub ruler_origin: Option<(usize, [usize; 2], u8)>,
    pub convert: Export,
    pub brand: Option<TextureHandle>,
    pub no_files: bool,
    pub files_visible: bool,
    pub file_row: Option<usize>,
    pub file_loop: bool,
    pub file_auto: bool,
    pub no_queue: bool,
    pub edit_mask: [bool; 2],
    pub tags: Vec<(String, String)>,
    pub left_width: f32,
    pub inspect_width: f32,
    pub files_h: f32,
    pub rack_h: f32,
    pub stack: bool,
    pub tray: usize,
    pub snap_mode: usize,
    pub amplitude: usize,
    pub draft: Options,
    pub draft_samples: bool,
    pub draft_metadata: bool,
    pub draft_amp: usize,
    pub draft_follow: bool,
    pub draft_tail: bool,
    pub devices: Vec<String>,
    pub cache_info: Option<([Option<u64>; 2], (u64, u64))>,
    pub physical: Option<(u64, Option<u64>)>,
    pub ram: Option<[usize; 3]>,
    pub cache_error: String,
    pub pref_page: usize,
    pub save_layout: String,
    pub plugin_search: String,
    pub rack_search: String,
    pub scan_folder: Option<usize>,
    pub force_scan: bool,
    pub insert_place: usize,
    pub percent: bool,
    pub play_origin: usize,
    pub selection_export: bool,
    pub full_editor: bool,

    pub rack_levels: [f32; 4],
    pub meter: [f32; 2],
    pub post: Option<Stats>,
    pub dc: bool,
    pub findings: Vec<(usize, usize, usize)>,
    pub fft: usize,
    pub plan: Option<std::sync::Arc<dyn rustfft::Fft<f32>>>,
    pub hold_rates: [u32; 8],
    pub rect_window: bool,
    pub all_tabs: bool,
    pub right: bool,
    pub no_left: bool,
    pub no_sel: bool,
    pub no_levels: bool,
    pub freq: bool,
    pub(super) disk: super::chrome::DiskSpace,
    pub compare: bool,
    pub record_at: Option<usize>,
    pub follow: bool,
    pub snap: bool,
    pub samples: bool,
    pub slot: usize,
    pub insert_slot: Option<usize>,
    pub filter: [String; 2],
    pub rack_name: String,
    pub bypass: bool,
    pub entire: bool,
    pub input: f32,
    pub dry: f32,
    pub output: f32,
    pub gain: f32,
    pub hud: Vec2,
    pub page: usize,
    pub dialog: String,
    pub destination: String,
    pub source_folder: bool,
    pub overwrite: bool,
    pub inputs:Option<Vec<(String,usize)>>,
    pub linear: bool,
    pub line: bool,
    pub peak: bool,
    pub holds: Vec<Vec<f32>>,
    pub old: Option<Export>,
}
impl Desk {
    pub fn chain(&self, fx: &[crate::rack::Fx]) -> Vec<crate::rack::Fx> {
        if self.bypass {
            return vec![];
        }
        let gain = |gain| crate::rack::Fx {
            routing: Default::default(),
            empty: false,
            on: true,
            gain,
            path: None,
            state: vec![],
        };
        let mut rack = fx.to_vec();
        if self.input != 0. {
            rack.insert(0, gain(self.input));
        }
        if self.output != 0. {
            rack.push(gain(self.output));
        }
        rack
    }
}
impl App {
    pub(super) fn desktop(&mut self, u: &mut Ui, cmd: &mut String) {
        let r = u.max_rect();
        let w = r.width();
        let h = r.height();
        block(u, r, BASE);
        u.add_enabled_ui(
            self.job.is_none() && self.popup.is_empty() && self.desk.capture.is_none(),
            |u| {
                self.chrome(u, w, cmd);
                self.desk.drop_zones.clear();
                self.panels(u, w, h, cmd);
            },
        );
        if let Some(r) = self.desk.editor_area
            && self.desk.capture.is_some()
        {
            self.recording_editor(u, r, cmd);
        }
        self.status_bar(u, w, h);
        if !cfg!(target_os = "macos") && !u.input(|i| i.viewport().maximized.unwrap_or(false)) {
            use ResizeDirection::*;
            for (d, rr, c) in [
                (North, rect(5., 0., w - 10., 3.), CursorIcon::ResizeVertical),
                (
                    South,
                    rect(5., h - 4., w - 10., 4.),
                    CursorIcon::ResizeVertical,
                ),
                (West, rect(0., 4., 4., h - 8.), CursorIcon::ResizeHorizontal),
                (
                    East,
                    rect(w - 4., 4., 4., h - 8.),
                    CursorIcon::ResizeHorizontal,
                ),
                (
                    SouthEast,
                    rect(w - 8., h - 8., 8., 8.),
                    CursorIcon::ResizeNwSe,
                ),
                (SouthWest, rect(0., h - 8., 8., 8.), CursorIcon::ResizeNeSw),
                (NorthWest, rect(0., 0., 7., 7.), CursorIcon::ResizeNwSe),
                (NorthEast, rect(w - 7., 0., 7., 7.), CursorIcon::ResizeNeSw),
            ] {
                if u.interact(rr, Id::new(format!("resize{d:?}")), Sense::drag())
                    .on_hover_cursor(c)
                    .drag_started()
                {
                    u.ctx().send_viewport_cmd(ViewportCommand::BeginResize(d));
                }
            }
        }
    }
    pub(super) fn dispatch(&mut self, cmd: &str) {
        if !self.command_available(cmd) {
            return;
        }
        if matches!(cmd, "Stop" | "Pause" | "Play") && self.audition.take().is_some() {
            return;
        }
        match cmd {
            "Open file" => { self.dispatch("Open"); return; }
            _ => {}
        }
        if cmd == "Delete" && self.desk.focus.is_some() {
            self.delete_in_panel();
            return;
        }
        self.focus_panel(cmd);
        if self.more(cmd) {
            return;
        }
        if matches!(
            cmd,
            "Properties"
                | "History"
                | "Diagnostics panel"
                | "Match Loudness"
                | "Right panels"
                | "Left panels"
                | "Levels"
                | "Selection / View"
        ) {
            self.desk.full_editor = false;
        }
        match cmd {
            "Left panels" => {
                self.desk.no_left = !self.desk.no_left;
            }
            "Right panels" => self.desk.right = !self.desk.right,
            "All document tabs" => self.desk.all_tabs = !self.desk.all_tabs,
            "Levels" => self.desk.no_levels = !self.desk.no_levels,
            "Selection / View" => self.desk.no_sel = !self.desk.no_sel,
            "Match Loudness" => self.desk.compare = !self.desk.compare,
            "Frequency analysis" => {
                self.desk.freq = !self.desk.freq;
                self.spectrum.clear();
            }
            "Properties" | "History" | "Diagnostics panel" => {
                self.desk.page = match cmd {
                    "History" => 1,
                    "Diagnostics panel" => 2,
                    _ => 0,
                };
                self.desk.right = true;
            }
            "About Menta" => self.popup = cmd.into(),
            "Zoom selection" => {
                if let Some(d) = self.docs.get_mut(self.idx) {
                    d.view = d.range();
                }
            }
            _ => {
                if let Err(e) = self.run(cmd) {
                    self.report = format!("{e:#}");
                    self.status = self.report.clone();
                    if self.popup.is_empty() {
                        self.popup = "Operation failed".into();
                    }
                }
            }
        }
    }
}

pub(super) fn splitter(u: &mut Ui, id: &str, r: Rect, horizontal: bool) -> Option<f32> {
    let resp = u
        .interact(r, Id::new(id), Sense::drag())
        .on_hover_cursor(if horizontal {
            CursorIcon::ResizeVertical
        } else {
            CursorIcon::ResizeHorizontal
        });
    if resp.hovered() || resp.dragged() {
        block(u, r, DARK);
    }
    resp.dragged().then(|| {
        if horizontal {
            resp.drag_delta().y
        } else {
            resp.drag_delta().x
        }
    })
}
