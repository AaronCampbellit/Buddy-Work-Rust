//! One native tooltip window per owner. Keep each registered UTF-16 string alive
//! until Windows destroys the tooltip, including during nested message loops.
use super::*;
use std::{collections::HashMap, mem::size_of};
use windows_sys::Win32::UI::{Controls::*, Shell::GetWindowSubclass};

type Labels = HashMap<usize, Vec<u16>>;

const PROPERTY: *const u16 = windows_sys::w!("BuddyControlTooltips");

pub(crate) fn install_tips<'a>(owner: HWND, buttons: impl IntoIterator<Item=(HWND, &'a str)>) {
    // Callers can also create controls in the iterator.
    let buttons: Vec<_> = buttons.into_iter().collect();
    unsafe {
        let mut tips = GetPropW(owner, PROPERTY);
        let mut state = 0;
        if tips.is_null() || GetWindowSubclass(tips, Some(tip_proc), 1, &mut state) == 0 {
            let init = INITCOMMONCONTROLSEX { dwSize: size_of::<INITCOMMONCONTROLSEX>() as _, dwICC: ICC_BAR_CLASSES };
            InitCommonControlsEx(&init);
            tips = CreateWindowExW(WS_EX_TOPMOST|WS_EX_NOACTIVATE|WS_EX_TOOLWINDOW, TOOLTIPS_CLASSW, null(),
                WS_POPUP|TTS_ALWAYSTIP|TTS_NOPREFIX, 0,0,0,0, owner, null_mut(), null_mut(), null());
            if tips.is_null() { return; }
            let labels = Box::new(Labels::new());
            state = Box::into_raw(labels) as usize;
            if SetWindowSubclass(tips, Some(tip_proc), 1, state) == 0 {
                drop(Box::from_raw(state as *mut Labels));
                DestroyWindow(tips);
                return;
            }
            SetPropW(owner, PROPERTY, tips);
            scroll::register_themed_window(tips);
        }
        let labels = &mut *(state as *mut Labels);
        for (button, name) in buttons {
            let mut label = wide(name);
            let tool = TTTOOLINFOW { cbSize: size_of::<TTTOOLINFOW>() as _, uFlags: TTF_IDISHWND|TTF_SUBCLASS|TTF_TRANSPARENT,
                hwnd:owner, uId:button as usize, lpszText:label.as_mut_ptr(), ..Default::default() };
            if SendMessageW(tips, TTM_ADDTOOLW, 0, &tool as *const _ as _) != 0 { labels.insert(button as usize,label); }
        }
    }
}

// A disabled Win32 button does not receive mouse messages. Its parent receives
// them instead, so register the visible disabled rectangle with the same label.
pub(crate) unsafe fn disabled_tip(owner: HWND, button: HWND, disabled: bool) {
    let tips=GetPropW(owner,PROPERTY);
    if tips.is_null() { return; }
    let mut tool=TTTOOLINFOW { cbSize:size_of::<TTTOOLINFOW>() as _, hwnd:owner,
        uId:GetDlgCtrlID(button) as _, uFlags:TTF_SUBCLASS|TTF_TRANSPARENT, ..Default::default() };
    if !disabled || GetWindowLongW(button,GWL_STYLE) as u32 & WS_VISIBLE==0 {
        SendMessageW(tips,TTM_DELTOOLW,0,&tool as *const _ as _);
        return;
    }
    let mut existing=tool;
    let registered=SendMessageW(tips,TTM_GETTOOLINFOW,0,&mut existing as *mut _ as _)!=0;
    let mut state=0;
    if GetWindowSubclass(tips,Some(tip_proc),1,&mut state)==0 {return;}
    let Some(label)=(&*(state as *const Labels)).get(&(button as usize)) else {return;};
    GetWindowRect(button,&mut tool.rect);
    MapWindowPoints(null_mut(),owner,(&mut tool.rect as *mut RECT).cast(),2);
    tool.lpszText=label.as_ptr().cast_mut();
    SendMessageW(tips,if registered {TTM_NEWTOOLRECTW} else {TTM_ADDTOOLW},0,&tool as *const _ as _);
}

unsafe extern "system" fn tip_proc(hwnd: HWND, msg: u32, wp: usize, lp: isize, id: usize, data: usize) -> isize {
    if msg == WM_NCDESTROY {
        RemovePropW(GetWindow(hwnd,GW_OWNER), PROPERTY);
        RemoveWindowSubclass(hwnd, Some(tip_proc), id);
        let result = DefSubclassProc(hwnd,msg,wp,lp);
        drop(Box::from_raw(data as *mut Labels));
        return result;
    }
    DefSubclassProc(hwnd,msg,wp,lp)
}
