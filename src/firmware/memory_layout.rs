//! Verified addresses for the 61-key application, version 1.2.1 build 746.
use std::ops::Range;

pub const APPLICATION_START: u64 = 0x0800_7800;
pub const FLASH_PAGES: Range<u64> = 0x0800_7000..0x0803_7000;
pub const FLASH_END: u64 = 0x0804_0000;
pub const FACTORY_INFORMATION_PAGE: u64 = 0x1FFF_7000;
pub const AUXILIARY_REGISTERS: Range<u64> = 0x4001_5000..0x4001_6000;
pub const SWITCH_DESCRIPTORS: u64 = 0x2000_1C98;
pub const SWITCH_STRIDE: u64 = 40;
pub const SRAM: Range<u64> = 0x2000_0000..0x2002_4000;
pub const VECTOR_TABLE_REGISTER: u64 = 0xE000_ED08;
pub const CONSTRUCTOR_TABLE: Range<u64> = 0x0803_5458..0x0803_54BC;
pub const INITIAL_DATA_SOURCE: u64 = 0x0803_54DC;
pub const INITIALIZED_DATA: Range<u64> = 0x2000_0004..0x2000_166C;
pub const ZEROED_DATA: Range<u64> = 0x2000_1670..0x2000_D208;
pub const TICK_COUNTER: u64 = 0x2000_D1F4;

pub const DISPLAY_ADAPTER: u32 = 0x2000_2128;
pub const STARTUP_BUFFER: u32 = 0x2000_0734;
pub const DISPLAY_CONTEXT: u32 = 0x2000_84F4;
pub const FRAMEBUFFER: u32 = 0x2000_8514;
pub const BITMAP: u32 = 0x2000_8914;
pub const DRAWING_CONTEXT: u32 = 0x2000_891C;
pub const ACTIVE_BUFFER_POINTER: u64 = DISPLAY_ADAPTER as u64 + 4;
pub const BITMAP_BUFFER_POINTER: u64 = BITMAP as u64 + 4;
pub const DRAWING_BITMAP_POINTER: u64 = DRAWING_CONTEXT as u64 + 4;
pub const CLIP_DIMENSIONS: u64 = DRAWING_CONTEXT as u64 + 0x1C;

// Reserved by the isolated display harness only.
pub const TEXT_SCRATCH: u32 = 0x2001_0000;
pub const CALL_RETURN_SENTINEL: u64 = APPLICATION_START - 2;
