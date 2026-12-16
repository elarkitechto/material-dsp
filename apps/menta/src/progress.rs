//! Seguimiento exclusivo del hilo de trabajo. Nunca se consulta desde el callback de audio.
use std::{
    cell::RefCell,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU32, Ordering::Relaxed},
    },
    time::Instant,
};

const SCALE: u32 = 1_000_000;
#[derive(Default)]
struct State {
    value: AtomicU32,
    stop: AtomicBool,
}

pub struct Progress {
    pub label: String,
    pub started: Instant,
    pub cancellable: bool,
    state: Arc<State>,
}

#[derive(Clone)]
struct Range {
    state: Arc<State>,
    own: Arc<AtomicU32>,
    start: f64,
    span: f64,
}
thread_local! { static CURRENT: RefCell<Option<Range>> = const { RefCell::new(None) }; }

pub struct Scope(Option<Range>);
impl Drop for Scope {
    fn drop(&mut self) {
        CURRENT.set(self.0.take());
    }
}

impl Progress {
    pub fn new(label: &str, cancellable: bool) -> Self {
        Self {
            label: label.into(),
            started: Instant::now(),
            cancellable,
            state: Arc::default(),
        }
    }
    pub fn worker(&self) -> impl FnOnce() -> Scope + use<> {
        let state = self.state.clone();
        move || {
            Scope(CURRENT.replace(Some(Range {
                state,
                own: Arc::default(),
                start: 0.,
                span: 1.,
            })))
        }
    }
    pub fn cancel(&self) {
        if self.cancellable {
            self.state.stop.store(true, Relaxed);
        }
    }
    pub fn cancelled(&self) -> bool {
        self.state.stop.load(Relaxed)
    }
    pub fn fraction(&self) -> f64 {
        self.state.value.load(Relaxed).min(SCALE) as f64 / SCALE as f64
    }
    pub fn remaining(&self) -> Option<u64> {
        let p = self.fraction();
        let elapsed = self.started.elapsed().as_secs_f64();
        (elapsed >= 0.8 && p >= 0.002 && p < 1.).then(|| ((1. - p) * elapsed / p).ceil() as u64)
    }
}

// Cada etapa ocupa un intervalo dentro de su operación padre.
pub fn part(start: usize, count: usize, total: usize) -> Scope {
    let next = CURRENT.with_borrow(|r| {
        r.as_ref().map(|r| {
            let unit = r.span / total.max(1) as f64;
            Range {
                state: r.state.clone(),
                own: r.own.clone(),
                start: r.start + unit * start as f64,
                span: unit * count as f64,
            }
        })
    });
    Scope(CURRENT.replace(next))
}

// Los codificadores avanzan en paralelo. Cada uno suma solo su propio incremento.
pub fn encoder(outputs: usize) -> impl FnOnce() -> Scope + use<> {
    let range = CURRENT.with_borrow(|r| {
        r.as_ref().map(|r| Range {
            state: r.state.clone(),
            own: Arc::default(),
            start: 0.,
            span: 0.5 / outputs.max(1) as f64,
        })
    });
    move || Scope(CURRENT.replace(range))
}

pub fn cancelled() -> bool {
    CURRENT.with_borrow(|r| r.as_ref().is_some_and(|r| r.state.stop.load(Relaxed)))
}

pub fn report(done: usize, total: usize) -> anyhow::Result<()> {
    CURRENT.with_borrow(|r| {
        if let Some(r) = r {
            anyhow::ensure!(!r.state.stop.load(Relaxed), "Cancelled");
            if total > 0 {
                let p = r.start + r.span * (done.min(total) as f64 / total as f64);
                let next = (p * SCALE as f64).round() as u32;
                let previous = r.own.fetch_max(next, Relaxed);
                if next > previous {
                    r.state.value.fetch_add(next - previous, Relaxed);
                }
            }
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn concurrent_outputs_add_their_own_work() {
        let p = Progress::new("Export", false);
        let _job = p.worker()();
        report(1, 2).unwrap();
        let tasks: Vec<_> = (0..2)
            .map(|_| {
                let enter = encoder(2);
                std::thread::spawn(move || {
                    let _scope = enter();
                    report(1, 2).unwrap();
                    report(1, 2).unwrap();
                })
            })
            .collect();
        for t in tasks {
            t.join().unwrap();
        }
        assert_eq!(p.fraction(), 0.75);
    }

    #[test]
    fn nested_passes_and_cancellation_are_local() {
        let mut p = Progress::new("Apply", true);
        let _job = p.worker()();
        assert_eq!(p.remaining(), None);
        {
            let _file = part(1, 1, 2);
            let _slot = part(0, 1, 2);
            report(1, 2).unwrap();
            assert_eq!(p.fraction(), 0.625);
        }
        report(1, 4).unwrap();
        p.started -= std::time::Duration::from_secs(4);
        assert_eq!(p.remaining(), Some(3));
        p.cancel();
        assert!(report(2, 4).is_err());
        assert!(!std::thread::spawn(cancelled).join().unwrap());
        let save = Progress::new("Save", false);
        save.cancel();
        assert!(!save.cancelled());
    }
}
