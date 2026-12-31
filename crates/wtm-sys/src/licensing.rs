//! Windows activation via SLIsGenuineLocal, without PowerShell.

use windows::Win32::Security::Authentication::Identity::{
    SL_GEN_STATE_IS_GENUINE, SL_GEN_STATE_OFFLINE, SL_GENUINE_STATE, SLIsGenuineLocal,
};
use windows::core::GUID;

/// Application ID of Windows itself.
const WINDOWS_APP_ID: GUID = GUID::from_u128(0x55c92734_d682_4d71_983e_d6ec3f16059f);

/// `Some(true)` when Windows is genuine, `Some(false)` when the license is
/// invalid or tampered, `None` when the API cannot say.
pub fn windows_genuine() -> Option<bool> {
    let mut state = SL_GENUINE_STATE::default();
    // SAFETY: WINDOWS_APP_ID and `state` live for the call; no UI options.
    let result = unsafe { SLIsGenuineLocal(&WINDOWS_APP_ID, &mut state, None) };
    result.ok()?;
    if state == SL_GEN_STATE_IS_GENUINE {
        Some(true)
    } else if state == SL_GEN_STATE_OFFLINE {
        None
    } else {
        Some(false)
    }
}
