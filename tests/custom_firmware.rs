use anyhow::Result;
use keylab61_lab::emulation::{CustomFirmware, PanelButton::*};

#[test]
fn arm_guest_wraps_the_menu_and_can_cancel_or_save_an_edit() -> Result<()> {
    let mut guest = CustomFirmware::power_on()?;
    guest.input([Bank], 0)?;
    let home = guest.display().clone();
    assert!(home.bytes().iter().any(|&byte| byte != 0));
    assert_eq!(guest.frame_number(), 2);
    guest.input([], -1)?;
    let tempo = guest.display().clone();
    assert_ne!(home, tempo);
    guest.input([Soft3], 0)?;
    assert_eq!(guest.display(), &home);
    guest.input([Soft2], 0)?;
    assert_eq!(guest.display(), &tempo);
    guest.input([Encoder], 0)?;
    let editor = guest.display().clone();
    assert_ne!(editor, tempo);
    guest.input([], 5)?;
    let changed = guest.display().clone();
    assert_ne!(changed, editor);
    guest.input([Soft1], 0)?;
    assert_eq!(guest.display(), &tempo);
    guest.input([Soft4], 0)?;
    assert_eq!(guest.display(), &editor);
    guest.input([], 5)?;
    guest.input([Encoder], 0)?;
    assert_ne!(guest.display(), &tempo);
    guest.input([Soft4], 0)?;
    assert_eq!(guest.display(), &changed);
    guest.input([Program], 0)?;
    guest.input([], -1)?;
    guest.input([Encoder], 0)?;
    assert_eq!(guest.display(), &changed);
    Ok(())
}

#[test]
fn channel_limits_and_button_increments_are_applied_by_the_guest() -> Result<()> {
    let mut guest = CustomFirmware::power_on()?;
    guest.input([Bank], 0)?;
    guest.input([Encoder], 0)?;
    let minimum = guest.display().clone();
    guest.input([Soft2], 0)?;
    assert_eq!(guest.display(), &minimum);
    guest.input([Soft3], 0)?;
    assert_ne!(guest.display(), &minimum);
    guest.input([], 14)?;
    let maximum = guest.display().clone();
    guest.input([], 1)?;
    assert_eq!(guest.display(), &maximum);
    guest.input([], -15)?;
    assert_eq!(guest.display(), &minimum);
    Ok(())
}
