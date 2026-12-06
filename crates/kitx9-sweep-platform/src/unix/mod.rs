//! Adapters shared by macOS and Linux (both are Unix with `lstat`).

pub mod fs;

/// Local timezone offset from UTC in seconds at `ts` (positive east of UTC).
pub fn local_utc_offset_secs(ts: kitx9_sweep_core::Timestamp) -> i64 {
    let secs = ts.unix_ms().div_euclid(1000) as libc::time_t;
    let mut tm = std::mem::MaybeUninit::<libc::tm>::zeroed();
    // SAFETY: `secs` and `tm` are valid pointers; `localtime_r` writes into
    // `tm` and returns null on failure.
    let ptr = unsafe { libc::localtime_r(&secs, tm.as_mut_ptr()) };
    if ptr.is_null() {
        return 0;
    }
    // SAFETY: `localtime_r` returned non-null, so `tm` is initialized.
    let tm = unsafe { tm.assume_init() };
    // `tm_gmtoff` is `c_long`, which is `i64` on 64-bit Unix and `i32` on 32-bit.
    #[allow(clippy::unnecessary_cast)]
    {
        tm.tm_gmtoff as i64
    }
}
