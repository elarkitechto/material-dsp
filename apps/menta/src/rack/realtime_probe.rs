//! Sonda del hilo actual. Se excluyen la preparación y la destrucción del rack.
#[cfg(test)]
use super::*;
use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
};

struct Probe;
#[global_allocator]
static ALLOCATOR: Probe = Probe;
thread_local! {
    static COUNTS: Cell<Option<[usize;2]>> = const { Cell::new(None) };
}
fn record(index: usize) {
    let _ = COUNTS.try_with(|cell| {
        if let Some(mut n) = cell.get() {
            n[index] += 1;
            cell.set(Some(n));
        }
    });
}
// Solo en pruebas y diagnóstico ASIO. La celda TLS no reserva memoria. System recibe intactos
// los punteros y layouts originales. realloc por defecto pasa por ambos.
unsafe impl GlobalAlloc for Probe {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        record(0);
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        record(1);
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[test]
fn realtime_probe() -> Result<()> {
    use std::{hint::black_box, time::Instant};
    COUNTS.with(|c| c.set(Some([0; 2])));
    drop(black_box(Box::new(123u32)));
    assert_eq!(COUNTS.with(|c| c.take()), Some([1, 1]));
    for delay in [0, 1, Q - 1, Q, Q + 7, 4097] {
        let mut p = Processor::new(&mut Host::default(), &[], 48000, 2)?;
        p.delay = vec![[0.; 2]; delay];
        p.stages.push(Stage::Gain(0.5));
        let controls = Controls::default();
        controls.set(0., 0., 1.);
        let mut feed = sidechain::Feed::new(
            delay,
            &sidechain::SendRoute {
                source: 0,
                bus: 1,
                channels: 2,
                db: 0.,
            },
        );
        let mut input = [[0.; Q]; 2];
        input[0][Q - 1] = 0.75;
        input[1][Q - 1] = -0.25;
        let mut key = [[0.; Q]; 2];
        let mut times = [0u64; 512];
        for (k, time) in times.iter_mut().enumerate() {
            COUNTS.with(|c| c.set(Some([0; 2])));
            let start = Instant::now();
            let out = black_box(p.process(black_box(input), 2, &controls));
            let ns = start.elapsed().as_nanos() as u64;
            feed.read(&input, 2, &mut key);
            let counts = COUNTS.with(|c| c.take());
            assert_eq!(counts, Some([0, 0]));
            *time = ns;
            for i in 0..Q {
                let expected = if k * Q + i == Q - 1 + delay {
                    [0.75, -0.25]
                } else {
                    [0.; 2]
                };
                assert_eq!([out[0][i], out[1][i]], expected);
                assert_eq!([key[0][i], key[1][i]], expected);
            }
            input = [[0.; Q]; 2];
        }
        times.sort_unstable();
        eprintln!(
            "delay={delay} p50={} ns p99={} ns max={} ns",
            times[256], times[506], times[511]
        );
    }
    Ok(())
}
