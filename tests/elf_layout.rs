#[path = "../firmware/build_support/elf.rs"]
mod elf;

const ARM: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/native-firmware.elf"));
const FLAT: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/native-firmware.bin"));

fn headers() -> usize {
    u32::from_le_bytes(ARM[28..32].try_into().unwrap()) as usize
}

#[test]
fn linked_images_match_extracted_bytes() {
    assert_eq!(elf::verify(ARM, FLAT), Ok(3));
    assert_eq!(
        elf::verify(
            include_bytes!(concat!(env!("OUT_DIR"), "/startup-probe.elf")),
            include_bytes!(concat!(env!("OUT_DIR"), "/startup-probe.bin"))
        ),
        Ok(3)
    );
}

#[test]
fn loadable_headers_below_the_application_fail_even_if_flat_is_unchanged() {
    let mut old = ARM.to_vec();
    let ph = headers();
    // Simulate a read-only PT_LOAD of the ELF headers in the reserved prefix.
    for (i, w) in [1u32, 0, 0x08000000, 0x08000000, 276, 276, 4, 0x10000]
        .iter()
        .enumerate()
    {
        old[ph + i * 4..ph + i * 4 + 4].copy_from_slice(&w.to_le_bytes());
    }
    assert_eq!(
        elf::verify(&old, FLAT),
        Err("Load outside contiguous application image")
    );
}

#[test]
fn reject_aliases_header_bytes_and_bad_ram_initializers() {
    for (field, value) in [
        (28, u32::MAX),
        (24, 0x0800_7801),
        (headers() + 4, 0),
        (headers() + 12, 0x0800_77fc),
        (headers() + 32 + 24, 7),
        (headers() + 64 + 12, 0x0803_7000),
        (headers() + 64 + 8, 0x2000_0000),
        (headers() + 96 + 12, 0x0800_0000),
        (headers() + 96 + 20, u32::MAX),
    ] {
        let mut damaged = ARM.to_vec();
        damaged[field..field + 4].copy_from_slice(&value.to_le_bytes());
        assert!(elf::verify(&damaged, FLAT).is_err(), "field {field}");
    }
    let mut mismatch = FLAT.to_vec();
    *mismatch.last_mut().unwrap() ^= 1;
    assert!(elf::verify(ARM, &mismatch).is_err());
    assert!(elf::verify(&ARM[..50], FLAT).is_err());
    assert!(elf::verify(ARM, &FLAT[..100]).is_err());
}
