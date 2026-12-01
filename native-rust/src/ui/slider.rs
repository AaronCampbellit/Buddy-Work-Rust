//! Each native trackbar position represents one selectable value.
use super::*;
use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::UI::Controls::{
    CDDS_ITEMPREPAINT, CDDS_PREPAINT, CDRF_NOTIFYITEMDRAW, CDRF_SKIPDEFAULT, NMCUSTOMDRAW,
    NMHDR, NM_CUSTOMDRAW, TBCD_CHANNEL, TBCD_THUMB, TBCD_TICS, TBM_CLEARTICS, TBM_GETCHANNELRECT, TBM_GETNUMTICS,
    TBM_GETTHUMBLENGTH, TBM_GETTHUMBRECT, TBM_GETTICPOS, TBM_SETPAGESIZE, TBM_SETPOS,
    TBM_SETRANGEMAX, TBM_SETTHUMBLENGTH, TBM_SETTIC,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Steps {
    min: i32,
    max: i32,
    step: i32,
}

pub(crate) const ISLAND_SCALE: Steps = Steps { min: 75, max: 175, step: 5 };
pub(crate) const SCALE_ID: u16 = 3624;
pub(crate) const SEEK_ID: u16 = 3523;

pub(super) fn update_colors(owner: Handle) {
    unsafe {
        let pane = GetDlgItem(owner, 3211);
        for slider in [GetDlgItem(pane, SCALE_ID as i32), GetDlgItem(owner, SEEK_ID as i32)] {
            if !slider.is_null() {
                // Trackbars cache their rendered channel and ticks between paints.
                SendMessageW(slider, WM_SYSCOLORCHANGE, 0, 0);
                InvalidateRect(slider, std::ptr::null(), 1);
            }
        }
    }
}

pub(crate) unsafe fn draw_ticks(owner: Handle, notification: isize) -> isize {
    let Some(header) = (notification as *const NMHDR).as_ref() else { return 0 };
    if header.code != NM_CUSTOMDRAW { return 0 }
    let draw = &*(notification as *const NMCUSTOMDRAW);
    if draw.dwDrawStage == CDDS_PREPAINT { return CDRF_NOTIFYITEMDRAW as isize }
    if draw.dwDrawStage != CDDS_ITEMPREPAINT { return 0 }
    let Some(paint) = NATIVE_COLORS.get().filter(|p| p.owner == owner) else { return 0 };

    // The classic trackbar paints black ticks even on a dark Buddy background.
    let slider = header.hwndFrom;
    let mut channel = RECT::default();
    let mut thumb = RECT::default();
    SendMessageW(slider, TBM_GETCHANNELRECT, 0, &mut channel as *mut _ as _);
    SendMessageW(slider, TBM_GETTHUMBRECT, 0, &mut thumb as *mut _ as _);
    let height = (thumb.bottom - thumb.top).max(1);
    let (_, field, ink, accent) = paint.colors;
    let active = windows_sys::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled(slider) != 0;
    let rail = chrome::mix(field, ink, 78);
    let knob = if active {accent} else {rail};
    if draw.dwItemSpec == TBCD_CHANNEL as usize {
        if channel.right <= channel.left {return CDRF_SKIPDEFAULT as isize}
        let middle = (thumb.top + thumb.bottom) / 2;
        let thickness = (height / 4).max(2);
        let groove = chrome::rect(channel.left, middle - thickness / 2, channel.right - channel.left, thickness);
        chrome::panel(draw.hdc, groove, thickness / 2, rail, rail);
        let filled = RECT {right: ((thumb.left+thumb.right)/2).clamp(groove.left,groove.right), ..groove};
        if filled.right > filled.left {chrome::panel(draw.hdc, filled, thickness / 2, knob, knob);}
        return CDRF_SKIPDEFAULT as isize
    }
    if draw.dwItemSpec == TBCD_THUMB as usize {
        let focused = windows_sys::Win32::UI::Input::KeyboardAndMouse::GetFocus() == slider;
        chrome::panel(draw.hdc, thumb, (thumb.right-thumb.left)/2, knob, if focused {ink} else {knob});
        return CDRF_SKIPDEFAULT as isize
    }
    if draw.dwItemSpec != TBCD_TICS as usize {return 0}
    let top = thumb.bottom + (height / 8).max(1);
    let length = (height / 4).max(2);
    let color = chrome::muted(paint.colors);
    let tick = |x, h| chrome::fill(draw.hdc, chrome::rect(x, top, 1, h), color);
    tick(channel.left, length + 1);
    tick(channel.right - 1, length + 1);
    let count = SendMessageW(slider, TBM_GETNUMTICS, 0, 0);
    for index in 0..count-2 {
        let x = SendMessageW(slider, TBM_GETTICPOS, index as _, 0);
        if x >= 0 { tick(x as i32, length); }
    }
    CDRF_SKIPDEFAULT as isize
}

pub(super) fn size_thumb(ui: &Ui, hwnd: Handle) {
    let length = ui.px(16);
    unsafe {
        if SendMessageW(hwnd, TBM_GETTHUMBLENGTH, 0, 0) != length as isize {
            SendMessageW(hwnd, TBM_SETTHUMBLENGTH, length as _, 0);
        }
    }
}

impl Steps {
    pub(super) fn playback(duration: i64) -> Self {
        let max = duration.clamp(0, i64::from(i32::MAX)) as i32;
        Self { min: 0, max, step: if max < 10 { 1 } else { 5 } }
    }

    pub(super) fn last(self) -> i32 {
        let span = self.max - self.min;
        span / self.step + i32::from(span % self.step != 0)
    }

    pub(super) fn value(self, position: i32) -> i32 {
        let offset = position.clamp(0, self.last()).saturating_mul(self.step);
        self.min + offset.min(self.max - self.min)
    }

    fn position(self, value: i32) -> i32 {
        let value = value.clamp(self.min, self.max);
        let lower = (value - self.min) / self.step;
        let upper = (lower + 1).min(self.last());
        // The final interval can be shorter than the others.
        if value - self.value(lower) < self.value(upper) - value { lower } else { upper }
    }

    pub(crate) fn snap(self, value: i32) -> i32 {
        self.value(self.position(value))
    }

    pub(super) fn configure(self, hwnd: Handle, tick_every: i32, page: i32) {
        unsafe {
            SendMessageW(hwnd, TBM_CLEARTICS, 0, 0);
            SendMessageW(hwnd, TBM_SETRANGEMAX, 0, self.last() as _);
            SendMessageW(hwnd, TBM_SETPAGESIZE, 0, page as _);
            // The native control draws the two endpoints itself.
            for mark in (tick_every..self.last()).step_by(tick_every as usize) {
                SendMessageW(hwnd, TBM_SETTIC, 0, mark as _);
            }
            InvalidateRect(hwnd, std::ptr::null(), 0);
        }
    }

    pub(super) fn set(self, hwnd: Handle, value: i32) {
        unsafe { SendMessageW(hwnd, TBM_SETPOS, 1, self.position(value) as _); }
    }

    pub(super) fn read(self, hwnd: Handle) -> i32 {
        const TBM_GETPOS: u32 = WM_USER;
        self.value(unsafe { SendMessageW(hwnd, TBM_GETPOS, 0, 0) } as i32)
    }
}

pub(crate) fn interface_scale(ui: &Ui) -> i32 {
    ISLAND_SCALE.snap(core::setting(ui, "scale", "100").parse().unwrap_or(100))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_scale_stop_round_trips_and_legacy_values_snap_to_the_nearest() {
        for position in 0..=20 {
            let value = 75 + 5 * position;
            assert_eq!(ISLAND_SCALE.value(position), value);
            assert_eq!(ISLAND_SCALE.position(value), position);
        }
        for (value, expected) in [(74, 75), (82, 80), (83, 85), (176, 175)] {
            assert_eq!(ISLAND_SCALE.snap(value), expected);
        }
    }

    #[test]
    fn playback_includes_the_exact_end_and_supports_short_clips() {
        for duration in [0, 1, 7, 9, 10, 11, 12, 183, 604800, i32::MAX] {
            let steps = Steps::playback(i64::from(duration));
            assert_eq!(steps.value(steps.last()), duration);
            assert_eq!(steps.position(duration), steps.last());
            assert_eq!(steps.snap(-1), 0);
            assert_eq!(steps.snap(i32::MAX), duration);
        }
        for second in 0..=9 {
            assert_eq!(Steps::playback(9).position(second), second);
        }
        let steps = Steps::playback(183);
        assert_eq!(steps.snap(178), 180);
        assert_eq!(steps.snap(181), 180);
        assert_eq!(steps.snap(182), 183);
    }
}
