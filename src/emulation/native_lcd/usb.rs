//! Host-side control and bulk tokens on the simulated USB controller.
use super::*;
mod port_marker;

const USB: u64 = 0x4000_5c00;
const ISTR: u64 = USB + 0x44;
const PMA: u64 = 0x4000_9800;
const RESET: u32 = 0x400;
const TRANSFER: u32 = 0x8000;
const SETUP: u32 = 0x800;
const ACK_TX: u32 = 0x80;
const PRIVATE_TEST: bool = cfg!(feature = "private-usb-test");

pub(super) fn install(cpu: &mut Cpu<'static>) -> Result<()> {
    cpu.mem_map(0x4000_6000, 4096, Prot::READ | Prot::WRITE)?;
    for address in [USB, PMA] {
        cpu.mem_map(address & !4095, 4096, Prot::READ | Prot::WRITE)?;
    }
    cpu.add_mem_hook(
        HookType::MEM_WRITE,
        USB + 0x40,
        ISTR,
        |cpu, _, addr, width, value| {
            if cpu.get_data().usb_start.len() < 4 {
                if width != 4 {
                    cpu.get_data_mut().error = Some("Unexpected USB access width".into());
                }
                let pc = cpu.reg_read(RegisterARM::PC).unwrap_or_default();
                cpu.get_data_mut().usb_start.push((addr, value as u32, pc));
            }
            true
        },
    )?;
    cpu.add_mem_hook(
        HookType::MEM_READ | HookType::MEM_WRITE,
        USB + 4,
        USB + 11,
        |cpu, kind, addr, width, value| {
            let old = if addr == USB + 4 {
                cpu.get_data().ep1
            } else {
                cpu.get_data().ep2
            };
            let data = value as u32;
            if addr % 4 != 0 || width != 4 {
                cpu.get_data_mut().error = Some("Bad USB endpoint register width".into());
            } else if kind == MemType::READ {
                if cpu.mem_write(addr, &old.to_le_bytes()).is_err() {
                    return false;
                }
            } else {
                let value = ((old ^ data) & 0x7070) | (data & 0x70f) | (old & data & 0x8080);
                if addr == USB + 4 {
                    cpu.get_data_mut().ep1 = value;
                } else {
                    cpu.get_data_mut().ep2 = value;
                }
            }
            true
        },
    )?;
    Ok(())
}

pub(super) fn seed_handoff(cpu: &mut Cpu<'_>) -> Result<()> {
    // Synthetic warm entry from a live EP0. No claim about loader register values.
    for (offset, value) in [
        (0, 0x3220u32),
        (0x40, 0x8400),
        (0x44, 0x8000),
        (0x4c, 0xa5),
        (0x58, 0x8000),
    ] {
        cpu.mem_write(USB + offset, &value.to_le_bytes())?;
    }
    cpu.mem_write(RCC + 0x3c, &0x2000u32.to_le_bytes())?;
    // A peripheral reset cannot be assumed to clear shared packet memory.
    cpu.mem_write(PMA, &[0xa5; 448])?;
    cpu.get_data_mut().ep1 = 0xb0b1;
    cpu.get_data_mut().ep2 = 0xb0b2;
    Ok(())
}

pub(super) fn peripheral_reset(cpu: &mut Cpu<'_>, value: u32) -> Result<()> {
    ensure!(
        cpu.reg_read(RegisterARM::PRIMASK)? == 1,
        "USB reset outside masked startup"
    );
    if value & 0x2000 != 0 {
        // Model only the registers observed at handoff. The PMA is separate.
        for offset in [0, 4, 8, 0x40, 0x44, 0x4c, 0x58] {
            cpu.mem_write(USB + offset, &[0; 4])?;
        }
        cpu.get_data_mut().ep1 = 0;
        cpu.get_data_mut().ep2 = 0;
    } else {
        ensure!(
            word(cpu, RCC + 0x2c)? & 0x2000 != 0
                && word(cpu, RCC + 0x3c)? & 0x2000 != 0
                && word(cpu, RCC + 0x58)? & 0x3000 == 0
                && word(cpu, RCC)? & 0xc00000 == 0xc00000,
            "USB released before clock selection"
        );
    }
    Ok(())
}

