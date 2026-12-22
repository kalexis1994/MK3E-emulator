//! Adapt Desktop's ordered stream to the dedicated physical MIDI panel.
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
    let mut profile = mapping::Profile::new()?;
    let mut route = frame_route::FrameRoute::default();
    let mut surface = surface::LiveSurface::default();
    let mut controls = performance::LiveControls::default();
    let mut display = display_transfer::DisplayTransfer::default();
    let mut offer_controls = false;
    let scripted = std::env::var("RF_SMALL_GALLERY").as_deref() == Ok("1");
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
        let mut reply;
        let mut finish = false;
        if !linked {
            reply = device.request(&packet)?;
            if !device.panel {
                // Keep the display-only 0.0.9 profile usable with the console.
                reply[9..11].copy_from_slice(&[4, 1]);
                println!("Display only. Using console controls.");
            } else {
                println!("Physical panel linked.");
            }
            offer_controls = device.controls
                && !scripted
                && std::env::var("RF_SMALL_CONTROLS").as_deref() == Ok("1");
            if offer_controls {
                // This extension is local. The USB protocol stays unchanged.
                reply[4] += 1;
                reply.push(1);
            }
            linked = true;
        } else if offer_controls && packet == b"RF\x01\x40\0\0" {
            reply = controls.poll(device)?;
        } else {
            if device.panel && !scripted {
                let old = profile.active.settings;
                profile.reload(device)?;
                let new = profile.active.settings;
                if (old.hold_ms, old.transitions, old.reverse)
                    != (new.hold_ms, new.transitions, new.reverse)
                {
                    surface.reset_bindings();
                }
            }
            let request = route.forward(&packet, &profile.active, device.sequence)?;
            reply = display.exchange(device, &request, controls.armed())?;
            reply[6..10].copy_from_slice(&route.desktop_sequence.to_le_bytes());
            if packet[3] == 3 {
                finish = committed(&packet)?;
                if !device.panel {
                    println!("Virtual key RGB {:?}", &request[11..23]);
                }
            }
            if scripted {
                reply.truncate(10);
            }
            for event in &mut reply[10..] {
                *event = profile.active.event(*event);
            }
            if device.surface && !scripted {
                surface.sync(device, &mut reply, route.soft_key_colors())?;
            }
            if !scripted && reply.len() > 10 {
                println!("Panel input {:?}", &reply[10..]);
            }
            reply.extend(events.try_iter().take(42 - reply.len()));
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
    let trace_frames = std::env::var("RF_SMALL_TRACE").as_deref() == Ok("1");
    let (send, events) = mpsc::sync_channel(32);
    println!(
        "Ready for Link KeyLab. Edit panel.txt for live tuning. Console fallback: 1-4 tap, 5-8 hold, p push, < or > turn."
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
        let confirmed = |frame: &[u8]| -> Result<bool> {
            if trace_frames {
                let sequence = u32::from_le_bytes(frame[6..10].try_into()?);
                println!(
                    "Desktop frame {sequence} acknowledged, page mask {:02x}",
                    frame[10]
                );
            }
            Ok(false)
        };
        if let Err(error) = session(peer?, device, &events, confirmed) {
            eprintln!("Session ended: {error}");
        }
    }
    Ok(())
}
