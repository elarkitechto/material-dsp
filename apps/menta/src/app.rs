use crate::{audio::*, doc::*, rack::*};
use anyhow::{Context, Result, ensure};

use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::PathBuf, sync::mpsc::*};
pub const FMTS: [&str; 4] = ["wav", "flac", "mp3", "aiff"];
pub const OPS: [&str; 13] = [
    "Gain",
    "Normalize peak",
    "Insert silence",
    "At start",
    "At end",
    "Fade in",
    "Fade out",
    "Reverse",
    "Invert",
    "Remove DC",
    "Silence",
    "Crop",
    "Delete",
];
#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub options: crate::ui::Options,
    pub recent: Vec<PathBuf>,
    #[serde(skip)]
    pub catalog: Vec<PathBuf>,
    pub folders: Vec<PathBuf>,
    #[serde(skip)]
    pub groups: BTreeMap<PathBuf, (String, String)>,
    pub layouts: BTreeMap<String, crate::ui::Workspace>,
    pub layout: Option<crate::ui::Workspace>,
    pub rack: Vec<Fx>,
    pub last_rack: Option<Vec<Fx>>,
    pub hidden_columns: Vec<String>,
    #[serde(default)]
    pub favorite_racks: std::collections::BTreeSet<String>,
    pub racks: BTreeMap<String, Vec<Fx>>,
    pub exports: BTreeMap<String, Export>,
    pub export: Export,
    pub disabled: std::collections::BTreeSet<PathBuf>,
    pub recordings: BTreeMap<String, Vec<FavoriteStep>>,
    pub fx_favorites: BTreeMap<String, Fx>,
    pub actions: BTreeMap<String, Vec<(String, f32)>>,
    pub keys: BTreeMap<String, String>,
    pub tail: bool,
}
impl Default for Prefs {
    fn default() -> Self {
        Self {
            options: Default::default(),
            recent: vec![],
            folders: vec![],
            catalog: vec![],
            groups: Default::default(),
            layouts: Default::default(),
            layout: None,
            rack: vec![],
            last_rack: None,
            hidden_columns: vec![],
            favorite_racks: Default::default(),
            racks: BTreeMap::new(),
            exports: BTreeMap::new(),
            export: Export::default(),
            disabled: Default::default(),
            recordings: Default::default(),
            fx_favorites: Default::default(),
            actions: [
                ("+1.5 Start".into(), vec![("At start".into(), 1.5)]),
                ("Add 1.5 at end".into(), vec![("At end".into(), 1.5)]),
            ]
            .into(),
            keys: [
                ("New Audio File", "Ctrl+N"),
                ("Open", "Ctrl+O"),
                ("Save", "Ctrl+S"),
                ("Export", "Ctrl+E"),
                ("Undo", "Ctrl+Z"),
                ("Redo", "Ctrl+Shift+Z"),
                ("Select all", "Ctrl+A"),
                ("Copy", "Ctrl+C"),
                ("Paste", "Ctrl+V"),
                ("Cut", "Ctrl+X"),
                ("Delete", "Delete"),
                ("Play", "Space"),
                ("Add marker", "M"),
                ("Next marker", "Ctrl+ArrowRight"),
                ("Previous marker", "Ctrl+ArrowLeft"),
                ("Delete marker", ""),
                ("Rename marker", ""),
                ("Fit", "F"),
                ("Crop", "Ctrl+T"),
                ("Gain", ""),
                ("Preferences", "Ctrl+Shift+K"),
                ("Shortcuts", "Alt+K"),
                ("Clear selection", "G"),
                ("Snap", "S"),
                ("Enable all channels", "Ctrl+Shift+B"),
                ("Copy to new", "Alt+Shift+C"),
                ("Save as", "Ctrl+Shift+S"),
                ("Close", "Ctrl+W"),
                ("Save selection as", "Ctrl+Alt+S"),
                ("Convert sample type", "Shift+T"),
            ]
            .into_iter()
            .map(|(a, b)| (a.into(), b.into()))
            .collect(),
            tail: false,
        }
    }
}
pub enum Done {
    Properties(Stats, Stats),
    Findings(Stats, Vec<(usize, usize, usize)>),
    Opened(Vec<Doc>, String, bool, Option<usize>),
    Recovered(Box<crate::journal::Restored>),
    Analysis(Vec<(usize, Stats)>, bool),
    Converted(Audio),
    Applied(Snapshot, bool, Option<FavoriteStep>),
    Replayed(Snapshot),
    Gained(Snapshot, f32),
    Listen(Audio, usize),
    Saved(PathBuf, bool),
    SavedAll(Vec<usize>, Vec<String>),
    Batch(String, Vec<usize>),

    Matched(Audio, Stats),
}
#[derive(Default)]
pub struct App {
    pub desk: crate::ui::Desk,
    pub report: String,
    pub host: Host,
    pub offline: OfflinePool,
    pub rack_version: Vec<Fx>,
    pub rack_bypass: bool,
    pub docs: Vec<Doc>,
    pub tray: Vec<Doc>,
    pub lists: [Vec<Doc>; 2],
    pub idx: usize,
    pub player: Option<Player>,
    pub audition: Option<Player>,
    pub prefs: Prefs,
    pub status: String,
    pub popup: String,
    pub job: Option<Receiver<Result<Done>>>,
    pub progress: Option<crate::progress::Progress>,
    pub clipboard: Option<Audio>,
    pub repeat: bool,
    pub zoom: f32,
    pub value: f32,
    pub search: String,
    pub recording_favorite: bool,
    pub take: Vec<FavoriteStep>,
    pub action: String,
    pub pending_favorite: Option<Fx>,
    pub name: String,
    pub steps: Vec<(String, f32)>,
    pub markers: bool,
    pub batch: bool,
    pub use_rack: bool,
    pub recipe: String,
    pub batch_export: bool,
    pub preview: Option<(Audio, usize)>,
    pub hold: [f32; 2],
    pub clips: [usize; 2],
    pub last: usize,
    pub anchor: usize,
    pub quit: bool,
    pub closing: Option<crate::ui::Closing>,
    pub recoverable: Vec<crate::journal::Group>,
    pub journal: crate::journal::Journal,
    pub exit_pending: bool,
    pub retry_exit: Option<(bool, bool, usize)>,
    pub offer_recovery: bool,
    pub prompt_focus: usize,
    pub recovery_due: Option<std::time::Instant>,
    pub command: String,
    pub spectrum: Vec<f32>,
}
pub fn dialog() -> rfd::FileDialog {
    rfd::FileDialog::new().add_filter(
        "Audio",
        &[
            "wav", "wave", "bwf", "flac", "mp3", "aiff", "aif", "aifc", "m4a", "ogg",
        ],
    )
}
#[derive(Clone, Serialize, Deserialize)]
pub enum FavoriteStep {
    Edit(String, f32, bool),
    Selection(f64, f64),
    Whole,
    Cursor(f64),
    Edge(f64, bool, f32, bool),
    Rack(Vec<Fx>, bool, f32),
}