// Invoke the compiled driver as a local function on an isolated CPU. This is
// independent of the normal startup policy and never contacts a Windows hub.
fn pullup(cpu: &mut Cpu<'_>, enable: bool) -> Result<bool> {
    let context = cpu.context_init()?;
    cpu.reg_write(RegisterARM::R0, u64::from(enable))?;
    cpu.reg_write(RegisterARM::LR, CALL_RETURN_SENTINEL | 1)?;
    cpu.emu_start(USB_PULLUP | 1, CALL_RETURN_SENTINEL, 500_000, 512)?;
    ensure!(
        cpu.reg_read(RegisterARM::PC)? == CALL_RETURN_SENTINEL,
        "PHY call failed"
    );
    let ok = cpu.reg_read(RegisterARM::R0)? == 1;
    cpu.context_restore(&context)?;
    Ok(ok)
}

pub(super) fn probe_attachment(reference: &[u8]) -> Result<Value> {
    let mut cpu = boot(reference, 0x5a, 2, Fault::None)?;
    let startup_attached = word(&cpu, USB + 0x58)? & 0x8000 != 0;
    ensure!(
        startup_attached == PRIVATE_TEST,
        "Unexpected USB attachment at boot"
    );
    let marker = port_marker::simulate(&mut cpu)?;
    ensure!(
        pullup(&mut cpu, true)? && word(&cpu, USB + 0x58)? == 0x8000,
        "D+ attach failed"
    );
    reset(&mut cpu)?;
    // A host can reset the bus again after the first short device descriptor.
    expect(
        &mut cpu,
        [128, 6, 0, 1, 0, 0, 8, 0],
        &[18, 1, 0, 2, 0, 0, 0, 64],
    )?;
    enumerate(&mut cpu)?;
    let snapshot = transact(&mut cpu, BANKS, 8)?.context("No EP0 reply after attach")?;
    ensure!(
        &snapshot[..4] == b"RF\x01B" && word(&cpu, USB + 0x58)? == 0x8000,
        "USB session lost"
    );
    ensure!(
        pullup(&mut cpu, false)? && word(&cpu, USB + 0x58)? == 0,
        "D+ detach failed"
    );
    let mut faulted = boot(reference, 0xa5, 0, Fault::UsbClock)?;
    ensure!(
        !pullup(&mut faulted, true)? && word(&faulted, USB + 0x58)? == 0,
        "D+ without USB clock"
    );
    Ok(
        json!({"scope":"isolated ARM driver in Unicorn","pullup_cycle":true, "port_marker":marker,
        "clock_timeout_rejected":true,"enumerated_after_second_reset":true,
        "normal_startup_attaches":startup_attached,"physical_enumeration_verified":false}),
    )
}

pub(super) fn check_handoff(cpu: &mut Cpu<'_>) -> Result<()> {
    let timeout = cpu.get_data().usb_timeout_expected;
    let start = &cpu.get_data().usb_start;
    if timeout {
        ensure!(start.is_empty(), "Core started without HSI48");
    } else {
        ensure!(
            start.iter().map(|&(a, v, _)| (a, v)).eq([
                (USB + 64, 1),
                (USB + 64, 0),
                (ISTR, 0),
                (USB + 64, 0x8400)
            ]),
            "USB transceiver startup order mismatch"
        );
        let first = start[0].2;
        let last = start[1].2;
        ensure!(
            last > first && last - first <= 512,
            "Invalid PHY delay code range"
        );
        let code = cpu.mem_read_as_vec(first, (last - first) as usize)?;
        let nops = code
            .as_chunks::<2>()
            .0
            .iter()
            .filter(|&&x| x == [0, 0xbf])
            .count();
        ensure!(nops >= 64, "USB startup delay too short");
        ensure!(
            word(cpu, RCC + 0x3c)? & 0x10000 != 0
                && word(cpu, 0x4000_6c00)? == 0x4060
                && word(cpu, 0x4000_6c04)? == 0x2022_bb7f,
            "Missing SOF trimming"
        );
        cpu.get_data_mut().phy_nops = nops;
    }
    ensure!(
        (word(cpu, RCC + 0x2c)? & 0x2000 != 0) == timeout
            && word(cpu, USB + 0x40)? == if timeout { 0 } else { 0x8400 },
        "USB startup state mismatch"
    );
    ensure!(
        word(cpu, USB + 0x58)? == if PRIVATE_TEST && !timeout { 0x8000 } else { 0 },
        "Unexpected D+ state after handoff"
    );
    ensure!(
        cpu.get_data().ep1 == 0 && cpu.get_data().ep2 == 0,
        "Stale bulk endpoints"
    );
    for offset in [0, 0x44, 0x4c] {
        ensure!(
            word(cpu, USB + offset)? == 0,
            "Stale USB state at {offset:#x}"
        );
    }
    Ok(())
}

