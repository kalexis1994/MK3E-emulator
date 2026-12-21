.syntax unified
.thumb
.section .ready,"ax",%progbits
.global reset, first_step, record_started, entry_committed, unexpected_interrupt

.thumb_func
reset:
.ifdef PULSE_PROBE
.if ENTRY_DELAY
    @ No stack, literal pool, SRAM, peripheral, reset request or clock setup.
    .global delay_loop, delay_done
    cpsid i
    movs r6, #8
    movs r4, #1
    lsls r4, r4, #26
delay_loop:
    subs r4, #1
    bne delay_loop
delay_done:
.else
    movs r6, #7
.endif
.else
    movs r6, #6
.endif
first_step:
    mrs r0, primask
    cpsid i
    ldr r7, =entry_record
    movs r5, #0
    str r5, [r7, #28]  @ Invalidate any stale DONE before publishing the header.
    dmb
.ifdef PULSE_PROBE
.if ENTRY_DELAY
    ldr r5, =0x38304652
.else
    ldr r5, =0x37304652
.endif
.else
    ldr r5, =0x36304652
.endif
    str r5, [r7, #0]
record_started:
    str r0, [r7, #4]
    mrs r1, control
    str r1, [r7, #8]
    mrs r2, ipsr
    str r2, [r7, #12]
    mrs r3, msp
    str r3, [r7, #16]
    mrs r4, psp
    str r4, [r7, #20]
    mov r5, sp
    str r5, [r7, #24]
    dmb
    ldr r5, =0x454e4f44
    str r5, [r7, #28]
    dsb
entry_committed:
.ifdef PULSE_PROBE
    ldr r3, =__stack_top
    msr msp, r3
    movs r3, #0
    msr control, r3
    isb
    ldr r3, =emit_marker
    bx r3
.else
    b .
.endif
.thumb_func
unexpected_interrupt:
    b .
.ltorg
