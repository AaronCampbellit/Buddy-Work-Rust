use super::{preferences::button, scroll_pane::ScrollPane, *};
use std::cell::RefCell;
use windows_sys::Win32::Foundation::RECT;
const STATIC_NO_PREFIX: u32 = 0x80; // SS_NOPREFIX, display ampersands literally.
use windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow;

pub(super) const PANE: u16 = 3700;
pub(super) const CAPTURE: u16 = 3701;
const FOLDER: u16 = 3702;
const CHECK: u16 = 3703;
pub(super) const DOWNLOAD: u16 = 3704;

pub(super) struct Diagnostics {
    pane: ScrollPane,
    capture_title: Handle,
    capture_status: Handle,
    start: Handle,
    reports: Handle,
    report_title: Handle,
    report_body: Handle,
    update_title: Handle,
    update_status: Handle,
    check: Handle,
    download: Handle,
    preview: RefCell<String>,
}

impl Diagnostics {
    fn new(ui: &Ui) -> Self {
        let pane = ScrollPane::new(ui, PANE);
        let text = |name: &str, id, font| add(pane.hwnd, "STATIC", name, id, STATIC_NO_PREFIX, 0, font);
        Self {
            capture_title: text("Performance diagnostics", 3710, ui.fonts[1]),
            capture_status: text("", 3711, ui.fonts[0]),
            start: button(pane.hwnd, "Capture 15 seconds", CAPTURE, ui.fonts[0]),
            reports: button(pane.hwnd, "Open reports folder", FOLDER, ui.fonts[0]),
            report_title: text("Latest report", 3712, ui.fonts[4]),
            report_body: text("", 3713, ui.fonts[0]),
            update_title: text("Application updates", 3714, ui.fonts[1]),
            update_status: text("", 3715, ui.fonts[0]),
            check: button(pane.hwnd, "Check for update", CHECK, ui.fonts[0]),
            download: button(pane.hwnd, "Open release", DOWNLOAD, ui.fonts[0]),
            pane,
            preview: RefCell::default(),
        }
    }

    fn load(&self, ui: &Ui) {
        let text = match activity::diagnostics::latest(&ui.profile.join("diagnostics")) {
            Ok(Some(report)) => format!("{}\r\n{}", report.name, report.summary),
            Ok(None) => "Your first completed capture will appear here.".into(),
            Err(e) => format!("Could not read the latest report. {e}"),
        };
        self.preview.replace(text);
    }

    fn layout(&self, ui: &Ui, bounds: RECT) {
        let (status, running) = activity::capture_feedback();
        caption(self.capture_status, if status.is_empty() { "Record Buddy's memory, CPU time and handle count once a second." } else { &status });
        caption(self.report_body, &self.preview.borrow());
        let (message, url) = activity::update_feedback();
        caption(self.download,activity::download_caption());
        let version = format!("Installed version {}", env!("CARGO_PKG_VERSION"));
        caption(self.update_status, if message.is_empty() { &version } else { &message });
        unsafe {
            EnableWindow(self.start, (!running) as _);
            EnableWindow(self.check, (!activity::checking_for_update()) as _);
            EnableWindow(self.download, url.is_some() as _);
        }
        // Stack the sections when a large text scale leaves too little room for two columns.
        let side_by_side = bounds.right - bounds.left >= ui.px(676);
        let width = self.pane.layout(ui, bounds, if side_by_side { 205 } else { 327 });
        let column = if side_by_side { (width - 24) * 57 / 100 } else { width };
        let (update_x, update_y) = if side_by_side { (column + 24, 0) } else { (0, 207) };
        let update_width = width - update_x;
        let place = |h, x, y, w, ht| self.pane.place(ui, h, x, y, w, ht);
        let font_handles = [(self.capture_title,1),(self.capture_status,0),(self.report_title,4),
            (self.report_body,0),(self.update_title,1),(self.update_status,0)];
        for (handle, index) in font_handles {unsafe{
            if SendMessageW(handle, WM_GETFONT, 0, 0) as HFONT != ui.fonts[index] {
                SendMessageW(handle, WM_SETFONT, ui.fonts[index] as _, 1);
            }
        }}
        place(self.capture_title, 0, 0, column, 28);
        place(self.capture_status, 0, 32, column, 38);
        let half = (column - 8) / 2;
        place(self.start, 0, 73, half, 30);
        place(self.reports, half + 8, 73, column - half - 8, 30);
        place(self.report_title, 0, 115, column, 20);
        place(self.report_body, 0, 137, column, 66);
        place(self.update_title, update_x, update_y, update_width, 28);
        place(self.update_status, update_x, update_y + 32, update_width, 38);
        let half = (update_width - 8) / 2;
        place(self.check, update_x, update_y + 73, half, 30);
        place(self.download, update_x + half + 8, update_y + 73, update_width - half - 8, 30);
        show(self.pane.hwnd, true);
    }
}

impl Ui {
    pub(crate) fn reload_diagnostic_report(&self) {
        if let Some(view) = self.diagnostics.get() { view.load(self); }
    }

    pub(super) fn layout_diagnostics(&self, visible: bool, bounds: RECT) {
        if visible {
            let view = self.diagnostics.get_or_init(|| {
                let view = Diagnostics::new(self);
                view.load(self);
                view
            });
            view.layout(self, bounds);
        } else if let Some(view) = self.diagnostics.get() {
            show(view.pane.hwnd, false);
        }
    }

    pub(super) fn diagnostic_command(&mut self, id: u16, code: u16) -> bool {
        if self.page != "diagnostics" || code != BN_CLICKED as u16 { return false; }
        let key = match id { CAPTURE => "capture", FOLDER => "open", CHECK => "update", DOWNLOAD => "download", _ => return false };
        self.run_action(key);
        true
    }
}