impl Prefs {
    pub fn favorites(&self) -> impl Iterator<Item = &String> {
        self.actions
            .keys()
            .chain(self.fx_favorites.keys())
            .chain(self.recordings.keys())
    }
}

fn recorded_range(d: &Doc) -> Option<FavoriteStep> {
    let sr = d.snap.a.sr as f64;
    let [l, r] = d.range();
    (l != 0 || r != d.snap.a.len()).then_some(FavoriteStep::Selection(l as f64 / sr, r as f64 / sr))
}

pub fn replay(tmp: &mut Doc, steps: &[FavoriteStep]) -> Result<()> {
    ensure!(!steps.is_empty(), "Empty favorite");
    let initial_selection = tmp.sel;
    let mut scoped = false;
    for step in steps {
        if !scoped
            && !matches!(
                step,
                FavoriteStep::Selection(..) | FavoriteStep::Cursor(..) | FavoriteStep::Whole
            )
        {
            tmp.sel = if initial_selection[1] <= tmp.snap.a.len() {
                initial_selection
            } else {
                [0; 2]
            };
        }
        scoped = matches!(
            step,
            FavoriteStep::Selection(..) | FavoriteStep::Cursor(..) | FavoriteStep::Whole
        );
        match step {
            FavoriteStep::Whole => tmp.sel = [0; 2],
            FavoriteStep::Selection(start, end) => {
                let a = &tmp.snap.a;
                let frame = |t: f64| ((t * a.sr as f64).round() as usize).min(a.len());
                tmp.sel = [frame(*start), frame(*end)];
                ensure!(
                    tmp.sel[1] > tmp.sel[0],
                    "Recorded selection is outside this file"
                );
            }
            FavoriteStep::Cursor(t) => {
                tmp.pos = ((*t * tmp.snap.a.sr as f64).round() as usize).min(tmp.snap.a.len());
                tmp.sel = [tmp.pos; 2];
            }
            FavoriteStep::Edit(op, value, cosine) => {
                tmp.cosine = *cosine;
                tmp.edit(op, *value, &mut None)?;
            }
            FavoriteStep::Edge(seconds, out, curve, cosine) => {
                let n = tmp.snap.a.len();
                let len = ((*seconds * tmp.snap.a.sr as f64).round() as usize).min(n);
                tmp.apply_fade(Fade {
                    start: if *out { n - len } else { 0 },
                    end: if *out { n } else { len },
                    out: *out,
                    curve: *curve,
                    cosine: *cosine,
                })?;
            }
            FavoriteStep::Rack(rack, tail, dry) => {
                let [l, r] = tmp.range();
                let wet = render_with_pool(rack_input(&tmp.snap.a, l, r), rack, *tail, *dry, None)?;
                let extra = wet.len().saturating_sub(r - l);
                for m in &mut tmp.snap.a.marks {
                    if m.start >= r {
                        m.start += extra;
                    }
                }
                replace_rack_samples(&mut tmp.snap.a, l, r, wet)?;
                if extra > 0 {
                    tmp.sel = [0; 2];
                }
            }
        }
    }
    Ok(())
}
pub fn edit_steps(d: &mut Doc, steps: &[(String, f32)]) -> Result<()> {
    let mut tmp = Doc::new(d.path.clone(), d.snap.a.clone());
    tmp.snap = d.snap.clone();
    tmp.sel = d.sel;
    tmp.pos = d.pos;
    tmp.mask = d.mask;
    for (op, v) in steps {
        tmp.edit(op, *v, &mut None)?;
    }
    d.change(tmp.snap);
    Ok(())
}
impl App {
    pub fn persist(&mut self) -> Result<()> {
        self.host.capture(&mut self.prefs.rack, true)?;
        self.prefs.layout = Some(self.workspace());
        let mut f = tempfile::NamedTempFile::new_in(home())?;
        serde_json::to_writer(&mut f, &self.prefs)?;
        f.persist(home().join("prefs.json"))?;
        Ok(())
    }
    pub fn work(&mut self, label: &str, f: impl FnOnce() -> Result<Done> + Send + 'static) {
        self.start_worker(label, false, f);
    }
    pub fn cancellable_work(&mut self, label: &str, f: impl FnOnce() -> Result<Done> + Send + 'static) {
        self.start_worker(label, true, f);
    }
    fn start_worker(&mut self, label: &str, cancellable: bool, f: impl FnOnce() -> Result<Done> + Send + 'static) {
        self.status = label.into();
        let (tx, rx) = channel();
        self.job = Some(rx);
        let progress = crate::progress::Progress::new(label, cancellable);
        let enter = progress.worker();
        self.progress = Some(progress);
        std::thread::spawn(move || {
            let _scope = enter();
            let _ = tx.send(f());
        });
    }
    pub fn open(&mut self, paths: Vec<PathBuf>) {
        self.import(paths, true)
    }
    fn import(&mut self, paths: Vec<PathBuf>, activate: bool) {
        self.load_into(paths, activate, None);
    }
    pub fn enqueue(&mut self, q: usize, mut doc: Doc) {
        let list = &mut self.lists[q];
        doc.queues[q] = QueueEntry {
            present: true,
            included: true,
            selected: false,
        };
        if let Some(entry) = list.iter_mut().find(|d| {
            d.path == doc.path && (doc.path.is_absolute() || d.snap.a.x.same(&doc.snap.a.x))
        }) {
            *entry = doc;
        } else {
            list.push(doc);
        }
    }
    pub fn load_into(&mut self, paths: Vec<PathBuf>, activate: bool, target: Option<usize>) {
        self.cancellable_work("Decoding audio…", move || {
            let mut docs = vec![];
            let mut errors = vec![];
            let total = paths.len();
            for (i, path) in paths.into_iter().enumerate() {
                crate::progress::report(i, total)?;
                let _file = crate::progress::part(i, 1, total);
                match Audio::read(&path) {
                    Ok(a) => docs.push(Doc::new(path, a)),
                    Err(e) => errors.push(format!("{} â€¢ {e}", path.display())),
                }
            }
            Ok(Done::Opened(docs, errors.join(" / "), activate, target))
        })
    }
    pub fn switch(&mut self, i: usize) {
        self.idx = i;
        self.audition = None;
        self.desk.file_row = None;
        self.desk.play_origin = 0;
        self.player = None;
        self.preview = None;
        self.hold = [0.; 2];
        self.desk.meter = [0.; 2];
        self.clips = [0; 2];
        self.zoom = 1.;
        self.spectrum.clear();
        self.desk.findings.clear();
        self.desk.post = None;
    }
    pub fn changed(&mut self) {
        self.player = None;
        self.preview = None;
        self.recovery_due = self.prefs.options.recovery.then(std::time::Instant::now);
        self.spectrum.clear();
        self.desk.findings.clear();
        self.desk.post = None;
    }
    pub fn poll(&mut self) -> Result<()> {
        if let Some(rx) = &self.job {
            let result = match rx.try_recv() {
                Err(TryRecvError::Empty) => return Ok(()),
                Err(_) => Err(anyhow::anyhow!("Worker stopped")),
                Ok(v) => v,
            };
            self.job = None;
            if self.progress.take().is_some_and(|p| p.cancelled()) {
                self.status = "Cancelled".into();
                return Ok(());
            }

            self.status = "Ready".into();
            match result? {
                Done::Recovered(restored) => self.apply_recovery(*restored)?,
                Done::Opened(mut docs, msg, activate, target) => {
                    if let Some(q) = target {
                        for doc in docs {
                            if !self.docs.iter().chain(&self.tray).any(|v|v.path==doc.path){
                                self.tray.push(Doc::new(doc.path.clone(),doc.snap.a.clone()));
                            }
                            self.enqueue(q, doc);
                        }
                        self.status = msg;
                        return Ok(());
                    }
                    if !activate {
                        if !docs.is_empty(){self.desk.file_row=Some(self.docs.len()+self.tray.len());}
                        self.tray.append(&mut docs);
                        self.status=msg;
                        return Ok(());
                    }
                    if !docs.is_empty() {
                        self.tray.retain(|v|!docs.iter().any(|a|a.path==v.path));
                        if activate || self.docs.is_empty() {
                            self.switch(self.docs.len());
                        } else {
                            self.desk.file_row = Some(self.docs.len());
                        }
                        for doc in docs.iter().rev() {
                            self.prefs.recent.retain(|p| p != &doc.path);
                            self.prefs.recent.insert(0, doc.path.clone());
                        }
                        self.prefs.recent.truncate(14);
                        for d in &mut docs {
                            d.history_states = self.prefs.options.history_states;
                        }
                        self.docs.append(&mut docs);
                    }
                    if !msg.is_empty() {
                        self.status = msg;
                    }
                }
                Done::Properties(s, post) => {
                    self.docs[self.idx].stats = Some(s);
                    self.desk.post = Some(post);
                }
                Done::Findings(s, list) => {
                    self.docs[self.idx].stats = Some(s);
                    self.desk.findings = list;
                    self.status = format!("{} results", self.desk.findings.len());
                }
                Done::Analysis(list, queue) => {
                    let docs = if queue {
                        &mut self.lists[1]
                    } else {
                        &mut self.docs
                    };
                    for (i, s) in list {
                        docs[i].stats = Some(s)
                    }
                }
                Done::Converted(a) => {
                    let doc = &mut self.docs[self.idx];
                    doc.change(Snapshot { a });
                    doc.mask = [true; 2];
                    doc.pos = 0;
                    doc.sel = [0; 2];
                    self.changed();
                    self.status = "Sample type converted".into();
                }
                Done::Gained(s, value) => {
                    if self.recording_favorite {
                        self.take.extend(recorded_range(&self.docs[self.idx]));
                        self.take.push(FavoriteStep::Edit("Gain".into(),value,false));
                    }
                    let d = &mut self.docs[self.idx];
                    let old = (d.view, d.sel, d.pos, std::mem::take(&mut d.scale));
                    d.change(s);
                    (d.view, d.sel, d.pos, d.scale) = old;
                    self.changed();
                    self.status = "Gain applied".into();
                }
                Done::Replayed(s) => {
                    self.docs[self.idx].change(s);
                    self.changed();
                    self.status = "Favorite applied".into();
                }
                Done::Applied(s, remember, step) => {
                    if let Some(step) = step {
                        if remember && self.desk.entire {
                            self.take.push(FavoriteStep::Whole);
                        } else {
                            self.take.extend(recorded_range(&self.docs[self.idx]));
                        }
                        self.take.push(step);
                    }
                    if remember {
                        self.prefs.last_rack = Some(self.prefs.rack.clone());
                    }
                    self.docs[self.idx].change(s);
                    self.changed();
                    self.status = "Rack applied".into();
                }
                Done::Matched(a, s) => {
                    let d = &mut self.docs[self.idx];
                    d.change(Snapshot { a });
                    d.stats = Some(s);
                    self.changed();
                    self.status = format!("Measured {:.2} LUFS   {:.2} dBTP", s.lufs, db(s.tp));
                }
                Done::Listen(a, l) => {
                    self.last = 0;
                    self.player = Some(Player::start(
                        a.clone(),
                        0,
                        a.len(),
                        self.repeat,
                        l,
                        &self.prefs.options,
                    )?);
                    self.preview = Some((a, l));
                }
                Done::SavedAll(indices, errors) => {
                    let n = indices.len();
                    for i in indices {
                        let d = &mut self.docs[i];
                        d.mark_saved();
                        d.clear_backup()?;
                    }
                    self.journal.reset();
                    self.status = format!("{n} saved");
                    if !errors.is_empty() {
                        self.report = errors.join("\n");
                        self.popup = "Delivery report".into();
                    }
                }
                Done::Saved(path, save) => {
                    if save {
                        let d = &mut self.docs[self.idx];
                        d.path = path.clone();
                        d.mark_saved();
                        d.clear_backup()?;
                    }
                    self.journal.reset();
                    self.status = format!("Saved {}", path.display());
                }
                Done::Batch(msg, completed) => {
                    let mut completed = completed;
                    completed.sort_unstable();
                    for i in completed.into_iter().rev() {
                        self.lists[self.desk.export_queue].remove(i);
                    }
                    self.status = msg.lines().next().unwrap_or_default().into();
                    self.report = msg;
                    self.popup = "Delivery report".into();
                }
            }
        }
        Ok(())
    }
    pub fn audio_ram(&self) -> [usize; 3] {
        let mut bytes = [0; 3];
        let mut seen = std::collections::HashSet::new();
        for doc in &self.docs {
            doc.snap.a.x.ram_sources(&mut seen, &mut bytes);
            for v in doc.past.iter().chain(&doc.future) {
                for part in v.pieces.iter() {
                    part.ram_sources(&mut seen, &mut bytes);
                }
            }
        }
        if let Some(clip) = &self.clipboard {
            clip.x.ram_sources(&mut seen, &mut bytes);
        }
        bytes
    }
    pub fn history_bytes(&self) -> (u64, u64) {
        let mut kept = std::collections::HashMap::new();
        for (i, doc) in self.docs.iter().enumerate() {
            doc.snap.a.x.disk_sources(&mut kept);
            if i != self.idx {
                for v in doc.past.iter().chain(&doc.future) {
                    for part in v.pieces.iter() {
                        part.disk_sources(&mut kept);
                    }
                }
            }
        }
        if let Some(clip) = &self.clipboard {
            clip.x.disk_sources(&mut kept);
        }
        let base = kept.values().sum::<u64>();
        if let Some(doc) = self.docs.get(self.idx) {
            for v in doc.past.iter().chain(&doc.future) {
                for part in v.pieces.iter() {
                    part.disk_sources(&mut kept);
                }
            }
        }
        let total = kept.values().sum::<u64>();
        (total, total - base)
    }
    pub fn command_available(&self, cmd: &str) -> bool {
        match cmd {
            "Batch export" => return self.lists[0].iter().any(|d| d.queues[0].included),
            "Match export" | "Scan queue" => {
                return self.lists[1].iter().any(|d| d.queues[1].included);
            }
            "Recover"=>return !self.recoverable.is_empty(),
            "Open recent"=>return !self.prefs.recent.is_empty(),
            "Delete" => return self.can_delete(),
            _ => {}
        }
        // Only file-independent actions are available on the empty desktop.
        let Some(doc) = self.docs.get(self.idx) else {
            return matches!(
                cmd,
                "New Audio File"
                    | "Record"
                    | "Generate Tones"
                    | "Open"
                    | "Open file"
                    | "Open recent"
                    | "Import files"
                    | "Recover"
                    | "Exit"
                    | "Preferences"
                    | "Commands"
                    | "Shortcuts"
                    | "About Menta"
                    | "Add Gain"
                    | "Plug-in manager"
                    | "Rack presets"
                    | "Favorites"
                    | "Files"
                    | "Markers"
                    | "Effects rack"
                    | "Batch process"
                    | "Loudness queue"
                    | "Maximize editor"
                    | "Group rack and batch"
                    | "Workspaces"
                    | "Save workspace"
                    | "Reset workspace"
                    | "Properties"
                    | "History"
                    | "Diagnostics panel"
                    | "Match Loudness"
                    | "Left panels"
                    | "Right panels"
                    | "All document tabs"
                    | "Selection / View"
                    | "Levels"
                    | "Snap"
                    | "Loop"
                    | "Selection"
            );
        };
        match cmd {
            s if s.starts_with("Adjust ") => doc.sel[0] < doc.sel[1],
            "Delete marker" | "Rename marker" => {
                doc.snap.a.marks.iter().any(|m| m.start == doc.pos)
            }
            "Next marker" | "Previous marker" => !doc.snap.a.marks.is_empty(),
            "Undo" => !doc.past.is_empty(),
            "Redo" => !doc.future.is_empty(),
            "Paste" => self.clipboard.is_some(),
            "Save selection as" | "Copy to new" => doc.sel[0] != doc.sel[1],
            _ => true,
        }
    }
    pub fn run(&mut self, cmd: &str) -> Result<()> {
        if !self.command_available(cmd) {
            return Ok(());
        }
        self.audition = None;
        if matches!(
            cmd,
            "Apply"
                | "Preview"
                | "A/B"
                | "Rack presets"
                | "Match export"
                | "Batch export"
                | "Export"
        ) {
            self.host.capture(&mut self.prefs.rack, true)?;
        }
        if self.job.is_some() {
            return Ok(());
        }
        self.status = String::new();
        match cmd {
            "Analyze" | "Scan queue" => {
                let queue = cmd == "Scan queue";
                let list: Vec<_> = (if queue { &self.lists[1] } else { &self.docs })
                    .iter()
                    .enumerate()
                    .filter(|(i, d)| {
                        if cmd == "Analyze" {
                            *i == self.idx
                        } else {
                            d.queues[1].included
                        }
                    })
                    .map(|(i, d)| (i, d.snap.a.clone()))
                    .collect();
                if cmd == "Analyze" {
                    self.popup = "Diagnostics".into();
                }
                self.cancellable_work("Measuring…", move || {
                    let total = list.len();
                    Ok(Done::Analysis(
                        list.into_iter()
                            .enumerate()
                            .map(|(n, (i, a))| {
                                let _file = crate::progress::part(n, 1, total);
                                Ok((i, a.stats()?))
                            })
                            .collect::<Result<_>>()?,
                        queue,
                    ))
                });
                return Ok(());
            }
            "Batch export" | "Match export" => {
                self.desk.export_queue = usize::from(cmd == "Match export");
                self.desk.selection_export = false;
                self.batch_export = true;
                self.popup = "Export".into();
                return Ok(());
            }
            "Open" | "Import files" => {
                if let Some(p) = dialog().pick_files() {
                    self.import(p, cmd == "Open")
                }
                return Ok(());
            }
            "Save all" => {
                if self.docs.iter().any(|d| d.dirty) {
                    self.popup = "Save modified WAV files?".into();
                } else {
                    self.status = "No unsaved changes".into();
                }
                return Ok(());
            }
            "Confirm save all" => {
                self.popup.clear();
                let mut paths = std::collections::HashSet::new();
                let mut items = vec![];
                for (i, d) in self.docs.iter().enumerate().filter(|(_, d)| d.dirty) {
                    ensure!(
                        d.path.is_absolute()
                            && d.path.is_file()
                            && d.path
                                .extension()
                                .is_some_and(|v| v.eq_ignore_ascii_case("wav")),
                        "Use Save as for {} before Save all",
                        d.name()
                    );
                    d.verify_original()?;
                    let key = d.path.canonicalize()?.to_string_lossy().to_lowercase();
                    ensure!(paths.insert(key), "Duplicate document. Use Save as");
                    items.push((i, d.path.clone(), d.snap.a.clone(), d.stamp));
                }
                self.work("Saving WAV files…", move || {
                    let mut ok = vec![];
                    let mut errors = vec![];
                    let total = items.len();
                    for (n, (i, p, a, stamp)) in items.into_iter().enumerate() {
                        let _file = crate::progress::part(n, 1, total);
                        match a.save_checked(&p, &source_options(&a), true, stamp) {
                            Ok(()) => ok.push(i),
                            Err(e) => errors.push(format!("{}   {e}", p.display())),
                        }
                    }
                    Ok(Done::SavedAll(ok, errors))
                });
                return Ok(());
            }
            "Recover" if !self.recoverable.is_empty() => {
                self.popup = "Recover session".into();
                self.prompt_focus = 0;
                return Ok(());
            }
            "Recover" => {
                if let Some(p) = dialog().set_directory(home()).pick_files() {
                    self.open(p)
                }
                return Ok(());
            }
            "Favorites" | "Shortcuts" | "Rack presets" => {
                self.popup = cmd.into();
                return Ok(());
            }

            "Add Gain" => {
                self.place_effect(Fx {
                    routing: Default::default(),
                    empty: false,
                    path: None,
                    on: true,
                    state: vec![],
                    gain: 0.,
                });
                return Ok(());
            }
            _ => {}
        }
        let d = self
            .docs
            .get_mut(self.idx)
            .context("Open an audio file first")?;
        d.cosine = self.prefs.options.cosine;
        d.history_states = self.prefs.options.history_states;
        d.copy_marks = self.prefs.options.copy_markers;
        let a = &d.snap.a;
        let n = a.len();
        let [l, r] = d.range();
        match cmd {
            "History storage" => {
                let (total, exclusive) = self.history_bytes();
                self.report = format!(
                    "Open documents and clipboard: {:.2} MiB of temporary PCM.\nOnly in this history: {:.2} MiB.\nActive workers may retain blocks. Recovery copies are separate.",
                    total as f64 / 1048576.,
                    exclusive as f64 / 1048576.
                );
                if let Some(bytes) =
                    crate::recovery::free_space(&self.prefs.options.cache.primary_dir())
                {
                    self.report.push_str(&format!(
                        "\nPrimary Temp free: {:.2} GiB",
                        bytes as f64 / 1073741824.
                    ));
                }
                self.popup = "History storage".into();
            }
            "Clear history?" => self.popup = cmd.into(),
            "Purge" => {
                d.past.clear();
                d.future.clear();
            }
            "Close" => self.begin_close(false, false),
            "Discard" => {
                d.clear_backup()?;
                self.docs.remove(self.idx);
                self.journal.reset();
                self.switch(self.idx.saturating_sub(1));
                self.popup.clear();
            }
            "Play" | "Dry" => {
                if self.player.take().is_some() && cmd == "Play" {
                    if self.prefs.options.return_start {
                        d.pos = self.desk.play_origin.min(n);
                    }
                } else {
                    let start = if cmd == "Dry" || d.sel[0] != d.sel[1] {
                        l
                    } else if d.pos < n {
                        d.pos
                    } else {
                        0
                    };
                    self.last = start;
                    self.desk.play_origin = start;
                    let end = if self.prefs.options.stop_range || cmd == "Dry" {
                        r
                    } else {
                        n
                    };
                    let audio = a.clone();
                    if cmd == "Play" {
                        self.start_rack(audio, start, end)?;
                    } else {
                        self.player = Some(Player::start(
                            audio,
                            start,
                            end,
                            self.repeat,
                            0,
                            &self.prefs.options,
                        )?);
                    }
                }
            }
            "Stop" => {
                self.player = None;
                if self.prefs.options.return_start {
                    d.pos = self.desk.play_origin.min(n);
                }
            }
            "Wet" => {
                let (a, l) = self.preview.as_ref().context("Render A/B first")?;
                self.last = 0;
                self.player = Some(Player::start(
                    a.clone(),
                    0,
                    a.len(),
                    self.repeat,
                    *l,
                    &self.prefs.options,
                )?);
            }
            "Select all" => d.sel = [0, n],
            "Fit" => {
                d.view = [0, n];
                d.scale = Default::default();
                self.zoom = 1.;
            }
            "Undo" | "Redo" => {
                d.undo(cmd == "Redo")?;
                self.changed();
            }
            "Add marker" => {
                let mut s = d.snap.clone();
                let range = self.player.is_none() && d.sel[0] != d.sel[1]
                    && !s.a.marks.iter().any(|m| m.start == l && m.duration == r-l);
                let start = if range { l } else { d.pos };
                let duration = if range { r - l } else { 0 };
                let mut marker = Marker::cue(
                    start,
                    self.prefs
                        .options
                        .cue_name(duration > 0, s.a.marks.len() + 1),
                );
                marker.duration = duration;
                s.a.marks.push(marker);
                s.a.marks.sort_by_key(|m| m.start);
                d.change_markers(s);
                d.pos = start;
                self.recovery_due = self.prefs.options.recovery.then(std::time::Instant::now);
            }
            "Split" => {
                ensure!(d.pos > 0 && d.pos < n, "Place cursor inside file");
                let p = d.pos;
                let parts = [a.part(0, p), a.part(p, n)];
                let stem = d.path.file_stem().unwrap().to_string_lossy().to_string();
                for (i, b) in parts.into_iter().enumerate() {
                    let mut v = Doc::new(format!("{stem}_{}.wav", i + 1).into(), b);
                    v.dirty = true;
                    self.docs.push(v);
                }
                self.switch(self.docs.len() - 2);
                self.changed();
            }
            "Export" => {
                self.desk.export_queue = usize::from(cmd == "Match export");
                self.desk.selection_export = false;
                self.batch_export = cmd != "Export";
                self.popup = "Export".into();
            }
            "Metadata" | "Frequency analysis" => {
                self.desk.tags = d.snap.a.tags.clone();
                self.popup = cmd.into();
                self.spectrum.clear();
                self.desk.findings.clear();
                self.desk.post = None;
            }
            "Save" | "Save as" => {
                if cmd == "Save" && d.path.is_absolute() && d.path.exists() {
                    self.popup = "Replace original?".into()
                } else if let Some(p) = rfd::FileDialog::new()
                    .add_filter("WAV", &["wav"])
                    .set_file_name(format!(
                        "{}_edit.wav",
                        d.path.file_stem().unwrap().to_string_lossy()
                    ))
                    .save_file()
                {
                    ensure!(
                        p.extension().is_some_and(|x| x.eq_ignore_ascii_case("wav")),
                        "Choose a WAV file"
                    );
                    let a = a.clone();
                    if self.closing.is_some() && p.exists() {
                        let dest = p.canonicalize()?;
                        ensure!(
                            !self
                                .docs
                                .iter()
                                .any(|doc| doc.path.canonicalize().ok().as_ref() == Some(&dest)),
                            "Choose a different destination"
                        );
                    }
                    let opt = source_options(&a);
                    self.work("Saving WAV…", move || {
                        a.save(&p, &opt, true)?;
                        Ok(Done::Saved(p, true))
                    });
                }
            }
            "Replace" => {
                d.verify_original()?;
                let p = d.path.clone();
                ensure!(
                    p.extension().is_some_and(|x| x.eq_ignore_ascii_case("wav")),
                    "Use Export for compressed formats"
                );
                let stamp = d.stamp;
                let a = a.clone();
                let opt = source_options(&a);
                self.popup.clear();
                self.work("Saving WAV…", move || {
                    a.save_checked(&p, &opt, true, stamp)?;
                    Ok(Done::Saved(p, true))
                });
            }
            "Match" => {
                let mut a = a.clone();
                let o = self.prefs.export.clone();
                self.cancellable_work("Matching…", move || {
                    let s = a.match_settings(&o)?;
                    Ok(Done::Matched(a, s))
                });
            }
            "Preview" | "Apply" | "A/B" | "Run"
                if cmd != "Run" || self.prefs.fx_favorites.contains_key(&self.action) =>
            {
                let favorite = if cmd == "Run" {
                    self.prefs.fx_favorites.get(&self.action).cloned()
                } else {
                    None
                };
                let [l, r] = if self.desk.entire && favorite.is_none() {
                    [0, n]
                } else {
                    [l, r]
                };
                let (rack, dry_mix) = if let Some(f) = favorite {
                    (vec![f], 0.)
                } else {
                    (self.desk.chain(&self.prefs.rack), self.desk.dry)
                };
                ensure!(rack.iter().any(|f| f.on), "Enable an effect first");
                let tail = self.prefs.tail;
                let mut s = d.snap.clone();
                let capture = self.recording_favorite;
                let mode = cmd.to_string();
                let mask = d.mask;
                self.player = None;
                let offline = self.offline.clone();
                let label = if matches!(mode.as_str(), "Apply" | "Run") {
                    "Applying Effects Rack…"
                } else {
                    "Rendering rack…"
                };
                self.cancellable_work(label, move || {
                    let dry = rack_input(&s.a, l, r);
                    let mut wet =
                        render_with_pool(dry.clone(), &rack, tail, dry_mix, Some(&offline))?;
                    if mode == "A/B" {
                        let delta = dry.stats()?.lufs - wet.stats()?.lufs;
                        if delta.is_finite() {
                            wet.x = wet.x.scale(amp(delta))?;
                        }
                    }
                    if wet.ch == 2 && (!mask[0] || !mask[1]) {
                        wet.x = wet.x.transform(|at, samples| {
                            for (i, v) in samples.iter_mut().enumerate() {
                                if !mask[i % 2] {
                                    *v = dry.x.sample_or_zero(at + i);
                                }
                            }
                            Ok(())
                        })?;
                    }
                    if mode != "Apply" && mode != "Run" {
                        return Ok(Done::Listen(wet, l));
                    }
                    for m in &mut s.a.marks {
                        if m.start >= r {
                            m.start += wet.len() - (r - l);
                        }
                    }
                    replace_rack_samples(&mut s.a, l, r, wet)?;
                    Ok(Done::Applied(s, mode == "Apply", capture.then(||FavoriteStep::Rack(rack,tail,dry_mix))))
                });
            }
            "Run" if self.prefs.recordings.contains_key(&self.action) => {
                let steps = self.prefs.recordings[&self.action].clone();
                let mut tmp = Doc::new(d.path.clone(),a.clone());
                tmp.sel = d.sel;
                tmp.pos = d.pos;
                tmp.mask = d.mask;
                self.player = None;
                self.cancellable_work("Running favorite…", move || {
                    replay(&mut tmp,&steps)?;
                    Ok(Done::Replayed(tmp.snap))
                });
            }
            "Run" => {
                let steps = self
                    .prefs
                    .actions
                    .get(&self.action)
                    .context("Choose a favorite")?;
                edit_steps(d, steps)?;
                self.changed();
            }
            "Do Gain" => {
                let mut tmp = Doc::new(d.path.clone(), a.clone());
                tmp.mask = d.mask;
                tmp.sel = d.sel;
                let value = self.value;
                self.popup.clear();
                self.player = None;
                self.cancellable_work("Applying Gain…", move || {
                    tmp.edit("Gain", value, &mut None)?;
                    Ok(Done::Gained(tmp.snap,value))
                });
            }
            "Gain" | "Normalize peak" | "Insert silence" => {
                self.desk.edit_mask = d.mask;
                self.value = match cmd {
                    "Gain" => 0.,
                    "Insert silence" => 1.5,
                    _ => -1.,
                };
                self.popup = cmd.into();
            }
            _ => {
                let op = cmd.strip_prefix("Do ").unwrap_or(cmd);
                let range = if op=="Insert silence" {
                    Some(FavoriteStep::Cursor(d.pos as f64/d.snap.a.sr as f64))
                } else {recorded_range(d)};
                d.edit(op, self.value, &mut self.clipboard)?;
                if self.recording_favorite && OPS.contains(&op) {
                    self.take.extend(range);
                    self.take.push(FavoriteStep::Edit(op.into(),self.value,d.cosine));
                }
                if op != "Copy" {
                    self.changed();
                }
                self.popup.clear();
            }
        }
        Ok(())
    }
    pub fn export(&mut self) -> Result<()> {
        let o = self.prefs.export.clone();
        let dequeue = self.batch_export && o.dequeue;
        ensure!(
            !o.template.contains(['/', '\\', ':']),
            "Invalid name template"
        );
        ensure!(o.formats.contains(&true), "Select a format");
        ensure!(!o.suffix.contains(['/', '\\', ':']), "Invalid suffix");
        let items: Vec<_> = (if self.batch_export {
            &self.lists[self.desk.export_queue]
        } else {
            &self.docs
        })
        .iter()
        .enumerate()
        .filter(|(i, d)| {
            if self.batch_export {
                d.queues[self.desk.export_queue].included
            } else {
                *i == self.idx
            }
        })
        .map(|(idx, d)| {
                (
                    idx,
                    d.path.clone(),
                    if self.desk.selection_export {
                        d.snap.a.part(d.sel[0], d.sel[1])
                    } else {
                        d.snap.a.clone()
                    },
                )
            })
            .collect();
        ensure!(!items.is_empty(), "Queue empty");
        ensure!(!o.prefix.contains(['/', '\\', ':']), "Invalid prefix");
        let source_folder = self.desk.source_folder;
        let overwrite = self.desk.overwrite;
        let mut folder = PathBuf::from(&self.desk.destination);
        if !source_folder && !folder.is_dir() {
            let Some(dir) = rfd::FileDialog::new().pick_folder() else {
                return Ok(());
            };
            folder = dir;
            self.desk.destination = folder.display().to_string();
        }
        let protected: Vec<_> = self
            .docs
            .iter()
            .chain(self.lists.iter().flatten())
            .filter_map(|d| d.path.canonicalize().ok())
            .collect();
        self.desk.overwrite = false;
        let dry_mix = self.desk.dry;
        let rack = if self.use_rack {
            self.desk.chain(&self.prefs.rack)
        } else {
            vec![]
        };
        let tails = self.prefs.tail;
        let recipe = if self.batch_export && self.desk.export_queue == 0 {
            &self.desk.batch_recipe
        } else {
            &self.recipe
        };
        let recording = self.prefs.recordings.get(recipe).cloned();
        let fx_step = self.prefs.fx_favorites.get(recipe).cloned();
        let cosine = self.prefs.options.cosine;
        let steps = self
            .prefs
            .actions
            .get(recipe)
            .cloned()
            .unwrap_or_default();
        self.popup.clear();
        self.persist()?;
        let offline = self.offline.clone();
        self.work("Rendering deliveries…", move || {
            let mut report = vec![];
            let mut written = std::collections::HashSet::new();
            let mut count = 0;
            let mut errors = vec![];
            let mut completed = vec![];
            let total = items.len();
            let mut encoders = Encoders {
                outputs: total * o.formats.iter().filter(|&&on| on).count(),
                ..Default::default()
            };
            let _prepare = crate::progress::part(0, 1, 2);
            for (order, (idx, p, mut a)) in items.into_iter().enumerate() {
                let _file = crate::progress::part(order, 1, total);
                let prior = errors.len();
                let result = (|| -> Result<()> {
                    if let Some(take) = &recording {
                        let mut d = Doc::new(p.clone(),a);
                        replay(&mut d,take)?;
                        a = d.snap.a;
                    }
                    if !steps.is_empty() {
                        let mut d = Doc::new(p.clone(), a);
                        d.cosine = cosine;
                        edit_steps(&mut d, &steps)?;
                        a = d.snap.a;
                    }
                    if let Some(fx) = &fx_step {
                        a = render_rack(a, std::slice::from_ref(fx), tails)?;
                    }
                    a = {
                        let _pass = crate::progress::part(0, 1, if o.normalize { 2 } else { 1 });
                        render_with_pool(a, &rack, tails, dry_mix, Some(&offline))?
                    };
                    if o.no_metadata {
                        a.marks.clear();
                        a.tags.clear();
                        a.extra.clear();
                    }
                    if !o.source {
                        a.set_channels(o.channels)?;
                    }
                    let dir = if source_folder {
                        p.parent()
                            .filter(|d| d.is_dir())
                            .context("Source folder unavailable")?
                    } else {
                        folder.as_path()
                    };
                    if o.normalize {
                        let _pass = crate::progress::part(1, 1, 2);
                        a.match_settings(&o)?;
                    }
                    crate::progress::report(1, 1)?;
                    for (i, fmt) in FMTS.iter().enumerate() {
                        if !o.formats[i] {
                            continue;
                        }
                        let path = dir.join(o.filename(
                            &p.file_stem().unwrap().to_string_lossy(),
                            order + 1,
                            fmt,
                        ));
                        let key = path.to_string_lossy().to_lowercase();
                        if !written.insert(key)
                            || path
                                .canonicalize()
                                .is_ok_and(|target| protected.contains(&target))
                        {
                            errors
                                .push(format!("Protected source or duplicate: {}", path.display()));
                            continue;
                        }
                        let mut opt = o.clone();
                        if o.source {
                            opt.rate = 0;
                            opt.bits = source_options(&a).bits;
                            opt.dither = false;
                        }
                        opt.fmt = fmt.to_string();
                        if *fmt == "mp3"
                            && opt.rate.max(if opt.rate == 0 { a.sr } else { 0 }) > 48000
                        {
                            opt.rate = 48000;
                        }
                        encoders.submit(idx, a.clone(), path, opt, overwrite)?;
                    }
                    Ok(())
                })();
                if let Err(e) = result {
                    errors.push(format!("{e:#}"))
                } else if dequeue && errors.len() == prior {
                    completed.push(idx);
                }
            }
            for (idx, result) in encoders.finish() {
                match result {
                    Ok(line) => {
                        count += 1;
                        report.push(line);
                    }
                    Err(error) => {
                        completed.retain(|&i| i != idx);
                        errors.push(format!("{error:#}"));
                    }
                }
            }
            Ok(Done::Batch(
                format!(
                    "{count} files written to {}\n{}\n{}",
                    if source_folder {
                        "source folders".into()
                    } else {
                        folder.display().to_string()
                    },
                    report.join("\n"),
                    errors.join("\n")
                ),
                completed,
            ))
        });
        Ok(())
    }
    pub fn editor(&mut self, i: usize) {
        let (sr, ch) = self
            .docs
            .get(self.idx)
            .map_or((48000, 2), |d| (d.snap.a.sr, d.snap.a.ch));
        let result = (|| -> Result<()> {
            let same_rack = self.rack_version == self.prefs.rack;
            if self.host.capture(&mut self.prefs.rack, true)? {
                self.preview = None;
                if same_rack {
                    self.rack_version.clone_from(&self.prefs.rack);
                }
            }
            self.host.open_editor(i, &self.prefs.rack, sr, ch)?;
            Ok(())
        })();
        if let Err(e) = result {
            self.report = format!("{e:#}");
            self.popup = "Operation failed".into();
        }
    }
    pub fn monitor(&mut self) -> Result<()> {
        let delay_changed = self
            .host
            .service(self.player.as_ref().is_some_and(|p| p.rack))?;
        let topology_changed = self.rack_version != self.prefs.rack;
        if self.host.capture(
            &mut self.prefs.rack,
            topology_changed && self.player.is_some(),
        )? {
            self.preview = None;
            self.rack_version.clone_from(&self.prefs.rack);
            self.persist()?;
        }
        if let Some(p) = &self.player
            && p.rack
        {
            if topology_changed
                || delay_changed
                || self.rack_version != self.prefs.rack
                || self.rack_bypass != self.desk.bypass
            {
                let start = p.cursor.load(std::sync::atomic::Ordering::Relaxed);
                let end = p.end;
                let origin = p.origin;
                let source = p.source.clone();
                self.player = None;
                if start < end {
                    self.start_rack(source, start, end)?;
                    self.player.as_mut().unwrap().origin = origin;
                }
            } else {
                p.controls.set(
                    self.desk.input,
                    self.desk.output,
                    if self.desk.bypass { 1. } else { self.desk.dry },
                );
            }
        }
        Ok(())
    }
    fn start_rack(&mut self, a: Audio, start: usize, end: usize) -> Result<()> {
        let d = &self.desk;
        self.host.capture(&mut self.prefs.rack, true)?;
        let processor = Processor::new(
            &mut self.host,
            if d.bypass { &[] } else { &self.prefs.rack },
            a.sr,
            a.ch,
        )?;
        self.rack_version.clone_from(&self.prefs.rack);
        self.rack_bypass = d.bypass;
        self.player = Some(Player::play(
            a,
            start,
            end,
            self.repeat,
            0,
            &self.prefs.options,
            Some(processor),
            (d.input, d.output, if d.bypass { 1. } else { d.dry }),
        )?);
        Ok(())
    }
}
fn source_options(a: &Audio) -> Export {
    Export {
        bits: match a.format.as_str() {
            "pcm_u8" | "pcm_s8" => 8,
            "pcm_s16le" | "pcm_s16be" => 16,
            "pcm_s32le" | "pcm_s32be" => 32,
            "pcm_f32le" | "pcm_f32be" | "pcm_f64le" | "pcm_f64be" => 33,
            _ => 24,
        },
        dither: false,
        ..Default::default()
    }
}

