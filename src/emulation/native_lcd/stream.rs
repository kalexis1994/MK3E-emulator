//! Drive SMALL through EP1, IRQ8 and the foreground loop. There is no
//! host USB device and the LCD is reconstructed exclusively from SPI writes.
use super::*;
use crate::emulation::{CableEndpoint, PanelButton};

pub struct NativeTerminal {
    pub(super) cpu: Cpu<'static>,
    display: Framebuffer,
    last_pages: u8,
    now: u32,
    pub(super) configured: bool,
}

impl NativeTerminal {
    pub fn power_on() -> Result<Self> {
        let mut cpu = boot(IMAGE, 0xa5, 2, Fault::None)?;
        let display = frame(&cpu.get_data().bus)?;
        ensure!(diagnostic(&mut cpu)?["error"] == 0, "Native startup error");
        cpu.get_data_mut().bus.transfers.clear();
        Ok(Self {
            cpu,
            display,
            last_pages: 255,
            now: 0,
            configured: false,
        })
    }

    pub fn display(&self) -> &Framebuffer {
        &self.display
    }

    pub fn scan(&mut self, buttons: &[PanelButton], detents: i8, now: u32) -> Result<()> {
        let mut low = [0; 2];
        for b in buttons {
            match b {
                PanelButton::Soft1 => low[0] |= 1 << 9,
                PanelButton::Soft2 => low[0] |= 1 << 10,
                PanelButton::Soft3 => low[0] |= 1 << 15,
                PanelButton::Soft4 => low[1] |= 1 << 8,
                PanelButton::Encoder => low[1] |= 1 << 9,
                _ => bail!("Unsupported panel input"),
            }
        }
        ensure!(
            now.saturating_sub(self.now) <= 10_000,
            "Excessive tick advance"
        );
        while self.now < now {
            self.tick()?;
        }
        self.cpu.get_data_mut().buttons_low = low;
        for _ in 0..3 {
            self.tick()?;
        }
        for _ in 0..usize::from(detents.unsigned_abs()) * 2 {
            let s = self.cpu.get_data_mut();
            let next = if detents < 0 {
                [2, 0, 3, 1]
            } else {
                [1, 3, 0, 2]
            };
            s.phase = next[s.phase as usize];
            self.tick()?;
        }
        Ok(())
    }

    pub(super) fn tick(&mut self) -> Result<()> {
        interrupt::tick(&mut self.cpu)?;
        self.now += 1;
        self.render()
    }

    pub(super) fn render(&mut self) -> Result<()> {
        let bus = &mut self.cpu.get_data_mut().bus;
        bus.finish()?;
        let mut bytes: [u8; 1024] = self.display.bytes().try_into()?;
        let mut mask = 0u8;
        let (groups, tail) = bus.transfers.as_chunks::<3>();
        ensure!(tail.is_empty(), "Incomplete SPI group");
        for group in groups {
            let [
                PanelTransfer::Command(page),
                PanelTransfer::Command(column),
                PanelTransfer::Data(data),
            ] = group
            else {
                bail!("Invalid LCD group")
            };
            let [row @ 0xb0..=0xb7] = page.as_slice() else {
                bail!("Invalid LCD page")
            };
            let index = (row - 0xb0) as usize;
            ensure!(
                column == &[0x10, 4] && data.len() == 128 && (1u16 << index) > u16::from(mask),
                "Bad LCD position or order"
            );
            mask |= 1 << index;
            bytes[index * 128..(index + 1) * 128].copy_from_slice(data);
        }
        bus.transfers.clear();
        self.last_pages = mask;
        self.display = Framebuffer::from_pages(bytes);
        Ok(())
    }

    pub(super) fn connect(&mut self) -> Result<()> {
        if !self.configured {
            usb::enumerate(&mut self.cpu)?;
            self.configured = true;
            self.tick()?;
        }
        Ok(())
    }

    pub(super) fn fragment(&mut self, payload: &[u8]) -> Result<Vec<u8>> {
        self.connect()?;
        ensure!(usb::out(&mut self.cpu, payload)?, "Bulk OUT unavailable");
        usb::dispatch(&mut self.cpu)?;
        interrupt::service(&mut self.cpu)?;
        let response = usb::receive(&mut self.cpu)?;
        self.render()?;
        Ok(response)
    }
}