fn inject(cpu: &mut Cpu<'_>, status: u32, ep: u32) -> Result<u32> {
    cpu.mem_write(ISTR, &status.to_le_bytes())?;
    cpu.mem_write(USB, &ep.to_le_bytes())?;
    if cpu.get_data().polling_entry {
        super::usb_entry_probe::poll(cpu)?;
    } else {
        ensure!(interrupt::usb(cpu)?, "USB IRQ masked");
    }
    // Apply toggle-on-write status and clear-on-zero completion flags after the
    // handler's single EP0 write. The hardware clears SETUP with VTRX.
    let written = word(cpu, USB)?;
    ensure!(
        written & 0x060f == 0x200 && written & 0x8080 == 0,
        "Missing EP0 acknowledge"
    );
    let next = ((written ^ ep) & 0x7070) | (written & 0x70f);
    if status & RESET != 0 {
        ensure!(word(cpu, ISTR)? & RESET == 0, "Reset flag remains set");
    }
    cpu.mem_write(USB, &next.to_le_bytes())?;
    cpu.mem_write(ISTR, &[0; 4])?;
    if cpu.get_data().polling_entry {
        return Ok(next);
    }
    #[cfg(test)]
    if cpu.get_data().pause_foreground {
        return Ok(next);
    }
    if cpu.reg_read(RegisterARM::PC)? == WAKE {
        interrupt::service(cpu)?;
    } else {
        interrupt::resume(cpu)?;
    }
    Ok(next)
}

pub(super) fn reset(cpu: &mut Cpu<'_>) -> Result<()> {
    ensure!(
        word(cpu, RCC + 0x2c)? & 0x2000 == 0
            && word(cpu, RCC)? & 0xc00000 == 0xc00000
            && word(cpu, RCC + 0x58)? & 0x3000 == 0
            && word(cpu, RCC + 0x3c)? & 8192 != 0,
        "USB clock unavailable"
    );
    let ready = inject(cpu, RESET, 0)?;
    ensure!(
        ready == 0x3220 && word(cpu, USB + 0x4c)? == 0x80,
        "Control endpoint disabled"
    );
    ensure!(
        word(cpu, PMA)? == 64 && word(cpu, PMA + 4)? == 0x8400_0080,
        "Invalid EP0 descriptor table"
    );
    Ok(())
}

fn setup(cpu: &mut Cpu<'_>, bytes: [u8; 8], length: u32) -> Result<Option<Vec<u8>>> {
    let rx = word(cpu, PMA + 4)?;
    ensure!(rx == 0x8400_0080, "Unexpected RX buffer");
    cpu.mem_write(PMA + 128, &bytes)?;
    cpu.mem_write(PMA + 4, &(rx | (length << 16)).to_le_bytes())?;
    let status = inject(cpu, TRANSFER | 16, 0x2220 | SETUP | TRANSFER)?;
    let tx = word(cpu, PMA)?;
    if status == 0x3210 {
        ensure!(tx == 64, "Stall exposed a stale transmit length");
        return Ok(None);
    }
    let count = (tx >> 16) as usize;
    let requested = u16::from_le_bytes([bytes[6], bytes[7]]) as usize;
    ensure!(
        status == 0x3230 && tx & 0xffff == 64 && count <= requested.min(64),
        "Invalid EP0 IN response"
    );
    let mut output = vec![0; count];
    if count != 0 {
        cpu.mem_read(PMA + 64, &mut output)?;
    }
    Ok(Some(output))
}

