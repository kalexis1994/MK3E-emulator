"""Offline landmarks and intraprocedural flow checks for the pinned API DLL."""
if __package__:
    from .mcc_host_image import require
else:
    from mcc_host_image import require


class Routine:
    """Follow direct branches inside one x64 routine. Assume calls can return."""

    def __init__(self, image, start, end):
        data = image.data[image.offset(start):image.offset(end-1)+1]
        self.code = {i.address: i for i in image.decoder.disasm(data, start)}
        require(sum(i.size for i in self.code.values()) == len(data), "Partial routine")

    def reachable(self, start, exclude=()):
        pending = [start]
        visited = set()
        while pending:
            address = pending.pop()
            if address in visited or address in exclude:
                continue
            require(address in self.code, "Branch outside audited routine")
            visited.add(address)
            ins = self.code[address]
            if ins.mnemonic in ("ret", "int3"):
                continue
            if ins.mnemonic.startswith("j"):
                require(ins.op_str.startswith("0x"), "Unresolved jump")
                pending.append(ins.operands[0].imm)
            if ins.mnemonic != "jmp":
                pending.append(address + ins.size)
        return visited

    def calls(self, start, target):
        return sorted(a for a in self.reachable(start) if self.code[a].mnemonic == "call"
                      and self.code[a].op_str == hex(target))

    def check_chain(self, *sites):
        for start, end in zip(sites, sites[1:]):
            require(end in self.reachable(start), f"Missing path from {start:#x} to {end:#x}")


def check_import(api, address, name):
    require(api.import_name(api.relative(address)) == name, "Unexpected import " + name)


def check_transition_selection(host, api):
    # Last-entry boolean passes through the two x64 wrappers into StartDfuDownload.
    host.expect(0x4A3048, "mov rcx, qword ptr [rdi + 0x20]")
    host.expect(0x4A304C, "mov rax, qword ptr [rdi + 0x18]")
    host.expect(0x4A3050, "dec rax")
    host.expect(0x4A3053, "cmp rcx, rax")
    host.expect(0x4A3056, "sete r12b")
    host.expect(0x4A3129, "mov byte ptr [rsp + 0x48], r12b")
    host.expect(0x4A33C9, "movzx eax, byte ptr [rsp + 0xa8]")
    host.expect(0x4A33D4, "mov byte ptr [rsp + 0x40], al")
    host.expect(0x4A3866, "movzx r8d, byte ptr [rbp + 0x220]")
    host.expect(0xAEBB62, "je 0xaebb6f")
    host.expect(0xAEBB6A, "cmp edi, 1")
    host.expect(0xAEBB6D, "jne 0xaebb75")
    host.expect(0xAEBB6F, "mov r8d, 0x20")
    api.expect(0x2390, "mov r9d, r8d")
    api.expect(0x12484, "mov esi, r9d")
    api.expect(0x124C3, "mov dword ptr [rsp + 0x38], esi")
    api.expect(0x125BE, "mov edx, dword ptr [rsp + 0x348]")
    api.expect(0x125C7, "shr eax, 4")
    api.expect(0x125CA, "not al")
    api.expect(0x125CC, "and al, 1")
    api.expect(0x125CE, "mov byte ptr [rdi + 0x1fc], al")
    api.expect(0x125D4, "shr edx, 5")
    api.expect(0x125D7, "and dl, 1")
    api.expect(0x125DA, "mov byte ptr [rdi + 0x1fd], dl")


def check_mode_change(api, worker):
    # A shared helper receives opposite choices on entry and return.
    api.expect(0x12B19, "mov dl, 1")
    api.expect(0x13041, "xor edx, edx")
    require(worker.calls(0x12A40, 0x114B0) == [0x12B1F, 0x13047], "Unexpected transition calls")
    api.expect(0x114D4, "mov dword ptr [rsp + 0x40], 0xffffffff")
    api.expect(0x1150E, "call 0x3f40")
    api.expect(0x400B, "mov r8d, dword ptr [rsp + 0xc0]")
    check_import(api, 0x3FE5, "DeviceIoControl")
    api.expect(0x4019, "call 0x6ea0")
    api.expect(0x6EBD, "cmp r8d, -1")
    check_import(api, 0x6ED9, "WaitForSingleObject")
    api.expect(0x6EE4, "je 0x6ed0")
    api.expect(0x1304E, "test eax, eax")
    api.expect(0x13050, "jne 0x1309b")
    api.expect(0x13151, "mov eax, edi")
    api.expect(0x13153, "jmp 0x13224")
    worker.check_chain(0x1309B, 0x13151, 0x13224)
    require(0x13062 not in worker.reachable(0x1309B), "Unexpected success wait on failure")


