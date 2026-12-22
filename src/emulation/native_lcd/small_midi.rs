//! Run the dedicated display guest through real Thumb reset, USB IRQs and SPI.
use super::*;
mod panel;
mod redraw_cost;
pub(super) mod performance;
mod surface;
#[path = "../../../native-firmware/src/small_wire.rs"]
mod wire;
fn panel_profile() -> bool {
    matches!(
        option_env!("RF_SMALL_MIDI"),
        Some(
            "panel"
                | "surface"
                | "performance"
                | "velocity"
                | "controls"
                | "refresh"
                | "stream"
                | "dma"
        )
    )
}

fn enumerate(cpu: &mut Cpu<'_>) -> Result<()> {
    usb::reset(cpu)?;
    for setup in [
        [0, 5, 37, 0, 0, 0, 0, 0],
        [128, 6, 0, 1, 0, 0, 18, 0],
        [128, 6, 0, 2, 0, 0, 255, 0],
        [128, 6, 2, 3, 9, 4, 255, 0],
        [0, 9, 1, 0, 0, 0, 0, 0],
        [1, 11, 0, 0, 1, 0, 0, 0],
    ] {
        let answer = usb::transact(cpu, setup, 8)?.context("Missing USB control response")?;
        match setup[3] {
            1 => assert_eq!(&answer[8..12], &[9, 18, 1, 0]),
            2 => {
                assert_eq!(answer.len(), 101);
                assert_eq!(&answer[..6], &[9, 2, 101, 0, 2, 1]);
                assert_eq!(&answer[73..80], &[9, 5, 1, 2, 64, 0, 0]);
                assert_eq!(&answer[87..94], &[9, 5, 129, 2, 64, 0, 0]);
            }
            3 => assert_eq!(usb::string_value(&answer)?, "RackForge SMALL MIDI"),
            _ => assert!(answer.is_empty()),
        }
    }
    assert_eq!(cpu.get_data().ep1, 0x3021);
    assert_eq!(cpu.get_data().ep2, 0);
    Ok(())
}

fn exchange(cpu: &mut Cpu<'_>, packet: &[u8], corrupt: bool) -> Result<Vec<u8>> {
    exchange_with_service(cpu, packet, corrupt, interrupt::service)
}

