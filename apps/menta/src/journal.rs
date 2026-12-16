//! Registro de sesión. Las rutas del registro nunca autorizan borrados.
use crate::{
    app::App,
    audio::{Audio, Marker, home},
    doc::Doc,
    rack::Fx,
    recovery::{Backup, Stamp, stamp},
    ui::Workspace,
};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    path::{Path, PathBuf},
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};

#[derive(Serialize, Deserialize, PartialEq)]
struct Entry {
    path: PathBuf,
    stamp: Option<Stamp>,
    copy: Option<String>,
    copy_stamp: Option<Stamp>,
    dirty: bool,
    view: [usize; 2],
    sel: [usize; 2],
    pos: usize,
    mask: [bool; 2],
    marks: Vec<Marker>,
    frames: usize,
    sr: u32,
    ch: usize,
}
#[derive(Serialize, Deserialize, PartialEq)]
struct Record {
    docs: Vec<Entry>,
    active: usize,
    layout: Workspace,
    rack: Vec<Fx>,
    levels: [f32; 3],
    zoom: f32,
}
impl Record {
    fn take(app: &App) -> Self {
        let docs = app
            .docs
            .iter()
            .map(|d| Entry {
                path: d.path.clone(),
                stamp: d.stamp,
                dirty: d.dirty,
                copy: d.backup.as_ref().map(|b| key(b)),
                copy_stamp: d.backup.as_ref().and_then(|b| stamp(&b.path)),
                pos: d.pos,
                view: d.view,
                sel: d.sel,
                mask: d.mask,
                marks: d.snap.a.marks.clone(),
                frames: d.snap.a.len(),
                sr: d.snap.a.sr,
                ch: d.snap.a.ch,
            })
            .collect();
        Self {
            docs,
            active: app.idx,
            layout: app.workspace(),
            rack: app.prefs.rack.clone(),
            levels: [app.desk.input, app.desk.output, app.desk.dry],
            zoom: app.zoom,
        }
    }
}
fn key(b: &Backup) -> String {
    b.path.file_name().unwrap().to_string_lossy().into_owned()
}

struct Lease {
    _lock: File,
    path: PathBuf,
}
impl Lease {
    fn create(dir: &Path) -> Result<Self> {
        let f = tempfile::Builder::new()
            .prefix("Session-")
            .suffix(".lock")
            .tempfile_in(dir)?;
        f.as_file().try_lock()?;
        let (_lock, path) = f.keep()?;
        Ok(Self { _lock, path })
    }
    fn close(&self) -> Result<()> {
        for p in [self.path.with_extension("json"), self.path.clone()] {
            if let Err(e) = fs::remove_file(p)
                && e.kind() != std::io::ErrorKind::NotFound
            {
                return Err(e.into());
            }
        }
        Ok(())
    }
}
fn stage(dir: &Path, record: &Record) -> Result<tempfile::NamedTempFile> {
    let f = tempfile::NamedTempFile::new_in(dir)?;
    let data = serde_json::to_vec(record)?;
    use std::io::Write;
    (&*f.as_file()).write_all(&data)?;
    f.as_file().sync_all()?;
    Ok(f)
}

