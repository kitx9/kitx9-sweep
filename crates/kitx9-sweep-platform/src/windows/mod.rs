//! Windows adapters.

use kitx9_sweep_core::Os;

pub mod approver;
pub mod doctor;
pub mod fs;
pub mod paths;
pub mod process;
pub mod scheduler;
pub mod trash;

pub const OS: Os = Os::Windows;

/// Local timezone offset from UTC in seconds (positive east of UTC).
pub fn local_utc_offset_secs(_ts: kitx9_sweep_core::Timestamp) -> i64 {
    use windows_sys::Win32::System::Time::{
        GetTimeZoneInformation, TIME_ZONE_ID_INVALID, TIME_ZONE_INFORMATION,
    };
    const TIME_ZONE_ID_STANDARD: u32 = 1;
    const TIME_ZONE_ID_DAYLIGHT: u32 = 2;
    let mut tzi = std::mem::MaybeUninit::<TIME_ZONE_INFORMATION>::zeroed();
    // SAFETY: `tzi` is a valid out-pointer for `GetTimeZoneInformation`.
    let id = unsafe { GetTimeZoneInformation(tzi.as_mut_ptr()) };
    if id == TIME_ZONE_ID_INVALID {
        return 0;
    }
    // SAFETY: `GetTimeZoneInformation` succeeded and initialized `tzi`.
    let tzi = unsafe { tzi.assume_init() };
    // Windows defines `UTC = local + bias` (in minutes), so `local = UTC - bias`.
    let bias_mins = match id {
        TIME_ZONE_ID_DAYLIGHT => i64::from(tzi.Bias) + i64::from(tzi.DaylightBias),
        TIME_ZONE_ID_STANDARD => i64::from(tzi.Bias) + i64::from(tzi.StandardBias),
        _ => i64::from(tzi.Bias),
    };
    -bias_mins * 60
}