impl App {
    pub fn place_effect(&mut self, fx: Fx) {
        let rack = &mut self.prefs.rack;
        let index = self
            .desk
            .insert_slot
            .take()
            .unwrap_or_else(|| rack.iter().position(|f| f.empty).unwrap_or(rack.len()));
        if index >= rack.len() {
            rack.resize_with(index + 1, Fx::vacant);
        }
        self.host.slots.remove(&index);
        rack[index] = fx;
        self.desk.slot = index;
        self.preview = None;
    }
}

// Only independent destinations reach these workers. The caller reserves names,
// applies plug-ins, and prepares immutable audio before scheduling any writes.
// Sequence numbers distinguish multiple formats submitted for the same document.
struct Encoders {
    outputs: usize,
    #[cfg(test)]
    baseline: bool,
    #[cfg(test)]
    saved: Option<Sender<std::time::Instant>>,
    tx: Sender<usize>,
    rx: Receiver<usize>,
    active: BTreeMap<usize, (usize, usize, std::thread::JoinHandle<Result<String>>)>,
    done: BTreeMap<usize, (usize, Result<String>)>,
    bytes: usize,
}
impl Default for Encoders {
    fn default() -> Self {
        let (tx, rx) = channel();
        Self {
            #[cfg(test)]
            baseline: false,
            #[cfg(test)]
            saved: None,
            tx,
            rx,
            outputs: 0,
            active: BTreeMap::new(),
            done: BTreeMap::new(),
            bytes: 0,
        }
    }
}

