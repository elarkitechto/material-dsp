use super::*;
use anyhow::{Result, ensure};

pub struct Closing {
    pub(super) all: bool,
    pub(super) exit: bool,
    original: usize,
    remaining: Vec<usize>,
    save: Vec<usize>,
    pub(super) deciding: bool,
}

impl App {
    pub(crate) fn begin_close(&mut self, all: bool, exit: bool) {
        if self.job.is_some() || self.closing.is_some() {
            return;
        }
        let remaining: Vec<_> = self
            .docs
            .iter()
            .enumerate()
            .filter(|(i, d)| d.dirty && (all || *i == self.idx))
            .map(|(i, _)| i)
            .collect();
        let deciding = !remaining.is_empty();
        self.closing = Some(Closing {
            all,
            exit,
            original: self.idx,
            remaining,
            save: vec![],
            deciding,
        });
        self.prompt_focus = 0;
        self.popup = "Save before closing".into();
    }
    pub(super) fn failed_close(&mut self) {
        if let Some(p) = &self.closing {
            self.retry_exit = Some((p.all, p.exit, self.idx));
            self.cancel_close();
            self.popup = "Close failed".into();
            self.prompt_focus = 0;
        }
    }
    pub(super) fn cancel_close(&mut self) {
        if let Some(plan) = self.closing.take() {
            if self.idx != plan.original {
                self.switch(plan.original);
            }
            self.popup.clear();
        }
    }
    fn choose_close(&mut self, action: &str) {
        if action == "Cancel" {
            self.cancel_close();
            return;
        }
        let p = self.closing.as_mut().unwrap();
        let yes = action.starts_with("Yes");
        if action.ends_with("All") {
            if yes {
                p.save.extend(p.remaining.iter().rev().copied());
            }
            p.remaining.clear();
        } else if let Some(i) = p.remaining.pop()
            && yes
        {
            p.save.push(i);
        }
        p.deciding = !p.remaining.is_empty();
        self.prompt_focus = 0;
    }
    pub(super) fn advance_close(&mut self, ctx: &Context) -> Result<()> {
        let Some(p) = self.closing.as_mut() else {
            return Ok(());
        };
        if p.deciding || self.job.is_some() {
            return Ok(());
        }
        if !p.save.is_empty() {
            let i = p.save.remove(0);
            self.switch(i);
            let path = &self.docs[i].path;
            let direct = path.is_absolute()
                && path.is_file()
                && path
                    .extension()
                    .is_some_and(|x| x.eq_ignore_ascii_case("wav"));
            if direct {
                let dest = path.canonicalize()?;
                ensure!(
                    !self
                        .docs
                        .iter()
                        .enumerate()
                        .any(|(j, d)| j != i && d.path.canonicalize().ok().as_ref() == Some(&dest)),
                    "Duplicate document. Use Save as first."
                );
            }
            self.popup.clear();
            self.run(if direct { "Replace" } else { "Save as" })?;
            if self.job.is_none() {
                self.cancel_close();
            }
            return Ok(());
        }
        let (all, exit) = (p.all, p.exit);
        self.player = None;
        self.audition = None;
        self.preview = None;
        if exit {
            if let Err(e) = self.persist() {
                self.cancel_close();
                self.report = format!("Could not save preferences: {e}");
                self.popup = "Operation failed".into();
                return Ok(());
            }
        }
        if all {
            for doc in &mut self.docs {
                doc.clear_backup()?;
            }
            self.journal.finish()?;
            self.docs.clear();
            self.switch(0);
        } else {
            self.run("Discard")?;
            self.journal.reset();
            if self.prefs.options.recovery
                && let Err(e) = self.checkpoint(true)
            {
                self.status = format!("Session backup failed: {e}");
            }
        }
        self.popup.clear();
        self.closing = None;
        if exit {
            self.quit = true;
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
        Ok(())
    }
    pub(super) fn session_prompt(&mut self, u: &mut Ui) {
        let (message, choices): (String, &[&str]) = match self.popup.as_str() {
            "Save before closing" => {
                let Some(p) = &self.closing else { return };
                let Some(&idx) = p.remaining.last() else {
                    return;
                };
                let path = &self.docs[idx].path;
                let name = if self
                    .docs
                    .iter()
                    .filter(|d| d.path.file_name() == path.file_name())
                    .count()
                    > 1
                {
                    path.to_string_lossy()
                } else {
                    path.file_name().unwrap_or_default().to_string_lossy()
                };
                (
                    format!("Save changes to “{name}” before closing?"),
                    if p.remaining.len() > 1 {
                        &["Yes", "Yes To All", "No", "No To All", "Cancel"]
                    } else {
                        &["Yes", "No", "Cancel"]
                    },
                )
            }
            "Recover session" => {
                let msg = if let Some(g) = self.recoverable.first() {
                    format!("Open “{}” from the last recovery copy?", g.label)
                } else {
                    "Open the last recovery copy?".to_string()
                };
                (
                    msg,
                    if self.recoverable.len() > 1 {
                        &["Open", "Delete", "Later", "Next"]
                    } else {
                        &["Open", "Delete", "Later"]
                    },
                )
            }
            "Delete recovery" => (
                format!(
                    "Permanently delete recovery data for “{}”?",
                    self.recoverable
                        .first()
                        .map_or("this session", |g| g.label.as_str())
                ),
                &["Cancel", "Delete"],
            ),
            "Wait for task" => (
                "Wait for the current task to finish before closing Menta?".into(),
                &["Wait", "Cancel"],
            ),
            "Close failed" => (self.report.clone(), &["Retry", "Save As", "Cancel"]),
            _ => return,
        };
        let Some(action) = prompt(u, &self.popup, &message, choices, &mut self.prompt_focus) else {
            return;
        };
        self.prompt_focus = 0;
        if self.popup == "Save before closing" {
            self.choose_close(action);
            return;
        }
        if self.popup == "Wait for task" {
            self.exit_pending = action == "Wait";
            self.popup.clear();
            return;
        }
        if self.popup == "Close failed" {
            self.popup.clear();
            if action == "Retry" {
                if let Some((all, exit, failed)) = self.retry_exit.take() {
                    self.switch(failed);
                    self.begin_close(all, exit);
                }
            }
            if action == "Save As" {
                if let Some((_, _, failed)) = self.retry_exit.take() {
                    self.switch(failed);
                    self.dispatch("Save as");
                }
            }
            return;
        }
        let confirm = self.popup == "Delete recovery";
        self.popup.clear();
        match action {
            "Next" => {
                self.recoverable.rotate_left(1);
                self.popup = "Recover session".into();
            }
            "Open" if !self.recoverable.is_empty() => {
                let group = self.recoverable.remove(0);
                self.work("Recovering session…", move || {
                    Ok(Done::Recovered(Box::new(group.open())))
                });
            }
            "Delete" if confirm && !self.recoverable.is_empty() => {
                if let Err(e) = self.recoverable[0].delete() {
                    self.report = e.to_string();
                    self.popup = "Operation failed".into();
                } else {
                    self.recoverable.remove(0);
                }
            }
            "Delete" => self.popup = "Delete recovery".into(),
            "Cancel" => self.popup = "Recover session".into(),
            _ => {}
        }
    }
}

fn prompt<'a>(
    u: &mut Ui,
    title: &str,
    message: &str,
    buttons: &[&'a str],
    focus: &mut usize,
) -> Option<&'a str> {
    let labels: Vec<_> = buttons.iter().map(|&label| match label {
        "Yes" => "Save",
        "Yes To All" => "Save all",
        "No" => "Discard",
        "No To All" => "Discard all",
        _ => label,
    }).collect();
    let row = export::Actions::new(u, &labels);
    let (r, close) = export::notice(u, title, message, row);
    if close {
        return Some(if title == "Recover session" {
            "Later"
        } else {
            "Cancel"
        });
    }
    let n = buttons.len();
    let index = |i| export::visual_index(i, n, cfg!(target_os = "macos"));
    let mut position = index(*focus % n);
    u.input(|input| {
        if input.key_pressed(Key::ArrowLeft) || input.key_pressed(Key::Tab) && input.modifiers.shift {
            position = (position + n - 1) % n;
        } else if input.key_pressed(Key::ArrowRight) || input.key_pressed(Key::Tab) {
            position = (position + 1) % n;
        }
    });
    *focus = index(position);
    let mut clicked = None;
    for visual in 0..n {
        let i = index(visual);
        let label = buttons[i];
        let caption = labels[i];
        let b = row.at(r, i);
        let response = if i == 0 {
            primary(u, b, caption)
        } else {
            button(u, b, caption, false)
        };
        if *focus == i && i != 0 {
            u.painter()
                .rect_stroke(b, 4., Stroke::new(1., DIM), StrokeKind::Inside);
        }
        if response.clicked() {
            clicked = Some(label);
        }
    }
    if u.input(|i| {
        i.events.iter().any(|e| {
            matches!(
                e,
                Event::Key {
                    key: Key::Enter,
                    pressed: true,
                    repeat: false,
                    ..
                }
            )
        })
    }) {
        clicked = Some(buttons[*focus]);
    }
    clicked
}

