//! Read the profile baked into the emulator, regardless of the runtime environment.
#[path = "../firmware/build_support/small_profile.rs"]
mod selector;
pub(crate) use selector::SmallProfile;

pub(crate) fn selected_profile() -> SmallProfile {
    SmallProfile::parse(option_env!("RF_SMALL_MIDI")).expect("Unknown SMALL profile")
}
