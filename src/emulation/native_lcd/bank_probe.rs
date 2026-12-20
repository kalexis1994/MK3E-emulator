//! Fixed EP0 snapshot using synthetic factory fields. No host device access.
use super::*;

#[derive(Clone, Copy)]
pub(super) struct Profile {
    kib: u16,
    sales: u8,
    dual: bool,
    swap: bool,
}

pub(super) const DEFAULT: Profile = Profile {
    kib: 256,
    sales: 1,
    dual: false,
    swap: false,
};

pub(super) fn seed(cpu: &mut Cpu<'_>, p: Profile) -> Result<()> {
    cpu.mem_map(FACTORY_INFORMATION_PAGE, 4096, Prot::READ)?;
    cpu.mem_map(0x4002_2000, 4096, Prot::READ)?;
    // Nonzero unrelated bits make an accidental raw word disclosure detectable.
    let factory = 0xfc55_aaaau32 | (u32::from(p.sales) << 24);
    let options = 0xffcf_aaaau32 | (u32::from(p.dual) << 21) | (u32::from(!p.swap) << 20);
    cpu.mem_write(0x1fff_7500, &factory.to_le_bytes())?;
    cpu.mem_write(0x1fff_75e0, &(0xdead_0000 | u32::from(p.kib)).to_le_bytes())?;
    cpu.mem_write(0x4002_2020, &options.to_le_bytes())?;
    Ok(())
}

// RM0444 §3.5.3. Normalized physical page ranges, including both endpoints.
// No register decoding, device access or option-byte changes.
#[derive(Clone, Copy)]
struct ProtectedArea {
    bank: usize,
    first: usize,
    last: usize,
}

fn coverage(
    areas: &[ProtectedArea],
    banks: usize,
    per_bank: usize,
    first_bank: usize,
    reserved: usize,
    stock_end: usize,
) -> Result<(usize, usize)> {
    ensure!(
        matches!(banks, 1 | 2)
            && (1..=banks).contains(&first_bank)
            && reserved > 0
            && reserved <= per_bank
            && reserved < stock_end
            && stock_end <= banks * per_bank,
        "Invalid bank geometry"
    );
    for a in areas {
        ensure!(
            (1..=banks).contains(&a.bank) && a.first <= a.last && a.last < per_bank,
            "Invalid normalized WRP area"
        );
    }
    let protected = |logical: &usize| {
        let bank = if *logical < per_bank {
            first_bank
        } else {
            3 - first_bank
        };
        let page = logical % per_bank;
        areas
            .iter()
            .any(|a| a.bank == bank && (a.first..=a.last).contains(&page))
    };
    Ok((
        (0..reserved).filter(protected).count(),
        (reserved..stock_end).filter(protected).count(),
    ))
}

fn protection_scenarios(
    banks: usize,
    per_bank: usize,
    first_bank: usize,
    start: usize,
    stock_end: usize,
) -> Result<Value> {
    ensure!(start >= 2, "Insufficient reserved pages for test");
    let assess =
        |areas: &[ProtectedArea]| coverage(areas, banks, per_bank, first_bank, start, stock_end);
    let full = ProtectedArea {
        bank: first_bank,
        first: 0,
        last: start - 1,
    };
    let covered = assess(&[full])?;
    let gap = assess(&[ProtectedArea {
        last: start - 2,
        ..full
    }])?;
    let overlap = assess(&[ProtectedArea {
        last: start,
        ..full
    }])?;
    ensure!(
        assess(&[])? == (0, 0)
            && covered == (start, 0)
            && gap == (start - 1, 0)
            && overlap == (start, 1),
        "WRP boundary mismatch"
    );
    let other = if banks == 2 {
        let wrong = assess(&[ProtectedArea {
            bank: 3 - first_bank,
            ..full
        }])?;
        ensure!(wrong.0 == 0, "Wrong physical bank covered prefix");
        Some(wrong.0)
    } else {
        None
    };
    Ok(json!({
        "scope":"hypothetical WRP coverage only, no real settings sampled",
        "prefix_physical_bank":first_bank,"prefix_pages":start,
        "covered_pages_in_full_case":covered.0,"covered_pages_with_last_page_missing":gap.0,
        "covered_pages_on_wrong_bank":other,"stock_pages_blocked_by_one_extra_page":overlap.1,
        "actual_prefix_protected":null
    }))
}

