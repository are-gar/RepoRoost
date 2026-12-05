//! Small Win32 helpers shared by the GUI and the network code.
#![allow(clippy::missing_safety_doc)]

use std::ffi::c_void;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::DataExchange::*;
use windows_sys::Win32::System::Memory::*;
use windows_sys::Win32::System::Time::SystemTimeToTzSpecificLocalTime;
use windows_sys::Win32::System::SystemInformation::GetLocalTime;
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// UTF-16, null-terminated.
pub fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Read a null-terminated UTF-16 string.
pub unsafe fn from_wide_ptr(p: *const u16) -> String {
    if p.is_null() {
        return String::new();
    }
    let mut n = 0;
    while *p.add(n) != 0 {
        n += 1;
    }
    String::from_utf16_lossy(std::slice::from_raw_parts(p, n))
}

pub fn from_wide_buf(buf: &[u16]) -> String {
    let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..n])
}

pub const fn rgb(r: u8, g: u8, b: u8) -> u32 {
    (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
}

pub fn hex(c: u32) -> u32 {
    rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

pub fn loword(v: usize) -> u32 {
    (v & 0xFFFF) as u32
}
pub fn hiword(v: usize) -> u32 {
    ((v >> 16) & 0xFFFF) as u32
}

pub fn now_iso() -> String {
    unsafe {
        let mut st: SYSTEMTIME = std::mem::zeroed();
        GetLocalTime(&mut st);
        format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}", st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute, st.wSecond)
    }
}

pub fn today_ymd() -> String {
    now_iso().chars().take(10).collect()
}

/// "HH:MM" local time of a unix timestamp.
pub fn local_hhmm(epoch: i64) -> String {
    unsafe {
        let ticks = (epoch + 11_644_473_600) as u64 * 10_000_000;
        let ft = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
        let mut utc: SYSTEMTIME = std::mem::zeroed();
        let mut local: SYSTEMTIME = std::mem::zeroed();
        if windows_sys::Win32::System::Time::FileTimeToSystemTime(&ft, &mut utc) == 0 || SystemTimeToTzSpecificLocalTime(null(), &utc, &mut local) == 0 {
            return String::new();
        }
        format!("{:02}:{:02}", local.wHour, local.wMinute)
    }
}

pub fn shell_open(url: &str) {
    unsafe {
        ShellExecuteW(null_mut(), w("open").as_ptr(), w(url).as_ptr(), null(), null(), SW_SHOWNORMAL);
    }
}

pub fn message_box(owner: HWND, text: &str, flags: u32) -> i32 {
    unsafe { MessageBoxW(owner, w(text).as_ptr(), w(crate::APP_NAME).as_ptr(), flags) }
}

pub fn copy_to_clipboard(owner: HWND, text: &str) -> bool {
    unsafe {
        if OpenClipboard(owner) == 0 {
            return false;
        }
        EmptyClipboard();
        let data = w(text);
        let bytes = data.len() * 2;
        let h = GlobalAlloc(GMEM_MOVEABLE, bytes);
        let mut ok = false;
        if !h.is_null() {
            let p = GlobalLock(h) as *mut u16;
            if !p.is_null() {
                std::ptr::copy_nonoverlapping(data.as_ptr(), p, data.len());
                GlobalUnlock(h);
                ok = !SetClipboardData(13u32 /* CF_UNICODETEXT */, h as *mut c_void as HANDLE).is_null();
            }
            if !ok {
                GlobalFree(h);
            }
        }
        CloseClipboard();
        ok
    }
}

// Static-control styles and a message that windows-sys does not export.
pub const SS_LEFT: u32 = 0x0;
pub const SS_ICON: u32 = 0x3;
pub const SS_NOTIFY: u32 = 0x100;
pub const SS_CENTERIMAGE: u32 = 0x200;
pub const SS_ENDELLIPSIS: u32 = 0x4000;
pub const EM_SETLIMIT: u32 = 197; // EM_SETLIMITTEXT

// ---------------------------------------------------------------------------
// Token encryption (Windows DPAPI, bound to the current Windows account)
// ---------------------------------------------------------------------------
/// Extra secret mixed into the encryption, so other programs using DPAPI cannot decrypt the token
/// by accident (any program running as the same user still can, on purpose; DPAPI's limit).
// Must never change (also not for the rename to RepoRoost): saved tokens could not be decrypted.
const TOKEN_ENTROPY: &[u8] = b"GitHubReleaseTracker/token/v1";

unsafe fn dpapi(input: &[u8], encrypt: bool) -> Option<Vec<u8>> {
    use windows_sys::Win32::Security::Cryptography::*;
    let inb = CRYPT_INTEGER_BLOB { cbData: input.len() as u32, pbData: input.as_ptr() as *mut u8 };
    let ent = CRYPT_INTEGER_BLOB { cbData: TOKEN_ENTROPY.len() as u32, pbData: TOKEN_ENTROPY.as_ptr() as *mut u8 };
    let mut out = CRYPT_INTEGER_BLOB { cbData: 0, pbData: null_mut() };
    let ok = if encrypt {
        CryptProtectData(&inb, w("GitHub token").as_ptr(), &ent, null(), null(), CRYPTPROTECT_UI_FORBIDDEN, &mut out)
    } else {
        CryptUnprotectData(&inb, null_mut(), &ent, null(), null(), CRYPTPROTECT_UI_FORBIDDEN, &mut out)
    };
    if ok == 0 || out.pbData.is_null() {
        return None;
    }
    let bytes = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
    if !encrypt {
        // wipe the plain text DPAPI handed us before giving the memory back
        std::ptr::write_bytes(out.pbData, 0, out.cbData as usize);
    }
    LocalFree(out.pbData as HLOCAL);
    Some(bytes)
}

/// The token encrypted for this Windows account, as base64; None if Windows refused.
pub fn protect_token(token: &str) -> Option<String> {
    unsafe { dpapi(token.as_bytes(), true) }.map(|b| crate::base64_encode(&b))
}

/// The token from `protect_token`'s output; None if it cannot be decrypted here (another Windows
/// account or PC, or damaged).
pub fn unprotect_token(blob: &str) -> Option<String> {
    let bytes = crate::base64_decode(blob)?;
    let plain = unsafe { dpapi(&bytes, false) }?;
    String::from_utf8(plain).ok()
}

/// The progress shown on the app's taskbar button (ITaskbarList3, called through its vtable:
/// windows-sys has no COM wrappers).
pub struct Taskbar(*mut c_void);

pub const TBPF_NOPROGRESS: u32 = 0;
pub const TBPF_INDETERMINATE: u32 = 1;
pub const TBPF_NORMAL: u32 = 2;

impl Taskbar {
    /// None when the taskbar is not available (no Explorer shell, COM not initialised).
    pub fn new() -> Option<Taskbar> {
        use windows_sys::core::GUID;
        use windows_sys::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
        const CLSID_TASKBARLIST: GUID = GUID::from_u128(0x56fdf344_fd6d_11d0_958a_006097c9a090);
        const IID_ITASKBARLIST3: GUID = GUID::from_u128(0xea1afb91_9e28_4b86_90e9_9e9f8a5eefaf);
        unsafe {
            let mut p: *mut c_void = null_mut();
            if CoCreateInstance(&CLSID_TASKBARLIST, null_mut(), CLSCTX_INPROC_SERVER, &IID_ITASKBARLIST3, &mut p) != 0 || p.is_null() {
                return None;
            }
            let tb = Taskbar(p);
            // vtable: IUnknown (0-2), ITaskbarList: HrInit 3, AddTab 4, DeleteTab 5, ActivateTab 6,
            // SetActiveAlt 7; ITaskbarList2: MarkFullscreenWindow 8; ITaskbarList3:
            // SetProgressValue 9, SetProgressState 10.
            let init: unsafe extern "system" fn(*mut c_void) -> i32 = std::mem::transmute(tb.slot(3));
            if init(p) != 0 {
                return None; // dropped: released
            }
            Some(tb)
        }
    }

    unsafe fn slot(&self, i: usize) -> *const c_void {
        let vtable = *(self.0 as *const *const *const c_void);
        *vtable.add(i)
    }

    /// `state` is one of the TBPF_ values; `done` / `total` are used with TBPF_NORMAL.
    pub fn set(&self, hwnd: HWND, state: u32, done: u64, total: u64) {
        unsafe {
            let set_state: unsafe extern "system" fn(*mut c_void, HWND, u32) -> i32 = std::mem::transmute(self.slot(10));
            set_state(self.0, hwnd, state);
            if state == TBPF_NORMAL {
                let set_value: unsafe extern "system" fn(*mut c_void, HWND, u64, u64) -> i32 = std::mem::transmute(self.slot(9));
                set_value(self.0, hwnd, done, total.max(1));
            }
        }
    }
}

impl Drop for Taskbar {
    fn drop(&mut self) {
        unsafe {
            let release: unsafe extern "system" fn(*mut c_void) -> u32 = std::mem::transmute(self.slot(2));
            release(self.0);
        }
    }
}
