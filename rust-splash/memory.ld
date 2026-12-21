/* Build 746 only. Keep the application within the same last flash page. */
ENTRY(show_rust_band)
SECTIONS {
    .startup_display_call 0x080096D8 : { KEEP(*(.startup_display_call)) }
    .rust_display 0x08036B44 : {
        KEEP(*(.text.show_rust_band))
        *(.text .text.*)
        *(.rodata .rodata.*)
        . = ALIGN(8);
    }
    .unexpected : { *(.data .data.* .bss .bss.* COMMON) }
    /DISCARD/ : { *(.ARM.exidx* .ARM.extab* .comment) }
}
ASSERT(SIZEOF(.startup_display_call) == 4, "Expected one display call")
ASSERT(SIZEOF(.unexpected) == 0, "Unexpected static RAM requirements")
ASSERT(ADDR(.rust_display) + SIZEOF(.rust_display) <= 0x08037000, "Display exceeds final page")
