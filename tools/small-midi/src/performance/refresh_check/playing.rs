//! Start on a deliberate encoder turn. Measure the musical inputs during redraw.
use super::*;

pub(super) fn wait_for_dial(device: &mut Device) -> Result<()> {
    println!("Ready for dial turn");
    let deadline = Instant::now() + Duration::from_secs(90);
    while Instant::now() < deadline {
        let reply = device.request(crate::POLL)?;
        LiveSurface::check_switches(device)?;
        NoteBatch::parse(&device.exchange_raw(EVENTS)?)?;
        if reply[10..].iter().any(|code| matches!(code, 10 | 11)) {
            println!("Measuring 900 meter frames");
            return Ok(());
        }
        std::thread::sleep(PERIOD);
    }
    anyhow::bail!("No encoder turn before timeout")
}

#[derive(Default)]
pub(super) struct Activity {
    left: usize,
    right: usize,
    fader_range: Option<(u16, u16)>,
    notes: Vec<([u8; 3], u16)>,
}

impl Activity {
    pub(super) fn observe(&mut self, gestures: &[u8], batch: &NoteBatch, fader: u16) {
        self.left += gestures.iter().filter(|&&code| code == 10).count();
        self.right += gestures.iter().filter(|&&code| code == 11).count();
        let (low, high) = self.fader_range.get_or_insert((fader, fader));
        *low = (*low).min(fader);
        *high = (*high).max(fader);
        self.notes
            .extend(batch.events.iter().map(|n| (n.message, n.measurement)));
    }

    pub(super) fn report(&self) {
        println!(
            "Dial left={} right={} fader1={:?}",
            self.left, self.right, self.fader_range
        );
        for ([status, note, velocity], value) in &self.notes {
            println!("status={status:#04x} note={note} velocity={velocity} measurement={value}");
        }
    }
}