pub(super) fn transact(cpu: &mut Cpu<'_>, bytes: [u8; 8], length: u32) -> Result<Option<Vec<u8>>> {
    let address = word(cpu, USB + 0x4c)?;
    let Some(mut output) = setup(cpu, bytes, length)? else {
        return Ok(None);
    };
    ensure!(
        word(cpu, USB + 0x4c)? == address,
        "Address changed before status ACK"
    );
    let mut state = inject(cpu, TRANSFER, 0x3220 | ACK_TX)?;
    if state == 0x3230 {
        let tx = word(cpu, PMA)?;
        let n = (tx >> 16) as usize;
        let requested = u16::from_le_bytes([bytes[6], bytes[7]]) as usize;
        ensure!(
            output.len() == 64 && n <= 64 && tx & 65535 == 64 && 64 + n <= requested,
            "Invalid descriptor tail"
        );
        output.extend(cpu.mem_read_as_vec(PMA + 64, n)?);
        state = inject(cpu, TRANSFER, 0x3220 | ACK_TX)?;
    }
    ensure!(state == 0x3220, "Failed IN completion");
    if bytes[0] & 128 != 0 {
        ensure!(
            inject(cpu, TRANSFER | 16, 0x2220 | TRANSFER)? == 0x3220,
            "Missing control status"
        );
    }
    Ok(Some(output))
}

const SET_ADDRESS: [u8; 8] = [0, 5, 37, 0, 0, 0, 0, 0];
const SELECT: [u8; 8] = [0, 9, 1, 0, 0, 0, 0, 0];
const CURRENT: [u8; 8] = [128, 8, 0, 0, 0, 0, 1, 0];

fn expect(cpu: &mut Cpu<'_>, packet: [u8; 8], response: &[u8]) -> Result<()> {
    ensure!(
        transact(cpu, packet, 8)?.as_deref() == Some(response),
        "Control response mismatch for {packet:?}"
    );
    Ok(())
}

pub(super) fn unlink(cpu: &mut Cpu<'_>) -> Result<()> {
    expect(cpu, [1, 11, 0, 0, 0, 0, 0, 0], &[])
}

