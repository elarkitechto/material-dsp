//! Per-instance controls outside the VST client area. Never enter plugin code from WndProc.
use super::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::Controls::{
    DRAWITEMSTRUCT, MEASUREITEMSTRUCT, ODS_CHECKED, ODS_HOTLIGHT, ODS_SELECTED, ODT_MENU,
};
const TOOLBAR_GAP: i32 = 5;
const TITLE: u32 = GRID;
const TITLE_TEXT: u32 = 0xffffff;
const PANEL: u32 = 0x252422;
const MINT: u32 = 0xc9f49d;
const TEXT: u32 = 0xe4e9de;
const HOVER: u32 = 0x445028;
// COLORREF values from Menta's panel, grid and secondary text palette.
const GRID: u32 = 0x393834;
const DIM: u32 = 0x999f94;
const RAISED: u32 = 0x2e2d2a;
const INK: u32 = 0xcacfc6;
const QUIET: u32 = 0x83897f;
const TAG: usize = 0xABCD0000;
fn directory() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Menta/Presets"))
}
fn stem(path: &std::path::Path) -> String {
    path.file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}
fn item(id: usize) -> *const u16 {
    (TAG + id) as *const u16
}

use plughost_core::{PluginState, StatePurpose};
use std::{
    cell::RefCell,
    path::PathBuf,
    sync::mpsc::{self, Receiver},
};
type Choice = Result<Option<PathBuf>, String>;
#[derive(Default)]
pub(super) struct Bar {
    pub pending: Cell<usize>,
    dialog: RefCell<Option<(usize, Receiver<Choice>)>>,
    other: RefCell<Option<PluginState>>,
    b: Cell<bool>,
    layout: Cell<(u32, i32, bool)>,
    inset: Cell<i32>,
    menu: Cell<HMENU>,
    tips: Cell<HWND>,
    tip_font: Cell<HFONT>,
    tip_dpi: Cell<i32>,
    drag: Cell<Option<(i32, i32)>>,
    level: Cell<i32>,
    slot: Cell<usize>,
    hover: Cell<usize>,
    current: RefCell<Option<PathBuf>>,
    alternate: RefCell<Option<PathBuf>>,
    files: RefCell<Vec<PathBuf>>,
    standard: std::sync::Arc<std::sync::Mutex<Vec<PathBuf>>>,
    class: RefCell<String>,
    brush: Cell<HBRUSH>,
}
fn matches_class(p: &std::path::Path, class: &str) -> bool {
    use std::io::Read;
    let mut header = [0u8; 40];
    p.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("vstpreset"))
        && std::fs::File::open(p)
            .and_then(|mut f| f.read_exact(&mut header))
            .is_ok()
        && &header[..4] == b"VST3"
        && header[8..].eq_ignore_ascii_case(class.as_bytes())
}
impl Bar {
    pub fn install(&self, h: HWND, compat: bool, zoom: u32, class: &str, vendor: &str, name: &str) {
        *self.class.borrow_mut() = class.to_owned();
        if let Some(roots) = std::env::var_os("MENTA_PRESET_ROOTS") {
            let vendor = vendor.to_owned();
            let name = name.to_owned();
            let output = std::sync::Arc::downgrade(&self.standard);
            let class = class.to_string();
            std::thread::spawn(move || {
                let mut dirs: Vec<_> = std::env::split_paths(&roots)
                    .filter(|p| p.is_absolute())
                    .collect();
                dirs.reverse();
                let mut fast = Vec::new();
                if [&vendor, &name].iter().all(|s| {
                    !s.is_empty() && *s != "." && *s != ".." && !s.contains(['/', '\\', ':'])
                }) {
                    fast.extend(dirs.iter().map(|root| root.join(&vendor).join(&name)));
                }
                let mut seen = std::collections::HashSet::new();
                dirs.extend(fast);
                while let Some(dir) = dirs.pop() {
                    if !seen.insert(dir.clone()) {
                        continue;
                    }
                    let Ok(entries) = std::fs::read_dir(dir) else {
                        continue;
                    };
                    for entry in entries.flatten() {
                        if output.strong_count() == 0 {
                            return;
                        }
                        let Ok(kind) = entry.file_type() else {
                            continue;
                        };
                        if kind.is_dir() {
                            dirs.push(entry.path());
                        } else if kind.is_file()
                            && matches_class(&entry.path(), &class)
                            && let Some(out) = output.upgrade()
                            && let Ok(mut list) = out.lock()
                        {
                            list.push(entry.path());
                        }
                    }
                }
            });
        }
        #[link(name = "dwmapi")]
        unsafe extern "system" {
            fn DwmSetWindowAttribute(h: HWND, k: u32, v: *const i32, n: u32) -> i32;
        }
        // SAFETY: the parent owns its menus. The brush lives until after DestroyWindow.
        unsafe {
            for (key, color) in [(20, 1), (35, TITLE), (36, TITLE_TEXT), (34, TITLE)] {
                DwmSetWindowAttribute(h, key, &(color as i32), 4);
            }
            let bar = CreateMenu();
            let presets = CreatePopupMenu();
            let view = CreatePopupMenu();
            if bar.is_null() || presets.is_null() || view.is_null() {
                return;
            }
            let brush = CreateSolidBrush(PANEL);
            self.brush.set(brush);
            let info = MENUINFO {
                cbSize: size_of::<MENUINFO>() as u32,
                fMask: MIM_BACKGROUND,
                hbrBack: brush,
                ..Default::default()
            };
            for m in [bar, presets, view] {
                SetMenuInfo(m, &info);
            }
            for (id, n) in [(4106, 100), (4107, 125), (4108, 150), (4109, 200)] {
                AppendMenuW(
                    view,
                    MF_OWNERDRAW | if n == zoom && !compat { MF_CHECKED } else { 0 },
                    id,
                    item(id),
                );
            }
            AppendMenuW(view, MF_SEPARATOR, 0, null_mut());
            AppendMenuW(
                view,
                MF_OWNERDRAW | if compat { MF_CHECKED } else { 0 },
                4105,
                item(4105),
            );
            Self::commands(bar, presets, view);
            AppendMenuW(presets, MF_OWNERDRAW, 4101, item(4101));
            self.menu.set(bar);
        }
    }
    pub fn menu(&self) -> HMENU {
        self.menu.get()
    }
    pub fn height(h: HWND) -> i32 {
        Self::title_height(h) * 2
    }
    pub fn title_height(h: HWND) -> i32 {
        unsafe { (GetDpiForWindow(h) as i32 * 36 + 48) / 96 }
    }
    pub fn reflow(&self, h: HWND, width: u32) {
        let dpi = unsafe { GetDpiForWindow(h) }.max(1);
        let available = (width.saturating_mul(96) / dpi) as i32;
        let side = unsafe { GetPropW(h, w!("Menta.SC")) as usize } >= 2;
        let inset = ((available - 212) / 2).clamp(0, TOOLBAR_GAP);
        self.inset.set(inset);
        let compact = available < 485;
        let icons = if available < 320 { 20 } else { 26 };
        let fixed = if available < 320 { 0 } else { 12 }
            + icons * (if side { 8 } else { 6 })
            + if compact { 52 } else { 66 }
            + 16;
        let field = (available - 2 * inset - fixed).clamp(0, 288);
        self.layout.set((dpi, field, compact));
        self.labels(h);
        self.update_tips(h);
    }
    fn bounds(&self, h: HWND) -> [(usize, RECT); 11] {
        let mut r = RECT::default();
        unsafe {
            GetClientRect(h, &mut r);
        }
        let (dpi, field, compact) = self.layout.get();
        let sc = |n: i32| (n * dpi as i32 + 48) / 96;
        let side = unsafe { GetPropW(h, w!("Menta.SC")) as usize } >= 2;
        let inset = self.inset.get();
        let icon = if r.right < sc(320) { 20 } else { 26 };
        let area = |l, r| RECT {
            left: sc(l),
            right: sc(r),
            top: Self::title_height(h),
            bottom: Self::height(h),
        };
        let ab = inset + icon + 4;
        let copy = ab + icon + if r.right < sc(320) { 0 } else { 12 };
        let send = copy + icon + 4;
        let preset = send + if side { 2 * icon + 4 } else { 0 };
        let a = preset + field;
        let end = a + 3 * icon;
        [
            (4112, area(inset, inset + icon)),
            (1, area(preset, a)),
            (4102, area(a, a + icon)),
            (4110, area(a + icon, a + 2 * icon)),
            (4111, area(a + 2 * icon, end)),
            (4103, area(copy, copy + icon)),
            (4104, area(ab, copy)),
            (
                2,
                RECT {
                    left: sc(end).max(r.right - sc(inset + if compact { 52 } else { 66 })),
                    right: r.right - sc(inset),
                    top: Self::title_height(h),
                    bottom: Self::height(h),
                },
            ),
            (
                4115,
                if side {
                    area(send + icon, send + 2 * icon)
                } else {
                    RECT::default()
                },
            ),
            (
                4116,
                if side {
                    area(send, send + icon)
                } else {
                    RECT::default()
                },
            ),
            (
                4114,
                RECT {
                    left: r.right - sc(42),
                    right: r.right - sc(14),
                    top: sc(4),
                    bottom: sc(32),
                },
            ),
        ]
    }
    fn update_tips(&self, h: HWND) {
        unsafe {
            if !self.tips.get().is_null() { return; }
            // Static centrado, sin foco, sin prefijos ni dependencia de comctl32.
            let tip = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT,
                w!("STATIC"), null_mut(), WS_POPUP | 0x0001 | 0x0200 | 0x0080,
                0, 0, 0, 0, h, null_mut(), null_mut(), null_mut());
            if !tip.is_null() {
                self.tips.set(tip);
                SetPropW(h, w!("Menta.Tip"), tip);
            }
        }
    }
    pub fn tip_color(&self, dc: HDC, window: HWND) -> Option<isize> {
        if window != self.tips.get() || window.is_null() { return None; }
        unsafe {
            SetBkColor(dc, GRID);
            SetTextColor(dc, TITLE_TEXT);
            SetDCBrushColor(dc, GRID);
            Some(GetStockObject(DC_BRUSH) as isize)
        }
    }
    pub fn tip(&self, h: HWND, id: usize) {
        let tip = self.tips.get();
        if tip.is_null() { return; }
        let level = format!("{:+.1} dB", self.level.get() as f32 / 10.);
        let text = match id {
            4104 if self.b.get() => "Switch to A",
            4104 => "Switch to B",
            4103 if self.b.get() => "Copy from A",
            4103 => "Copy from B",
            4116 => "Raw Sidechain",
            4115 if self.drag.get().is_some() => &level,
            4115 => "Sidechain Input",
            4112 => "Bypass effect",
            4102 => "Save preset",
            4110 => "Delete preset",
            4111 => "Save favorite",
            1 => "Choose a preset",
            2 => "View options",
            _ => {
                unsafe { ShowWindow(tip, SW_HIDE); }
                return;
            }
        };
        let Some((_, r)) = self.bounds(h).into_iter().find(|(k,_)| *k == id) else { return };
        unsafe {
            let mut pt = windows_sys::Win32::Foundation::POINT { x: r.left, y: r.bottom + 4 };
            ClientToScreen(h, &mut pt);
            let dpi = GetDpiForWindow(h) as i32;
            let sc = |v: i32| (v * dpi + 48) / 96;
            if self.tip_dpi.replace(dpi) != dpi {
                let font = CreateFontW(-sc(12), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, w!("Inter"));
                SendMessageW(tip, WM_SETFONT, font as _, 0);
                let old = self.tip_font.replace(font);
                if !old.is_null() { DeleteObject(old); }
            }
            let buf: Vec<_> = text.encode_utf16().chain([0]).collect();
            let dc = GetDC(tip);
            let old = SelectObject(dc, self.tip_font.get());
            let mut size = RECT::default();
            DrawTextW(dc, buf.as_ptr(), -1, &mut size, DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX);
            SelectObject(dc, old);
            ReleaseDC(tip, dc);
            let width = if self.drag.get().is_some() { sc(88) } else { size.right + sc(20) };
            let height = sc(26);
            let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as _, ..Default::default() };
            if GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut info) != 0 {
                pt.x = pt.x.min(info.rcWork.right - width).max(info.rcWork.left);
                if pt.y + height > info.rcWork.bottom { pt.y -= height + sc(42); }
            }
            SetWindowTextW(tip, buf.as_ptr());
            SetWindowPos(tip, HWND_TOPMOST, pt.x, pt.y, width, height, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        }
    }
    pub fn sync(&self, h: HWND, slot: usize, value: i32) {
        self.slot.set(slot);
        unsafe {
            SetPropW(h, w!("Menta.Slot"), slot as _);
            if self.drag.get().is_none() && GetPropW(h, w!("Menta.Change")).is_null() {
                self.level.set(value - 601);
                SetPropW(h, w!("Menta.Level"), value as _);
            }
        }
        self.labels(h);
    }
    fn change(&self, h: HWND, value: i32) {
        let db = value.clamp(-600, 120);
        if self.level.replace(db) == db { return; }
        unsafe {
            SetPropW(h, w!("Menta.Level"), (db + 601) as _);
            SetPropW(h, w!("Menta.Change"), (db + 601) as _);
        }
        if let Some((_, knob)) = self.bounds(h).into_iter().find(|(id, _)| *id == 4115) {
            unsafe { InvalidateRect(h, &knob, 0); }
        }
        self.tip(h, 4115);
    }
    pub fn pointer(&self, h: HWND, msg: u32, id: usize, y: i32) -> bool {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{SetCapture, ReleaseCapture};
        unsafe {
            if GetPropW(h, w!("Menta.SC")) as usize != 3 {
                if self.drag.take().is_some() {
                    ReleaseCapture();
                    self.tip(h, 0);
                }
                return id == 4115 && msg != WM_MOUSEMOVE;
            }
            if let Some((start, db)) = self.drag.get() {
                if msg == WM_MOUSEMOVE {
                    self.change(h, db + (start - y) * 3 * 96 / GetDpiForWindow(h).max(1) as i32);
                } else if matches!(msg, WM_LBUTTONUP | WM_CAPTURECHANGED | WM_CANCELMODE) {
                    self.drag.set(None);
                    if msg != WM_CAPTURECHANGED { ReleaseCapture(); }
                    self.tip(h, 0);
                }
                return true;
            }
            if id == 4115 && msg == WM_LBUTTONDOWN {
                self.drag.set(Some((y, self.level.get())));
                SetCapture(h);
                self.tip(h, id);
                return true;
            }
            if id == 4115 && msg == WM_LBUTTONDBLCLK {
                self.change(h, 0);
                return true;
            }
        }
        false
    }
    fn deletable(&self) -> bool {
        self.current.borrow().as_ref().is_some_and(|p| {
            p.parent() == directory().as_deref()
                && p.extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("vstpreset"))
        })
    }
    pub fn sidechain(&self, h: HWND, state: usize) {
        unsafe {
            SetPropW(h, w!("Menta.SC"), state as _);
        }
        let mut r = RECT::default();
        unsafe {
            GetClientRect(h, &mut r);
        }
        self.reflow(h, r.right.max(0) as u32);
    }
    pub fn bypass(&self, h: HWND, on: bool) {
        unsafe {
            if on {
                RemovePropW(h, w!("Menta.Bypass"));
            } else {
                SetPropW(h, w!("Menta.Bypass"), 1usize as _);
            }
        }
        self.labels(h);
    }
    pub fn hit(&self, h: HWND, x: i32, y: i32) -> usize {
        self.bounds(h)
            .into_iter()
            .find(|(_, r)| x >= r.left && x < r.right && y >= r.top && y < r.bottom)
            .map_or(0, |(id, _)| id)
    }
    pub fn hover(&self, h: HWND, id: usize) {
        if self.hover.replace(id) != id {
            if self.drag.get().is_none() {
                self.tip(h, 0);
                unsafe {
                    KillTimer(h, 0x4d54);
                    if id != 0 { SetTimer(h, 0x4d54, 380, None); }
                }
            }
            self.labels(h);
        }
    }
    pub fn show_hover(&self, h: HWND) {
        unsafe { KillTimer(h, 0x4d54); }
        self.tip(h, if self.drag.get().is_some() { 4115 } else { self.hover.get() });
    }
    pub fn activate(&self, h: HWND, id: usize) {
        self.tip(h, 0);
        if id == 4114 {
            unsafe {
                PostMessageW(h, WM_CLOSE, 0, 0);
            }
            return;
        }
        if matches!(id, 4111 | 4112 | 4116) {
            unsafe {
                if id != 4112 {
                    if let Ok(pid) = std::env::var("MENTA_UI_PID")
                        .unwrap_or_default()
                        .parse::<u32>()
                    {
                        AllowSetForegroundWindow(pid);
                    }
                    SetPropW(
                        h,
                        if id == 4116 {
                            w!("Menta.SCToggle")
                        } else {
                            w!("Menta.Favorite")
                        },
                        1usize as _,
                    );
                } else {
                    SetPropW(h, w!("Menta.Toggle"), 1usize as _);
                }
            }
            return;
        }
        if id == 4110 {
            if !self.deletable() || self.busy() {
                return;
            }
            unsafe {
                let m = CreatePopupMenu();
                let r = self.bounds(h)[3].1;
                let mut pt = windows_sys::Win32::Foundation::POINT {
                    x: r.left,
                    y: r.bottom,
                };
                ClientToScreen(h, &mut pt);
                AppendMenuW(m, MF_OWNERDRAW, 4110, item(4110));
                AppendMenuW(m, MF_OWNERDRAW, 4113, item(4113));
                let cmd = TrackPopupMenu(
                    m,
                    TPM_RETURNCMD | TPM_NONOTIFY,
                    pt.x,
                    pt.y,
                    0,
                    h,
                    null_mut(),
                );
                DestroyMenu(m);
                if cmd == 4110 {
                    self.pending.set(4110);
                }
            }
            return;
        }
        if id == 4103 && self.other.borrow().is_none() {
            return;
        }
        if matches!(id, 4102 | 4103 | 4104) {
            self.pending.set(id);
            return;
        }
        let Some((_, r)) = self.bounds(h).into_iter().find(|(n, _)| *n == id) else {
            return;
        };
        unsafe {
            let m = GetSubMenu(self.menu(), if id == 1 { 0 } else { 3 });
            if m.is_null() {
                return;
            }
            let mut pt = windows_sys::Win32::Foundation::POINT {
                x: if id == 1 { r.left } else { r.right },
                y: r.bottom,
            };
            ClientToScreen(h, &mut pt);
            if id == 2 {
                let compact = self.bounds(h)[5].1;
                let hidden = compact.left == compact.right;
                if hidden && GetMenuState(m, 4103, MF_BYCOMMAND) == u32::MAX {
                    AppendMenuW(m, MF_SEPARATOR, 0, null_mut());
                    for cmd in [4103, 4104] {
                        AppendMenuW(m, MF_OWNERDRAW, cmd, item(cmd));
                    }
                } else if !hidden && GetMenuState(m, 4103, MF_BYCOMMAND) != u32::MAX {
                    for _ in 0..3 {
                        DeleteMenu(m, (GetMenuItemCount(m) - 1) as u32, MF_BYPOSITION);
                    }
                }
            }
            self.hover(h, id);
            TrackPopupMenu(
                m,
                if id == 1 {
                    TPM_LEFTALIGN
                } else {
                    TPM_RIGHTALIGN
                },
                pt.x,
                pt.y,
                0,
                h,
                null_mut(),
            );
            self.hover(h, 0);
        }
    }
    fn draw_icon(&self, h: HWND, dc: HDC, r: RECT, id: usize, samples: i32) {
        use windows_sys::Win32::Foundation::POINT;
        unsafe {
            let saved = SaveDC(dc);
            let dpi = GetDpiForWindow(h) as f32 * samples as f32 / 96.;
            let x = (r.left + r.right) / 2;
            let y = r.bottom / 2;
            let enabled = match id {
                4110 => self.deletable(),
                4103 => self.other.borrow().is_some(),
                4115 => GetPropW(h, w!("Menta.SC")) as usize == 3,
                _ => true,
            };
            let hot = self.hover.get() == id && enabled;
            let active = match id {
                4112 => GetPropW(h, w!("Menta.Bypass")).is_null(),
                4104 => self.b.get(),
                4116 => GetPropW(h, w!("Menta.SC")) as usize == 3,
                _ => false,
            };
            let color = if !enabled {
                0x525657
            } else if id == 4114 {
                TITLE_TEXT
            } else if hot || active {
                MINT
            } else {
                DIM
            };
            SelectObject(dc, GetStockObject(NULL_PEN));
            if hot {
                let b = CreateSolidBrush(RAISED);
                let old = SelectObject(dc, b);
                let half = ((14. * dpi) as i32).min((r.right - r.left) / 2);
                RoundRect(
                    dc,
                    x - half,
                    y - half,
                    x + half,
                    y + half,
                    (8. * dpi) as i32,
                    (8. * dpi) as i32,
                );
                SelectObject(dc, old);
                DeleteObject(b);
            }
            let pen = CreatePen(PS_SOLID, (1.35 * dpi).round() as i32, color);
            SelectObject(dc, pen);
            SelectObject(dc, GetStockObject(NULL_BRUSH));
            let unit = dpi * 0.75;
            let point = |a: f32, b: f32| POINT {
                x: x + ((a - 12.) * unit).round() as i32,
                y: y + ((b - 12.) * unit).round() as i32,
            };
            let path = |coords: &[(i32, i32)]| {
                let pts: Vec<_> = coords
                    .iter()
                    .map(|&(a, b)| point(a as f32, b as f32))
                    .collect();
                Polyline(dc, pts.as_ptr(), pts.len() as i32);
            };
            match id {
                // Contornos Lucide a 24 unidades. Véase assets/Lucide-LICENSE.txt.
                4104 => {
                    // ArrowLeftRight y banco activo en un único botón.
                    let wide = (r.right - r.left) as f32 > 30. * dpi;
                    if wide {
                        path(&[(1, 3), (-3, 7), (1, 11)]);
                        path(&[(-3, 7), (13, 7)]);
                        path(&[(9, 21), (13, 17), (9, 13)]);
                        path(&[(13, 17), (-3, 17)]);
                    }
                    let a = if wide { 18 } else { 7 };
                    if self.b.get() {
                        path(&[
                            (a, 5),
                            (a + 6, 5),
                            (a + 9, 7),
                            (a + 9, 10),
                            (a + 6, 12),
                            (a, 12),
                            (a + 7, 12),
                            (a + 10, 14),
                            (a + 10, 17),
                            (a + 7, 19),
                            (a, 19),
                            (a, 5),
                        ]);
                    } else {
                        path(&[(a, 19), (a + 5, 5), (a + 10, 19)]);
                        path(&[(a + 2, 14), (a + 8, 14)]);
                    }
                }
                4103 => {
                    // Copy
                    let tl = point(8., 8.);
                    let br = point(22., 22.);
                    let radius = (4. * unit).round() as i32;
                    RoundRect(dc, tl.x, tl.y, br.x, br.y, radius, radius);
                    path(&[
                        (4, 16),
                        (3, 16),
                        (2, 15),
                        (2, 4),
                        (3, 2),
                        (14, 2),
                        (16, 3),
                        (16, 4),
                    ]);
                }
                4116 => {
                    // AudioLines
                    for (x, y, end) in [
                        (2, 10, 13),
                        (6, 6, 17),
                        (10, 3, 21),
                        (14, 8, 15),
                        (18, 5, 18),
                        (22, 10, 13),
                    ] {
                        path(&[(x, y), (x, end)]);
                    }
                }
                4115 => {
                    let angle = |i: i32| (135. + 270. * i as f32 / 720.).to_radians();
                    let at = |i, radius: f32| {
                        let a = angle(i);
                        point(12. + radius * a.cos(), 12. + radius * a.sin())
                    };
                    let value = self.level.get() + 600;
                    let base = CreatePen(PS_SOLID, (1.8 * dpi).round() as i32, 0x605d59);
                    let accent = CreatePen(PS_SOLID, (1.8 * dpi).round() as i32,
                        if enabled { MINT } else { 0x666866 });
                    for (p, end) in [(base, 720), (accent, value)] {
                        SelectObject(dc, p);
                        let pts = std::array::from_fn::<_, 49, _>(|n| at(end * n as i32 / 48, 10.));
                        Polyline(dc, pts.as_ptr(), pts.len() as i32);
                    }
                    Polyline(dc, [at(value, 2.), at(value, 7.)].as_ptr(), 2);
                    SelectObject(dc, pen);
                    DeleteObject(base);
                    DeleteObject(accent);
                }
                4114 => {
                    path(&[(6, 6), (18, 18)]);
                    path(&[(18, 6), (6, 18)]);
                }
                4102 => {
                    path(&[
                        (5, 3),
                        (15, 3),
                        (21, 9),
                        (21, 19),
                        (19, 21),
                        (5, 21),
                        (3, 19),
                        (3, 5),
                        (5, 3),
                    ]);
                    path(&[(7, 3), (7, 8), (15, 8)]);
                    path(&[(7, 21), (7, 13), (17, 13), (17, 21)]);
                }
                4110 => {
                    path(&[(3, 6), (21, 6)]);
                    path(&[(5, 6), (5, 20), (7, 22), (17, 22), (19, 20), (19, 6)]);
                    path(&[(8, 6), (8, 3), (16, 3), (16, 6)]);
                    path(&[(10, 11), (10, 17)]);
                    path(&[(14, 11), (14, 17)]);
                }
                4111 => path(&[
                    (12, 2),
                    (15, 9),
                    (22, 9),
                    (17, 14),
                    (18, 21),
                    (12, 17),
                    (6, 21),
                    (7, 14),
                    (2, 9),
                    (9, 9),
                    (12, 2),
                ]),
                _ => {
                    let pts: Vec<_> = (0..=32)
                        .map(|i| {
                            let t = 0.75 + i as f32 * (std::f32::consts::TAU - 1.5) / 32.;
                            point(12. + 9. * t.sin(), 12. - 9. * t.cos())
                        })
                        .collect();
                    Polyline(dc, pts.as_ptr(), pts.len() as i32);
                    path(&[(12, 2), (12, 12)]);
                }
            }
            RestoreDC(dc, saved);
            DeleteObject(pen);
        }
    }
    pub fn paint(&self, h: HWND) {
        unsafe {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(h, &mut ps);
            let mut client = RECT::default();
            GetClientRect(h, &mut client);
            client.bottom = Self::height(h);
            // El mando ya pinta su fondo en memoria. No mostrar un rectángulo vacío
            // entre el borrado de la barra y la copia del fotograma final.
            let saved_clip = SaveDC(dc);
            if saved_clip != 0 {
                if let Some((_, r)) = self.bounds(h).into_iter().find(|(id, _)| *id == 4115) {
                    ExcludeClipRect(dc, r.left, r.top, r.right, r.bottom);
                }
            }
            FillRect(dc, &client, self.brush.get());
            if saved_clip != 0 { RestoreDC(dc, saved_clip); }
            let mut title = RECT {
                bottom: Self::title_height(h),
                ..client
            };
            SetDCBrushColor(dc, TITLE);
            FillRect(dc, &title, GetStockObject(DC_BRUSH));
            let dpi = GetDpiForWindow(h) as i32;
            let sc = |n: i32| (n * dpi + 48) / 96;
            title.left += sc(16);
            title.right -= sc(58);
            let mut name = [0u16; 512];
            let len = GetWindowTextW(h, name.as_mut_ptr(), name.len() as i32);
            let slot = self.slot.get();
            let mut caption = String::from_utf16_lossy(&name[..len as usize]);
            if slot > 0 { caption = format!("Slot {slot:02}  ·  {caption}"); }
            let name: Vec<_> = caption.encode_utf16().collect();
            let len = name.len() as i32;
            let font = CreateFontW(-sc(11), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, w!("Inter"));
            let old = SelectObject(dc, font);
            SetBkMode(dc, TRANSPARENT as i32);
            SetTextColor(dc, TITLE_TEXT);
            DrawTextW(
                dc,
                name.as_ptr(),
                len,
                &mut title,
                DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS,
            );
            SelectObject(dc, old);
            DeleteObject(font);
            for (id, rc) in self.bounds(h) {
                let w = rc.right - rc.left;
                let height = rc.bottom - rc.top;
                if w <= 0
                    || height <= 0
                    || rc.right <= ps.rcPaint.left
                    || rc.left >= ps.rcPaint.right
                {
                    continue;
                }
                let render = |target, rect: RECT, samples| {
                    if matches!(id,4102..=4104|4110..=4112|4114..=4116) {
                        SetDCBrushColor(target, if id == 4114 { TITLE } else { PANEL });
                        FillRect(target, &rect, GetStockObject(DC_BRUSH));
                        self.draw_icon(h, target, rect, id, samples);
                    } else {
                        let mut item = DRAWITEMSTRUCT {
                            CtlType: ODT_MENU,
                            itemData: TAG + id,
                            hDC: target,
                            rcItem: rect,
                            itemState: if self.hover.get() == id {
                                ODS_HOTLIGHT
                            } else {
                                0
                            },
                            ..Default::default()
                        };
                        self.draw_scaled(
                            h,
                            WM_DRAWITEM,
                            (&mut item as *mut DRAWITEMSTRUCT) as LPARAM,
                            samples,
                        );
                    }
                };
                // Supersample only the host controls. The VST child and all hit
                // testing stay in the original window coordinate system.
                const N: i32 = 4;
                let mem = CreateCompatibleDC(dc);
                if mem.is_null() {
                    render(dc, rc, 1);
                    continue;
                }
                let bitmap = CreateCompatibleBitmap(dc, w * N, height * N);
                if bitmap.is_null() {
                    DeleteDC(mem);
                    render(dc, rc, 1);
                    continue;
                }
                let old = SelectObject(mem, bitmap);
                render(
                    mem,
                    RECT {
                        left: 0,
                        top: 0,
                        right: w * N,
                        bottom: height * N,
                    },
                    N,
                );
                let saved = SaveDC(dc);
                SetStretchBltMode(dc, HALFTONE as i32);
                SetBrushOrgEx(dc, 0, 0, null_mut());
                let ok = StretchBlt(
                    dc,
                    rc.left,
                    rc.top,
                    w,
                    height,
                    mem,
                    0,
                    0,
                    w * N,
                    height * N,
                    SRCCOPY,
                );
                RestoreDC(dc, saved);
                SelectObject(mem, old);
                DeleteObject(bitmap);
                DeleteDC(mem);
                if ok == 0 {
                    render(dc, rc, 1);
                }
            }
            EndPaint(h, &ps);
        }
    }
    unsafe fn commands(bar: HMENU, presets: HMENU, view: HMENU) {
        unsafe {
            AppendMenuW(bar, MF_POPUP | MF_OWNERDRAW, presets as usize, item(1));
            AppendMenuW(bar, MF_OWNERDRAW, 4103, item(4103));
            AppendMenuW(bar, MF_OWNERDRAW, 4104, item(4104));
            AppendMenuW(
                bar,
                MF_POPUP | MF_OWNERDRAW | MF_RIGHTJUSTIFY,
                view as usize,
                item(2),
            );
        }
    }
    pub fn busy(&self) -> bool {
        self.dialog.borrow().is_some()
    }
    fn labels(&self, h: HWND) {
        unsafe {
            let mut rect = RECT::default();
            GetClientRect(h, &mut rect);
            rect.bottom = Self::height(h);
            InvalidateRect(h, &rect, 0);
        }
    }
    fn index_path(&self) -> Option<PathBuf> {
        let id = self.class.borrow();
        if id.len() != 32 || !id.bytes().all(|v| v.is_ascii_hexdigit()) {
            return None;
        }
        Some(directory()?.join(format!("{id}.paths")))
    }
    fn remember(&self, path: &std::path::Path) {
        use std::io::Write;
        if let Some(index) = self.index_path()
            && path.parent() != index.parent()
            && !std::fs::read_to_string(&index)
                .unwrap_or_default()
                .lines()
                .any(|v| std::path::Path::new(v) == path)
            && let Ok(mut f) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(index)
        {
            let _ = writeln!(f, "{}", path.display());
        }
    }
    pub fn populate(&self, menu: HMENU) {
        let mut files = Vec::new();
        if let Some(dir) = directory()
            && let Ok(entries) = std::fs::read_dir(dir)
        {
            files.extend(entries.flatten().map(|e| e.path()));
        }
        if let Some(path) = self.index_path()
            && let Ok(list) = std::fs::read_to_string(path)
        {
            files.extend(list.lines().map(PathBuf::from));
        }
        let class = self.class.borrow();
        files.retain(|p| matches_class(p, &class));
        if let Ok(standard) = self.standard.lock() {
            files.extend(standard.iter().cloned());
        }
        files.sort();
        files.dedup();
        files.sort_by_cached_key(|p| stem(p).to_lowercase());
        files.dedup();
        files.truncate(55800);
        let n = files.len();
        *self.files.borrow_mut() = files;
        unsafe {
            for _ in 0..GetMenuItemCount(menu) {
                DeleteMenu(menu, 0, MF_BYPOSITION);
            }
            for i in 0..n {
                let selected = self.current.borrow().as_ref() == self.files.borrow().get(i);
                AppendMenuW(
                    menu,
                    MF_OWNERDRAW | if selected { MF_CHECKED } else { 0 },
                    4200 + i,
                    item(4200 + i),
                );
            }
            if n != 0 {
                AppendMenuW(menu, MF_SEPARATOR, 0, null_mut());
            }
            for id in [4101] {
                AppendMenuW(menu, MF_OWNERDRAW, id, item(id));
            }
        }
    }
    pub fn draw(&self, h: HWND, msg: u32, param: LPARAM) -> bool {
        self.draw_scaled(h, msg, param, 1)
    }
    fn draw_scaled(&self, h: HWND, msg: u32, param: LPARAM, samples: i32) -> bool {
        // SAFETY: Windows provides the matching owner-draw structure for this message.
        unsafe {
            let scale = |n: i32| (n * samples * GetDpiForWindow(h) as i32 + 48) / 96;
            let (_, field, compact) = self.layout.get();
            if msg == WM_MEASUREITEM {
                let m = &mut *(param as *mut MEASUREITEMSTRUCT);
                if m.CtlType != ODT_MENU || m.itemData >> 16 != TAG >> 16 {
                    return false;
                }
                let id = m.itemData & 65535;
                m.itemWidth = scale(match id {
                    1 => field.max(56),
                    2 => {
                        if compact {
                            36
                        } else {
                            48
                        }
                    }
                    4103 => {
                        if compact {
                            32
                        } else {
                            64
                        }
                    }
                    4104 => {
                        if compact {
                            32
                        } else {
                            76
                        }
                    }
                    _ => field.max(210),
                }) as u32;
                m.itemHeight = scale(if matches!(id, 1 | 2 | 4103 | 4104) {
                    24
                } else {
                    25
                }) as u32;
                return true;
            }
            let d = &*(param as *const DRAWITEMSTRUCT);
            if d.CtlType != ODT_MENU || d.itemData >> 16 != TAG >> 16 {
                return false;
            }
            let id = d.itemData & 65535;
            let label = match id {
                1 => self
                    .current
                    .borrow()
                    .as_ref()
                    .map(|p| stem(p))
                    .unwrap_or_else(|| "Custom".into()),
                2 => "View".into(),
                4110 => format!(
                    "Delete “{}”?",
                    self.current
                        .borrow()
                        .as_ref()
                        .map(|p| stem(p))
                        .unwrap_or_default()
                ),
                4113 => "Cancel".into(),
                4101 => "Load…".into(),
                4102 => "Save As…".into(),
                4103 => if self.b.get() {
                    "Replace B with settings from A"
                } else {
                    "Replace A with settings from B"
                }
                .into(),
                4104 => if self.b.get() {
                    "Compare: B"
                } else {
                    "Compare: A"
                }
                .into(),
                4105 => "Use Windows scaling".into(),
                4106..=4109 => format!("{}%", [100, 125, 150, 200][id - 4106]),
                4200.. => self
                    .files
                    .borrow()
                    .get(id - 4200)
                    .map(|p| stem(p))
                    .unwrap_or_default(),
                _ => return false,
            };
            let dc = d.hDC;
            let saved = SaveDC(dc);
            let mut r = d.rcItem;
            let fill = |r: &RECT, color| {
                SetDCBrushColor(dc, color);
                FillRect(dc, r, GetStockObject(DC_BRUSH));
            };
            let hot = d.itemState & (ODS_SELECTED | ODS_HOTLIGHT) != 0;
            let checked = d.itemState & ODS_CHECKED != 0;
            fill(&r, if hot && id != 1 { HOVER } else { PANEL });
            if matches!(id, 4104 | 2) && !hot {
                fill(
                    &RECT {
                        left: r.left,
                        right: r.left + samples,
                        top: r.top + scale(5),
                        bottom: r.bottom - scale(5),
                    },
                    GRID,
                );
            }
            if id == 1 {
                r.left += scale(TOOLBAR_GAP);
                r.right -= scale(4);
                r.top += scale(6);
                r.bottom -= scale(6);
                let brush = CreateSolidBrush(if hot { GRID } else { RAISED });
                let old = SelectObject(dc, brush);
                let pen = SelectObject(dc, GetStockObject(NULL_PEN));
                RoundRect(
                    dc,
                    r.left,
                    r.top,
                    r.right + 1,
                    r.bottom + 1,
                    scale(8),
                    scale(8),
                );
                SelectObject(dc, pen);
                SelectObject(dc, old);
                DeleteObject(brush);
            }
            static FONT: OnceLock<()> = OnceLock::new();
            FONT.get_or_init(|| {
                let font = include_bytes!("../../../../../apps/menta/assets/Inter-Regular.ttf");
                let mut count = 0;
                AddFontMemResourceEx(
                    font.as_ptr().cast(),
                    font.len() as u32,
                    null_mut(),
                    &mut count,
                );
            });
            let font = CreateFontW(
                -scale(12),
                0,
                0,
                0,
                400,
                0,
                0,
                0,
                1,
                0,
                0,
                if samples > 1 { 4 } else { 5 }, // grayscale on the offscreen bitmap
                0,
                w!("Inter"),
            );
            SelectObject(dc, font);
            SetBkMode(dc, TRANSPARENT as i32);
            SetTextColor(
                dc,
                if id == 1 {
                    INK
                } else if hot || checked || id == 4104 {
                    MINT
                } else if id == 1 && self.current.borrow().is_none() {
                    DIM
                } else {
                    TEXT
                },
            );
            let cy = (r.top + r.bottom) / 2;
            if id == 1 {
                let x = r.right - scale(11);
                for i in 0..scale(4) {
                    let half = (scale(3) * (scale(4) - i) / scale(4).max(1)).max(1);
                    let y = cy - scale(2) + i;
                    fill(
                        &RECT {
                            left: x - half,
                            right: x + half,
                            top: y,
                            bottom: y + 1,
                        },
                        QUIET,
                    );
                }
                r.right -= scale(18);
            } else if id == 2 {
                let x = r.right - scale(10);
                let span = scale(4);
                let pen = CreatePen(PS_SOLID, scale(1).max(1), if hot { MINT } else { DIM });
                let old = SelectObject(dc, pen);
                MoveToEx(dc, x - span, cy - span / 2, null_mut());
                LineTo(dc, x, cy + span / 2);
                LineTo(dc, x + span, cy - span / 2);
                SelectObject(dc, old);
                DeleteObject(pen);
                r.right -= scale(17);
            }
            if checked {
                fill(
                    &RECT {
                        left: r.left + scale(6),
                        right: r.left + scale(9),
                        top: cy - scale(5),
                        bottom: cy + scale(5),
                    },
                    MINT,
                );
            }
            let center = matches!(id, 2 | 4103 | 4104);
            if !center {
                r.left += scale(if id == 1 { 7 } else { 17 });
            }
            if id >= 4105 || matches!(id, 4101 | 4102) {
                r.right -= scale(10);
            }
            if compact && id == 4104 {
                // Keep comparison positions fixed when the active snapshot changes.
                for (offset, glyph, active) in
                    [(-10, b'A', !self.b.get()), (10, b'B', self.b.get())]
                {
                    let mut slot = r;
                    slot.left += scale(offset);
                    slot.right += scale(offset);
                    SetTextColor(dc, if active { MINT } else { TEXT });
                    DrawTextW(
                        dc,
                        &u16::from(glyph),
                        1,
                        &mut slot,
                        DT_VCENTER | DT_SINGLELINE | DT_CENTER,
                    );
                }
                SetTextColor(dc, DIM);
            }
            let wide: Vec<u16> = label.encode_utf16().collect();
            DrawTextW(
                dc,
                wide.as_ptr(),
                wide.len() as i32,
                &mut r,
                DT_VCENTER
                    | DT_SINGLELINE
                    | DT_NOPREFIX
                    | DT_END_ELLIPSIS
                    | if center { DT_CENTER } else { 0 },
            );
            RestoreDC(dc, saved);
            DeleteObject(font);
            true
        }
    }
    pub fn tick(&self, h: HWND, plugin: &mut dyn HostedPlugin) {
        if let Err(message) = self.handle(h, plugin) {
            let title: Vec<_> = format!("{} — Menta — {}", plugin.info().name, message)
                .encode_utf16()
                .chain([0])
                .collect();
            unsafe {
                SetWindowTextW(h, title.as_ptr());
            }
        }
    }
    fn handle(&self, h: HWND, plugin: &mut dyn HostedPlugin) -> Result<(), String> {
        let action = self.pending.take();
        let mut dialog = self.dialog.borrow_mut();
        let save = |p: &mut dyn HostedPlugin| {
            p.save_state(StatePurpose::Preset)
                .map_err(|e| format!("{e:?}"))
        };
        let load = |p: &mut dyn HostedPlugin, s: &PluginState| {
            let before = save(p)?;
            if let Err(e) = p.restore_state(s, StatePurpose::Preset) {
                let _ = p.restore_state(&before, StatePurpose::Preset);
                return Err(format!("{e:?}"));
            }
            Ok(())
        };
        if action == 4110 && self.deletable() && dialog.is_none() {
            let path = self.current.borrow().clone().ok_or("No preset selected")?;
            let trash = directory().ok_or("No preset directory")?.join("Deleted");
            std::fs::create_dir_all(&trash).map_err(|e| e.to_string())?;
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos();
            std::fs::rename(
                &path,
                trash.join(format!(
                    "{stamp}-{}",
                    path.file_name().unwrap_or_default().to_string_lossy()
                )),
            )
            .map_err(|e| e.to_string())?;
            if self.alternate.borrow().as_ref() == Some(&path) {
                self.alternate.take();
            }
            self.current.take();
            self.labels(h);
            return Ok(());
        }
        if action >= 4200 && dialog.is_none() {
            let path = self
                .files
                .borrow()
                .get(action - 4200)
                .cloned()
                .ok_or("Preset unavailable")?;
            let (tx, rx) = mpsc::channel();
            let _ = tx.send(Ok(Some(path)));
            *dialog = Some((4101, rx));
        }
        if let Some((cmd, rx)) = dialog.as_ref() {
            let cmd = *cmd;
            let answer = match rx.try_recv() {
                Ok(v) => v,
                Err(mpsc::TryRecvError::Empty) => return Ok(()),
                Err(_) => Err("Preset dialog closed".into()),
            };
            *dialog = None;
            if let Some(path) = answer? {
                if cmd == 4101 {
                    if std::fs::metadata(&path).map_err(|e| e.to_string())?.len() > 64 * 1024 * 1024
                    {
                        return Err("Preset exceeds 64 MB".into());
                    }
                    let data = std::fs::read(&path).map_err(|e| e.to_string())?;
                    let info = plugin.info();
                    let preset = plughost_formats::preset::decode(info.id.format(), &data)
                        .map_err(|_| "Invalid VST3 preset")?;
                    if plughost_core::PluginId::new(info.id.format(), preset.info.class_id)
                        != info.id
                    {
                        return Err("Preset belongs to a different plugin".into());
                    }
                    let state = PluginState::new(info, preset.component, preset.controller);
                    load(plugin, &state)?;
                }
                let title: Vec<_> = format!("{}  —  Menta", plugin.info().name)
                    .encode_utf16()
                    .chain([0])
                    .collect();
                unsafe {
                    SetWindowTextW(h, title.as_ptr());
                }
                self.remember(&path);
                *self.current.borrow_mut() = Some(path);
                self.labels(h);
            }
        } else if action == 4101 || action == 4102 {
            let bytes = if action == 4102 {
                Some(plughost_formats::preset::encode(&save(plugin)?).map_err(|e| e.to_string())?)
            } else {
                None
            };
            let (tx, rx) = mpsc::channel();
            *dialog = Some((action, rx));
            std::thread::spawn(move || {
                let _ = tx.send(choose(bytes));
            });
        } else if action == 4103 || action == 4104 {
            if action == 4104 {
                let current = save(plugin)?;
                if let Some(other) = self.other.borrow().as_ref() {
                    load(plugin, other)?;
                }
                if self.other.borrow().is_some() {
                    self.current.swap(&self.alternate);
                } else {
                    self.alternate.replace(self.current.borrow().clone());
                }
                self.b.set(!self.b.get());
                unsafe {
                    SetPropW(
                        h,
                        w!("Menta.Bank"),
                        if self.b.get() {
                            2usize as _
                        } else {
                            1usize as _
                        },
                    );
                }
                *self.other.borrow_mut() = Some(current);
                self.update_tips(h);
            } else if let Some(other) = self.other.borrow().as_ref() {
                load(plugin, other)?;
                self.current.replace(self.alternate.borrow().clone());
            }
            self.labels(h);
        }
        Ok(())
    }
}
fn choose(bytes: Option<Vec<u8>>) -> Choice {
    let dir = PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or("No preset directory")?)
        .join("Menta/Presets");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let dialog = rfd::FileDialog::new()
        .set_directory(dir)
        .add_filter("VST3 preset", &["vstpreset"]);
    if let Some(data) = bytes {
        use std::io::Write;
        let Some(path) = dialog.set_file_name("Untitled.vstpreset").save_file() else {
            return Ok(None);
        };
        let mut tmp = tempfile::NamedTempFile::new_in(path.parent().ok_or("Invalid preset path")?)
            .map_err(|e| e.to_string())?;
        tmp.write_all(&data).map_err(|e| e.to_string())?;
        tmp.persist(&path).map_err(|e| e.to_string())?;
        Ok(Some(path))
    } else {
        let path = dialog.pick_file();
        if let Some(p) = &path
            && std::fs::metadata(p).map_err(|e| e.to_string())?.len() > 64 * 1024 * 1024
        {
            return Err("Preset exceeds 64 MB".into());
        }
        Ok(path)
    }
}

impl Drop for Bar {
    fn drop(&mut self) {
        if !self.menu().is_null() {
            unsafe {
                DestroyMenu(self.menu());
            }
        }
        if !self.tip_font.get().is_null() {
            unsafe { DeleteObject(self.tip_font.get()); }
        }
        if !self.brush.get().is_null() {
            unsafe {
                DeleteObject(self.brush.get());
            }
        }
    }
}
