//! Finite physical test. Only the four RGB soft keys and display are driven.
use super::*;
use std::time::Instant;

const LABELS: [&[u8]; 12] = [
    b"READY", b"KEY 1", b"KEY 2", b"KEY 3", b"KEY 4", b"HOLD 1", b"HOLD 2", b"HOLD 3", b"HOLD 4",
    b"PUSH", b"LEFT", b"RIGHT",
];
const COLORS: [u8; 12] = [40, 0, 0, 0, 40, 0, 0, 0, 40, 32, 0, 32];

fn display(code: u8, position: i32) -> [u8; 1024] {
    let mut screen = lcd::Lcd::new();
    screen.invert(0, 0, 128, 11);
    screen.text(4, 2, b"RACKFORGE", 1);
    screen.text(93, 2, b"PANEL", 1);
    let text = LABELS[code as usize];
    screen.text(65 - text.len() * 6, 17, text, 2);
    screen.text(4, 37, b"DIAL", 1);
    for tick in 0..=24 {
        let height = if tick == 12 {
            7
        } else if tick % 4 == 0 {
            5
        } else {
            3
        };
        screen.invert(31 + tick * 3, 44 - height, 1, height);
    }
    screen.invert((67 + position.clamp(-12, 12) * 3) as usize - 1, 35, 3, 2);
    screen.text(
        104,
        37,
        format!("{:+04}", position.clamp(-999, 999)).as_bytes(),
        1,
    );
    for i in 0..4 {
        let x = i * 32 + 1;
        let active = code == i as u8 + 1 || code == i as u8 + 5;
        if active {
            screen.invert(x, 51, 30, 13);
        } else {
            screen.invert(x, 51, 30, 1);
        }
        screen.text(x + 12, 55, &[b'1' + i as u8], 1);
    }
    screen.bytes
}

pub fn run(device: &mut Device) -> Result<()> {
    device.request(HELLO)?;
    ensure!(device.panel, "Requires physical panel capabilities");
    device.request(
        &PanelSettings {
            brightness: 45,
            ..Default::default()
        }
        .packet(),
    )?;
    let (mut code, mut position) = (0, 0);
    let start = Instant::now();
    let mut repaint = true;
    println!("Panel connected. Red, green, blue, purple. Listening for 120 seconds.");
    while start.elapsed() < Duration::from_secs(120) {
        let response = if repaint {
            repaint = false;
            let mut packet = b"RF\x01\x03\x11\x04".to_vec();
            packet.extend((device.sequence + 1).to_le_bytes());
            packet.push(255);
            packet.extend(COLORS);
            packet.extend(display(code, position));
            device.request(&packet)?
        } else {
            device.request(POLL)?
        };
        for &event in &response[10..] {
            code = event;
            position += match event {
                10 => -1,
                11 => 1,
                _ => 0,
            };
            println!(
                "{} ms  {}  dial {position}",
                start.elapsed().as_millis(),
                std::str::from_utf8(LABELS[event as usize])?
            );
            repaint = true;
        }
        if std::env::var_os("RF_PANEL_STOP_FILE")
            .is_some_and(|path| std::path::Path::new(&path).exists())
        {
            break;
        }
        std::thread::sleep(Duration::from_millis(67));
    }
    device.request(HELLO)?;
    println!("Panel released.");
    Ok(())
}