pub(super) fn enumerate(cpu: &mut Cpu<'_>) -> Result<()> {
    reset(cpu)?;
    let mut device = [18, 1, 0, 2, 0, 0, 0, 64, 0, 0, 0, 0, 0, 1, 0, 0, 0, 1];
    if PRIVATE_TEST {
        device[8..12].copy_from_slice(&[9, 0x12, 1, 0]);
        device[14..16].copy_from_slice(&[1, 2]);
    }
    let mut config = [
        9, 2, 124, 0, 3, 1, 0, 128, 50, 9, 4, 0, 0, 2, 255, 0, 0, 0, 7, 5, 1, 2, 64, 0, 0, 7, 5,
        129, 2, 64, 0, 0, 9, 4, 1, 0, 0, 1, 1, 0, 0, 9, 36, 1, 0, 1, 9, 0, 1, 2, 9, 4, 2, 0, 2, 1,
        3, 0, 0, 7, 36, 1, 0, 1, 65, 0, 6, 36, 2, 1, 1, 0, 6, 36, 2, 2, 2, 0, 9, 36, 3, 1, 3, 1, 2,
        1, 0, 9, 36, 3, 2, 4, 1, 1, 1, 0, 9, 5, 2, 2, 64, 0, 0, 0, 0, 5, 37, 1, 1, 1, 9, 5, 130, 2,
        64, 0, 0, 0, 0, 5, 37, 1, 1, 3,
    ];
    if PRIVATE_TEST {
        config[6] = 3;
    }
    expect(cpu, [128, 6, 0, 1, 0, 0, 8, 0], &device[..8])?;
    expect(cpu, SET_ADDRESS, &[])?;
    ensure!(
        word(cpu, USB + 0x4c)? == 0x80 | 37,
        "Address missing after ACK"
    );
    expect(cpu, [128, 6, 0, 1, 0, 0, 18, 0], &device)?;
    if PRIVATE_TEST {
        expect(cpu, [128, 6, 0, 3, 0, 0, 255, 0], &[4, 3, 9, 4])?;
        for (index, name) in [(1, "RackForge"), (2, "RackForge SMALL Lab")] {
            let mut descriptor = vec![(2 + 2 * name.len()) as u8, 3];
            descriptor.extend(name.encode_utf16().flat_map(u16::to_le_bytes));
            expect(cpu, [128, 6, index, 3, 9, 4, 2, 0], &descriptor[..2])?;
            expect(cpu, [128, 6, index, 3, 9, 4, 255, 0], &descriptor)?;
        }
    }
    expect(cpu, [128, 6, 0, 2, 0, 0, 9, 0], &config[..9])?;
    expect(cpu, [128, 6, 0, 2, 0, 0, 255, 0], &config)?;
    expect(cpu, CURRENT, &[0])?;
    expect(cpu, SELECT, &[])?;
    expect(cpu, CURRENT, &[1])?;
    expect(cpu, [128, 0, 0, 0, 0, 0, 2, 0], &[0, 0])?;
    expect(cpu, [129, 10, 0, 0, 0, 0, 1, 0], &[0])?;
    expect(cpu, [129, 10, 0, 0, 2, 0, 1, 0], &[0])?;
    ensure!(cpu.get_data().ep2 == 0x3022, "EP2 not ready");
    ensure!(
        cpu.get_data().ep1 == 0x3021,
        "EP1 not ready: {:#x}",
        cpu.get_data().ep1
    );
    Ok(())
}

pub(super) fn out(cpu: &mut Cpu<'_>, data: &[u8]) -> Result<bool> {
    ensure!(data.len() <= 64, "Oversized bulk transaction");
    let ep = cpu.get_data().ep1;
    if ep & 0x3000 != 0x3000 {
        return Ok(false);
    }
    ensure!(
        ep & 0x070f == 1 && word(cpu, PMA + 12)? == 0x8400_0100,
        "Bad OUT descriptor"
    );
    if !data.is_empty() {
        cpu.mem_write(PMA + 256, data)?;
    }
    cpu.mem_write(
        PMA + 12,
        &(0x8400_0100 | ((data.len() as u32) << 16)).to_le_bytes(),
    )?;
    cpu.get_data_mut().ep1 = (ep ^ 0x5000) | 0x8000;
    cpu.mem_write(ISTR, &(TRANSFER | 17).to_le_bytes())?;
    Ok(true)
}

pub(super) fn dispatch(cpu: &mut Cpu<'_>) -> Result<()> {
    ensure!(interrupt::usb(cpu)?, "Masked EP1 event");
    ensure!(cpu.get_data().ep1 & 0x8080 == 0, "EP1 event unacknowledged");
    cpu.mem_write(ISTR, &[0; 4])?;
    Ok(())
}

pub(super) fn receive(cpu: &mut Cpu<'_>) -> Result<Vec<u8>> {
    let ep = cpu.get_data().ep1;
    if ep & 0x30 != 0x30 {
        return Ok(vec![]);
    }
    ensure!(ep & 0x3000 == 0x2000, "OUT must wait for IN completion");
    let descriptor = word(cpu, PMA + 8)?;
    let len = (descriptor >> 16) as usize;
    ensure!(
        descriptor & 0xffff == 192
            && (6..=if matches!(
                option_env!("RF_SMALL_MIDI"),
                Some(
                    "1" | "panel"
                        | "surface"
                        | "performance"
                        | "velocity"
                        | "controls"
                        | "refresh"
                        | "stream"
                        | "dma"
                )
            ) {
                64
            } else {
                42
            })
                .contains(&len),
        "Invalid IN descriptor"
    );
    let data = cpu.mem_read_as_vec(PMA + 192, len)?;
    cpu.get_data_mut().ep1 = (ep ^ 0x50) | ACK_TX;
    cpu.mem_write(ISTR, &(TRANSFER | 1).to_le_bytes())?;
    dispatch(cpu)?;
    interrupt::service(cpu)?;
    ensure!(cpu.get_data().ep1 & 0x3030 == 0x3020, "OUT not rearmed");
    Ok(data)
}

