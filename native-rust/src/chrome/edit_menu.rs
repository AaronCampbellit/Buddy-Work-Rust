//! Preserve native edit commands, cue text and accessibility while matching the current palette.
use windows_sys::Win32::{
    Foundation::HWND,
    UI::{
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::{WM_CONTEXTMENU, WM_NCDESTROY},
    },
};

pub(crate) fn attach(edit: HWND) {
    unsafe { SetWindowSubclass(edit, Some(edit_proc), 0xB063, 0); }
}

unsafe extern "system" fn edit_proc(
    hwnd: HWND, message: u32, wparam: usize, lparam: isize, id: usize, _: usize,
) -> isize {
    if message == WM_CONTEXTMENU {
        return super::menu::scope(hwnd, super::menu::colors(), || {
            DefSubclassProc(hwnd, message, wparam, lparam)
        });
    }
    if message == WM_NCDESTROY {
        RemoveWindowSubclass(hwnd, Some(edit_proc), id);
    }
    DefSubclassProc(hwnd, message, wparam, lparam)
}

/// Consume the key before TranslateMessage can generate a DEL character.
pub(crate) unsafe fn delete_word(msg: &windows_sys::Win32::UI::WindowsAndMessaging::MSG) -> bool {
    use windows_sys::Win32::UI::{
        Controls::{EM_GETSEL, EM_SETSEL, EM_REPLACESEL},
        Input::KeyboardAndMouse::{GetKeyState, VK_BACK, VK_CONTROL, VK_DELETE, VK_LEFT, VK_MENU, VK_RIGHT, VK_SHIFT},
        WindowsAndMessaging::*,
    };
    let key=msg.wParam as u16;
    if msg.message!=WM_KEYDOWN || !matches!(key,VK_BACK|VK_DELETE) || GetKeyState(VK_CONTROL as i32)>=0
        || GetKeyState(VK_MENU as i32)<0 || GetKeyState(VK_SHIFT as i32)<0 {return false;}
    let h=msg.hwnd;
    let mut class=[0u16;32];
    let count=GetClassNameW(h,class.as_mut_ptr(),class.len() as i32);
    let name=String::from_utf16_lossy(&class[..count as usize]);
    if !name.eq_ignore_ascii_case("EDIT") && !name.eq_ignore_ascii_case("RICHEDIT50W") {return false;}
    if GetWindowLongW(h,GWL_STYLE) as u32 & ES_READONLY as u32 !=0 {return true;}
    let selection=||{
        let (mut a,mut b)=(0u32,0u32);
        SendMessageW(h,EM_GETSEL,&mut a as *mut _ as _,&mut b as *mut _ as _);
        (a,b)
    };
    let (a,mut b)=selection();
    if a==b {
        // Ask this control to navigate using its own word-break rules.
        let arrow=if key==VK_BACK {VK_LEFT} else {VK_RIGHT};
        SendMessageW(h,WM_KEYDOWN,arrow as _,1);
        b=selection().1;
        if b==a {return true;}
        SendMessageW(h,EM_SETSEL,a.min(b) as _,a.max(b) as _);
    }
    SendMessageW(h,EM_REPLACESEL,1,windows_sys::w!("") as _);
    true
}

/// Windows supplies a fixed, low-contrast color for an edit cue even when
/// its parent supplies a dark field. Keep the actual cue on the native edit
/// so accessibility clients still retrieve it and the field value stays empty.
pub(crate) fn set_cue(edit: HWND, label: &str, show_focused: bool) {
    use windows_sys::Win32::UI::WindowsAndMessaging::SendMessageW;
    unsafe {
        SendMessageW(edit, 0x1501, show_focused as usize, crate::ui::wide(label).as_ptr() as _);
        SetWindowSubclass(edit, Some(cue_proc), 0xB06A, show_focused as usize);
    }
}

unsafe extern "system" fn cue_proc(edit: HWND, msg: u32, wp: usize, lp: isize, id: usize, show_focused: usize) -> isize {
    use windows_sys::Win32::{Foundation::RECT, Graphics::Gdi::*, UI::{
        Input::KeyboardAndMouse::GetFocus, WindowsAndMessaging::*}};
    if msg == WM_NCDESTROY { RemoveWindowSubclass(edit, Some(cue_proc), id); }
    let result = DefSubclassProc(edit, msg, wp, lp);
    if !matches!(msg, WM_PAINT | WM_PRINT | WM_PRINTCLIENT) || GetWindowTextLengthW(edit) != 0 ||
        (msg == WM_PRINT && lp as i32 & PRF_CLIENT == 0) || (GetFocus() == edit && show_focused == 0) {
        return result;
    }
    let mut cue = [0u16; 128];
    if SendMessageW(edit, 0x1502, cue.as_mut_ptr() as _, cue.len() as _) == 0 || cue[0] == 0 { return result; }
    let dc = if msg == WM_PAINT { GetDC(edit) } else { wp as HDC };
    if dc.is_null() { return result; }
    let saved = SaveDC(dc);
    let brush = SendMessageW(GetParent(edit), WM_CTLCOLOREDIT, dc as _, edit as _) as HBRUSH;
    if saved != 0 && !brush.is_null() {
        let field = GetBkColor(dc);
        let ink = crate::chrome::mix(field, GetTextColor(dc), 200);
        let mut rect = RECT::default();
        SendMessageW(edit, 0xB2, 0, &mut rect as *mut _ as _); // EM_GETRECT
        FillRect(dc, &rect, brush);
        let font = SendMessageW(edit, WM_GETFONT, 0, 0);
        if font != 0 { SelectObject(dc, font as _); }
        SetTextColor(dc, ink);
        SetBkMode(dc, TRANSPARENT as _);
        DrawTextW(dc, cue.as_ptr(), -1, &mut rect, DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS);
    }
    if saved != 0 { RestoreDC(dc, saved); }
    if msg == WM_PAINT { ReleaseDC(edit, dc); }
    result
}