// Notify on unwinding too, so a failed worker cannot stall the queue.
struct EncoderCompletion(Sender<usize>, usize);
impl Drop for EncoderCompletion {
    fn drop(&mut self) {
        let _ = self.0.send(self.1);
    }
}
impl Encoders {
    fn collect_one(&mut self) {
        #[cfg(test)]
        if self.baseline {
            return self.collect(*self.active.keys().next().unwrap());
        }
        let seq = self.rx.recv().expect("queue owns sender");
        self.collect(seq);
    }
    fn collect(&mut self, seq: usize) {
        let (idx, bytes, job) = self.active.remove(&seq).expect("active encoder");
        self.bytes -= bytes;
        let result = job
            .join()
            .unwrap_or_else(|_| Err(anyhow::anyhow!("Encoder worker stopped unexpectedly")));
        self.done.insert(seq, (idx, result));
    }
    fn submit(
        &mut self,
        idx: usize,
        a: Audio,
        path: PathBuf,
        opt: Export,
        overwrite: bool,
    ) -> Result<()> {
        let bytes = a.x.len() * std::mem::size_of::<f32>();
        let limit = std::thread::available_parallelism()
            .map_or(1, usize::from)
            .min(3);
        while !self.active.is_empty()
            && (self.active.len() >= limit || self.bytes.saturating_add(bytes) > 256 * 1024 * 1024)
        {
            self.collect_one();
        }
        #[cfg(test)]
        let saved = self.saved.clone();
        #[cfg(test)]
        let baseline = self.baseline;
        let seq = self.active.len() + self.done.len();
        let tx = self.tx.clone();
        let enter = crate::progress::encoder(self.outputs);
        let job = std::thread::Builder::new()
            .name("Menta encoder".into())
            .spawn(move || {
                let _completion = EncoderCompletion(tx, seq);
                let _encoder = enter();
                let writing = crate::progress::part(0, 1, 3);
                a.save(&path, &opt, overwrite)
                    .with_context(|| path.display().to_string())?;
                #[cfg(test)]
                if let Some(tx) = saved {
                    tx.send(std::time::Instant::now())?;
                }
                drop(a);
                drop(writing);
                let encoded = {
                    let _reading = crate::progress::part(1, 1, 3);
                    Audio::read(&path)
                };
                let _checking = crate::progress::part(2, 1, 3);
                let details = match encoded.and_then(|encoded| {
                    #[cfg(test)]
                    if baseline {
                        return encoded.stats().map(|s| (s.lufs, s.tp));
                    }
                    encoded.delivery_stats()
                }) {
                    Ok((lufs, tp)) => format!(
                        "{:.2} LUFS    {:.2} dBTP  {}",
                        lufs,
                        db(tp),
                        if opt.normalize
                            && (db(tp) > opt.ceiling + 0.01
                                || (lufs - opt.target).abs() > opt.tolerance)
                        {
                            "Check target"
                        } else {
                            ""
                        }
                    ),
                    Err(e) => format!("Measurement failed: {e}"),
                };
                Ok(format!(
                    "{}   {details}",
                    path.file_name().unwrap_or_default().to_string_lossy()
                ))
            })?;
        self.bytes += bytes;
        self.active.insert(seq, (idx, bytes, job));
        Ok(())
    }
    fn finish(mut self) -> Vec<(usize, Result<String>)> {
        while !self.active.is_empty() {
            self.collect_one();
        }
        self.done.into_values().collect()
    }
}
#[cfg(test)]
#[test]
fn bounded_export_order_and_errors() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut jobs = Encoders::default();
    let audio = Audio {
        sr: 48000,
        ch: 2,
        x: crate::pcm::Pcm::new(vec![0.1; 96000]),
        ..Default::default()
    };
    for idx in 0..5 {
        let path = dir.path().join(format!("{idx}.wav"));
        if idx == 2 {
            std::fs::write(&path, b"keep")?;
        }
        jobs.submit(idx, audio.clone(), path, Export::default(), false)?;
        assert!(jobs.active.len() <= 3);
    }
    for (idx, (doc, r)) in jobs.finish().into_iter().enumerate() {
        assert_eq!(idx, doc);
        if idx == 2 {
            assert!(r.is_err());
        } else {
            assert!(r?.starts_with(&format!("{idx}.wav")));
        }
    }
    assert_eq!(std::fs::read(dir.path().join("2.wav"))?, b"keep");
    Ok(())
}

