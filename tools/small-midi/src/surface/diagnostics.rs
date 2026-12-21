use super::*;
use crate::panel_protocol::*;

pub(super) struct Snapshot {
    pub tick: u32,
    pub raw: u32,
    pub down: u32,
    pub held: u32,
    pub events: Vec<u8>,
}
impl Snapshot {
    pub fn parse(reply: &[u8]) -> Result<Self> {
        ensure!(
            (24..=24 + EVENT_BYTES).contains(&reply.len())
                && reply.starts_with(b"RF\x01\x09")
                && reply[4] as usize == reply.len() - 6
                && reply[5] == 0,
            "Invalid panel report"
        );
        let word = |n: usize| u32::from_le_bytes(reply[n..n + 4].try_into().unwrap());
        let lost = u16::from_le_bytes(reply[22..24].try_into()?);
        ensure!(lost == 0, "Lost {lost} switch events. Reconnect to resync.");
        let report = Self {
            tick: word(6),
            raw: word(10),
            down: word(14),
            held: word(18),
            events: reply[24..].to_vec(),
        };
        ensure!(
            (report.raw | report.down) >> SWITCH_COUNT == 0 && report.held & !report.down == 0,
            "Invalid switch masks"
        );
        ensure!(
            report
                .events
                .iter()
                .all(|code| (1..=SWITCH_COUNT).contains(&((code & 63) as usize))
                    && code & 0xc0 != 0xc0),
            "Invalid switch event"
        );
        Ok(report)
    }
}

impl Device {
    pub(super) fn switches(&mut self) -> Result<Snapshot> {
        ensure!(self.surface, "Requires 0.0.11");
        Snapshot::parse(&self.exchange_raw(SNAPSHOT)?)
    }

    pub(super) fn set_lights(&mut self, colors: &Colors) -> Result<u32> {
        ensure!(
            self.surface && valid_frame(colors.as_flattened()),
            "Invalid surface lighting"
        );
        let mut request = [0; 6 + FRAME_BYTES];
        request[..6].copy_from_slice(&[b'R', b'F', 1, 10, FRAME_BYTES as u8, 0]);
        request[6..].copy_from_slice(colors.as_flattened());
        let reply = self.exchange_raw(&request)?;
        ensure!(
            reply.len() == 10 && reply[..6] == *b"RF\x01\x0b\x04\0",
            "Invalid lighting acknowledgement"
        );
        Ok(u32::from_le_bytes(reply[6..].try_into()?))
    }

    pub(super) fn read_lights(&mut self, revision: u32, brightness: u8) -> Result<Colors> {
        ensure!(self.surface, "Requires 0.0.11");
        let mut colors = [[0; 3]; LAMP_COUNT];
        for (page, chunk) in colors.chunks_exact_mut(PAGE_SIZE).enumerate() {
            let answer = self.exchange_raw(&page_request(page as u8))?;
            ensure!(
                answer.len() == 30
                    && answer.starts_with(b"RF\x01\x0d\x18\0")
                    && answer[6] == page as u8
                    && answer[7] == brightness
                    && answer[8..12] == revision.to_le_bytes()
                    && answer[12..].iter().all(|c| *c <= 63),
                "Stale or invalid light page"
            );
            chunk.as_flattened_mut().copy_from_slice(&answer[12..]);
        }
        Ok(colors)
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Diagnostic {
    Surface,
    Switches,
}

pub(crate) fn check(device: &mut Device, diagnostic: Diagnostic) -> Result<()> {
    device.request(HELLO)?;
    ensure!(device.surface, "Requires physical 0.0.11 capabilities");
    let result = monitor_switches(device, diagnostic);
    let released = device.request(HELLO);
    result?;
    released?;
    println!("Surface released.");
    Ok(())
}

fn monitor_switches(device: &mut Device, diagnostic: Diagnostic) -> Result<()> {
    let mut last = None;
    let start = std::time::Instant::now();
    let seconds = match diagnostic {
        Diagnostic::Surface => {
            println!(
                "Light walk, then switch monitor. Press buttons in any order for 120 seconds."
            );
            120
        }
        Diagnostic::Switches => {
            println!("Switch monitor only. Press buttons in any order for 300 seconds.");
            300
        }
    };
    let mut pins = (0, 0, 0);
    while start.elapsed().as_secs() < seconds {
        let index = (start.elapsed().as_millis() / 650) as usize;
        if matches!(diagnostic, Diagnostic::Surface) && last != Some(index) && index <= LAMP_COUNT {
            let mut colors = [[0; 3]; LAMP_COUNT];
            if index < LAMP_COUNT {
                colors[index] = [[32, 0, 0], [0, 32, 0], [0, 0, 32]][index % 3];
                println!("Light {} {:?}", LAMPS[index], colors[index]);
            }
            let revision = device.set_lights(&colors)?;
            ensure!(
                device.read_lights(revision, 63)? == colors,
                "Lighting state mismatch"
            );
            last = Some(index);
        }
        let report = device.switches()?;
        let current = (report.raw, report.down, report.held);
        if current != pins || !report.events.is_empty() {
            println!(
                "{} ms raw={:08x} stable={:08x} held={:08x}",
                report.tick, report.raw, report.down, report.held
            );
            pins = current;
        }
        trace_events(&report);
        if std::env::var_os("RF_PANEL_STOP_FILE").is_some_and(|p| std::path::Path::new(&p).exists())
        {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    Ok(())
}