// RM0444 Table 12. Address windows are logical. Bank swap changes the
// physical bank selected by each window without changing application addresses.
fn layout(reply: &[u8], stock_len: usize) -> Result<Value> {
    ensure!(
        reply.len() == 16 && &reply[..4] == b"RF\x01B" && reply[10..] == [0; 6],
        "Bank reply format"
    );
    let kib = usize::from(u16::from_le_bytes([reply[4], reply[5]]));
    let count = usize::from(reply[9]);
    if count == 0 {
        return Ok(Value::Null);
    }
    ensure!(
        matches!(
            (kib, reply[6], reply[7], count),
            (256, 1, 0, 1) | (256, 1, 1, 2) | (512, 2, 0..=1, 2)
        ) && reply[8] <= 1,
        "Inconsistent bank geometry"
    );
    let page_size = 2048;
    let pages = kib * 1024 / page_size;
    let per_bank = pages / count;
    let swapped = count == 2 && reply[8] == 0;
    let physical =
        |page: usize| ((page / per_bank) ^ usize::from(swapped)) * per_bank + page % per_bank;
    let base = 0x0800_0000;
    let idx = |addr: u64| ((addr - base) / page_size as u64) as usize;
    let start = idx(APPLICATION_START);
    let storage = idx(FLASH_PAGES.end);
    let end = start + IMAGE.len().div_ceil(page_size);
    let stock_end = start + stock_len.div_ceil(page_size);
    ensure!(
        start < end && end <= storage && stock_end <= storage && storage < pages,
        "Page span out of bounds"
    );
    // Label every physical page, including the unused half of 512 KiB targets.
    let mut tags = vec![None; pages];
    for logical in 0..pages {
        ensure!(
            tags[physical(logical)].replace(logical).is_none(),
            "Aliased pages"
        );
    }
    let before = tags.clone();
    for logical in start..end {
        tags[physical(logical)] = None;
    }
    for (page, tag) in before.iter().enumerate() {
        let original = tag.context("Unmapped physical page")?;
        ensure!(
            tags[page].is_none() == (start..end).contains(&original),
            "Unexpected page change"
        );
    }
    let bank = |page| physical(page) / per_bank + 1;
    Ok(
        json!({"pages_per_bank":per_bank,"bank_swap":swapped,"native_first_bank":bank(start),
        "native_last_bank":bank(end-1),"stock_last_bank":bank(stock_end-1),
        "user_program_bank":bank(idx(USER_PROGRAM_STORAGE.start)),
        "protected_pages_unchanged":true,"untouched_pages":pages-(end-start),
        "write_protection_model":protection_scenarios(count,per_bank,bank(0),start,stock_end)?}),
    )
}

// Capture the display through the guest's SPI writes without a USB reset,
// address, configuration, or any dependence on the host callback.
fn local_page(cpu: &mut Cpu<'_>) -> Result<Framebuffer> {
    let logo = frame(&cpu.get_data().bus)?;
    cpu.get_data_mut().bus.transfers.clear();
    cpu.get_data_mut().buttons_low[1] = 1 << 9;
    for _ in 0..2 {
        interrupt::tick(cpu)?;
    }
    ensure!(
        cpu.get_data().bus.transfers.is_empty(),
        "Encoder debounce lost"
    );
    interrupt::tick(cpu)?;
    let page = decode_frame(&cpu.get_data().bus.transfers)?;
    ensure!(page != logo, "Bank screen missing");
    cpu.get_data_mut().bus.transfers.clear();
    interrupt::tick(cpu)?;
    ensure!(
        cpu.get_data().bus.transfers.is_empty(),
        "Held encoder caused repeated refresh"
    );
    cpu.get_data_mut().buttons_low[1] = 0;
    for _ in 0..3 {
        interrupt::tick(cpu)?;
    }
    ensure!(
        decode_frame(&cpu.get_data().bus.transfers)? == logo && cpu.get_data().irqs == 0,
        "Bank page needs USB or failed to restore the logo"
    );
    cpu.get_data_mut().bus.transfers.clear();
    Ok(page)
}

pub fn local_bank_previews(image: &ApplicationImage) -> Result<[Framebuffer; 2]> {
    let mut normal = boot(image.bytes(), 0xa5, 2, Fault::None)?;
    let mut timeout = boot(image.bytes(), 0xa5, 2, Fault::UsbClock)?;
    let pages = [local_page(&mut normal)?, local_page(&mut timeout)?];
    ensure!(pages[0] != pages[1], "Missing USB timeout indication");
    Ok(pages)
}