#[cfg(test)]
#[test]
fn encoder_completion_releases_capacity_in_finish_order() {
    let mut jobs = Encoders::default();
    let (release, wait) = channel();
    let tx = jobs.tx.clone();
    let first = std::thread::spawn(move || {
        let _notify = EncoderCompletion(tx, 0);
        wait.recv_timeout(std::time::Duration::from_secs(5))
            .unwrap();
        Ok("first".to_owned())
    });
    let tx = jobs.tx.clone();
    let second = std::thread::spawn(move || {
        let _notify = EncoderCompletion(tx, 1);
        Ok("second".to_owned())
    });
    jobs.active.insert(0, (7, 100, first));
    jobs.active.insert(1, (7, 20, second));
    jobs.bytes = 120;
    jobs.collect_one();
    assert_eq!(jobs.bytes, 100);
    assert!(jobs.active.contains_key(&0));
    release.send(()).unwrap();
    let lines: Vec<_> = jobs
        .finish()
        .into_iter()
        .map(|(doc, r)| {
            assert_eq!(doc, 7);
            r.unwrap()
        })
        .collect();
    assert_eq!(lines, ["first", "second"]);
}

#[cfg(test)]
#[test]
fn delivery_matches_full_analysis() -> Result<()> {
    for (ch, sr) in [(1, 44100), (2, 48000), (2, 96000)] {
        let audio = Audio {
            sr,
            ch,
            x: crate::pcm::Pcm::new(
                (0..sr as usize * ch * 4)
                    .map(|i| (i as f32 * 0.09).sin() * 0.6)
                    .collect(),
            ),
            ..Default::default()
        };
        let full = audio.stats()?;
        assert_eq!(audio.delivery_stats()?, (full.lufs, full.tp));
    }
    Ok(())
}