#[derive(Default)]
pub struct Journal {
    owner: Option<Lease>,
    last: Option<Instant>,
    worker: Option<mpsc::Receiver<Result<tempfile::NamedTempFile>>>,
    pub enabled: bool,
    previous: Option<Arc<Record>>,
}
impl Journal {
    pub fn finish(&mut self) -> Result<()> {
        self.previous = None;
        self.worker = None;
        if let Some(l) = &self.owner {
            l.close()?;
        }
        self.owner = None;
        self.last = None;
        Ok(())
    }
    pub fn reset(&mut self) {
        self.last = None;
        self.previous = None;
        self.worker = None;
    }
    fn commit(&self, f: tempfile::NamedTempFile) -> Result<()> {
        f.persist(self.owner.as_ref().unwrap().path.with_extension("json"))?;
        Ok(())
    }
    pub fn busy(&self) -> bool {
        self.worker.is_some()
    }
}
pub struct Group {
    lease: Option<Lease>,
    record: Option<Record>,
    copies: Vec<Arc<Backup>>,
    pub label: String,
}
pub struct Restored {
    group: Group,
    docs: Vec<Doc>,
    active: usize,
    errors: Vec<String>,
}
impl Group {
    pub fn discover(dir: &Path) -> Vec<Self> {
        let mut copies = Backup::discover(dir);
        let mut groups = vec![];
        for e in fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = e.path();
            if !e.file_type().is_ok_and(|t| t.is_file())
                || !e.file_name().to_string_lossy().starts_with("Session-")
                || path.extension().is_none_or(|x| x != "lock")
            {
                continue;
            }
            let Ok(file) = File::options().read(true).write(true).open(&path) else {
                continue;
            };
            if file.try_lock().is_err() {
                continue;
            }
            let json = path.with_extension("json");
            if !fs::symlink_metadata(&json).is_ok_and(|m| m.is_file()) {
                continue;
            }
            let Ok(data) = fs::read(&json) else { continue };
            let Ok(record) = serde_json::from_slice::<Record>(&data) else {
                continue;
            };
            let mut ours = vec![];
            for row in &record.docs {
                if let Some(k) = &row.copy
                    && let Some(i) = copies.iter().position(|b| key(b) == *k)
                {
                    ours.push(copies.remove(i));
                }
            }
            let label = record
                .docs
                .get(record.active)
                .and_then(|r| r.path.file_name())
                .unwrap_or_default()
                .to_string_lossy();
            let date = json
                .metadata()
                .and_then(|m| m.modified())
                .map(crate::recovery::date)
                .unwrap_or_default();
            let mut label = format!("{date} · {} file(s) · {label}", record.docs.len());
            for d in record.docs.iter().filter(|d| d.dirty).take(5) {
                let when = ours
                    .iter()
                    .find(|b| Some(key(b)) == d.copy)
                    .map(|b| b.date())
                    .unwrap_or_else(|| "Backup unavailable".into());
                let name = d.path.file_name().unwrap_or_default().to_string_lossy();
                label.push_str(&format!(
                    "\n{} — {when}",
                    name.chars().take(45).collect::<String>()
                ));
            }
            groups.push(Self {
                lease: Some(Lease { _lock: file, path }),
                record: Some(record),
                copies: ours,
                label,
            });
        }
        groups.sort_by(|a, b| b.label.cmp(&a.label));
        if !copies.is_empty() {
            groups.push(Self {
                lease: None,
                record: None,
                label: format!("{} recovery file(s)", copies.len()),
                copies,
            });
        }
        groups
    }
    pub fn delete(&mut self) -> Result<()> {
        for b in &self.copies {
            b.retire()?;
        }
        if let Some(l) = &self.lease {
            l.close()?;
        }
        Ok(())
    }
    pub fn open(mut self) -> Restored {
        let mut docs = vec![];
        let mut errors = vec![];
        let mut active = 0;
        if let Some(record) = &mut self.record {
            let mut failed = vec![];
            for (i, row) in std::mem::take(&mut record.docs).into_iter().enumerate() {
                let result = (|| -> Result<Doc> {
                    let mut d = if row.dirty {
                        let index = self
                            .copies
                            .iter()
                            .position(|b| Some(key(b)) == row.copy)
                            .ok_or_else(|| anyhow::anyhow!("No completed backup"))?;
                        let d = self.copies[index].recover()?;
                        self.copies.remove(index);
                        d
                    } else {
                        ensure!(
                            row.path.is_absolute()
                                && row.stamp.is_some()
                                && stamp(&row.path) == row.stamp,
                            "Original missing or changed"
                        );
                        Doc::new(row.path.clone(), Audio::read(&row.path)?)
                    };
                    let n = d.snap.a.len();
                    if (n, d.snap.a.sr, d.snap.a.ch) == (row.frames, row.sr, row.ch) {
                        d.pos = row.pos.min(n);
                        if row.sel[0] <= row.sel[1] && row.sel[1] <= n {
                            d.sel = row.sel;
                        }
                        if row.view[0] < row.view[1] && row.view[1] <= n {
                            d.view = row.view;
                        }
                        d.mask = row.mask;
                        if row.dirty
                            && d.backup.as_ref().and_then(|b| stamp(&b.path)) == row.copy_stamp
                            && row
                                .marks
                                .iter()
                                .all(|m| m.start <= n && m.duration <= n - m.start)
                        {
                            d.snap.a.marks = row.marks.clone();
                        }
                    }
                    Ok(d)
                })();
                match result {
                    Ok(d) => {
                        if i == record.active {
                            active = docs.len();
                        }
                        docs.push(d);
                    }
                    Err(e) => {
                        errors.push(format!("{} — {e}", row.path.display()));
                        failed.push(row);
                    }
                }
            }
            record.docs = failed;
        } else {
            self.copies.retain(|b| match b.recover() {
                Ok(doc) => {
                    docs.push(doc);
                    false
                }
                Err(e) => {
                    errors.push(format!("{} — {e}", key(b)));
                    true
                }
            });
        }
        Restored {
            group: self,
            docs,
            active,
            errors,
        }
    }
}
impl App {
    pub fn checkpoint(&mut self, force: bool) -> Result<()> {
        if !self.journal.enabled {
            return Ok(());
        }
        if self.docs.is_empty() {
            return self.journal.finish();
        }
        if !self.prefs.options.recovery && !force {
            return Ok(());
        }
        if let Some(rx) = &self.journal.worker {
            match rx.try_recv() {
                Ok(result) => {
                    self.journal.worker = None;
                    if let Err(e) = result.and_then(|f| self.journal.commit(f)) {
                        self.journal.previous = None;
                        return Err(e);
                    }
                }
                Err(mpsc::TryRecvError::Empty) if !force => return Ok(()),
                Err(_) => self.journal.worker = None,
            }
        }
        if !force
            && self
                .journal
                .last
                .is_some_and(|i| i.elapsed() < Duration::from_secs(3))
        {
            return Ok(());
        }
        if !force
            && self.docs.iter().any(|d| {
                d.dirty
                    && (d.protected != Some(d.revision)
                        || d.backup.as_ref().is_some_and(|b| b.busy()))
            })
        {
            return Ok(());
        }
        self.journal.last = Some(Instant::now());
        let dir = home();
        if self.journal.owner.is_none() {
            self.journal.owner = Some(Lease::create(&dir)?);
        }
        if self.player.is_none()
            && self.host.slots.values().any(|s| s.open)
            && let Err(e) = self.host.capture(&mut self.prefs.rack, true)
        {
            self.status = format!("Rack checkpoint unavailable: {e}");
        }
        let r = Arc::new(Record::take(self));
        if !force && self.journal.previous.as_ref() == Some(&r) {
            return Ok(());
        }
        self.journal.previous = Some(r.clone());
        if force {
            self.journal.commit(stage(&dir, &r)?)?;
        } else {
            let (tx, rx) = mpsc::channel();
            std::thread::Builder::new()
                .name("session".into())
                .spawn(move || {
                    let _ = tx.send(stage(&dir, &r));
                })?;
            self.journal.worker = Some(rx);
        }
        Ok(())
    }
    pub fn apply_recovery(&mut self, mut restored: Restored) -> Result<()> {
        let g = &mut restored.group;
        if !restored.docs.is_empty() {
            self.player = None;
            self.audition = None;
            self.host.slots.clear();
            if let Some(record) = &g.record {
                self.restore(record.layout.clone());
                self.prefs.rack = record.rack.clone();
                [self.desk.input, self.desk.output, self.desk.dry] = record.levels;
            }
            self.desk.rack_name.clear();
            self.desk.bypass = true;
            self.rack_bypass = true;
            for doc in &mut restored.docs {
                doc.history_states = self.prefs.options.history_states;
                if doc.dirty {
                    doc.protected = Some(doc.revision);
                }
            }
            let at = self.docs.len() + restored.active;
            self.docs.append(&mut restored.docs);
            self.switch(at);
            if let Some(record) = &g.record {
                self.zoom = record.zoom;
            }
            self.journal.reset();
            self.checkpoint(true)?;
        }
        if restored.errors.is_empty() {
            if let Some(l) = &g.lease {
                l.close()?;
            }
        } else {
            if let (Some(l), Some(r)) = (&g.lease, g.record.as_ref()) {
                let tmp = tempfile::NamedTempFile::new_in(l.path.parent().unwrap())?;
                serde_json::to_writer(tmp.as_file(), r)?;
                tmp.as_file().sync_all()?;
                tmp.persist(l.path.with_extension("json"))?;
            }
            self.report = restored.errors.join("\n");
            self.popup = "Operation failed".into();
            self.recoverable.push(restored.group);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{audio::Export, pcm::Pcm};
    fn fixture() -> Audio {
        Audio {
            sr: 48000,
            ch: 2,
            x: Pcm::new(vec![1.125, -0.5, 0., 0., 0.25, 0.5, 0., 0.]),
            ..Default::default()
        }
    }
    #[test]
    fn changed_original_is_isolated_from_another_document() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut a = App::default();
        for name in ["good.wav", "changed.wav"] {
            let path = dir.path().join(name);
            fixture().save(
                &path,
                &Export {
                    bits: 33,
                    ..Default::default()
                },
                false,
            )?;
            a.docs.push(Doc::new(path, fixture()));
        }
        let record = Record::take(&a);
        let lease = Lease::create(dir.path())?;
        stage(dir.path(), &record)?.persist(lease.path.with_extension("json"))?;
        drop(lease);
        fs::write(&a.docs[1].path, b"external edit")?;
        let g = Group::discover(dir.path()).pop().unwrap();
        let restored = g.open();
        assert_eq!(restored.docs.len(), 1);
        assert_eq!(restored.errors.len(), 1);
        let mut b = App::default();
        b.apply_recovery(restored)?;
        assert_eq!(b.docs[0].path, a.docs[0].path);
        b.recoverable[0].delete()?;
        assert_eq!(fs::read(&a.docs[1].path)?, b"external edit");
        assert!(a.docs[0].path.exists());
        Ok(())
    }
    #[test]
    fn interrupted_session() -> Result<()> {
        if let Some(phase) = std::env::var_os("MENTA_TEST_PHASE") {
            let dir = home();
            ensure!(
                dir.join("isolated").is_file(),
                "Expected isolated test profile"
            );
            let mut a = App::default();
            a.journal.enabled = true;
            if phase == "write" {
                let path = dir.join("Original.wav");
                fixture().save(
                    &path,
                    &Export {
                        bits: 33,
                        ..Default::default()
                    },
                    false,
                )?;
                a.docs.push(Doc::new(path, fixture()));
                let mut d = Doc::new("Test.wav".into(), fixture());
                d.snap.a.marks.push(Marker::cue(1, "Chorus".into()));
                d.sel = [1, 3];
                d.view = [1, 4];
                d.pos = 2;
                d.dirty = true;
                d.backup_audio()?;
                while d.backup.as_ref().unwrap().busy() {
                    std::thread::sleep(Duration::from_millis(10));
                }
                assert!(d.backup.as_ref().unwrap().error().is_none());
                a.docs.push(d);
                a.idx = 1;
                a.zoom = 2.;
                a.desk.input = 1.25;
                a.prefs.rack = vec![Fx {
                    routing: Default::default(),
                    empty: false,
                    on: true,
                    path: None,
                    gain: -3.,
                    state: vec![1, 2, 3],
                }];
                a.checkpoint(true)?;
            } else {
                let mut groups = Group::discover(&dir);
                assert_eq!(groups.len(), 1);
                let result = groups.pop().unwrap().open();
                assert!(result.errors.is_empty(), "{:?}", result.errors);
                a.apply_recovery(result)?;
                assert_eq!(a.docs.len(), 2);
                assert_eq!(a.idx, 1);
                assert!(!a.docs[0].dirty && a.docs[1].dirty && a.desk.bypass);
                assert_eq!(a.prefs.rack[0].state, [1, 2, 3]);
                assert_eq!(a.desk.input, 1.25);
                assert_eq!(a.zoom, 2.);
                let d = &a.docs[1];
                assert_eq!((d.pos, d.sel, d.view), (2, [1, 3], [1, 4]));
                assert_eq!(d.snap.a.marks[0].name, "Chorus");
                assert_eq!(d.snap.a.x, fixture().x);
                if phase == "finish" {
                    for d in &mut a.docs {
                        d.clear_backup()?;
                    }
                    a.journal.finish()?;
                    return Ok(());
                }
            }
            fs::write(dir.join("ready"), b"ok")?;
            std::thread::sleep(Duration::from_secs(30));
            anyhow::bail!("Parent did not stop the test process");
        }
        let temp = tempfile::tempdir()?;
        let dir = temp.path().join("Menta");
        fs::create_dir(&dir)?;
        fs::write(dir.join("isolated"), b"test")?;
        let mut before = vec![];
        for phase in ["write", "recover", "finish"] {
            let mut child = std::process::Command::new(std::env::current_exe()?)
                .args([
                    "--exact",
                    "journal::tests::interrupted_session",
                    "--nocapture",
                ])
                .env("MENTA_TEST_PHASE", phase)
                .env("LOCALAPPDATA", temp.path())
                .spawn()?;
            if phase == "finish" {
                assert!(child.wait()?.success());
                break;
            }
            let start = Instant::now();
            while !dir.join("ready").exists() {
                assert!(child.try_wait()?.is_none(), "Child exited early");
                if start.elapsed() > Duration::from_secs(20) {
                    child.kill()?;
                    child.wait()?;
                    anyhow::bail!("No checkpoint");
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            assert!(Group::discover(&dir).is_empty());
            child.kill()?;
            child.wait()?;
            fs::remove_file(dir.join("ready"))?;
            if phase == "write" {
                before = fs::read(dir.join("Original.wav"))?;
            }
        }
        assert_eq!(before, fs::read(dir.join("Original.wav"))?);
        assert!(Group::discover(&dir).is_empty());
        assert_eq!(fs::read_dir(dir)?.count(), 2);
        Ok(())
    }
}
