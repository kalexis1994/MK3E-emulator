use super::*;
use crate::emulation::CableEndpoint;
const HELLO: &[u8] = b"RF\x01\x01\0\0";
fn present(seq: u32, full: bool, colors: [u8; 12]) -> Vec<u8> {
    let mut data = b"RF\x01\x03".to_vec();
    let size: u16 = if full { 1041 } else { 17 };
    data.extend(size.to_le_bytes());
    data.extend(seq.to_le_bytes());
    data.push(if full { 255 } else { 0 });
    data.extend(colors);
    data.resize(6 + size as usize, 0x55);
    data
}

#[test]
fn all_keys_and_releases_while_small_is_waiting_for_ack() -> Result<()> {
    let mut lab = NativeTerminal::power_on()?;
    lab.connect()?;
    assert!(usb::out(&mut lab.cpu, HELLO)?);
    usb::dispatch(&mut lab.cpu)?;
    interrupt::service(&mut lab.cpu)?;
    for key in 0..61 {
        contacts(&mut lab.cpu, key, true, false)?;
    }
    lab.advance_ms(10)?;
    for key in 0..61 {
        contacts(&mut lab.cpu, key, true, true)?;
    }
    lab.tick()?;
    for key in 0..61 {
        contacts(&mut lab.cpu, key, false, false)?;
    }
    lab.tick()?;
    let mut actual = Vec::new();
    for _ in 0..8 {
        actual.extend(lab.midi_in()?);
        lab.tick()?;
    }
    let mut expected: Vec<_> = (0..61)
        .map(|k| {
            let vel = if matches!(k % 12, 1 | 3 | 6 | 8 | 10) {
                74
            } else {
                88
            };
            [9, 144, k + 36, vel]
        })
        .collect();
    expected.extend((0..61).map(|k| [8, 128, k + 36, 0]));
    assert_eq!(actual, expected);
    assert!(lab.midi_in()?.is_empty());
    assert_eq!(usb::receive(&mut lab.cpu)?[3], 2);
    assert!(lab.set_key(61, true, 1).is_err());
    Ok(())
}

#[test]
fn small_timeout_and_rejection_leave_midi_running() -> Result<()> {
    let mut lab = NativeTerminal::power_on()?;
    lab.exchange(HELLO)?;
    lab.exchange(&present(1, true, [63; 12]))?;
    lab.set_key(24, true, 4)?;
    assert_eq!(lab.midi_in()?, [[9, 144, 60, 115]]);
    lab.advance_ms(2000)?;
    assert_eq!(lab.lights()?, PanelLights::default());
    lab.set_key(24, false, 0)?;
    assert_eq!(lab.midi_in()?, [[8, 128, 60, 0]]);
    lab.set_key(28, true, 30)?;
    assert_eq!(lab.exchange(&present(2, false, [0; 12]))?[3], 255);
    assert_eq!(lab.midi_in()?, [[9, 144, 64, 36]]);
    lab.set_key(28, false, 0)?;
    assert_eq!(lab.midi_in()?, [[8, 128, 64, 0]]);
    Ok(())
}

#[test]
fn systick_can_send_note_while_foreground_draws_lcd() -> Result<()> {
    let mut lab = NativeTerminal::power_on()?;
    lab.exchange(HELLO)?;
    let frame = present(1, true, [63; 12]);
    for chunk in frame[..1024].chunks(64) {
        lab.fragment(chunk)?;
    }
    let cpu = &mut lab.cpu;
    assert!(usb::out(cpu, &frame[1024..])?);
    usb::dispatch(cpu)?;
    cpu.emu_start(WAKE | 1, PARK, 0, 40_000)?;
    ensure!(
        (1..24).contains(&cpu.get_data().bus.transfers.len()),
        "Not drawing"
    );
    contacts(cpu, 0, true, true)?;
    interrupt::tick(cpu)?;
    assert_eq!(receive(cpu)?, [[9, 144, 36, 127]]);
    assert_eq!(usb::receive(cpu)?[3], 5);
    lab.render()?;
    assert_eq!(*lab.display().bytes(), [85; 1024]);
    lab.detach()?;
    lab.set_key(0, false, 0)?;
    assert_eq!(lab.midi_in()?, [[8, 128, 36, 0]]);
    Ok(())
}

