//! A single realtime chain owns contiguous effects. UI slot numbers may
//! contain gaps, so every editor carries its own dense chain index.
use super::*;
use std::{cell::RefCell, rc::Rc};

impl Hosted {
    pub(super) fn matches(&self, fx: &Fx, sr: u32, ch: usize) -> bool {
        self.fx.path == fx.path && self.fx.state == fx.state && self.sr == sr && self.ch == ch
    }
}

fn contiguous(fx: &[Fx]) -> bool {
    let mut seen = false;
    let mut gain = false;
    for f in fx.iter().filter(|f| !f.empty && f.on) {
        if f.path.is_some() {
            if gain {
                return false;
            }
            seen = true;
        } else if seen {
            gain = true;
        }
    }
    true
}

impl Host {
    pub fn open_editor(&mut self, i: usize, fx: &[Fx], sr: u32, ch: usize) -> Result<()> {
        let target = fx.get(i).context("Missing effect")?;
        if !self
            .slots
            .get(&i)
            .is_some_and(|h| h.matches(target, sr, ch))
            && (!target.on || !self.sync_group(fx, sr, ch)?)
        {
            self.slot(i, target, sr, ch)?;
        }
        let h = self.slots.get_mut(&i).context("Missing editor")?;
        h.chain.borrow_mut().open_editor(h.index)?;
        h.open = true;
        Ok(())
    }

    pub(super) fn sync_group(&mut self, fx: &[Fx], sr: u32, ch: usize) -> Result<bool> {
        if !contiguous(fx)
            || fx.iter().any(|f| f.routing.send.is_some())
            || self.slots.values().any(|s| s.fx.routing.send.is_some())
        {
            return Ok(false);
        }
        let active: Vec<_> = fx
            .iter()
            .enumerate()
            // Keep a bypassed resident effect editable. Never instantiate an
            // unknown disabled effect merely because a preset references it.
            .filter(|(i, f)| {
                !f.empty
                    && f.path.is_some()
                    && (f.on || self.slots.get(i).is_some_and(|s| s.matches(f, sr, ch)))
            })
            .collect();
        if active.len() < 2 || !active.iter().any(|(_, f)| f.on) {
            return Ok(false);
        }
        // Avoid new scans and serialized state copies on unchanged playback.
        if let Some(first) = self.slots.get(&active[0].0)
            && first.chain.borrow().plugins().len() == active.len()
            && active.iter().enumerate().all(|(index, (i, f))| {
                self.slots.get(i).is_some_and(|s| {
                    index == s.index && s.matches(f, sr, ch) && Rc::ptr_eq(&first.chain, &s.chain)
                })
            })
        {
            return Ok(true);
        }
        let helper = std::env::current_exe()?;
        let mut slots = Vec::new();
        let mut scale = None;
        for &(_, f) in &active {
            let (plugin, compat) = resolve_effect(&helper, f.path.as_ref().unwrap())?;
            if scale.replace(compat).is_some_and(|old| old != compat) {
                return Ok(false);
            }
            let mut slot = ChainSlot::new(plugin);
            if !f.state.is_empty() {
                slot = slot.with_state(PluginState::from_bytes(&f.state)?);
            }
            slots.push(slot);
        }
        let compat = scale.unwrap();
        let first = self.slots.get(&active[0].0).map(|s| s.chain.clone());
        let mut prefix = 0;
        if let Some(c) = &first {
            for (index, &(i, f)) in active.iter().enumerate() {
                if !self.slots.get(&i).is_some_and(|s| {
                    s.index == index
                        && s.compat == compat
                        && s.matches(f, sr, ch)
                        && Rc::ptr_eq(c, &s.chain)
                }) {
                    break;
                }
                prefix += 1;
            }
        }
        let shared = if let Some(c) = first.filter(|_| prefix > 0) {
            let old = c.borrow().plugins().len();
            if old == active.len() && prefix == old {
                return Ok(true);
            }
            // Keep untouched editors and their unsaved DSP state in the prefix.
            // Stop the endpoint before changing the layout. On failure an
            // unprepared helper must never be used on a later playback.
            let edit = (|| -> Result<()> {
                let mut chain = c.borrow_mut();
                chain.stop_realtime()?;
                for i in (prefix..old).rev() {
                    chain.remove_slot(i)?;
                }
                for (i, slot) in slots.iter().enumerate().skip(prefix) {
                    chain.insert_slot(i, slot)?;
                }
                let layout = if ch == 2 {
                    Layout::Stereo
                } else {
                    Layout::Mono
                };
                let mut cfg =
                    chain.main_bus_config(sr as f64, Q, layout, &vec![layout; active.len()])?;
                cfg.mode = ProcessMode::Realtime;
                chain.prepare_audio(&cfg)?;
                Ok(())
            })();
            if let Err(err) = edit {
                self.slots.retain(|_, s| !Rc::ptr_eq(&s.chain, &c));
                return Err(err);
            }
            c
        } else {
            let refs: Vec<_> = active.iter().map(|(_, f)| *f).collect();
            Rc::new(RefCell::new(Fx::prepare_group(&refs, sr, ch, true)?))
        };
        let mut reopen = Vec::new();
        for (index, &(i, f)) in active.iter().enumerate().skip(prefix) {
            if self
                .slots
                .get(&i)
                .is_some_and(|s| s.open && s.matches(f, sr, ch))
            {
                reopen.push(i);
            }
            self.slots.insert(
                i,
                Hosted {
                    chain: shared.clone(),
                    index,
                    compat,
                    reopen: false,
                    started: false,
                    live_delay: 0,
                    raw_gain: None,
                    #[cfg(any(target_os = "macos", test))]
                    comparison: Comparison::default(),
                    fx: f.clone(),
                    sr,
                    ch,
                    open: false,
                    #[cfg(windows)]
                    editor_handle: None,
                },
            );
        }
        self.slots.retain(|i, s| {
            !Rc::ptr_eq(&s.chain, &shared) || active.get(s.index).is_some_and(|(k, _)| k == i)
        });
        for i in reopen {
            let h = self.slots.get_mut(&i).unwrap();
            shared.borrow_mut().open_editor(h.index)?;
            h.open = true;
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn gain_order_and_gaps() {
        let mut plugin = Fx::vacant();
        plugin.empty = false;
        plugin.on = true;
        plugin.path = Some("test.vst3".into());
        let mut gain = plugin.clone();
        gain.path = None;
        gain.gain = -6.;
        assert!(contiguous(&[
            gain.clone(),
            plugin.clone(),
            Fx::vacant(),
            plugin.clone(),
            gain.clone()
        ]));
        assert!(!contiguous(&[plugin.clone(), gain.clone(), plugin.clone()]));
        gain.on = false;
        assert!(contiguous(&[plugin.clone(), gain, plugin]));
    }
}
