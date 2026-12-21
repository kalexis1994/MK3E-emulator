"""Follow only the two existing MCC mode operations in the pinned Arturia driver files."""
import json

if __package__:
    from .dfu_idle_reader import DRIVER_SHA256
    from .dfu_timing import fixture
    from .keylab_driver_profile import installed_driver, package_profile
    from .mcc_host_image import API, API_HASH, HostImage, require
else:
    from dfu_idle_reader import DRIVER_SHA256
    from dfu_timing import fixture
    from keylab_driver_profile import installed_driver, package_profile
    from mcc_host_image import API, API_HASH, HostImage, require


def imported(driver, site, name):
    require(driver.import_name(driver.relative(site)) == name, "Unexpected kernel import")


def dispatch_cases(api, driver):
    # Match the DLL's existing mode transition and public mode getter to two switch cases.
    api.expect(0x13041, "xor edx, edx")
    api.expect(0x13047, "call 0x114b0")
    api.expect(0x114B7, "xor eax, 1")
    api.expect(0x114BA, "inc eax")
    api.expect(0x1150E, "call 0x3f40")
    api.expect(0xDC6A, "call 0x3f40")
    require(api.import_name(api.relative(0x3FE5)) == "DeviceIoControl", "Missing DLL dispatch")
    driver.expect(0x250F3, "xor r14d, r14d")
    driver.expect(0x251D9, "mov edx, dword ptr [rsp + 0x5c]")
    require(driver.relative(0x25216) == 0, "Unexpected switch base")
    bias = driver.instruction(0x25205).operands[1].mem.disp
    limit = driver.instruction(0x2520B).operands[1].imm
    slots = driver.instruction(0x2521D).operands[1].mem.disp
    targets = driver.instruction(0x25226).operands[1].mem.disp
    for source, expected in ((0x114FF, 0x25E71), (0xDC65, 0x25FF5)):
        index = (api.instruction(source).operands[1].imm + bias) & 0xffffffff
        require(index <= limit, "Mode operation outside switch")
        slot, = driver.read(slots + index, "B")
        require(driver.read(targets + slot*4, "I") == (expected,), "Mode operation mismatch")
    driver.expect(0x26037, "cmp dword ptr [r15 + 0x4bc], 2")
    driver.expect(0x26047, "sete al")
    driver.expect(0x2604A, "mov dword ptr [r12 + 0xc], eax")
    api.expect(0xDC75, "cmp dword ptr [rsp + 0x6c], ebx")


def check_protocol_selection(driver):
    name = driver.relative(0x2CA20)
    start = driver.offset(name)
    require(driver.data[start:start+24].decode("utf-16-le") == "DFUProtocol\0", "Registry key mismatch")
    imported(driver, 0x2CA88, "RtlQueryRegistryValues")
    driver.expect(0x2CA9C, "cmp eax, 3")
    driver.expect(0x2CAA1, "mov dword ptr [rdi + 0x1f68], eax")
    driver.expect(0x236C2, "mov ecx, dword ptr [rbx + 0x1f68]")
    driver.expect(0x236CC, "sub ecx, 1")
    driver.expect(0x236D1, "cmp ecx, 1")
    driver.expect(0x236D4, "je 0x236fc")
    driver.expect(0x236FC, "mov al, 1")
    driver.expect(0x236FE, "mov byte ptr [rbx + 0x462], al")
    driver.expect(0x25F23, "cmp byte ptr [r15 + 0x462], r14b")
    driver.expect(0x25F2A, "je 0x25f40")