#[test]
fn independent_lamps_preserve_order_and_respond_to_zero_velocity() -> Result<()> {
    let mut lab = NativeTerminal::power_on()?;
    lab.exchange(HELLO)?;
    lab.exchange(&present(1, true, [0; 12]))?;
    let frame = lab.display().clone();
    let colors = [1, 2, 4, 8, 16, 32, 63, 0, 0, 0, 31, 17];
    let notes = [40, 41, 42, 43, 36, 37, 38, 39];
    lab.midi_out(&std::array::from_fn::<_, 8, _>(|i| {
        [9, 153, notes[i], 2 * (i + 1) as u8]
    }))?;
    lab.exchange(&present(2, false, colors))?;
    let lights = lab.lights()?;
    assert_eq!(lab.display(), &frame);
    assert_eq!(
        &lights.colors()[24..28],
        &[Rgb(1, 2, 4), Rgb(8, 16, 32), Rgb(63, 0, 0), Rgb(0, 31, 17)]
    );
    for (i, pad) in lights.pads().iter().enumerate() {
        assert_eq!(*pad, Rgb(0, i as u8 + 1, i as u8 + 1));
    }
    lab.midi_out(&[
        [9, 144, 40, 10],
        [25, 153, 41, 127],
        [9, 153, 42, 255],
        [8, 153, 43, 127],
    ])?;
    send(&mut lab.cpu, &[9, 0x99, 40])?;
    assert_eq!(lab.lights()?, lights);
    lab.detach()?;
    assert_eq!(&lab.lights()?.colors()[24..28], &[Rgb(0, 0, 0); 4]);
    assert_eq!(lab.lights()?.pads(), lights.pads());
    lab.midi_out(&[[9, 153, 40, 0], [8, 137, 41, 64]])?;
    assert_eq!(&lab.lights()?.pads()[..2], &[Rgb(0, 0, 0); 2]);
    lab.bus_reset()?;
    assert_eq!(lab.lights()?, PanelLights::default());
    Ok(())
}

#[test]
fn queue_overflow_silences_and_recovers_after_release() -> Result<()> {
    let mut lab = NativeTerminal::power_on()?;
    for _ in 0..65 {
        lab.set_key(4, true, 0)?;
        lab.set_key(4, false, 0)?;
    }
    assert_eq!(lab.midi_in()?, [[9, 144, 40, 127]]);
    lab.tick()?;
    assert_eq!(lab.midi_in()?, [[11, 176, 123, 0]]);
    lab.set_key(4, true, 0)?;
    assert_eq!(lab.midi_in()?, [[9, 144, 40, 127]]);
    lab.set_key(4, false, 0)?;
    lab.bus_reset()?;
    assert!(lab.midi_in()?.is_empty());
    Ok(())
}

#[test]
fn invalid_contacts_and_held_keys_after_reset_do_not_retrigger() -> Result<()> {
    let mut lab = NativeTerminal::power_on()?;
    lab.connect()?;
    contacts(&mut lab.cpu, 1, false, true)?;
    lab.tick()?;
    contacts(&mut lab.cpu, 1, true, true)?;
    lab.tick()?;
    assert!(lab.midi_in()?.is_empty());
    lab.set_key(1, false, 0)?;
    lab.set_key(1, true, 2)?;
    assert_eq!(lab.midi_in()?, [[9, 144, 37, 123]]);
    lab.bus_reset()?;
    lab.advance_ms(3)?;
    assert!(lab.midi_in()?.is_empty());
    lab.set_key(1, false, 0)?;
    assert!(lab.midi_in()?.is_empty());
    lab.set_key(1, true, 2)?;
    assert_eq!(lab.midi_in()?, [[9, 144, 37, 123]]);
    Ok(())
}
