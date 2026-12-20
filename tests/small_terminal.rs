use anyhow::Result;
use keylab61_lab::emulation::{CustomFirmware, PanelButton::*};

fn packet(kind: u8, body: &[u8]) -> Vec<u8> {
    let mut packet = vec![b'R', b'F', 1, kind];
    packet.extend((body.len() as u16).to_le_bytes());
    packet.extend(body);
    packet
}

fn frame(sequence: u32, mask: u8, fill: u8) -> Vec<u8> {
    let mut body = sequence.to_le_bytes().to_vec();
    body.push(mask);
    body.extend([5, 10, 15].repeat(4));
    body.extend(vec![fill; mask.count_ones() as usize * 128]);
    packet(3, &body)
}

#[test]
fn lcd_commits_complete_frames_and_uses_native_waiting_screen_on_disconnect() -> Result<()> {
    let mut guest = CustomFirmware::power_on()?;
    assert_eq!(guest.frame_number(), 1);
    let logo = guest.display().clone();
    assert_ne!(*logo.bytes(), [0; 1024]);
    guest.input([Encoder], 3)?;
    assert_eq!(guest.display(), &logo);
    assert_eq!(
        guest.exchange(&packet(1, &[]))?,
        packet(2, &[128, 64, 1, 4, 1, 30])
    );
    assert_eq!(
        guest.exchange(&frame(1, 255, 0xa5))?,
        packet(5, &[1, 0, 0, 0])
    );
    assert!(guest.linked());
    assert_eq!(*guest.display().bytes(), [0xa5; 1024]);
    assert_eq!(guest.lights().button(Soft3).unwrap().1, 10);
    guest.exchange(&frame(2, 0x81, 0x1e))?;
    for (page, bytes) in guest.display().bytes().chunks_exact(128).enumerate() {
        assert_eq!(
            bytes,
            &[if page == 0 || page == 7 { 0x1e } else { 0xa5 }; 128]
        );
    }
    guest.input([Soft1], 0)?;
    guest.detach()?;
    assert!(!guest.linked());
    assert_eq!(guest.display(), &logo);
    assert_eq!(guest.lights().button(Soft3).unwrap().1, 0);
    guest.exchange(&packet(1, &[]))?;
    assert_eq!(
        guest.exchange(&frame(1, 255, 0x01))?,
        packet(5, &[1, 0, 0, 0])
    );
    Ok(())
}

#[test]
fn guest_distinguishes_encoder_soft_keys_taps_and_holds_without_repeats() -> Result<()> {
    let mut guest = CustomFirmware::power_on()?;
    guest.exchange(&packet(1, &[]))?;
    guest.exchange(&frame(1, 255, 0))?;
    guest.input([Soft4], 0)?;
    guest.input([Encoder], 0)?;
    guest.input([], -2)?;
    guest.scan([Soft2], 0, 100)?;
    guest.scan([Soft2], 0, 750)?;
    guest.scan([Soft2], 0, 1200)?;
    guest.scan([], 0, 1300)?;
    let poll = packet(4, &[]);
    assert_eq!(
        guest.exchange(&poll)?,
        packet(5, &[1, 0, 0, 0, 4, 9, 10, 10, 6])
    );
    assert_eq!(guest.exchange(&poll)?, packet(5, &[1, 0, 0, 0]));
    Ok(())
}

#[test]
fn invalid_or_missing_pages_sequences_and_protocol_versions_abort_cleanly() -> Result<()> {
    let mut guest = CustomFirmware::power_on()?;
    let logo = guest.display().clone();
    let mut bad_rgb = frame(1, 255, 0x11);
    bad_rgb[11] = 64;
    for invalid in [
        bad_rgb,
        frame(1, 1, 0),
        frame(2, 255, 0),
        packet(3, &[1, 0, 0, 0, 255]),
        packet(4, &[]),
        b"RF\x02\x01\x00\x00".to_vec(),
    ] {
        guest.exchange(&packet(1, &[]))?;
        assert_eq!(guest.exchange(&invalid)?, packet(255, &[]));
        assert_eq!(guest.display(), &logo);
    }
    guest.exchange(&packet(1, &[]))?;
    guest.exchange(&frame(1, 255, 0x28))?;
    assert_eq!(guest.exchange(&frame(1, 255, 0x36))?, packet(255, &[]));
    assert_eq!(guest.display(), &logo);
    Ok(())
}

#[test]
fn held_keys_cannot_leak_into_a_new_session_and_overflow_never_replays() -> Result<()> {
    let mut guest = CustomFirmware::power_on()?;
    guest.scan([Soft3, Encoder], 0, 10)?;
    guest.exchange(&packet(1, &[]))?;
    guest.exchange(&frame(1, 255, 0x40))?;
    guest.scan([Soft3, Encoder], 0, 700)?;
    guest.scan([], 0, 720)?;
    assert_eq!(guest.exchange(&packet(4, &[]))?, packet(5, &[1, 0, 0, 0]));
    guest.input([], 33)?;
    assert_eq!(guest.exchange(&packet(4, &[]))?, packet(255, &[]));
    assert!(!guest.linked());
    Ok(())
}

#[test]
fn virtual_cable_buffers_fragmented_frames_and_expires_a_silent_peer() -> Result<()> {
    use keylab61_lab::emulation::VirtualCable;
    use std::{
        io::{Read, Write},
        net::{Ipv4Addr, TcpStream},
        time::{Duration, Instant},
    };
    let mut cable = VirtualCable::bind(0)?;
    let mut guest = CustomFirmware::power_on()?;
    let logo = guest.display().clone();
    let mut peer = TcpStream::connect((Ipv4Addr::LOCALHOST, cable.port()?))?;
    peer.set_nodelay(true)?;
    peer.set_read_timeout(Some(Duration::from_secs(1)))?;
    for fragment in packet(1, &[]).chunks(2) {
        peer.write_all(fragment)?;
        cable.poll(&mut guest)?;
    }
    let mut response = [0; 12];
    let deadline = Instant::now() + Duration::from_secs(2);
    peer.set_nonblocking(true)?;
    let mut received = 0;
    while received < response.len() {
        assert!(Instant::now() < deadline);
        cable.poll(&mut guest)?;
        match peer.read(&mut response[received..]) {
            Ok(n) => received += n,
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::yield_now()
            }
            Err(error) => return Err(error.into()),
        }
    }
    assert_eq!(response[..], packet(2, &[128, 64, 1, 4, 1, 30]));
    peer.set_nonblocking(false)?;
    let full = frame(1, 255, 0x5A);
    peer.write_all(&full[..900])?;
    cable.poll(&mut guest)?;
    assert_eq!(guest.display(), &logo);
    peer.write_all(&full[900..])?;
    while !guest.linked() {
        assert!(Instant::now() < deadline);
        cable.poll(&mut guest)?;
    }
    peer.write_all(&[b'R', b'F', 1])?;
    cable.poll(&mut guest)?;
    std::thread::sleep(Duration::from_millis(2050));
    cable.poll(&mut guest)?;
    assert_eq!(guest.display(), &logo);
    assert!(!guest.linked());
    Ok(())
}
