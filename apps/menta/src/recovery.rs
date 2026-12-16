//! Only managed backups with an unlocked owner file are offered on startup.
use crate::{audio::*, doc::Doc};
use anyhow::{Result, ensure};
use std::{
    fs::{self, File},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

pub struct Backup {
    pub(crate) path: PathBuf,
    name: String,
    _owner: File,
    writing: Mutex<State>,
}
#[derive(Default)]
struct State {
    pending: Option<Audio>,
    busy: bool,
    retired: bool,
    error: Option<String>,
}
impl Backup {
    fn create(dir: &Path, name: String) -> Result<Arc<Self>> {
        let f = tempfile::Builder::new()
            .prefix("Recovery-")
            .suffix(".owner")
            .tempfile_in(dir)?;
        f.as_file().try_lock()?;
        serde_json::to_writer(f.as_file(), &name)?;
        f.as_file().sync_all()?;
        let (file, path) = f.keep()?;
        Ok(Self::new(file, path, name))
    }
    fn new(file: File, path: PathBuf, name: String) -> Arc<Self> {
        Arc::new(Self {
            path: path.with_extension("wav"),
            name,
            _owner: file,
            writing: Default::default(),
        })
    }
    pub fn discover(dir: &Path) -> Vec<Arc<Self>> {
        let mut out = Vec::new();
        for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
            let p = entry.path();
            if !entry.file_type().is_ok_and(|t| t.is_file())
                || !entry.file_name().to_string_lossy().starts_with("Recovery-")
                || p.extension().is_none_or(|x| x != "owner")
            {
                continue;
            }
            let Ok(file) = File::options().read(true).write(true).open(&p) else {
                continue;
            };
            if file.try_lock().is_err() {
                continue;
            }
            let Ok(name) = serde_json::from_reader::<_, String>(&file) else {
                continue;
            };
            if fs::symlink_metadata(p.with_extension("wav")).is_ok_and(|m| m.is_file()) {
                out.push(Self::new(file, p, name));
            }
        }
        out.sort_by(|a, b| a.name.cmp(&b.name));
        out
    }
    pub fn recover(self: &Arc<Self>) -> Result<Doc> {
        let name = Path::new(&self.name)
            .file_name()
            .and_then(|x| x.to_str())
            .unwrap_or("Audio");
        let mut d = Doc::new(
            format!("Recovered - {name}").into(),
            Audio::read(&self.path)?,
        );
        d.dirty = true;
        d.backup = Some(self.clone());
        Ok(d)
    }
    pub fn retire(&self) -> Result<()> {
        let mut state = self.writing.lock().unwrap();
        state.retired = true;
        state.pending = None;
        for path in [self.path.clone(), self.path.with_extension("owner")] {
            if let Err(e) = fs::remove_file(path)
                && e.kind() != std::io::ErrorKind::NotFound
            {
                return Err(e.into());
            }
        }
        Ok(())
    }
    fn write(&self, a: Audio) -> Result<()> {
        // Serialize full WAV writes across the application, never on an audio thread.
        static IO: Mutex<()> = Mutex::new(());
        let _io = IO.lock().unwrap_or_else(|e| e.into_inner());
        if self.writing.lock().unwrap().retired {
            return Ok(());
        }
        let tmp = tempfile::NamedTempFile::new_in(self.path.parent().unwrap())?.into_temp_path();
        a.save(
            &tmp,
            &Export {
                bits: 33,
                dither: false,
                ..Default::default()
            },
            true,
        )?;
        let state = self.writing.lock().unwrap();
        if !state.retired {
            tmp.persist(&self.path)?;
        }
        Ok(())
    }
    pub fn date(&self) -> String {
        self.path
            .metadata()
            .and_then(|m| m.modified())
            .map(date)
            .unwrap_or_default()
    }
    pub fn busy(&self) -> bool {
        self.writing.lock().unwrap().busy
    }
    pub fn error(&self) -> Option<String> {
        self.writing.lock().unwrap().error.take()
    }
    fn queue(self: &Arc<Self>, audio: Audio) -> Result<()> {
        let mut state = self.writing.lock().unwrap();
        ensure!(!state.retired, "Recovery closed");
        state.pending = Some(audio);
        if !state.busy {
            let b = self.clone();
            std::thread::Builder::new()
                .name("recovery".into())
                .spawn(move || {
                    loop {
                        let audio = {
                            let mut state = b.writing.lock().unwrap();
                            let Some(a) = state.pending.take() else {
                                state.busy = false;
                                break;
                            };
                            a
                        };
                        if let Err(e) = b.write(audio) {
                            b.writing.lock().unwrap().error =
                                Some(format!("Recovery failed for {}: {e}", b.name));
                        }
                    }
                })?;
            state.busy = true;
        }
        Ok(())
    }
}
impl Doc {
    pub fn backup_audio(&mut self) -> Result<()> {
        if self.protected == Some(self.revision) && self.backup.is_some() {
            return Ok(());
        }
        if self.backup.is_none() {
            self.backup = Some(Backup::create(
                &home(),
                self.path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
            )?);
        }
        self.backup.as_ref().unwrap().queue(self.snap.a.clone())?;
        self.protected = Some(self.revision);
        Ok(())
    }
    pub fn clear_backup(&mut self) -> Result<()> {
        if let Some(b) = &self.backup {
            b.retire()?;
        }
        self.protected = None;
        self.backup = None;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn audio() -> Audio {
        Audio {
            sr: 48000,
            ch: 1,
            x: crate::pcm::Pcm::new(vec![0.75, -0.5, 1.25]),
            ..Default::default()
        }
    }
    #[test]
    fn unlocked_backups_only_and_retired_worker_cannot_publish() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let b = Backup::create(dir.path(), "Mix A.wav".into())?;
        let legacy = dir.path().join("Recovery-legacy.wav");
        fs::write(&legacy, b"legacy")?;
        b.write(audio())?;
        assert!(Backup::discover(dir.path()).is_empty());
        drop(b);
        let mut found = Backup::discover(dir.path());
        assert_eq!(found.len(), 1);
        let b = found.pop().unwrap();
        let mut doc = b.recover()?;
        assert!(doc.dirty && !doc.path.is_absolute());
        assert_eq!(doc.snap.a.x, audio().x);
        doc.clear_backup()?;
        b.write(audio())?;
        assert!(!b.path.exists());
        assert_eq!(fs::read(legacy)?, b"legacy");
        Ok(())
    }
}