pub(super) fn string_value(raw: &[u8]) -> Result<String> {
    ensure!(
        raw.len() >= 2
            && raw[0] as usize == raw.len()
            && raw[1] == 3
            && raw.len().is_multiple_of(2),
        "Invalid string descriptor"
    );
    Ok(String::from_utf16(
        &raw[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .copied()
            .map(u16::from_le_bytes)
            .collect::<Vec<_>>(),
    )?)
}

pub(super) fn verify(cpu: &mut Cpu<'_>) -> Result<Value> {
    enumerate(cpu)?;
    let capture = if PRIVATE_TEST {
        let device = transact(cpu, [128, 6, 0, 1, 0, 0, 18, 0], 8)?.context("Missing device")?;
        let configuration =
            transact(cpu, [128, 6, 0, 2, 0, 0, 124, 0], 8)?.context("Missing configuration")?;
        let mut names = Vec::new();
        for index in 1..=3 {
            let raw = transact(cpu, [128, 6, index, 3, 9, 4, 255, 0], 8)?
                .context("Missing USB string")?;
            names.push(string_value(&raw)?);
        }
        Some(
            json!({"device":device,"configuration":configuration,"manufacturer":names[0],
            "product":names[1],"configuration_name":names[2]}),
        )
    } else {
        None
    };
    for setup in [REQUEST, CONFIG, BANKS] {
        let expected = request(cpu, setup)?.context("Missing callback reply")?;
        expect(cpu, setup, &expected)?;
    }
    let mut out = REQUEST;
    out[0] = 0x40;
    ensure!(transact(cpu, out, 8)?.is_none(), "OUT accepted");
    ensure!(
        transact(cpu, REQUEST, 7)?.is_none(),
        "Truncated packet accepted"
    );
    ensure!(
        transact(cpu, REQUEST, 8)?.is_some(),
        "Recovery after stall failed"
    );
    let hello = b"RF\x01\x01\0\0";
    ensure!(
        self::out(cpu, hello)? && !self::out(cpu, hello)?,
        "Expected OUT backpressure"
    );
    dispatch(cpu)?;
    ensure!(
        !self::out(cpu, hello)? && receive(cpu)?.is_empty(),
        "Reply published during IRQ"
    );
    interrupt::service(cpu)?;
    ensure!(!self::out(cpu, hello)?, "Overwrote pending reply");
    let reply = receive(cpu)?;
    if matches!(cpu.get_data().fault, Fault::None | Fault::LedDma) {
        ensure!(
            reply == b"RF\x01\x02\x06\0\x80\x40\x01\x04\x01\x1e",
            "Bad capabilities"
        );
    } else {
        ensure!(
            reply == b"RF\x01\xff\0\0",
            "Display fault did not reject SMALL"
        );
    }
    reset(cpu)?;
    ensure!(!self::out(cpu, hello)?, "Bulk endpoint active after reset");
    Ok(
        json!({"irq":8,"dispatch":"modeled MSP exception","endpoint":0,
        "enumeration":"simulated EP0, EP1 and EP2","address_after_ack":37,"configuration":1,
        "application_identity":if PRIVATE_TEST {"1209:0001"} else {"0000:0000"},
        "simulated_descriptors":capture,
        "private_test_pid":PRIVATE_TEST,"unique_id_assigned":false,
        "product":if PRIVATE_TEST {Some("RackForge SMALL Lab")} else {None},
        "bulk":{"out":1,"in":129,"max_packet":64,"backpressure":true,"reply_kind":reply[3]},
        "irq8_entries":cpu.get_data().irqs,
        "matched_reports":3,"stalls_checked":2,"recovered":true}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pending_out_waits_for_primask_and_iser() -> Result<()> {
        let mut cpu = boot(IMAGE, 0xa5, 0, Fault::None)?;
        enumerate(&mut cpu)?;
        let before = cpu.get_data().irqs;
        assert!(out(&mut cpu, b"RF\x01\x01\0\0")?);
        cpu.reg_write(RegisterARM::PRIMASK, 1)?;
        assert!(!interrupt::usb(&mut cpu)?);
        assert_eq!(word(&cpu, 0xe000_e200)?, 256);
        cpu.mem_write(0xe000_e100, &[0; 4])?;
        cpu.reg_write(RegisterARM::PRIMASK, 0)?;
        assert!(!interrupt::usb(&mut cpu)?);
        cpu.mem_write(0xe000_e100, &256u32.to_le_bytes())?;
        dispatch(&mut cpu)?;
        assert_eq!(word(&cpu, 0xe000_e200)?, 0);
        assert_eq!(cpu.get_data().irqs, before + 1);
        interrupt::service(&mut cpu)?;
        assert_eq!(receive(&mut cpu)?[3], 2);
        Ok(())
    }
    #[test]
    fn reset_and_new_setup_cancel_pending_address() -> Result<()> {
        let mut cpu = boot(IMAGE, 0x5a, 0, Fault::None)?;
        reset(&mut cpu)?;
        for packet in [REQUEST, SELECT, [0, 5, 128, 0, 0, 0, 0, 0]] {
            assert!(transact(&mut cpu, packet, 8)?.is_none());
        }
        for bus_reset in [false, true] {
            assert_eq!(setup(&mut cpu, SET_ADDRESS, 8)?, Some(vec![]));
            if bus_reset {
                reset(&mut cpu)?;
            }
            expect(&mut cpu, [128, 6, 0, 1, 0, 0, 2, 0], &[18, 1])?;
            assert_eq!(word(&cpu, USB + 0x4c)?, 0x80);
        }
        enumerate(&mut cpu)?;
        for packet in [
            SET_ADDRESS,
            [0, 9, 2, 0, 0, 0, 0, 0],
            [128, 6, 4, 3, 9, 4, 8, 0],
        ] {
            assert!(transact(&mut cpu, packet, 8)?.is_none());
        }
        expect(&mut cpu, CURRENT, &[1])?;
        expect(&mut cpu, [0, 9, 0, 0, 0, 0, 0, 0], &[])?;
        assert!(transact(&mut cpu, REQUEST, 8)?.is_none());
        enumerate(&mut cpu)?;
        reset(&mut cpu)?;
        assert!(transact(&mut cpu, REQUEST, 8)?.is_none());
        Ok(())
    }
    #[test]
    fn configuration_tail_is_bounded_and_cancelled_by_setup() -> Result<()> {
        let mut cpu = boot(IMAGE, 0xa5, 0, Fault::None)?;
        reset(&mut cpu)?;
        let full = transact(&mut cpu, [128, 6, 0, 2, 0, 0, 124, 0], 8)?.unwrap();
        assert_eq!(full.len(), 124);
        for length in [9, 63, 64, 65, 123, 124, 255] {
            expect(
                &mut cpu,
                [128, 6, 0, 2, 0, 0, length, 0],
                &full[..usize::from(length).min(124)],
            )?;
        }
        assert_eq!(
            setup(&mut cpu, [128, 6, 0, 2, 0, 0, 124, 0], 8)?
                .unwrap()
                .len(),
            64
        );
        expect(&mut cpu, [128, 6, 0, 1, 0, 0, 2, 0], &[18, 1])?;
        Ok(())
    }

    #[test]
    fn control_requests_use_irq8_and_packet_memory() -> Result<()> {
        let mut cpu = boot(IMAGE, 0xa5, 2, Fault::None)?;
        let before = cpu.mem_read_as_vec(SRAM.start, 128)?;
        verify(&mut cpu)?;
        assert_eq!(before, cpu.mem_read_as_vec(SRAM.start, 128)?);
        Ok(())
    }
}
