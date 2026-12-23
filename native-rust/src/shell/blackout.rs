//! An opaque visual cover that leaves the underlying desktop available to agents.
use super::*;
use std::cell::Cell;
use windows_sys::Win32::System::Power::{
    SetThreadExecutionState, ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED,
};

const EXIT_ID: i32 = 2;
const KEEP_AWAKE: u32 = ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED;

#[derive(Clone, Copy)]
struct Session {
    hwnd: HWND,
    previous_power: u32,
}

thread_local! {
    static SESSION: Cell<Option<Session>> = const { Cell::new(None) };
}

pub fn active() -> bool {
    SESSION.get().is_some()
}

unsafe fn release(session: Session) {
    UnregisterHotKey(session.hwnd, EXIT_ID);
    SetThreadExecutionState(ES_CONTINUOUS | session.previous_power);
}

// During session lock or shutdown the island must stay hidden.
pub fn teardown() {
    if let Some(session) = SESSION.take() {
        unsafe {
            release(session);
            DestroyWindow(session.hwnd);
        }
    }
}

unsafe fn fit(h: HWND) -> bool {
    // Include taskbars and monitors to the left of or above the primary.
    let x = GetSystemMetrics(SM_XVIRTUALSCREEN);
    let y = GetSystemMetrics(SM_YVIRTUALSCREEN);
    let width = GetSystemMetrics(SM_CXVIRTUALSCREEN);
    let height = GetSystemMetrics(SM_CYVIRTUALSCREEN);
    width > 0 && height > 0 &&
        SetWindowPos(h, HWND_TOPMOST, x, y, width, height, SWP_NOACTIVATE) != 0
}

unsafe fn prepare(h: HWND) -> Result<(), &'static str> {
    // WS_EX_TRANSPARENT on a layered window passes input through even at full opacity.
    if SetLayeredWindowAttributes(h, 0, 255, LWA_ALPHA) == 0 {
        return Err("Windows couldn't create a click-through cover.");
    }
    if SetWindowDisplayAffinity(h, WDA_EXCLUDEFROMCAPTURE) == 0 {
        return Err("Windows couldn't exclude the cover from screen captures.");
    }
    if RegisterHotKey(h, EXIT_ID, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, VK_B as u32) == 0 {
        return Err("Ctrl+Alt+B is unavailable. Free that shortcut before starting Agent Mode.");
    }
    Ok(())
}

unsafe fn start(ui: &mut Ui, setup: unsafe fn(HWND) -> Result<(), &'static str>) -> Result<(), &'static str> {
    if active() || ui.locked { return Ok(()); }
    let instance = GetModuleHandleW(null());
    let class = windows_sys::w!("BuddyBlackout");
    RegisterClassW(&WNDCLASSW {
        lpfnWndProc: Some(proc),
        hInstance: instance,
        hbrBackground: GetStockObject(BLACK_BRUSH) as HBRUSH,
        lpszClassName: class,
        ..Default::default()
    });
    let h = CreateWindowExW(
        WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT,
        class, windows_sys::w!("Buddy Agent Mode · Ctrl+Alt+B to return"),
        WS_POPUP, 0, 0, 0, 0, null_mut(), null_mut(), instance, null(),
    );
    if h.is_null() || !fit(h) {
        if !h.is_null() { DestroyWindow(h); }
        return Err("Buddy couldn't cover the displays.");
    }
    // Finish every fallible step before hiding Buddy or showing the cover.
    if let Err(reason) = setup(h) {
        DestroyWindow(h);
        return Err(reason);
    }
    let previous_power = SetThreadExecutionState(KEEP_AWAKE);
    if previous_power == 0 {
        UnregisterHotKey(h, EXIT_ID);
        DestroyWindow(h);
        return Err("Windows couldn't keep this computer awake.");
    }
    SESSION.set(Some(Session { hwnd: h, previous_power }));
    ShowWindow(h, SW_SHOWNOACTIVATE);
    UpdateWindow(h);
    ShowWindow(ui.hwnd.0, SW_HIDE);
    side_widgets::sync(ui);
    Ok(())
}

pub fn show(ui: &mut Ui) {
    unsafe {
        if let Err(reason) = start(ui, prepare) {
            if ui.isolated { ui.error(reason); return; }
            MessageBoxW(ui.hwnd.0, wide(reason).as_ptr(),
                windows_sys::w!("Buddy couldn't start Agent Mode"), MB_OK | MB_ICONWARNING);
        }
    }
}

#[cfg(test)]
pub(crate) fn start_on_private_station(ui: &mut Ui) {
    assert!(ui.isolated);
    // A noninteractive station has no DWM compositor or global shortcut support.
    unsafe {
        assert!(start(ui, |_| Err("Shortcut unavailable")).is_err());
        assert!(!active());
        start(ui, |_| Ok(())).unwrap();
    }
}

unsafe extern "system" fn proc(h: HWND, msg: u32, wp: usize, lp: isize) -> isize {
    match msg {
        WM_NCHITTEST => HTTRANSPARENT as isize,
        WM_MOUSEACTIVATE => MA_NOACTIVATE as isize,
        WM_PRINTCLIENT => {
            let mut r = RECT::default();
            GetClientRect(h, &mut r);
            FillRect(wp as HDC, &r, GetStockObject(BLACK_BRUSH) as HBRUSH);
            0
        }
        WM_DISPLAYCHANGE | WM_DPICHANGED if SESSION.get().is_some_and(|s| s.hwnd == h) => {
            if !fit(h) { DestroyWindow(h); }
            0
        }
        WM_HOTKEY if wp == EXIT_ID as usize => { DestroyWindow(h); 0 }
        WM_DESTROY => {
            if let Some(session) = SESSION.get().filter(|s| s.hwnd == h) {
                SESSION.set(None);
                release(session);
                crate::with_ui(|ui| {
                    if !ui.locked && !ui.paused && !ui.suppressed && ui.hidden_until.is_none() {
                        ShowWindow(ui.hwnd.0, SW_SHOWNOACTIVATE);
                    }
                    side_widgets::sync(ui);
                });
            }
            0
        }
        _ => DefWindowProcW(h, msg, wp, lp),
    }
}
