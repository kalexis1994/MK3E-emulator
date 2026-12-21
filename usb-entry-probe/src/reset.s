.syntax unified
.thumb
.section .text.reset,"ax",%progbits
.global reset
.thumb_func
reset:
    mrs r0, primask
    cpsid i
    mrs r1, control
    mrs r2, ipsr
    ldr r3, =__stack_top
    msr msp, r3
    movs r3, #0
    msr control, r3
    isb
    ldr r3, =startup_complete
    bx r3
.ltorg

@ A single stack-owned endpoint survives every poll. No USB interrupts.
.global poll_forever, poll_start, poll_end, entry_failed
.thumb_func
poll_forever:
    mov r4, r0
.thumb_func
poll_start:
1:
    mov r0, r4
    bl poll_once
.thumb_func
poll_end:
    b 1b
.thumb_func
entry_failed:
2:
    wfi
    b 2b
