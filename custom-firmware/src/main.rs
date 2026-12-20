#![no_std]
#![no_main]

mod board;
mod board_layout;
mod font;
mod lcd;
mod menu;
mod screen;

#[unsafe(no_mangle)]
pub extern "C" fn reset() -> ! {
    let mut menu = menu::Menu::default();
    loop {
        let mut display = lcd::Lcd::new();
        screen::render(&mut display, &menu);
        board::present(&display, menu.is_editing());
        let (buttons, detents) = board::wait_for_input();
        menu.navigate(buttons, detents);
    }
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    // A guest fault must be visible to the emulator.
    unsafe { core::arch::asm!("udf #0", options(noreturn)) }
}
