//! Fixed-rate diagnostic clock. Count late starts against the same budget as
//! display work and control polls. Never reset the deadline on wake-up.
use super::{Duration, Instant, PERIOD};

#[derive(Default)]
struct SlowestFrame {
    index: usize,
    start_delay: Duration,
    display: Duration,
    controls: Duration,
}

pub(super) struct Pacing {
    scheduled: Instant,
    maximum_start_delay: Duration,
    worst_budget_used: Duration,
    slowest: SlowestFrame,
    pub(super) misses: usize,
}

impl Pacing {
    pub(super) fn new(start: Instant) -> Self {
        Self {
            scheduled: start,
            maximum_start_delay: Duration::ZERO,
            worst_budget_used: Duration::ZERO,
            slowest: SlowestFrame::default(),
            misses: 0,
        }
    }

    pub(super) fn wait_for_start(&self) -> Instant {
        // Leave the final fraction of a millisecond to the diagnostic thread.
        // This does not change system timer resolution or Desktop scheduling.
        const SPIN_WINDOW: Duration = Duration::from_micros(750);
        let remaining = self.scheduled.saturating_duration_since(Instant::now());
        if remaining > SPIN_WINDOW {
            std::thread::sleep(remaining - SPIN_WINDOW);
        }
        loop {
            let now = Instant::now();
            if now >= self.scheduled {
                return now;
            }
            std::hint::spin_loop();
        }
    }

    pub(super) fn finish(&mut self, index: usize, begin: Instant, ack: Instant, finished: Instant) {
        self.maximum_start_delay = self.maximum_start_delay.max(begin - self.scheduled);
        if finished - self.scheduled > self.worst_budget_used {
            self.worst_budget_used = finished - self.scheduled;
            self.slowest = SlowestFrame {
                index,
                start_delay: begin - self.scheduled,
                display: ack - begin,
                controls: finished - ack,
            };
        }
        self.scheduled += PERIOD;
        if finished > self.scheduled {
            self.misses += 1;
            // Skip catch-up bursts, retaining the overrun in the measurements.
            self.scheduled = finished;
        }
    }

    pub(super) fn report(&self) {
        println!(
            "Pacing: max_start_delay_us={} worst_including_delay_us={}",
            self.maximum_start_delay.as_micros(),
            self.worst_budget_used.as_micros()
        );
        println!(
            "Slowest: frame={} start_delay_us={} image_to_ack_us={} controls_us={}",
            self.slowest.index,
            self.slowest.start_delay.as_micros(),
            self.slowest.display.as_micros(),
            self.slowest.controls.as_micros()
        );
    }
}

#[test]
fn delayed_start_can_miss_despite_a_short_cycle() {
    let start = Instant::now();
    let mut clock = Pacing::new(start);
    let late = Duration::from_millis(1);
    let finished = start + PERIOD + late / 2;
    clock.finish(1, start + late, start + PERIOD, finished);
    assert_eq!(clock.misses, 1);
    assert_eq!(clock.scheduled, finished);
    clock.finish(2, finished, finished + late, finished + PERIOD);
    assert_eq!(clock.slowest.index, 1);
    assert_eq!(clock.slowest.display, PERIOD - late);
    assert_eq!(clock.slowest.controls, late / 2);
    assert_eq!(clock.misses, 1);
    assert_eq!(clock.scheduled, finished + PERIOD);
    assert_eq!(clock.maximum_start_delay, late);
    assert_eq!(clock.worst_budget_used, PERIOD + late / 2);
}
