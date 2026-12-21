//! Aligned peripheral register access for the isolated probe.
use core::ptr::{read_volatile, write_volatile};

pub(crate) fn read(address: usize) -> u32 {
    // SAFETY: callers supply aligned, fixed peripheral addresses on this profile.
    unsafe { read_volatile(address as *const u32) }
}
pub(crate) fn write(address: usize, value: u32) {
    // SAFETY: register addresses are internal constants, never host-provided.
    unsafe { write_volatile(address as *mut u32, value) }
}
pub(crate) fn modify(address: usize, mask: u32, bits: u32) {
    write(address, (read(address) & !mask) | bits);
}
