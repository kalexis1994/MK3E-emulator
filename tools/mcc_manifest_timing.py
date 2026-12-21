"""Compare host sleep arguments with the observed timing of two state 7 transitions."""
import json

if __package__:
    from .dfu_timing import fixture
    from .mcc_host_image import API, API_HASH, MCC, MCC_HASH, HostImage, require
    from .mcc_transition_path import check_import, transition_path
    from .mcc_update_flow import operations
else:
    from dfu_timing import fixture
    from mcc_host_image import API, API_HASH, MCC, MCC_HASH, HostImage, require
    from mcc_transition_path import check_import, transition_path
    from mcc_update_flow import operations


def check_terminal_status(api):
    # Descriptor pointer -> third byte (attributes) and status reply -> fifth byte (state).
    api.expect(0x12F1D, "lea rdx, [r14 + 0x121]")
    api.expect(0x12F28, "call 0x11050")
    api.expect(0x110A8, "mov dword ptr [rsp + 0x28], 9")
    api.expect(0x12F9D, "lea rdx, [r14 + 0x121]")
    api.expect(0x12FA8, "call 0xaf70")
    api.expect(0xAFA2, "mov qword ptr [rsp + 0x58], rdx")
    api.expect(0xAFC8, "mov ebp, 0x64")
    api.expect(0xB24C, "mov rsi, qword ptr [rsp + 0x58]")
    api.expect(0xB296, "lea r8, [rsp + 0x50]")
    api.expect(0xB29B, "lea rdx, [rdi + 0x122]")
    api.expect(0xB2A5, "call 0xad70")
    api.expect(0xADCA, "mov byte ptr [rsp + 0x64], 3")
    api.expect(0xAE2E, "cmp dword ptr [rsp + 0x50], 6")
    api.expect(0xAE57, "mov dword ptr [rdi], ecx")
    api.expect(0xB2B2, "movzx edx, byte ptr [rdi + 0x126]")
    api.expect(0xB2D3, "sub ecx, 2")
    api.expect(0xB2D8, "sub ecx, 4")
    api.expect(0xB2DD, "sub ecx, 1")
    api.expect(0xB2E0, "jne 0xb343")
    api.expect(0xB2E6, "mov ecx, dword ptr [rsp + 0x50]")
    api.expect(0xB2EE, "call 0x7120")
    api.expect(0xB2F5, "test byte ptr [rsi + 2], 4")
    api.expect(0xB2F9, "je 0xb35f")
    api.expect(0xB30A, "call 0xad70")
    api.expect(0xB35F, "xor eax, eax")


def check_sleep_adjustment(api):
    check_import(api, 0x70BD, "GetSystemTimeAdjustment")
    api.expect(0x70DE, "mov edi, dword ptr [rsp + 0x30]")
    api.expect(0x70E2, "lea ecx, [rdi + 0x270f]")
    api.expect(0x70E8, "mov eax, 0xd1b71759")
    api.expect(0x70ED, "mul ecx")
    api.expect(0x70F2, "shr r8d, 0xd")
    api.expect(0x70FB, "lea ecx, [rbx - 1]")
    api.expect(0x7105, "add ecx, r8d")
    api.expect(0x710A, "div r8d")
    api.expect(0x710D, "sub ecx, edx")
    api.expect(0x7137, "call 0x70a0")
    api.expect(0x713C, "mov ecx, eax")
    check_import(api, 0x7142, "Sleep")
    for argument, call, delay in ((0x1305D, 0x13062, 200), (0x13067, 0x13079, 1000),
                                  (0xBB21, 0xBB26, 100)):
        api.expect(argument, f"mov ecx, {delay:#x}")
        api.expect(call, "call 0x7120")
    api.expect(0x1316A, "call 0x7120")


def rounded_sleep_ms(request_ms, increment_100ns):
    """Positive small waits on the normal clock-query path, with zero bypass."""
    require(0 <= request_ms <= 0xFFFFFF and 0 < increment_100ns <= 10_000_000, "Invalid timing input")
    quantum = (increment_100ns + 9999) // 10000
    return ((request_ms + quantum - 1) // quantum) * quantum


def terminal_action(reply, attributes):
    require(len(reply) == 6 and reply[0] == 0 and reply[4] == 7, "Expected successful DFU state 7")
    return dict(poll_ms=int.from_bytes(reply[1:4], "little"),
                next_action="poll_status" if attributes & 4 else "return_from_download")


def compare_capture(capture, attributes, increment):
    transfer = capture["transfer"]
    action = terminal_action(bytes.fromhex(transfer["terminal_reply"]), attributes)
    require(action["next_action"] == "return_from_download", "Expected a non-tolerant transition")
    wait = rounded_sleep_ms(action["poll_ms"], increment)
    submit = capture["submit_us"]
    disconnect = transfer["timing"]["manifest_to_disconnect_us"]
    require(0 < submit < disconnect and disconnect-submit == capture["submit_to_disconnect_us"],
            "Inconsistent recorded transition")
    return dict(profile=transfer["timing"]["stage"], **action, modeled_sleep_argument_ms=wait,
                submit_us=submit, submit_minus_modeled_sleep_us=submit-1000*wait,
                submit_to_disconnect_us=disconnect-submit, observed_sleep_us=None,
                matched_mode_change=None)


def compare(timing, configuration, increment):
    descriptor = bytes(configuration[18:])
    require(len(configuration) == 27 and descriptor[:2] == bytes([9, 0x21]), "Unexpected descriptor")
    return dict(attributes=descriptor[2], reference_increment_100ns=increment,
                increment_observed_during_update=False,
                adjusted_sleep_arguments_ms={str(ms): rounded_sleep_ms(ms, increment)
                                             for ms in (1, 100, 200, 1000)},
                captures={key: compare_capture(timing[key], descriptor[2], increment)
                          for key in ("diagnostic", "recovery")})


def replay():
    host, api = HostImage(MCC, MCC_HASH), HostImage(API, API_HASH)
    require(operations(host, api) == fixture("mcc-update-flow")["operations"], "Dispatch mismatch")
    check_terminal_status(api)
    check_sleep_adjustment(api)
    # GetSystemTimeAdjustment was sampled separately on the capture PC after recovery.
    model = compare(fixture("entry-delay-activity"), fixture("physical-update-usb")["configuration"], 156250)
    return dict(driver_api_sha256=API_HASH, mcc_sha256=MCC_HASH, path=transition_path(host, api),
                timing=model, half_second_cause=None, bootloader_rejected=None)


if __name__ == "__main__":
    print(json.dumps(replay(), indent=2))