// Keep the undo snapshot shared until the render succeeds. Only swap samples,
// since marks, format and other metadata belong to the document.
fn rack_input(audio: &Audio, l: usize, r: usize) -> Audio {
    if l == 0 && r == audio.len() {
        audio.clone()
    } else {
        audio.part(l, r)
    }
}

fn replace_rack_samples(audio: &mut Audio, l: usize, r: usize, wet: Audio) -> Result<()> {
    if l == 0 && r == audio.len() {
        audio.x = wet.x;
    } else {
        let k = audio.ch;
        audio.x = audio.x.replace(l * k..r * k, &wet.x)?;
    }
    Ok(())
}

#[cfg(test)]
#[test]
fn whole_rack_keeps_undo_and_adopts_output_with_tail() {
    let mut doc = Audio {
        ch: 2,
        x: crate::pcm::Pcm::new(vec![1., 2., 3., 4.]),
        format: "wav".into(),
        ..Default::default()
    };
    let undo = rack_input(&doc, 0, 2);
    assert!(doc.x.same(&undo.x));
    let result = crate::pcm::Pcm::new(vec![0.; 6]);
    let wet = Audio {
        ch: 2,
        x: result.clone(),
        ..Default::default()
    };
    replace_rack_samples(&mut doc, 0, 2, wet).unwrap();
    assert!(doc.x.same(&result));
    assert_eq!(doc.format, "wav");
    assert_eq!(*undo.x, [1., 2., 3., 4.]);
    let part = rack_input(&undo, 1, 2);
    replace_rack_samples(&mut doc, 1, 2, part).unwrap();
    assert_eq!(*doc.x, [0., 0., 3., 4., 0., 0.]);
    assert_eq!(*result, [0.; 6]);
}
