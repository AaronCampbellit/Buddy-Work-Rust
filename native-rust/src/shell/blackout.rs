//! An opaque visual cover that leaves the underlying desktop available to agents.
use super::*;
use std::cell::Cell;
use windows_sys::Win32::UI::Magnification::{MagInitialize, MagShowSystemCursor, MagUninitialize};
use windows_sys::Win32::System::Power::{
    SetThreadExecutionState, ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED,
};

const EXIT_ID: i32 = 2;
const KEEP_AWAKE: u32 = ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED;

#[derive(Clone, Copy)]
struct Session {
    hwnd: HWND,
    previous_power: u32,
    mouse: HHOOK,
}

thread_local! {
    static CLICKS: Cell<Clicks> = Cell::new(Clicks::default());
    static SESSION: Cell<Option<Session>> = const { Cell::new(None) };
}

pub fn active() -> bool {
    SESSION.get().is_some()
}

#[derive(Default, Clone, Copy)]
struct Clicks {
    first: Option<(u32, i32, i32)>,
    wake_on_release: bool,
}

impl Clicks {
    fn down(&mut self, time: u32, x: i32, y: i32, delay: u32, width: i32, height: i32) {
        self.wake_on_release = self.first.is_some_and(|(t, a, b)| {
            time.wrapping_sub(t) <= delay && x.abs_diff(a) <= width as u32 / 2
                && y.abs_diff(b) <= height as u32 / 2
        });
        self.first = Some((time, x, y));
    }
}

fn physical_button(message: u32, flags: u32) -> bool {
    matches!(message, WM_LBUTTONDOWN | WM_LBUTTONUP) && flags & LLMHF_INJECTED == 0
}

// The cover itself is click-through. Consume only the local wake gesture, so
// neither click activates an unseen control. Never block automation input.
unsafe extern "system" fn mouse_proc(code: i32, wp: usize, lp: isize) -> isize {
    if code == HC_ACTION as i32 && lp != 0 && matches!(wp as u32, WM_LBUTTONDOWN | WM_LBUTTONUP) {
        let event = &*(lp as *const MSLLHOOKSTRUCT);
        if let Some(session) = SESSION.get().filter(|_| physical_button(wp as u32, event.flags)) {
            let mut clicks = CLICKS.get();
            if wp as u32 == WM_LBUTTONDOWN {
                clicks.down(event.time, event.pt.x, event.pt.y, GetDoubleClickTime(),
                    GetSystemMetrics(SM_CXDOUBLECLK), GetSystemMetrics(SM_CYDOUBLECLK));
            } else if clicks.wake_on_release {
                PostMessageW(session.hwnd, WM_CLOSE, 0, 0);
                clicks = Clicks::default();
            }
            CLICKS.set(clicks);
            return 1;
        }
    }
    CallNextHookEx(null_mut(), code, wp, lp)
}

unsafe fn stop_mouse(mouse: HHOOK) {
    CLICKS.take();
    if !mouse.is_null() {
        UnhookWindowsHookEx(mouse);
        MagShowSystemCursor(1);
        MagUninitialize();
    }
}

unsafe fn release(session: Session) {
    stop_mouse(session.mouse);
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

unsafe fn prepare(h: HWND) -> Result<HHOOK, &'static str> {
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
    let mouse = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), GetModuleHandleW(null()), 0);
    if mouse.is_null() {
        UnregisterHotKey(h, EXIT_ID);
        return Err("Windows couldn't enable double-click to exit.");
    }
    // The system cursor belongs to the foreground app. Hiding just our
    // window's cursor has no effect on the applications underneath.
    let initialized = MagInitialize() != 0;
    if !initialized || MagShowSystemCursor(0) == 0 {
        if initialized { MagUninitialize(); }
        UnhookWindowsHookEx(mouse);
        UnregisterHotKey(h, EXIT_ID);
        return Err("Windows couldn't hide the pointer.");
    }
    Ok(mouse)
}

unsafe fn start(ui: &mut Ui, setup: unsafe fn(HWND) -> Result<HHOOK, &'static str>) -> Result<(), &'static str> {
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
    let mouse = match setup(h) {
        Ok(mouse) => mouse,
        Err(reason) => { DestroyWindow(h); return Err(reason); }
    };
    let previous_power = SetThreadExecutionState(KEEP_AWAKE);
    if previous_power == 0 {
        stop_mouse(mouse);
        UnregisterHotKey(h, EXIT_ID);
        DestroyWindow(h);
        return Err("Windows couldn't keep this computer awake.");
    }
    SESSION.set(Some(Session { hwnd: h, previous_power, mouse }));
    ShowWindow(h, SW_SHOWNOACTIVATE);
    UpdateWindow(h);
    ShowWindow(ui.hwnd.0, SW_HIDE);
    side_widgets::sync(ui);
    Ok(())
}

pub fn show(ui: &mut Ui) {
    if ui.isolated { return; }
    unsafe {
        if let Err(reason) = start(ui, prepare) {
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
        start(ui, |_| Ok(null_mut())).unwrap();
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

#[cfg(test)]
pub(crate) unsafe fn test_double_click() {
    // Invoke the same callback on the private station without sending real input.
    let session=SESSION.get().unwrap();
    assert!(session.mouse.is_null());
    let mut msg=MSG::default();
    for time in [10, 11] {
        let event=MSLLHOOKSTRUCT{time,..Default::default()};
        for button in [WM_LBUTTONDOWN,WM_LBUTTONUP] {
            assert_eq!(mouse_proc(HC_ACTION as _,button as _,&event as *const _ as _),1);
            let closed=PeekMessageW(&mut msg,session.hwnd,WM_CLOSE,WM_CLOSE,PM_REMOVE)!=0;
            assert_eq!(closed,time==11 && button==WM_LBUTTONUP);
        }
    }
    DispatchMessageW(&msg);
    assert!(!active());
}

#[test]
fn blackout_only_physical_double_clicks_wake_the_desktop() {
    assert!(!physical_button(WM_LBUTTONDOWN, LLMHF_INJECTED));
    assert!(!physical_button(WM_LBUTTONUP, LLMHF_INJECTED));
    assert!(!physical_button(WM_MOUSEMOVE, 0));
    assert!(physical_button(WM_LBUTTONDOWN, 0));
    let mut clicks = Clicks::default();
    for (t, x, wake) in [(10, -22, false), (530, -22, false), (650, 51, false), (730, 50, true)] {
        clicks.down(t, x, 31, 500, 4, 4);
        assert_eq!(clicks.wake_on_release, wake);
    }
}
