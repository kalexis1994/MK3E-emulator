/* Offline reset fixture. Keep the loader, modeled storage and first RAM word untouched. */
ENTRY(reset)
PROVIDE(systick = unexpected_interrupt);
MEMORY {
    FLASH (rx) : ORIGIN = 0x08007800, LENGTH = 128K
    RAM (rw) : ORIGIN = 0x20000004, LENGTH = 144K - 4
}
__stack_top = ORIGIN(RAM) + LENGTH(RAM);
/* Explicit segments keep ELF and program headers out of the flash image.
 * With implicit segments LLD also mapped the headers below the application. */
PHDRS {
    vectors PT_LOAD FLAGS(4);
    code PT_LOAD FLAGS(5);
    init PT_LOAD FLAGS(6);
    zero PT_LOAD FLAGS(6);
}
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
        LONG(systick) /* SysTick */
        KEEP(*(.external_interrupts))
        LONG(0) /* Unused last word in the build 746 window */
    } > FLASH :vectors
    /* Unicorn stops at the first instruction here, before entering idle. */
    .ready : { KEEP(*(.ready)) } > FLASH :code
    .text : { *(.text .text.*) *(.rodata .rodata.*) . = ALIGN(4); } > FLASH :code
    .data : ALIGN(4) {
        __data_start = .;
        KEEP(*(.data .data.*))
        . = ALIGN(4);
        __data_end = .;
    } > RAM AT> FLASH :init
    __data_load = LOADADDR(.data);
    .bss (NOLOAD) : ALIGN(4) {
        __bss_start = .;
        KEEP(*(.bss .bss.*))
        . = ALIGN(4);
        __bss_end = .;
    } > RAM :zero
    /DISCARD/ : { *(.ARM.exidx*) *(.ARM.extab*) }
}
ASSERT((__vectors & 255) == 0 && SIZEOF(.vectors) == 192, "Invalid vector window")
ASSERT(ADDR(.ready) == __vectors + 192, "Unexpected reset checkpoint")
ASSERT(__data_load + SIZEOF(.data) <= ORIGIN(FLASH) + LENGTH(FLASH), "Flash budget exceeded")
ASSERT(__data_load + SIZEOF(.data) <= 0x08037000, "Modeled storage overlap")
ASSERT(__bss_end + 4096 <= __stack_top, "Insufficient stack space")
