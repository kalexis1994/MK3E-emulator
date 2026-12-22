use crate::{packed_frame::decode_packet, wire};

fn compare(raw: &[u8], capacity: usize) {
    let mut expected = [0u8; wire::MAX_PACKET];
    let mut actual = [0u8; wire::MAX_PACKET];
    let n = wire::decode(raw, &mut expected[..capacity]);
    assert_eq!(decode_packet(raw, &mut actual[..capacity]), n);
    if let Some(len) = n {
        assert_eq!(actual[..len], expected[..len]);
    }
}

#[test]
fn optimized_decoder_matches_reference_at_all_group_boundaries() {
    for length in 6..=wire::MAX_PACKET {
        let mut packet: Vec<_> = (0..length).map(|i| (i * 73 + length) as u8).collect();
        packet[..4].copy_from_slice(b"RF\x01\x03");
        packet[4..6].copy_from_slice(&((length - 6) as u16).to_le_bytes());
        let mut raw = [0; wire::MAX_SYSEX];
        let n = wire::encode(&packet, &mut raw).unwrap();
        compare(&raw[..n], length);
        compare(&raw[..n], length - 1);
        raw[n - 2] ^= 1;
        compare(&raw[..n], length);
    }
}

#[test]
fn high_bits_truncations_and_noncanonical_tails_fail_closed() {
    let mut frame = [0x81; wire::MAX_PACKET];
    frame[..6].copy_from_slice(b"RF\x01\x03\x11\x04");
    let mut raw = [0; wire::MAX_SYSEX];
    let n = wire::encode(&frame, &mut raw).unwrap();
    for i in 0..n {
        compare(&raw[..i], frame.len());
        raw[i] ^= 128;
        compare(&raw, frame.len());
        raw[i] ^= 128;
    }
    raw[n - 7] |= 64;
    raw[n - 2] ^= 64;
    compare(&raw, frame.len());
    assert_eq!(decode_packet(&raw, &mut frame), None);
}
