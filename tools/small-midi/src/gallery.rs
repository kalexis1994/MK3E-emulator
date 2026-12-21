//! Opt-in peer for Desktop's small_arm_roundtrip. No window or live audio session.
use super::*;
use std::{
    io::{self, Write},
    net::{TcpListener, TcpStream},
    path::Path,
    time::Instant,
};

fn connect(listener: &TcpListener) -> Result<TcpStream> {
    let deadline = Instant::now() + Duration::from_secs(8);
    loop {
        match listener.accept() {
            Ok((peer, _)) => {
                peer.set_nonblocking(false)?;
                return Ok(peer);
            }
            Err(e) if e.kind() == io::ErrorKind::WouldBlock && Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(5));
            }
            Err(e) => return Err(e.into()),
        }
    }
}

fn apply(display: &mut [u8; 1024], packet: &[u8]) -> Result<()> {
    let mask = packet[10];
    ensure!(
        packet.len() == 23 + 128 * mask.count_ones() as usize,
        "Invalid page mask"
    );
    let mut pages = packet[23..].chunks_exact(128);
    for (i, page) in display.chunks_exact_mut(128).enumerate() {
        if mask & (1 << i) != 0 {
            page.copy_from_slice(pages.next().context("Missing page")?);
        }
    }
    Ok(())
}

pub fn run(device: &mut Device, directory: &Path) -> Result<()> {
    ensure!(
        directory
            .parent()
            .context("Missing parent")?
            .canonicalize()?
            == std::env::temp_dir().canonicalize()?
            && directory
                .file_name()
                .and_then(|s| s.to_str())
                .and_then(|s| s.strip_prefix("rackforge-small-arm-"))
                .is_some_and(|p| p.parse::<u32>().is_ok()),
        "Expected Desktop test directory"
    );
    std::fs::create_dir(directory)?;
    let listener = TcpListener::bind(("127.0.0.1", 0))?;
    listener.set_nonblocking(true)?;
    println!("{}", listener.local_addr()?.port());
    io::stdout().flush()?;
    let (sender, events) = mpsc::sync_channel(32);
    let mut index = 0;
    let mut display = [0; 1024];
    let first = bridge::session(connect(&listener)?, device, &events, |packet| {
        ensure!(index > 0 || packet[10] == 255, "Missing full initial frame");
        apply(&mut display, packet)?;
        if index < 10 {
            std::fs::write(directory.join(format!("frame-{index}.raw")), display)?;
        }
        let turns: &[u8] = match index {
            0 | 5 => &[4],
            1 => &[10; 7],
            2 | 3 => &[9],
            4 => &[11; 2],
            6..=8 => &[3],
            _ => &[],
        };
        for &code in turns {
            sender.try_send(code)?;
        }
        index += 1;
        Ok(false)
    });
    let closed = first.err().and_then(|e| e.downcast::<io::Error>().ok());
    ensure!(
        index >= 10
            && closed.is_some_and(|e| matches!(
                e.kind(),
                io::ErrorKind::UnexpectedEof
                    | io::ErrorKind::ConnectionReset
                    | io::ErrorKind::ConnectionAborted
                    | io::ErrorKind::BrokenPipe
            )),
        "Gallery stopped after {index} updates"
    );
    bridge::session(connect(&listener)?, device, &events, |packet| {
        ensure!(packet[10] == 255, "Expected full refresh");
        apply(&mut display, packet)?;
        std::fs::write(directory.join("resumed.raw"), display)?;
        Ok(true)
    })?;
    println!(
        "Physical MIDI display acknowledged {index} gallery updates and one full refresh after reconnection."
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn partial_pages_keep_the_last_acknowledged_pixels() -> Result<()> {
        let mut display = [49; 1024];
        let mut packet = vec![0; 23];
        packet[10] = 0x81;
        packet.extend([17; 128]);
        assert!(apply(&mut display, &packet).is_err());
        packet.extend([34; 128]);
        apply(&mut display, &packet)?;
        assert_eq!(display[..128], [17; 128]);
        assert_eq!(display[128..896], [49; 768]);
        assert_eq!(display[896..], [34; 128]);
        Ok(())
    }
}