def check_return_request(driver):
    # The return branch leaves the direction selector clear. Decode the passive label only.
    driver.expect(0x25EBC, "xor sil, sil")
    driver.expect(0x25EC4, "sub ecx, 1")
    driver.expect(0x25EC9, "cmp ecx, 1")
    driver.expect(0x25ECC, "je 0x25f0c")
    driver.expect(0x25F11, "mov word ptr [rsp + 0x78], 0x100")
    driver.expect(0x25F18, "mov byte ptr [rsp + 0x7a], 1")
    driver.expect(0x25F2C, "test sil, sil")
    driver.expect(0x25F2F, "mov word ptr [rsp + 0x7c], r14w")
    driver.expect(0x25F35, "sete al")
    driver.expect(0x25F38, "add al, 0xf2")
    driver.expect(0x25F3A, "mov byte ptr [rsp + 0x7b], al")
    driver.expect(0x25F3E, "jmp 0x25f52")
    driver.expect(0x25F86, "call 0x8750")
    # WDK URB_FUNCTION_CLASS_INTERFACE, Request and Value in the control header.
    driver.expect(0x878B, "je 0x87b5")
    driver.expect(0x87B5, "mov eax, 0x18")
    driver.expect(0x87BA, "lea ecx, [rax + 3]")
    driver.expect(0x87C9, "cmp r11b, 1")
    driver.expect(0x87CD, "cmove ax, cx")
    driver.expect(0x87E2, "movzx r10d, byte ptr [rdx + 3]")
    driver.expect(0x887C, "mov byte ptr [rsp + 0xa1], r10b")
    driver.expect(0x8889, "mov word ptr [rsp + 0xa2], r9w")
    return "ARTURIA_APP_MODE_CANDIDATE"


def check_timeout(driver):
    driver.expect(0x2285D, "mov dword ptr [rsi + 0x1f70], 0x1388")
    driver.expect(0x25F66, "mov eax, dword ptr [r15 + 0x1f70]")
    driver.expect(0x25F72, "mov dword ptr [rsp + 0x30], eax")
    driver.expect(0x8811, "mov ebx, dword ptr [rsp + 0x100]")
    driver.expect(0x88DE, "mov r8d, ebx")
    driver.expect(0x88F6, "call 0x5440")
    driver.expect(0x544F, "mov esi, r8d")
    imported(driver, 0x548E, "IofCallDriver")
    driver.expect(0x54C3, "imul rcx, rsi, -0x2710")
    imported(driver, 0x54DE, "KeWaitForSingleObject")
    driver.expect(0x54E8, "je 0x54b0")
    imported(driver, 0x54ED, "IoCancelIrp")
    return driver.instruction(0x2285D).operands[1].imm


def compare_capture(run, timeout_ms):
    first = run["first_control"]
    result = dict(profile=run["transfer"]["timing"]["stage"],
                  submission_to_disconnect_us=run["submit_to_disconnect_us"],
                  matched_request_duration_us=None, classifier_label=None,
                  request_identified=False, driver_timeout_expired=None)
    if first is not None:
        require(first["submitted_us"] == run["submit_us"] and first["completed_us"] == run["completion_us"]
                and first["phase"] == "complete", "Inconsistent request evidence")
        duration = first["completed_us"] - first["submitted_us"]
        require(0 < duration == run["event_spacing_us"], "Invalid timing")
        result.update(matched_request_duration_us=duration, classifier_label=first["request"],
                      shorter_than_default_timeout=duration < timeout_ms*1000)
    return result


def replay():
    path = installed_driver()
    profile = package_profile(path.with_suffix(".inf"))
    driver = HostImage(path, DRIVER_SHA256)
    dispatch_cases(HostImage(API, API_HASH), driver)
    check_protocol_selection(driver)
    label = check_return_request(driver)
    timeout = check_timeout(driver)
    logs = fixture("entry-delay-activity")
    return dict(driver_sha256=DRIVER_SHA256, api_sha256=API_HASH, profile=profile,
                predicted_label=label, default_timeout_ms=timeout,
                captures={name: compare_capture(logs[name], timeout) for name in ("diagnostic", "recovery")},
                transfer_origin_confirmed=False, application_entered=None, bootloader_rejected=None)


if __name__ == "__main__":
    print(json.dumps(replay(), indent=2))