def check_rediscovery(api, worker):
    api.expect(0x12FB1, "jne 0x12ee7")
    api.expect(0x12FB7, "cmp byte ptr [r14 + 0x1fc], 0")
    api.expect(0x12FBF, "je 0x13222")
    api.expect(0x12FC5, "mov edx, 4")
    api.expect(0x12FCD, "call 0x12240")
    api.expect(0x12FDE, "cmp byte ptr [r14 + 0x1fd], 0")
    api.expect(0x12FE6, "je 0x13041")
    api.expect(0x1300B, "call 0x42c0")
    api.expect(0x13025, "call 0xd580")
    api.expect(0x1306C, "cmp byte ptr [r14 + 0x1fd], dil")
    api.expect(0x13073, "je 0x1316a")
    api.expect(0x1308C, "call 0xba10")
    api.expect(0x13095, "je 0x13170")
    worker.check_chain(0x12FA8, 0x12FCD, 0x1300B, 0x13025, 0x13047, 0x13062, 0x13079,
                       0x1308C, 0x13170, 0x13222)
    worker.check_chain(0x13041, 0x13062, 0x1316A, 0x13222)
    require(0x13222 not in worker.reachable(0x12FCD, exclude={0x13047}),
            "Found a successful transition without the mode helper")
    check_import(api, 0x4323, "SetupDiGetClassDevsW")
    check_import(api, 0x475F, "SetupDiGetDeviceInstanceIdW")
    search = Routine(api, 0xBA10, 0xBB8C)
    search.check_chain(0xBA6B, 0xBAAC, 0xBAD3, 0xBAF1, 0xBB49)
    search.check_chain(0xBB0E, 0xBB26, 0xBA6B)
    api.expect(0xBA6B, "call 0x42c0")
    api.expect(0xBAAC, "call 0x46b0")
    api.expect(0xBAD3, "call 0x24d0")
    api.expect(0xBADA, "jne 0xbafc")
    api.expect(0xBAFC, "inc esi")
    api.expect(0xBAF1, "call 0x108e0")
    api.expect(0x108F8, "call 0x10760")
    api.expect(0xBB0E, "cmp r15d, dword ptr [r13 + 0x1f8]")
    api.expect(0x882A, "mov dword ptr [rdi + 0x1f8], 0x1d4c0")
    api.expect(0xBB2B, "add r15d, 0x64")
    api.expect(0xBB2F, "jmp 0xba60")
    api.expect(0xBB15, "jae 0xbb3b")


def check_mode_observations(api, worker):
    # Link offsets in the same 16-byte response to the public mode getter.
    api.expect(api.export("TUSBAUDIO_GetDeviceUsbMode")+12, "jmp 0xdbb0")
    controls = [api.instruction(site).operands[1].imm for site in (0xDC65, 0xF425, 0xD6FB, 0x10968)]
    require(len(set(controls)) == 1, "Different device information query")
    for address in (0xDC6A, 0xF432, 0xD704, 0x10978):
        api.expect(address, "call 0x3f40")
    api.expect(0xDC55, "lea rax, [rsp + 0x60]")
    api.expect(0xDC75, "cmp dword ptr [rsp + 0x6c], ebx")
    api.expect(0xDC79, "setne al")
    api.expect(0xF410, "lea rax, [rsp + 0x58]")
    api.expect(0xF43B, "cmp dword ptr [rsp + 0x64], eax")
    api.expect(0xF43F, "setne al")
    api.expect(0xD6EC, "lea rax, [rbp - 0x40]")
    api.expect(0xD711, "cmp dword ptr [rbp - 0x34], eax")
    api.expect(0xD714, "je 0xd792")
    api.expect(0xD78D, "jmp 0xd601")
    api.expect(0x10953, "lea rax, [rsp + 0x58]")
    api.expect(0x10990, "movzx eax, byte ptr [rsp + 0x60]")
    api.expect(0x10995, "mov byte ptr [rbx + 0x118], al")
    api.expect(0x1099B, "xor eax, eax")
    api.expect(0x12B4E, "call 0xba10")
    api.expect(0x12B5E, "call 0xf3d0")
    worker.check_chain(0x12B4E, 0x12B5E, 0x12B65)
    api.expect(0x12B65, "jne 0x12c4c")
    require(worker.calls(0x12A40, 0xF3D0) == [0x12A91, 0x12B5E], "Unexpected direct mode checks")
    require(not worker.calls(0x1308C, 0xF3D0), "Mode check after app rediscovery")


def transition_path(host, api):
    worker = Routine(api, 0x12A40, 0x1325E)
    check_transition_selection(host, api)
    check_mode_change(api, worker)
    check_rediscovery(api, worker)
    check_mode_observations(api, worker)
    return dict(last_entry_selects_app_transition=True, driver_change_precedes_success_sleeps=True,
                enumerates_device_instances=True, direct_mode_recheck_after_update_open=True,
                direct_mode_recheck_after_app_open=False, rediscovery_counter_default_ms=120000,
                observed_runtime_branch=None, application_entered=None)