#[cfg(test)]
mod tests {
    use super::*;
    fn session() -> App {
        let mut a = App::default();
        for name in ["A.wav", "B.wav"] {
            let mut d = Doc::new(
                name.into(),
                Audio {
                    sr: 48000,
                    ch: 1,
                    x: crate::pcm::Pcm::new(vec![0.5, -0.5]),
                    ..Default::default()
                },
            );
            d.dirty = true;
            a.docs.push(d);
        }
        a
    }
    #[test]
    fn cancellation_retains_every_document() {
        let mut a = session();
        a.begin_close(true, true);
        a.choose_close("No");
        a.choose_close("Cancel");
        assert!(a.closing.is_none() && !a.quit && a.docs.len() == 2);
        assert!(a.docs.iter().all(|d| d.dirty));
        a.begin_close(false, false);
        a.choose_close("No");
        a.advance_close(&Context::default()).unwrap();
        assert_eq!(a.docs.len(), 1);
        assert_eq!(a.docs[0].name(), "B.wav *");
    }
    #[test]
    fn failed_save_keeps_deferred_discards_and_files() -> Result<()> {
        let mut a = session();
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("A.wav");
        std::fs::write(&path, b"original")?;
        a.docs[0].path = path.clone();
        a.docs[0].stamp = crate::recovery::stamp(&path);
        std::fs::write(&path, b"changed by another program")?;
        a.begin_close(true, true);
        a.choose_close("No");
        a.choose_close("Yes");
        assert!(a.advance_close(&Context::default()).is_err());
        a.failed_close();
        assert_eq!(a.popup, "Close failed");
        assert!(a.docs.len() == 2 && a.docs.iter().all(|d| d.dirty) && !a.quit);
        assert_eq!(std::fs::read(path)?, b"changed by another program");
        Ok(())
    }
    #[test]
    fn all_save_before_close() -> Result<()> {
        let mut a = session();
        let dir = tempfile::tempdir()?;
        for doc in &mut a.docs {
            doc.path = dir.path().join(&doc.path);
            std::fs::write(&doc.path, b"test")?;
            doc.stamp = crate::recovery::stamp(&doc.path);
        }
        a.begin_close(true, false);
        a.choose_close("Yes To All");
        let ctx = Context::default();
        for _ in 0..2 {
            a.advance_close(&ctx)?;
            assert!(a.job.is_some());
            assert_eq!(a.docs.len(), 2);
            while a.job.is_some() {
                a.poll()?;
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
        }
        for doc in &a.docs {
            assert!(!doc.dirty);
            assert_eq!(Audio::read(&doc.path)?.len(), 2);
        }
        a.advance_close(&ctx)?;
        assert!(a.docs.is_empty() && !a.quit);
        Ok(())
    }
}