impl CableEndpoint for NativeTerminal {
    fn exchange(&mut self, packet: &[u8]) -> Result<Vec<u8>> {
        ensure!(
            (6..=1047).contains(&packet.len())
                && u16::from_le_bytes([packet[4], packet[5]]) as usize + 6 == packet.len(),
            "Invalid stream envelope"
        );
        let mut pieces = packet.chunks(64).peekable();
        while let Some(piece) = pieces.next() {
            let result = self.fragment(piece)?;
            if !result.is_empty() {
                ensure!(
                    pieces.peek().is_none() || result[3] == 255,
                    "Unexpected early ACK"
                );
                return Ok(result);
            }
        }
        bail!("No reply from native endpoint")
    }

    fn detach(&mut self) -> Result<()> {
        if self.configured {
            usb::unlink(&mut self.cpu)?;
        }
        self.render()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn packet(seq: u32, mask: u8, ink: u8) -> Vec<u8> {
        let mut p = b"RF\x01\x03".to_vec();
        let len = 17 + mask.count_ones() as u16 * 128;
        p.extend(len.to_le_bytes());
        p.extend(seq.to_le_bytes());
        p.push(mask);
        p.extend([0; 12]);
        p.resize(6 + len as usize, ink);
        p
    }

    #[test]
    fn local_bank_screen_yields_to_small_and_does_not_steal_encoder() -> Result<()> {
        let mut guest = NativeTerminal::power_on()?;
        let logo = guest.display.clone();
        guest.scan(&[PanelButton::Encoder], 0, 0)?;
        assert_ne!(guest.display, logo);
        guest.exchange(b"RF\x01\x01\0\0")?;
        guest.exchange(&packet(1, 255, 42))?;
        guest.scan(&[PanelButton::Encoder], 0, 0)?;
        assert_eq!(*guest.display.bytes(), [42; 1024]);
        guest.scan(&[], 0, 0)?;
        guest.detach()?;
        assert_eq!(guest.display, logo);
        Ok(())
    }

    #[test]
    fn interrupt_reset_discards_partial_request_and_queued_input() -> Result<()> {
        let mut guest = NativeTerminal::power_on()?;
        let logo = guest.display.clone();
        let hello = b"RF\x01\x01\0\0";
        guest.exchange(hello)?;
        guest.exchange(&packet(1, 255, 18))?;
        guest.scan(&[], 2, 1)?;
        guest.fragment(&packet(2, 1, 42)[..26])?;
        guest.bus_reset()?;
        guest.scan(&[], 0, 2)?;
        assert_eq!(guest.display, logo);
        assert_eq!(guest.exchange(hello)?[3], 2);
        assert_eq!(&guest.exchange(&packet(1, 255, 99))?[6..], &[1, 0, 0, 0]);
        assert_eq!(*guest.display.bytes(), [99; 1024]);
        Ok(())
    }

    #[test]
    fn native_gpio_filters_bounce_held_keys_and_impossible_dial_jumps() -> Result<()> {
        use PanelButton::*;
        let mut guest = NativeTerminal::power_on()?;
        guest.scan(&[Soft1, Encoder], 0, 0)?;
        guest.exchange(b"RF\x01\x01\0\0")?;
        guest.exchange(&packet(1, 255, 0))?;
        guest.scan(&[], 0, 1)?;
        guest.cpu.get_data_mut().buttons_low = [1 << 9, 0];
        guest.tick()?;
        guest.cpu.get_data_mut().phase = 0;
        // Release on the very next sample, before debounce can acquire it.
        guest.scan(&[], 0, guest.now)?;
        let poll = b"RF\x01\x04\0\0";
        assert!(guest.exchange(poll)?[10..].is_empty());
        for (index, key) in [Soft1, Soft2, Soft3, Soft4, Encoder]
            .into_iter()
            .enumerate()
        {
            guest.scan(&[key], 0, 20)?;
            guest.scan(&[], 0, 21)?;
            let expected = if index == 4 { 9 } else { 1 + index as u8 };
            assert_eq!(&guest.exchange(poll)?[10..], &[expected]);
        }
        guest.scan(&[], -2, 23)?;
        assert_eq!(&guest.exchange(poll)?[10..], &[10, 10]);
        guest.scan(&[], 33, 25)?;
        assert_eq!(guest.exchange(poll)?[3], 255);
        Ok(())
    }

    #[test]
    fn systick_expires_partial_frame_without_host_reset() -> Result<()> {
        let mut guest = NativeTerminal::power_on()?;
        let logo = guest.display.clone();
        let hello = b"RF\x01\x01\0\0";
        guest.exchange(hello)?;
        guest.exchange(&packet(1, 255, 0x55))?;
        guest.fragment(&packet(2, 1, 0x77)[..64])?;
        for _ in 0..1999 {
            guest.tick()?;
        }
        assert_eq!(*guest.display.bytes(), [0x55; 1024]);
        guest.tick()?;
        assert_eq!(guest.display, logo);
        assert_eq!(guest.exchange(hello)?[3], 2);
        Ok(())
    }

    #[test]
    fn unread_reply_expires_and_new_session_can_connect() -> Result<()> {
        let mut guest = NativeTerminal::power_on()?;
        let hello = b"RF\x01\x01\0\0";
        usb::enumerate(&mut guest.cpu)?;
        guest.configured = true;
        assert!(usb::out(&mut guest.cpu, hello)?);
        usb::dispatch(&mut guest.cpu)?;
        interrupt::service(&mut guest.cpu)?;
        assert!(!usb::out(&mut guest.cpu, hello)?);
        for _ in 0..2000 {
            guest.tick()?;
        }
        assert!(usb::receive(&mut guest.cpu)?.is_empty());
        assert_eq!(guest.exchange(hello)?[3], 2);
        Ok(())
    }

    #[test]
    fn reset_preempts_lcd_write_and_cancels_old_ack() -> Result<()> {
        let mut guest = NativeTerminal::power_on()?;
        let logo = guest.display.clone();
        let hello = b"RF\x01\x01\0\0";
        guest.exchange(hello)?;
        let full = packet(1, 255, 90);
        for chunk in full[..1024].chunks(64) {
            guest.fragment(chunk)?;
        }
        let cpu = &mut guest.cpu;
        assert!(usb::out(cpu, &full[1024..])?);
        usb::dispatch(cpu)?;
        cpu.emu_start(WAKE | 1, PARK, 0, 40_000)?;
        let count = cpu.get_data().bus.transfers.len();
        ensure!(
            (1..24).contains(&count),
            "Expected partial LCD writes, got {count}"
        );
        usb::reset(cpu)?;
        assert!(usb::receive(cpu)?.is_empty());
        let transfers = &mut cpu.get_data_mut().bus.transfers;
        assert_eq!(transfers.len(), 48);
        let interrupted: Vec<_> = transfers.drain(..24).collect();
        assert_eq!(*decode_frame(&interrupted)?.bytes(), [90; 1024]);
        guest.render()?;
        assert_eq!(guest.display, logo);
        guest.configured = false;
        assert_eq!(guest.exchange(hello)?[3], 2);
        Ok(())
    }

    #[test]
    fn fragmented_display_only_clocks_selected_pages_and_recovers() -> Result<()> {
        let mut guest = NativeTerminal::power_on()?;
        let logo = guest.display.clone();
        let hello = b"RF\x01\x01\0\0";
        assert_eq!(guest.exchange(hello)?[3], 2);
        let full = packet(1, 255, 42);
        for b in &full[..full.len() - 1] {
            assert!(guest.fragment(&[*b])?.is_empty());
            assert_eq!(guest.display, logo);
            assert_eq!(guest.last_pages, 0);
        }
        assert_eq!(guest.fragment(&[42])?[3], 5);
        assert_eq!(guest.last_pages, 255);
        assert_eq!(*guest.display.bytes(), [42; 1024]);
        guest.scan(&[PanelButton::Soft4], 0, 10)?;
        guest.scan(&[], 2, 660)?;
        assert_eq!(&guest.exchange(&packet(2, 0x81, 72))?[10..], &[8, 11, 11]);
        assert_eq!(guest.last_pages, 0x81);
        for (index, page) in guest
            .display
            .bytes()
            .as_chunks::<128>()
            .0
            .iter()
            .enumerate()
        {
            assert_eq!(*page, [if index == 0 || index == 7 { 72 } else { 42 }; 128]);
        }
        guest.exchange(&packet(3, 0, 0))?;
        assert_eq!(guest.last_pages, 0);
        assert_eq!(guest.exchange(&packet(5, 1, 0))?[3], 255);
        assert_eq!(guest.display, logo);
        guest.exchange(hello)?;
        guest.fragment(&full[..63])?;
        guest.detach()?;
        guest.exchange(hello)?;
        assert_eq!(guest.exchange(&full)?[3], 5);
        guest.detach()?;
        assert_eq!(guest.display, logo);
        Ok(())
    }
}