pub type Stamp = (u64, std::time::SystemTime);
pub fn stamp(path: &Path) -> Option<Stamp> {
    let m = path.metadata().ok()?;
    Some((m.len(), m.modified().ok()?))
}

pub fn date(t: std::time::SystemTime) -> String {
    chrono::DateTime::<chrono::Local>::from(t)
        .format("%Y-%m-%d %H:%M:%S")
        .to_string()
}

#[cfg(windows)]
pub fn free_space(path: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetDiskFreeSpaceExW(
            dir: *const u16,
            available: *mut u64,
            total: *mut u64,
            free: *mut u64,
        ) -> i32;
    }
    let wide: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
    let mut bytes = 0;
    // The directory is NUL-terminated and available points to writable storage.
    (unsafe {
        GetDiskFreeSpaceExW(
            wide.as_ptr(),
            &mut bytes,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    } != 0)
        .then_some(bytes)
}
#[cfg(unix)]
pub fn free_space(path: &Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt;
    let path = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut stat = std::mem::MaybeUninit::<libc::statvfs>::uninit();
    // statvfs initializes the result on success only.
    if unsafe { libc::statvfs(path.as_ptr(), stat.as_mut_ptr()) } != 0 {
        return None;
    }
    let stat = unsafe { stat.assume_init() };
    Some((stat.f_bavail as u64).saturating_mul(stat.f_frsize as u64))
}
