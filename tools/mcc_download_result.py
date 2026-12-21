"""Trace the Windows worker error field and the local MCC download result on the pinned builds."""


if __package__:
    from .mcc_transition_path import Routine, require
else:
    from mcc_transition_path import Routine, require


def verify_worker_error_path(host, api):
    # Worker status is a DWORD. The export forwards its fourth output to the getter's fifth argument.
    api.expect(0x1329D, "mov dword ptr [rdi + 0x1b4], esi")
    api.expect(0x124AA, "lea rcx, [rbx + 0x1e0]")
    api.expect(0x1D34, "mov qword ptr [rsp + 0x20], r9")
    api.expect(0x1D49, "call 0xdcb0")
    api.expect(0xDD06, "mov ebp, dword ptr [rsi + 0x394]")
    api.expect(0xDD53, "mov rax, qword ptr [rsp + 0x90]")
    api.expect(0xDD60, "mov dword ptr [rax], ebp")
    # The byte in the progress record and the full worker result follow separate paths.
    host.expect(0xAEBC65, "mov rbx, rdx")
    host.expect(0xAEBC9A, "lea r9, [rsp + 0x40]")
    host.expect(0xAEBCAA, "call rax")
    host.expect(0xAEBCAE, "test eax, eax")
    host.expect(0xAEBCB0, "jne 0xaebdac")
    host.expect(0xAEBCB6, "mov edx, dword ptr [rsp + 0x40]")
    host.expect(0xAEBCBA, "mov byte ptr [rbx + 4], dl")
    host.expect(0xAEBD0B, "mov edi, edx")
    host.expect(0xAEBD0D, "jmp 0xaebd14")
    host.expect(0xAEBD14, "mov dword ptr [rbx], 7")
    host.expect(0xAEBDAC, "mov ecx, edi")
    host.expect(0xAEBDAE, "call 0xaef080")
    host.expect(0x4A39AA, "lea rdx, [rsp + 0x40]")
    host.expect(0x4A39B5, "mov dword ptr [rsp + 0x50], eax")
    host.expect(0x4A39B9, "movzx ecx, byte ptr [rsp + 0x44]")
    host.expect(0x4A39BE, "mov byte ptr [r13 + 0x50], cl")


def rediscovery_timeout(host, api):
    search = Routine(api, 0xBA10, 0xBB8C)
    search.check_chain(0xBB0E, 0xBB15, 0xBB3B, 0xBB47, 0xBB5F, 0xBB8B)
    api.expect(0xBB0E, "cmp r15d, dword ptr [r13 + 0x1f8]")
    api.expect(0xBB15, "jae 0xbb3b")
    api.expect(0xBB3B, "mov eax, 0xee000003")
    api.expect(0xBB47, "mov ebp, eax")
    api.expect(0xBB5F, "mov eax, ebp")
    worker = Routine(api, 0x12A40, 0x1325E)
    worker.check_chain(0x1308C, 0x13091, 0x1309B, 0x13151, 0x13224, 0x13250)
    api.expect(0x1308C, "call 0xba10")
    api.expect(0x13091, "mov edi, eax")
    api.expect(0x13093, "test eax, eax")
    api.expect(0x13095, "je 0x13170")
    api.expect(0x13151, "mov eax, edi")
    api.expect(0x13153, "jmp 0x13224")
    # MCC converts the entire error before considering the byte-based message.
    host.expect(0xAEF098, "test ecx, ecx")
    host.expect(0xAEF09A, "je 0xaef0d6")
    host.expect(0xAEF0D6, "xor eax, eax")
    host.expect(0xAEF0A8, "cmp ecx, 0xee000003")
    host.expect(0xAEF0AE, "je 0xaef0d0")
    host.expect(0xAEF0D0, "mov eax, 4")
    host.expect(0x4A4075, "mov rdx, qword ptr [rdx + rax*8 + 0x11a10c0]")
    labels = host.instruction(0x4A4075).operands[1].mem.disp
    code = host.instruction(0xAEF0D0).operands[1].imm
    error = api.instruction(0xBB3B).operands[1].imm
    label = host.text(host.pointer(labels + 8*code))
    require(label == "Timeout", "Unexpected manager error label")
    return dict(worker_error=hex(error), progress_byte=error & 0xff, manager_result=code,
                manager_label=label, uses_byte_message=False, observed_in_trial=None)


def verify_result_selection(host):
    # This path follows an ordinary terminal poll. The stalled progress branch exits separately.
    host.expect(0x4A3D2F, "mov byte ptr [rsi], 0")
    host.expect(0x4A3D59, "jmp 0x4a42be")
    host.expect(0x4A3E6D, "mov r15b, 1")
    host.expect(0x4A3E90, "movsxd rax, dword ptr [rsp + 0x50]")
    host.expect(0x4A3E95, "test eax, eax")
    host.expect(0x4A3E97, "jne 0x4a406e")
    host.expect(0x4A3E9D, "cmp dword ptr [rsp + 0x40], 7")
    host.expect(0x4A3EA2, "jne 0x4a3f18")
    host.expect(0x4A3EA4, "movzx edx, byte ptr [rsp + 0x44]")
    host.expect(0x4A3EA9, "test dl, dl")
    host.expect(0x4A3EAB, "jne 0x4a3ec7")
    host.expect(0x4A3EC2, "jmp 0x4a422a")
    host.expect(0x4A3ECE, "call 0xae8870")
    host.expect(0x4A3F13, "jmp 0x4a4225")
    host.expect(0x4A4069, "jmp 0x4a422d")
    host.expect(0x4A422A, "xor r15b, r15b")
    host.expect(0x4A423A, "call qword ptr [rax + 0x80]")
    host.expect(0x4A4240, "mov byte ptr [rsi], r15b")


def verify_outer_loop(host):
    host.expect(0x4A315B, "lea rdx, [rbp + 0xd8]")
    host.expect(0x4A3312, "mov rbx, rdx")
    host.expect(0x4A33E3, "mov rdx, rbx")
    host.expect(0x4A3478, "mov rsi, rdx")
    host.expect(0x4A31A6, "cmp byte ptr [rdi + 0x51], 0")
    host.expect(0x4A31AA, "jne 0x4a31b5")
    host.expect(0x4A31AC, "cmp byte ptr [rbp + 0xd8], 0")
    host.expect(0x4A31B3, "je 0x4a31d1")
    host.expect(0x4A31B5, "inc qword ptr [rdi + 0x20]")
    host.expect(0x4A31CC, "jmp 0x4a303f")
    host.expect(0x4A31D1, "mov byte ptr [rbx], 0")
    host.expect(0x4A3042, "je 0x4a321c")
    host.expect(0x4A321C, "mov byte ptr [rbx], 1")


def download_result(host, api):
    verify_worker_error_path(host, api)
    verify_result_selection(host)
    verify_outer_loop(host)
    return dict(worker_error_bits=32, progress_byte_bits=8, rediscovery_timeout=rediscovery_timeout(host, api),
                zero_manager_result_by_mcc_state={"5": True, "6": True, "7": False},
                nonzero_manager_result=False, stalled_progress_result=False,
                zero_manager_result_state_7_byte_zero_fallback=host.text(host.relative(0x4A3EB2)),
                outer_loop_has_separate_continue_flag=True,
                actual_worker_error=None, actual_dialog_source=None)
