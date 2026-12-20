/* Offline reset fixture. Keep the loader, modeled storage and first RAM word untouched. */
ENTRY(reset)
MEMORY {
    FLASH (rx) : ORIGIN = 0x08007800, LENGTH = 128K
    RAM (rw) : ORIGIN = 0x20000004, LENGTH = 144K - 4
}
__stack_top = ORIGIN(RAM) + LENGTH(RAM);
SECTIONS {
    .vectors : {
        __vectors = .;
        LONG(__stack_top)
        LONG(reset)
        LONG(unexpected_interrupt) /* NMI */
        LONG(unexpected_interrupt) /* HardFault */
        LONG(0) LONG(0) LONG(0) LONG(0) LONG(0) LONG(0) LONG(0)
        LONG(unexpected_interrupt) /* SVC */
        LONG(0) LONG(0)
        LONG(unexpected_interrupt) /* PendSV */
        LONG(unexpected_interrupt) /* SysTick */
        KEEP(*(.external_interrupts))
        LONG(0) /* Unused last word in the build 746 window */
    } > FLASH
    /* Unicorn stops at the first instruction here, before entering idle. */
    .ready : { KEEP(*(.ready)) } > FLASH
    .text : { *(.text .text.*) *(.rodata .rodata.*) } > FLASH
    .data : ALIGN(4) {
        __data_start = .;
        KEEP(*(.data .data.*))
        . = ALIGN(4);
        __data_end = .;
    } > RAM AT> FLASH
    __data_load = LOADADDR(.data);
    .bss (NOLOAD) : ALIGN(4) {
        __bss_start = .;
        KEEP(*(.bss .bss.*))
        . = ALIGN(4);
        __bss_end = .;
    } > RAM
    /DISCARD/ : { *(.ARM.exidx*) *(.ARM.extab*) }
}
ASSERT((__vectors & 255) == 0 && SIZEOF(.vectors) == 192, "Invalid vector window")
ASSERT(ADDR(.ready) == __vectors + 192, "Unexpected reset checkpoint")
ASSERT(__data_load + SIZEOF(.data) <= ORIGIN(FLASH) + LENGTH(FLASH), "Flash budget exceeded")
ASSERT(__data_load + SIZEOF(.data) <= 0x08037000, "Modeled storage overlap")
ASSERT(__bss_end + 4096 <= __stack_top, "Insufficient stack space")
