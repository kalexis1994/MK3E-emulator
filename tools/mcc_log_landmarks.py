"""Identify log filters, relative clock and updater messages in the pinned MCC image."""
import json

if __package__:
    from .mcc_host_image import HostImage, MCC, MCC_HASH, require
else:
    from mcc_host_image import HostImage, MCC, MCC_HASH, require


def verify_output_selection(host):
    host.expect(0x391B3A, "call 0xb08a20")
    host.expect(0xB08A97, "call 0xb07fc0")
    host.expect(0xB082CA, "call 0xb08300")
    host.expect(0xB08389, "jne 0xb084b1")
    host.expect(0xB083BA, "jne 0xb084b1")
    host.expect(0xB084B4, "je 0xb08906")
    host.expect(0xB09C6C, "cmp qword ptr [rdi + 0xf0], 0")
    host.expect(0xB09C74, "je 0xb09c9d")
    controls = [host.text(host.relative(site)) for site in
                (0x391AD8, 0xB091CE, 0xB09254, 0xB093C7, 0xB08369, 0xB083A4)]
    require(controls == ["log.conf", "OutputFile", "ExtendedFilename", "DebugAllFlag", "/", chr(92)],
            "Logger path controls changed")


def verify_clock(host):
    host.expect(0xB09A04, "call 0xc47614")
    host.expect(0xC4761D, "call 0xc493a4")
    require(host.import_name(host.relative(0xC493B7)) == "GetSystemTimeAsFileTime",
            "Unexpected clock fallback")
    require(host.import_name(host.relative(0xB09A13)) == "GetCurrentThreadId", "Unexpected thread field")
    host.expect(0xB09A0C, "mov rsi, qword ptr [r14 + 0x170]")
    host.expect(0xB09A6E, "sub rbx, rsi")
    host.expect(0xB09A71, "movabs rax, 0x346dc5d63886594b")
    host.expect(0xB09A7B, "imul rbx")
    host.expect(0xB09A7E, "sar rdx, 0xb")
    multiplier = host.instruction(0xB09A71).operands[1].imm
    require(multiplier == (2**(64+11) + 9999) // 10000, "Unexpected clock divisor")


def updater_messages(host):
    levels = host.relative(0xB09B6B)
    names = [host.text(host.pointer(levels + 8*index)) for index in range(5)]
    require(names == ["debug", "info", "notice", "warning", "error"], "Unexpected logger levels")
    # Each tuple links category, message, level and emission sites in the same local block.
    sites = [
        (0x391B75, 0x391B91, 0x391B98, 0x391BA5),
        (0x392043, 0x392063, 0x39206A, 0x392078),
        (0x4258E2, 0x42590A, 0x425911, 0x425921),
        (0x4A3A83, 0x4A3AD2, 0x4A3AFB, 0x4A3B08),
        (0x4A3BF8, 0x4A3C47, 0x4A3CA7, 0x4A3CB4),
        (0x4A3D78, 0x4A3DC7, 0x4A3DEE, 0x4A3DFB),
        (0x425BBD, 0x425BE2, 0x425BE9, 0x425BF6),
        (0x425E4D, 0x425E9C, 0x425EDD, 0x425EEA),
    ]
    messages = []
    for category, message, level, emit in sites:
        index = host.instruction(level).operands[1].imm
        host.expect(level, f"mov r8d, {index}")
        host.expect(emit, "call 0x393000" if emit in (0x391BA5, 0x392078, 0x425921, 0x425BF6) else "call 0xb09c30")
        messages.append(dict(category=host.text(host.relative(category)), level=names[index],
                             prefix=host.text(host.relative(message)), emit_rva=hex(emit)))
    return messages


def replay():
    host = HostImage(MCC, MCC_HASH)
    verify_output_selection(host)
    verify_clock(host)
    host.expect(0x4A39AA, "lea rdx, [rsp + 0x40]")
    host.expect(0x4A39B2, "call qword ptr [rax + 0x78]")
    host.expect(0x4A39C2, "mov r8d, dword ptr [rsp + 0x40]")
    host.expect(0x4A3D63, "lea eax, [r8 - 5]")
    host.expect(0x4A3D67, "cmp eax, 2")
    host.expect(0x4A3D6A, "ja 0x4a3940")
    host.expect(0x4A3DD8, "mov edx, dword ptr [rsp + 0x40]")
    host.expect(0x4A3DDF, "call 0x3a0360")
    return dict(mcc_sha256=MCC_HASH, messages=updater_messages(host), clock="relative_ms",
                finished_field="mcc_progress_state", observed_terminal_state=None)


if __name__ == "__main__":
    print(json.dumps(replay(), indent=2))