fn exchange_with_service(
    cpu: &mut Cpu<'_>,
    packet: &[u8],
    corrupt: bool,
    mut service: impl FnMut(&mut Cpu<'_>) -> Result<()>,
) -> Result<Vec<u8>> {
    let mut sysex = [0; wire::MAX_SYSEX];
    let count = wire::encode(packet, &mut sysex).context("SysEx packet")?;
    if corrupt {
        sysex[count - 2] ^= 1;
    }
    let mut events = [0; 1616];
    let size = wire::usb_events(&sysex[..count], &mut events).context("USB packet")?;
    for chunk in events[..size].chunks(64) {
        ensure!(usb::out(cpu, chunk)?, "NAK on OUT");
        usb::dispatch(cpu)?;
        service(cpu)?;
    }
    let answer = usb::receive(cpu)?;
    let mut received = Vec::new();
    for event in answer.chunks_exact(4) {
        let len = match event[0] {
            4 => 3,
            5..=7 => event[0] as usize - 4,
            _ => bail!("Unexpected MIDI event"),
        };
        received.extend_from_slice(&event[1..=len]);
    }
    let mut bytes = [0; 42];
    let n = wire::decode(&received, &mut bytes).context("Missing or damaged reply")?;
    Ok(bytes[..n].to_vec())
}

const HELLO: &[u8] = b"RF\x01\x01\0\0";
const POLL: &[u8] = b"RF\x01\x04\0\0";

fn verify_session(cpu: &mut Cpu<'_>, waiting: &Framebuffer) -> Result<()> {
    enumerate(cpu)?;
    assert_eq!(
        exchange(cpu, HELLO, false)?,
        if performance::selected() {
            performance::capabilities()
        } else if option_env!("RF_SMALL_MIDI") == Some("surface") {
            b"RF\x01\x02\x0a\0\x80\x40\x01\x04\x01\x0f\x0b\x1d\x24\x01".as_slice()
        } else if panel_profile() {
            b"RF\x01\x02\x06\0\x80\x40\x01\x04\x01\x0f"
        } else {
            b"RF\x01\x02\x06\0\x80\x40\x01\0\0\x0f"
        }
    );
    let mut present = vec![0; 1047];
    present[..11].copy_from_slice(b"RF\x01\x03\x11\x04\x01\0\0\0\xff");
    for (i, byte) in present[23..].iter_mut().enumerate() {
        *byte = i as u8;
    }
    let ack = b"RF\x01\x05\x04\0\x01\0\0\0";
    assert_eq!(exchange(cpu, &present, false)?, ack);
    let bus = &mut cpu.get_data_mut().bus;
    bus.finish()?;
    assert_eq!(decode_frame(&bus.transfers)?.bytes(), &present[23..]);
    bus.transfers.clear();
    assert_eq!(exchange(cpu, POLL, false)?, ack);
    assert!(cpu.get_data().bus.transfers.is_empty());
    present.truncate(151);
    present[4..11].copy_from_slice(&[145, 0, 2, 0, 0, 0, 4]);
    present[23..].fill(0x81);
    assert_eq!(
        exchange(cpu, &present, false)?,
        b"RF\x01\x05\x04\0\x02\0\0\0"
    );
    let bus = &mut cpu.get_data_mut().bus;
    bus.finish()?;
    assert_eq!(bus.transfers.len(), 3);
    assert_eq!(bus.transfers[0], PanelTransfer::Command(vec![0xb2]));
    assert_eq!(bus.transfers[2], PanelTransfer::Data(vec![0x81; 128]));
    bus.transfers.clear();
    assert_eq!(exchange(cpu, POLL, true)?, b"RF\x01\xff\0\0");
    assert_eq!(decode_frame(&cpu.get_data().bus.transfers)?, *waiting);
    cpu.get_data_mut().bus.transfers.clear();
    exchange(cpu, HELLO, false)?;
    present.resize(1047, 0xa5);
    present[4..11].copy_from_slice(&[17, 4, 1, 0, 0, 0, 255]);
    assert_eq!(exchange(cpu, &present, false)?, ack);
    cpu.get_data_mut().bus.transfers.clear();
    for _ in 0..1999 {
        interrupt::tick(cpu)?;
    }
    assert!(cpu.get_data().bus.transfers.is_empty());
    interrupt::tick(cpu)?;
    assert_eq!(decode_frame(&cpu.get_data().bus.transfers)?, *waiting);
    assert_eq!(cpu.get_data().scans, 0);
    assert_eq!(
        cpu.get_data().led_frames,
        if panel_profile() { 1 } else { 0 }
    );
    Ok(())
}

#[test]
#[ignore = "Dedicated isolated USB MIDI screen profile"]
fn verify_small_midi_display() -> Result<()> {
    ensure!(
        matches!(
            option_env!("RF_SMALL_MIDI"),
            Some(
                "1" | "panel"
                    | "surface"
                    | "performance"
                    | "velocity"
                    | "controls"
                    | "refresh"
                    | "stream"
                    | "dma"
            )
        ) && cfg!(feature = "private-usb-test"),
        "Wrong profile"
    );
    let reference = ApplicationImage::open(std::path::Path::new(crate::firmware::DEFAULT_PACKAGE))?;
    let output = std::path::Path::new("out/small-midi-check");
    std::fs::create_dir_all(output)?;
    let package = crate::firmware::package_audit::small_midi_package()?;
    for (fill, control) in [(0xa5, 0), (0x5a, 2)] {
        let mut cpu = boot_from(
            &package.application,
            reference.bytes(),
            fill,
            control,
            Fault::None,
        )?;
        let waiting = frame(&cpu.get_data().bus)?;
        cpu.get_data_mut().bus.transfers.clear();
        verify_session(&mut cpu, &waiting)?;
        if panel_profile() {
            panel::verify_controls(&mut cpu, &waiting)?;
        }
        if performance::selected() || option_env!("RF_SMALL_MIDI") == Some("surface") {
            surface::verify_surface(&mut cpu)?;
        }
        if performance::selected() {
            performance::verify(&mut cpu, fill == 0xa5)?;
        }
        waiting.save_preview(&output.join("waiting.png"))?;
        if output.join("preview.bin").is_file() {
            let data = std::fs::read(output.join("preview.bin"))?;
            ensure!(data.len() == 1024, "Invalid preview");
            cpu.get_data_mut().bus.transfers.clear();
            exchange(&mut cpu, HELLO, false)?;
            let mut request = vec![0; 23];
            request[..11].copy_from_slice(b"RF\x01\x03\x11\x04\x01\0\0\0\xff");
            request.extend(&data);
            exchange(&mut cpu, &request, false)?;
            let display = decode_frame(&cpu.get_data().bus.transfers)?;
            assert_eq!(display.bytes(), data);
            display.save_preview(&output.join("demo.png"))?;
        }
    }
    if std::env::var("RF_EXPORT_SMALL_MIDI").as_deref() == Ok("1") {
        package.save()?;
    }
    Ok(())
}
