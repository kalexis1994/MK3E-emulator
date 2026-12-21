.syntax unified
.thumb
.section .ready,"ax",%progbits
.global reset, marker_stop
.thumb_func
reset:
    mrs r0, primask
    cpsid i
    mrs r1, control
    ldr r2, =__stack_top
    msr msp, r2
    movs r2, #0
    msr control, r2
    isb
    b draw_entry
.thumb_func
marker_stop:
    b marker_stop
.ltorg
