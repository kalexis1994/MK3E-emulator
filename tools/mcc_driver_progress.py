"""Check the local driver status fields, worker result and teardown wait."""
if __package__:
    from .mcc_host_image import require
else:
    from mcc_host_image import require


def check_worker(api):
    api.expect(0x124AA, "lea rcx, [rbx + 0x1e0]")
    api.expect(0x124D9, "call 0x12500")
    api.expect(0x127E1, "lea rdx, [rdi + 0x170]")
    api.expect(0x127F5, "call 0x3cb0")
    api.expect(0x87CB, "mov qword ptr [rdi + 0x170], rax")
    table = api.relative(0x87C4)
    require(api.relative(0x3CD3) == 0x7930 and api.pointer(table) == 0x12990, "Worker entry")
    api.expect(0x7933, "jmp qword ptr [rax]")
    api.expect(0x12997, "jmp qword ptr [rax + 0x10]")
    require(api.pointer(table+16) == 0x106A0, "Worker callback")
    api.expect(0x106AC, "jmp qword ptr [rax + 0x10]")
    api.expect(0x883D, "mov qword ptr [rdi + 0x178], rdi")
    require(api.relative(0x8844) == 0x13260, "Unexpected callback target")
    api.expect(0x884B, "mov qword ptr [rdi + 0x180], rax")
    api.expect(0x13272, "call 0x12a40")
    api.expect(0x13277, "mov esi, eax")
    api.expect(0x13288, "test eax, eax")
    api.expect(0x1328A, "je 0x132a5")
    api.expect(0x13293, "mov dword ptr [rdi + 0x1b0], 6")
    api.expect(0x1329D, "mov dword ptr [rdi + 0x1b4], esi")
    api.expect(0x132AC, "mov dword ptr [rdi + 0x1b0], 5")
    api.expect(0x12FB7, "cmp byte ptr [r14 + 0x1fc], 0")
    api.expect(0x12FBF, "je 0x13222")
    api.expect(0x12FC5, "mov edx, 4")
    api.expect(0x12FCD, "call 0x12240")
    api.expect(0x1226A, "mov dword ptr [rdi + 0x1b0], esi")


def check_status(api):
    api.expect(0xDCFE, "mov eax, dword ptr [rsi + 0x390]")
    api.expect(0xDD06, "mov ebp, dword ptr [rsi + 0x394]")
    api.expect(0xDD22, "mov r12d, dword ptr [rsi + 0x310]")
    api.expect(0xDD29, "mov r13d, dword ptr [rsi + 0x314]")
    calls = []
    for ins in api.decoder.disasm(api.data[api.offset(0xDCB0):api.offset(0xDD87)], 0xDCB0):
        if ins.mnemonic == "call":
            calls.append(api.import_name(api.relative(ins.address)))
    require(calls == ["EnterCriticalSection"]*3 + ["LeaveCriticalSection"]*3, "Unexpected status calls")


def check_wait(api):
    api.expect(0xB78C, "mov edx, 0xc8")
    api.expect(0xB798, "call 0x6f60")
    api.expect(0xB7BE, "mov edx, 0xc8")
    api.expect(0xB7CA, "call 0x6f60")
    api.expect(0xB7D1, "jne 0xb7b0")
    api.expect(0x6F72, "cmp edx, -1")
    api.expect(0x6F75, "jne 0x6f98")
    require(api.import_name(api.relative(0x6F98)) == "WaitForSingleObject", "Wait target")


def driver_progress(api):
    for name, offset, operation in (
        ("LoadFirmwareImageFromFile", 13, "jmp 0xfd20"),
        ("StartDfuDownload", 15, "jmp 0x12470"),
        ("GetDfuStatus", 25, "call 0xdcb0"),
        ("EndDfuProc", 7, "jmp 0xb770"),
    ):
        api.expect(api.export("TUSBAUDIO_" + name)+offset, operation)
    check_worker(api)
    check_status(api)
    check_wait(api)
    return dict(status_reads_local_fields=True, worker_zero_return=5, worker_nonzero_return=6,
                conditional_app_transition=4, cleanup_wait_argument_ms=200, cleanup_can_retry=True,
                measured_cleanup_duration_us=None)
