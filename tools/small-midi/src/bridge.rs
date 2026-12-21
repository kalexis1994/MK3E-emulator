//! Expose a local SMALL v1 terminal with virtual controls and a physical display.
use super::*;
use std::{
    io::{self, Read, Write},
    net::{TcpListener, TcpStream},
};

pub(super) fn session(
    mut peer: TcpStream,
    device: &mut Device,
    events: &mpsc::Receiver<u8>,
    mut committed: impl FnMut(&[u8]) -> Result<bool>,
) -> Result<()> {
    peer.set_nodelay(true)?;
    peer.set_read_timeout(Some(Duration::from_secs(1)))?;
    peer.set_write_timeout(Some(Duration::from_secs(1)))?;
    while events.try_recv().is_ok() {}
    let mut linked = false;
    let mut lights = [0; 12];
    loop {
        let mut packet = vec![0; 6];
        peer.read_exact(&mut packet)?;
        let size = u16::from_le_bytes([packet[4], packet[5]]) as usize;
        ensure!(
            size <= wire::MAX_PACKET - 6 && linked != (packet == HELLO),
            "Unexpected handshake or packet length"
        );
        packet.resize(6 + size, 0);
        peer.read_exact(&mut packet[6..])?;
        let mut reply = device.request(&packet)?;
        let mut finish = false;
        if !linked {
            // Desktop requires four keys and an encoder. The console supplies them.
            reply[9..11].copy_from_slice(&[4, 1]);
            linked = true;
        } else {
            if packet[3] == 3 {
                finish = committed(&packet)?;
            }
            if size >= 17 && lights != packet[11..23] {
                lights.copy_from_slice(&packet[11..23]);
                println!("Virtual key RGB {lights:?}");
            }
            reply.extend(events.try_iter().take(32));
            reply[4] = (reply.len() - 6) as u8;
        }
        peer.write_all(&reply)?;
        if finish {
            return Ok(());
        }
    }
}

pub fn run(device: &mut Device) -> Result<()> {
    let listener = TcpListener::bind(("127.0.0.1", 47861))?;
    let (send, events) = mpsc::sync_channel(32);
    println!(
        "Ready for Link KeyLab. Enter 1-4 for taps, 5-8 for holds, p for press, < or > to turn."
    );
    std::thread::spawn(move || {
        for byte in io::stdin().lock().bytes().map_while(Result::ok) {
            let code = match byte {
                b'1'..=b'8' => byte - b'0',
                b'p' => 9,
                b'<' => 10,
                b'>' => 11,
                _ => continue,
            };
            if send.send(code).is_err() {
                break;
            }
        }
    });
    for peer in listener.incoming() {
        if let Err(error) = session(peer?, device, &events, |_| Ok(false)) {
            eprintln!("Session ended: {error}");
        }
    }
    Ok(())
}
