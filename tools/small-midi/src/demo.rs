use super::*;

// A generated PC frame with a moving peak and a visible commit number.
pub fn screen(step: u8) -> [u8; 1024] {
    let mut lcd = lcd::Lcd::new();
    lcd.invert(0, 0, 128, 12);
    lcd.text(4, 2, b"RACKFORGE", 1);
    lcd.text(94, 2, b"SMALL", 1);
    lcd.text(5, 20, b"LINK", 2);
    lcd.text(5, 38, b"ONLINE", 1);
    for x in 0..13 {
        let h = 4 + ((x * 17 + step as usize * 7) % 24);
        for y in (0..h).step_by(3) {
            lcd.invert(60 + x * 5, 43 - y, 3, 2);
        }
    }
    lcd.invert(4, 50, 120, 1);
    lcd.text(4, 55, b"USB MIDI", 1);
    lcd.text(77, 55, b"FRAME", 1);
    lcd.text(112, 55, &[b'0' + step / 10, b'0' + step % 10], 1);
    lcd.bytes
}
pub fn run(device: &mut Device) -> Result<()> {
    device.request(HELLO)?;
    println!("SMALL ready, 128 x 64, physical panel = {}", device.panel);
    for i in 1..=24 {
        let mut packet = b"RF\x01\x03\x11\x04\0\0\0\0\xff".to_vec();
        packet[6] = i;
        packet.extend([0; 12]);
        packet.extend(screen(i));
        device.request(&packet)?;
        println!("Frame {i} acknowledged");
        std::thread::sleep(Duration::from_millis(400));
    }
    ensure!(
        device.request(POLL)?[6..10] == 24u32.to_le_bytes(),
        "Lost last frame"
    );
    Ok(())
}