pub(super) fn check(reference: &[u8]) -> Result<Value> {
    let mut rows = Vec::new();
    let mut screens = Vec::new();
    for (p, banks) in [
        (DEFAULT, 1u8),
        (
            Profile {
                dual: true,
                ..DEFAULT
            },
            2,
        ),
        (
            Profile {
                dual: true,
                swap: true,
                ..DEFAULT
            },
            2,
        ),
        (
            Profile {
                kib: 512,
                sales: 2,
                ..DEFAULT
            },
            2,
        ),
        (
            Profile {
                kib: 512,
                sales: 2,
                swap: true,
                ..DEFAULT
            },
            2,
        ),
        (
            Profile {
                sales: 3,
                ..DEFAULT
            },
            0,
        ),
    ] {
        let mut cpu = boot_profile(IMAGE, reference, 0xa5, 2, Fault::None, p)?;
        let page = local_page(&mut cpu)?;
        ensure!(
            !screens.contains(&page),
            "Distinct memory profiles rendered identically"
        );
        screens.push(page);
        usb::enumerate(&mut cpu)?;
        let response = usb::transact(&mut cpu, BANKS, 8)?.context("Bank reply missing")?;
        let mut expected = [0; 16];
        expected[..4].copy_from_slice(b"RF\x01B");
        expected[4..6].copy_from_slice(&p.kib.to_le_bytes());
        expected[6..10].copy_from_slice(&[p.sales, p.dual.into(), (!p.swap).into(), banks]);
        ensure!(response == expected, "Incorrect masked bank snapshot");
        let label = usb::transact(&mut cpu, [128, 6, 3, 3, 9, 4, 255, 0], 8)?;
        let label = if cfg!(feature = "private-usb-test") {
            let bytes = label.context("Missing bank label")?;
            ensure!(
                bytes.len() >= 2
                    && bytes[0] as usize == bytes.len()
                    && bytes[1] == 3
                    && bytes.len() % 2 == 0,
                "Malformed configuration string"
            );
            let text = usb::string_value(&bytes)?;
            let expected = match banks {
                1 => format!("SMALL {} KiB single", p.kib),
                2 => format!(
                    "SMALL {} KiB dual {}",
                    p.kib,
                    if p.swap { "2-1" } else { "1-2" }
                ),
                _ => "SMALL geometry unknown".into(),
            };
            ensure!(text == expected, "Bank label disagrees with diagnostic");
            Some(text)
        } else {
            ensure!(label.is_none(), "Default image exposed a test descriptor");
            None
        };
        rows.push(
            json!({"synthetic_kib":p.kib,"sales_type":p.sales,"dual_option":p.dual,
            "private_configuration_string":label,
            "nswap_bit":!p.swap,"decoded_banks":if banks==0 {None} else {Some(banks)},
            "modeled_layout":layout(&response,reference.len())?}),
        );
    }
    Ok(
        json!({"source":"synthetic factory fields in Unicorn","physical_bank_mapping_known":false,
        "distinct_local_screens_before_usb":screens.len(),"profiles":rows}),
    )
}

#[test]
fn normalized_protection_matches_physical_pages_even_after_swap() -> Result<()> {
    let a = ProtectedArea {
        bank: 2,
        first: 0,
        last: 6,
    };
    let b = ProtectedArea {
        bank: 2,
        first: 7,
        last: 14,
    };
    let assess = |ranges: &[ProtectedArea]| coverage(ranges, 2, 64, 2, 15, 110);
    assert_eq!(assess(&[a, b])?, (15, 0));
    assert_eq!(assess(&[a, ProtectedArea { first: 6, ..b }])?, (15, 0));
    assert_eq!(assess(&[a, ProtectedArea { first: 8, ..b }])?, (14, 0));
    assert_eq!(
        assess(&[ProtectedArea {
            bank: 1,
            first: 0,
            last: 14
        }])?,
        (0, 15)
    );
    for area in [
        ProtectedArea { bank: 3, ..a },
        ProtectedArea { last: 64, ..b },
        ProtectedArea { first: 15, ..b },
    ] {
        assert!(assess(&[area]).is_err());
    }
    Ok(())
}

#[test]
fn malformed_bank_snapshot_cannot_select_a_layout() {
    for data in [
        &b"RF\x01B"[..],
        &b"RF\x01B\x00\x02\x02\x00\x01\x01\0\0\0\0\0\0"[..],
    ] {
        assert!(layout(data, 193_348).is_err());
    }
}

#[test]
fn bank_request_is_fixed_configured_and_frozen() -> Result<()> {
    let mut cpu = boot(IMAGE, 0x5a, 2, Fault::None)?;
    usb::reset(&mut cpu)?;
    ensure!(
        usb::transact(&mut cpu, BANKS, 8)?.is_none(),
        "Premature bank reply"
    );
    usb::enumerate(&mut cpu)?;
    let snapshot = usb::transact(&mut cpu, BANKS, 8)?.unwrap();
    cpu.mem_write(0x4002_2020, &[0; 4])?;
    for index in 0..8 {
        let mut invalid = BANKS;
        invalid[index] ^= 0x80;
        assert!(usb::transact(&mut cpu, invalid, 8)?.is_none());
    }
    assert_eq!(usb::transact(&mut cpu, BANKS, 8)?.unwrap(), snapshot);
    usb::reset(&mut cpu)?;
    assert!(usb::transact(&mut cpu, BANKS, 8)?.is_none());
    Ok(())
}
