"""Check the MCC updater's virtual dispatch and local progress translation offline."""
import json

if __package__:
    from .mcc_host_image import API, API_HASH, MCC, MCC_HASH, HostImage, require
    from .mcc_driver_progress import driver_progress
    from .mcc_download_result import download_result
else:
    from mcc_host_image import API, API_HASH, MCC, MCC_HASH, HostImage, require
    from mcc_driver_progress import driver_progress
    from mcc_download_result import download_result


def manager_table(host):
    # Follow the manager field through the initializer, dispatch wrapper and progress loop.
    host.expect(0x4A2F78, "call 0x4a25e0")
    host.expect(0x4A2757, "call 0xae9f80")
    host.expect(0x4A275F, "lea rbx, [rdi + 8]")
    host.expect(0x4A2773, "mov qword ptr [rbx], rcx")
    host.expect(0x4A2FBB, "mov rax, qword ptr [rdi + 8]")
    host.expect(0x4A2FBF, "mov qword ptr [rsp + 0x60], rax")
    host.expect(0x4A3152, "mov r9, qword ptr [rsp + 0x60]")
    host.expect(0x4A3165, "call 0x4a32f0")
    host.expect(0x4A3318, "mov r14, r9")
    host.expect(0x4A33D8, "mov r8, r14")
    host.expect(0x4A3407, "call 0x4a3430")
    host.expect(0x4A3475, "mov r14, r8")
    table = host.relative(0xAE9FCB)
    host.expect(0xAE9FD2, "mov qword ptr [rdi], rax")
    locator = host.pointer(table-8)
    type_info, = host.read(locator+12, "I")
    require(host.text(type_info+16) == ".?AVTUSBAudioDeviceManager@USB@Arturia@@", "Manager class")
    host.expect(0xAEA071, "lea rcx, [rdi + 0x18]")
    host.expect(0xAEA075, "call 0xb03930")
    host.expect(0xB03961, "mov rsi, rcx")
    host.expect(0xB03A92, "mov rcx, rsi")
    host.expect(0xB03A95, "call 0xb02d70")
    host.expect(0xB02D85, "mov rdi, rcx")
    return table


def operations(host, api):
    table = manager_table(host)
    # Call sites, table slot, manager method and the corresponding API binding.
    bindings = [
        ([0x4A3704], 0x40, 0xAEB780, 0xAEB791, 0xAEB7B2, 0xB034F2, "LoadFirmwareImageFromFile"),
        ([0x4A3877], 0x68, 0xAEBB20, 0xAEBB75, 0xAEBB93, 0xB03582, "StartDfuDownload"),
        ([0x4A39B2], 0x78, 0xAEBC40, 0xAEBC7C, 0xAEBCAA, 0xB035EE, "GetDfuStatus"),
        ([0x4A36C2, 0x4A388A, 0x4A423A], 0x80, 0xAEBE00, 0xAEBEDA, 0xAEBEFC, 0xB03612, "EndDfuProc"),
    ]
    result = []
    for sites, slot, method, read, call, store, label in bindings:
        for site in sites:
            host.expect(site, f"call qword ptr [rax + {slot:#x}]")
        require(host.pointer(table+slot) == method, "Unexpected virtual method")
        name = "TUSBAUDIO_" + label
        require(host.text(host.relative(store-13)) == name, "Unexpected API name")
        require(host.import_name(host.relative(store-6)) == "GetProcAddress", "Unexpected API resolver")
        displacement = host.instruction(store).operands[0].mem.disp
        host.expect(store, f"mov qword ptr [rdi + {displacement:#x}], rax")
        load = host.instruction(read)
        require(load.mnemonic == "mov" and load.operands[1].mem.disp == displacement+0x18, "API slot")
        host.expect(call, "call " + load.op_str.split(",")[0])
        result.append(dict(api=name, caller_rvas=list(map(hex, sites)), manager_rva=hex(method),
                           dll_export_rva=hex(api.export(name))))
    return result


def progress(host):
    host.expect(0x4A3940, "call 0xc47514")
    host.expect(0x4A3948, "call 0xc474f8")
    require([host.import_name(host.relative(a)) for a in (0xC47529, 0xC47501)] ==
            ["QueryPerformanceFrequency", "QueryPerformanceCounter"], "Expected performance clock")
    host.expect(0x4A3961, "imul rcx, rax, 0x3b9aca00")
    host.expect(0x4A3986, "add rax, 0x17d7840")
    host.expect(0x4A39A2, "call 0x3b5f10")
    host.expect(0x4A3B9A, "add rbx, 0x19")
    host.expect(0x4A3B9E, "cmp rbx, 0x7530")
    host.expect(0x4A3D63, "lea eax, [r8 - 5]")
    host.expect(0x4A3D67, "cmp eax, 2")
    host.expect(0x4A3D6A, "ja 0x4a3940")
    host.expect(0xAEBCC9, "cmp eax, 6")
    table = host.instruction(0xAEBCCE).operands[1].mem.disp
    names = host.instruction(0xAEBD25).operands[1].mem.disp
    labels = [host.text(host.pointer(names+8*i)) for i in range(8)]
    mapping = []
    for state, target in enumerate(host.read(table, "7I")):
        if state == 6:
            host.expect(target, "mov edi, edx")
            host.expect(target+2, "jmp 0xaebd14")
            target = 0xAEBD14
        translated = host.instruction(target).operands[1].imm
        host.expect(target, f"mov dword ptr [rbx], {translated}")
        mapping.append(dict(driver=state, mcc=translated, label=labels[translated]))
    host.expect(0x4A4069, "jmp 0x4a422d")
    host.expect(0x4A422A, "xor r15b, r15b")
    host.expect(0x4A4240, "mov byte ptr [rsi], r15b")
    return dict(nominal_poll_ms=25, conditional_counter_limit=30000, loop_exit_codes=[5, 6, 7],
                states=mapping, unused_label=labels[2], result_flag_stored_after_cleanup=True)


def replay():
    host, api = HostImage(MCC, MCC_HASH), HostImage(API, API_HASH)
    return dict(mcc_sha256=MCC_HASH, driver_api_sha256=API_HASH, operations=operations(host, api),
                progress=progress(host), driver=driver_progress(api),
                download_result=download_result(host, api), runtime_path=None,
                post_manifest_request=None, application_entered=None)


if __name__ == "__main__":
    print(json.dumps(replay(), indent=2))
