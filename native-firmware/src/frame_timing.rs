//! Cumulative frame intervals in SysTick units. Reading telemetry never
//! changes the counters or adds an exchange to a measured frame.
use core::sync::atomic::{AtomicU32, Ordering::Relaxed};

static FIRST_OUT: AtomicU32 = AtomicU32::new(0);
static LAST_OUT: AtomicU32 = AtomicU32::new(0);
static FRAMES: AtomicU32 = AtomicU32::new(0);
static RECEIVE: AtomicU32 = AtomicU32::new(0);
static PREPARE: AtomicU32 = AtomicU32::new(0);
static DISPLAY: AtomicU32 = AtomicU32::new(0);

fn now() -> u32 {
    crate::TICKS.load(Relaxed)
}

pub fn receive(first: u32, continuation: bool) {
    if first.to_le_bytes() == [4, 0xf0, 0x7d, b'R'] {
        FIRST_OUT.store(now(), Relaxed);
    }
    if !continuation {
        LAST_OUT.store(now(), Relaxed);
    }
}

pub fn paint<T, E>(operation: impl FnOnce() -> Result<T, E>) -> Result<T, E> {
    let first = FIRST_OUT.load(Relaxed);
    let last = LAST_OUT.load(Relaxed);
    let start = now();
    let result = operation()?;
    let end = now();
    // Foreground is the sole writer. Thumbv6-M needs no atomic RMW.
    for (counter, delta) in [
        (&RECEIVE, last.wrapping_sub(first)),
        (&PREPARE, start.wrapping_sub(last)),
        (&DISPLAY, end.wrapping_sub(start)),
        (&FRAMES, 1),
    ] {
        counter.store(counter.load(Relaxed).wrapping_add(delta), Relaxed);
    }
    Ok(result)
}

pub fn report(reply: &mut [u8; 36]) -> usize {
    reply[..6].copy_from_slice(b"RF\x01\x1e\x10\0");
    for (field, value) in reply[6..22]
        .chunks_exact_mut(4)
        .zip([&FRAMES, &RECEIVE, &PREPARE, &DISPLAY])
    {
        field.copy_from_slice(&value.load(Relaxed).to_le_bytes());
    }
    22
}
