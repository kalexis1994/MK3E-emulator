use super::*;

#[test]
fn member_fields_round_trip_without_filling_unknown_bytes() {
    let mut data = vec![0; HEADER_SIZE + APPLICATION_SIZE];
    data[..4].copy_from_slice(&[0x75, 0x1c, 0x8c, 0x02]);
    data[6..10].copy_from_slice(&(APPLICATION_SIZE as u32).to_le_bytes());
    data[10..12].copy_from_slice(&[0x12, 0x34]);
    data[12..16].copy_from_slice(&(APPLICATION_START as u32).to_le_bytes());
    data[16..20].copy_from_slice(&0x0803_fff7u32.to_le_bytes());
    data[63] = 0xaa;
    let header = header::Header::parse(&data).unwrap();
    assert_eq!(header.product, 652);
    assert_eq!(header.field_0a, 0x3412);
    assert_eq!(header.encode(), data[..HEADER_SIZE]);
    for index in [6, 12, 16, 25] {
        data[index] ^= 1;
        assert!(header::Header::parse(&data).is_err());
        data[index] ^= 1;
    }
    assert!(header::Header::parse(&data[..63]).is_err());
    assert!(header::Header::parse(&data[1..]).is_err());
}

#[test]
fn a_valid_reset_address_does_not_supply_exception_handlers() {
    let mut reference = [0u8; 256];
    let handler = (APPLICATION_START as u32 + 193).to_le_bytes();
    for i in 1..=3 {
        reference[4 * i..4 * i + 4].copy_from_slice(&handler);
    }
    let mut candidate = reference;
    candidate[8..12].copy_from_slice(&[0x80, 0xb5, 0, 0xaf]);
    candidate[12..16].fill(0);
    candidate[16..20].copy_from_slice(&handler);
    let report = startup::compare(&candidate, &reference).unwrap();
    assert_eq!(report["reset_in_image_and_thumb"], true);
    assert_eq!(
        report["vector_slots_incompatible_with_reference_layout"],
        json!([2, 3, 4])
    );
    assert!(startup::compare(&candidate[..8], &reference).is_err());
}
