//! Native editor parents. Window messages only update state; plugin calls stay outside WndProc.

use std::cell::Cell;
use std::io;
use std::ptr::null_mut;
use std::rc::Rc;
use std::sync::OnceLock;

use plughost_core::remote::{EditorId, Region};
use plughost_core::{Failure, FailureKind};
use plughost_formats::{EditorView, HostedPlugin, ResizeRequest};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::StationsAndDesktops::{
    GetProcessWindowStation, GetUserObjectInformationW, UOI_FLAGS, USEROBJECTFLAGS,
};
use windows_sys::Win32::UI::HiDpi::{
    AdjustWindowRectExForDpi, DPI_AWARENESS_CONTEXT, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
    GetDpiForWindow, GetSystemMetricsForDpi, SetThreadDpiAwarenessContext,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::core::w;

use crate::errors::EDITOR_WINDOW;

const CLASS: windows_sys::core::PCWSTR = w!("PlughostEditorWindow");
const STYLE: u32 = WS_POPUP | WS_SYSMENU | WS_CLIPCHILDREN;

struct DpiContext(DPI_AWARENESS_CONTEXT);

impl DpiContext {
    fn enter(compat: bool) -> Self {
        // SAFETY: sets this thread's DPI awareness to a constant context; the drop restores the old
        // one.
        Self(unsafe {
            SetThreadDpiAwarenessContext(if compat {
                windows_sys::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_UNAWARE
            } else {
                DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2
            })
        })
    }
}

impl Drop for DpiContext {
    fn drop(&mut self) {
        // SAFETY: restores the context `enter` replaced, on the same thread.
        unsafe { SetThreadDpiAwarenessContext(self.0) };
    }
}

#[path = "windows/presets.rs"]
mod presets;
#[derive(Default)]
struct WindowState {
    hwnd: Cell<HWND>,
    surface: Cell<HWND>,
    closed: Cell<bool>,
    presets: presets::Bar,
    compat: bool,
    size: Cell<(u32, u32)>,
    zoom: Cell<u32>,
    saved_base: Cell<Option<(u32, u32, u32)>>,
    fit_at: Cell<Option<std::time::Instant>>,
    initial_zoom: Cell<Option<std::time::Instant>>,
    base: Cell<(u32, u32)>,
    scale: Cell<Option<u32>>,
    synced: Cell<Option<(u32, u32, u32)>>,
}

impl WindowState {
    // A plugin can report physical pixels but leave its only native child in logical units.
    // Reconcile after attach and each negotiated change, never during a window message.
    fn fit_frame(&self) {
        use windows_sys::Win32::Graphics::Gdi::{
            GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
        };
        let h = self.hwnd.get();
        // SAFETY: called by the window thread while its own editor parent is alive.
        unsafe {
            if IsIconic(h) != 0 || IsZoomed(h) != 0 {
                return;
            }
            let dpi = GetDpiForWindow(h);
            let (w, t) = self.size.get();
            if w == 0 || t == 0 || self.synced.get() == Some((w, t, dpi)) {
                return;
            }
            let mut info = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            let mut outer = RECT::default();
            if GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut info) != 0
                && GetWindowRect(h, &mut outer) != 0
            {
                let work = info.rcWork;
                let x = outer
                    .left
                    .min(work.right - (outer.right - outer.left))
                    .max(work.left);
                let y = outer
                    .top
                    .min(work.bottom - (outer.bottom - outer.top))
                    .max(work.top);
                if (x, y) != (outer.left, outer.top) {
                    SetWindowPos(
                        h,
                        null_mut(),
                        x,
                        y,
                        0,
                        0,
                        SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                }
            }
            let child = GetWindow(self.surface.get(), GW_CHILD);
            if child.is_null() || !GetWindow(child, GW_HWNDNEXT).is_null() {
                return;
            }
            let mut rect = RECT::default();
            if GetWindowRect(child, &mut rect) == 0 {
                return;
            }
            let cw = rect.right - rect.left;
            let ch = rect.bottom - rect.top;
            let logical = |n: i32, expected: u32| {
                (i64::from(n) * i64::from(dpi) - i64::from(expected) * 96).abs()
                    <= 2 * i64::from(dpi)
            };
            self.synced.set(Some((w, t, dpi)));
            if dpi > 96 && logical(cw, w) && logical(ch, t) {
                SetWindowPos(
                    child,
                    null_mut(),
                    0,
                    0,
                    w as i32,
                    t as i32,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
        }
    }

    /// Restores a maximized window that shows, without activating it, for an editor that cannot
    /// take its size.
    fn unmaximize(&self) {
        let hwnd = self.hwnd.get();
        // SAFETY: window calls take the handle by value; `hwnd` is this editor's window, alive
        // until the drop.
        if unsafe { IsZoomed(hwnd) } != 0 && unsafe { IsWindowVisible(hwnd) } != 0 {
            // SAFETY: window calls take the handle by value; `hwnd` is this editor's window, alive
            // until the drop.
            unsafe { ShowWindow(hwnd, SW_SHOWNOACTIVATE) };
        }
    }

    fn resize(&self, width: u32, height: u32) -> bool {
        let _context = DpiContext::enter(self.compat);
        let hwnd = self.hwnd.get();
        let (Ok(width_i32), Ok(height_i32)) = (i32::try_from(width), i32::try_from(height)) else {
            return false;
        };
        self.presets.reflow(hwnd, width);
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: width_i32,
            bottom: height_i32.saturating_add(presets::Bar::height(hwnd)),
        };
        // SAFETY: the window belongs to this thread and outlives every plugin resize callback.
        if unsafe {
            AdjustWindowRectExForDpi(
                &mut rect,
                GetWindowLongW(hwnd, GWL_STYLE) as u32,
                0,
                WS_EX_TOOLWINDOW,
                GetDpiForWindow(hwnd),
            )
        } == 0
        {
            return false;
        }
        // WM_NCCALCSIZE integra el borde superior en el título de Menta.
        rect.top = 0;
        let (outer_width, outer_height) = (rect.right - rect.left, rect.bottom - rect.top);
        // `SetWindowPos` sizes what shows: the frame of a maximized window, which stays
        // maximized, or nothing of a minimized one, not the window either restores to.
        // SAFETY: window calls take the handle by value; `hwnd` is this editor's window, alive
        // until the drop.
        if unsafe { IsZoomed(hwnd) } != 0 {
            // A maximized window keeps its size, which `tick` offers the editor.
            self.size.set((width, height));
            return true;
        }
        // SAFETY: window calls take the handle by value; `hwnd` is this editor's window, alive
        // until the drop.
        if unsafe { IsIconic(hwnd) } != 0 {
            // The window restores to this size, still minimized and not activated meanwhile.
            // `SetWindowPlacement` stores any size, so the window's smallest and largest sizes,
            // which restoring applies, are applied here.
            // SAFETY: window calls take the handle by value; `hwnd` is this editor's window, alive
            // until the drop.
            let dpi = unsafe { GetDpiForWindow(hwnd) };
            // SAFETY: GetSystemMetricsForDpi takes plain values.
            let metric = |index| unsafe { GetSystemMetricsForDpi(index, dpi) };
            let restored = (
                outer_width.clamp(metric(SM_CXMINTRACK), metric(SM_CXMAXTRACK)),
                outer_height.clamp(metric(SM_CYMINTRACK), metric(SM_CYMAXTRACK)),
            );
            let mut placement = WINDOWPLACEMENT {
                length: size_of::<WINDOWPLACEMENT>() as u32,
                ..WINDOWPLACEMENT::default()
            };
            // SAFETY: window calls take the handle by value; `hwnd` is this editor's window, alive
            // until the drop. `placement` is a local.
            let got = unsafe { GetWindowPlacement(hwnd, &mut placement) } != 0;
            let normal = &mut placement.rcNormalPosition;
            normal.right = normal.left + restored.0;
            normal.bottom = normal.top + restored.1;
            placement.showCmd = SW_SHOWMINNOACTIVE as u32;
            // SAFETY: window calls take the handle by value; `hwnd` is this editor's window, alive
            // until the drop. `placement` is a local.
            if !got || unsafe { SetWindowPlacement(hwnd, &placement) } == 0 {
                return false;
            }
            // A minimized window has no client area; record the one it restores to, which
            // `tick` compares the window with once it shows.
            self.size.set((
                (width_i32 + restored.0 - outer_width) as u32,
                (height_i32 + restored.1 - outer_height) as u32,
            ));
            return true;
        }
        // SAFETY: window calls take the handle by value; `hwnd` is this editor's window, alive
        // until the drop.
        let resized = unsafe {
            SetWindowPos(
                hwnd,
                null_mut(),
                0,
                0,
                outer_width,
                outer_height,
                SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
            )
        } != 0;
        // The system keeps a window between its smallest and largest sizes. Record the size the
        // window got, which `tick` compares it with.
        let mut client = RECT::default();
        // SAFETY: window calls take the handle by value; `hwnd` is this editor's window, alive
        // until the drop. `client` is a local.
        if resized && unsafe { GetClientRect(self.surface.get(), &mut client) } != 0 {
            self.size.set((
                (client.right - client.left) as u32,
                (client.bottom - client.top) as u32,
            ));
        }
        resized
    }

    /// Gives the window the size a plugin asked for. When the system keeps the window from
    /// taking exactly that size, the window goes back to the size it had and the request fails;
    /// a maximized window takes no other size.
    fn resize_exactly(&self, width: u32, height: u32) -> bool {
        // SAFETY: window calls take the handle by value; `hwnd` is this editor's window, alive
        // until the drop.
        if unsafe { IsZoomed(self.hwnd.get()) } != 0 {
            return false;
        }
        let previous = self.size.get();
        if self.resize(width, height) && self.size.get() == (width, height) {
            return true;
        }
        self.resize(previous.0, previous.1);
        false
    }
}

/// Whether the helper runs on a desktop someone sees, with a monitor: a service's window station
/// is not visible, and a session without monitors shows nothing.
fn interactive() -> bool {
    let mut flags = USEROBJECTFLAGS::default();
    // SAFETY: the window station handle needs no closing, and `flags` has the size passed.
    let visible = unsafe {
        GetUserObjectInformationW(
            GetProcessWindowStation(),
            UOI_FLAGS,
            (&raw mut flags).cast(),
            size_of::<USEROBJECTFLAGS>() as u32,
            null_mut(),
        )
    } != 0
        && flags.dwFlags & WSF_VISIBLE as u32 != 0;
    // SAFETY: reads a system metric.
    visible && unsafe { GetSystemMetrics(SM_CMONITORS) } != 0
}

fn scale_path(plugin: &dyn HostedPlugin) -> Option<std::path::PathBuf> {
    let id = plugin.info().id.class_id().as_str();
    if id.len() != 32 || !id.bytes().all(|v| v.is_ascii_hexdigit()) {
        return None;
    }
    Some(
        std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA")?)
            .join("Menta/EditorScale")
            .join(format!("{id}.windows")),
    )
}

pub struct EditorWindow {
    state: Rc<WindowState>,
    /// The plugin draws in its own window; this one stays hidden.
    floating: bool,
    /// Hidden at the plugin's request, not closed.
    hidden: bool,
}

impl EditorWindow {
    /// Opens the editor in a new window in front; with `activate` it becomes the foreground
    /// window and takes the keyboard.
    pub fn open(plugin: &mut dyn HostedPlugin, activate: bool) -> Result<Self, Failure> {
        let pref = std::env::var("MENTA_DPI").ok();
        let compat = pref.as_deref() == Some("windows");
        // A fixed VST3 view can still resize itself via IPlugFrame. Bitmap
        // scaling can break nested GPU surfaces, so require explicit opt-in.
        let window = Self::open_scaled(plugin, compat).or_else(|e| {
            if compat {
                Self::open_scaled(plugin, false)
            } else {
                Err(e)
            }
        })?;
        if !window.floating {
            window.present(activate);
        }
        Ok(window)
    }
    fn open_scaled(plugin: &mut dyn HostedPlugin, compat: bool) -> Result<Self, Failure> {
        if !interactive() {
            return Err(Failure::new(
                FailureKind::NoDisplay,
                crate::errors::NO_DISPLAY,
            ));
        }
        let _context = DpiContext::enter(compat);
        register().map_err(window_error)?;
        let state = Rc::new(WindowState {
            compat,
            ..Default::default()
        });
        let title: Vec<u16> = format!("{}  —  Menta", plugin.info().name)
            .encode_utf16()
            .chain([0])
            .collect();
        // SAFETY: state has a stable allocation, owned until after DestroyWindow; title is read
        // during this call. WM_NCCREATE installs the state pointer before other messages use it.
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW,
                CLASS,
                title.as_ptr(),
                STYLE,
                96,
                96,
                400,
                300,
                // A cross-process owner joins the input queues while the app is
                // synchronously waiting for open_editor. Keep this tool window independent.
                null_mut(),
                null_mut(),
                GetModuleHandleW(null_mut()),
                Rc::as_ptr(&state).cast(),
            )
        };
        if hwnd.is_null() {
            return Err(window_error(io::Error::last_os_error()));
        }
        state.hwnd.set(hwnd);
        // Keep the VST client origin at (0,0) regardless of toolbar height.
        let surface = unsafe {
            CreateWindowExW(
                0,
                w!("STATIC"),
                null_mut(),
                WS_CHILD | WS_VISIBLE | WS_CLIPCHILDREN | WS_CLIPSIBLINGS,
                0,
                presets::Bar::height(hwnd),
                1,
                1,
                hwnd,
                null_mut(),
                GetModuleHandleW(null_mut()),
                null_mut(),
            )
        };
        if surface.is_null() {
            let err = window_error(io::Error::last_os_error());
            unsafe {
                DestroyWindow(hwnd);
            }
            return Err(err);
        }
        state.surface.set(surface);
        let setting = scale_path(plugin)
            .and_then(|path| std::fs::read_to_string(path.with_extension("zoom")).ok())
            .unwrap_or_default();
        let mut parts = setting.split_whitespace().map(|v| v.parse::<u32>().ok());
        let zoom = parts
            .next()
            .flatten()
            .filter(|v| matches!(v, 100 | 125 | 150 | 200))
            .unwrap_or(100);
        if let (Some(Some(w)), Some(Some(h)), Some(Some(dpi))) =
            (parts.next(), parts.next(), parts.next())
            && (1..=32768).contains(&w)
            && (1..=32768).contains(&h)
            && dpi > 0
        {
            state.saved_base.set(Some((w, h, dpi)));
        }
        state.zoom.set(zoom);
        state.presets.install(
            hwnd,
            compat,
            zoom,
            plugin.info().id.class_id().as_str(),
            &plugin.info().vendor,
            &plugin.info().name,
        );
        let mut window = Self {
            state,
            floating: false,
            hidden: false,
        };
        window.attach(plugin)?;
        window.state.fit_frame();

        Ok(window)
    }

    /// Remote editors are available on macOS only, where a chain can start in remote mode.
    pub fn open_remote(
        _plugin: &mut dyn HostedPlugin,
        _region: Region,
        _id: EditorId,
    ) -> Result<Self, Failure> {
        Err(Failure::new(
            FailureKind::Unsupported,
            crate::errors::NOT_REMOTE,
        ))
    }

    /// No editor is remote on Windows.
    pub fn remote_id(&self) -> Option<EditorId> {
        None
    }

    pub fn size(&self) -> (u32, u32) {
        self.state.size.get()
    }

    /// The window's `HWND`, or `None` while the plugin draws in a window of its own.
    pub fn id(&self) -> Option<u64> {
        (!self.floating).then(|| self.state.hwnd.get() as usize as u64)
    }

    pub fn set_region(&mut self, _region: Region) {}

    /// Opens `plugin`'s editor in this window after [`EditorWindow::detach`]. The window keeps
    /// its place, order, and minimized or hidden state, and does not take focus; it shows again
    /// when a floating editor before hid it. On failure the caller drops the window.
    pub fn reattach(&mut self, plugin: &mut dyn HostedPlugin) -> Result<(), Failure> {
        let _context = DpiContext::enter(self.state.compat);
        let was_floating = self.floating;
        self.attach(plugin)?;
        if self.hidden {
            plugin.set_editor_visible(false);
        } else if was_floating && !self.floating {
            // The floating editor before hid the window; it shows again without activating.
            // SAFETY: window calls take the handle by value; `hwnd` is this editor's window, alive
            // until the drop.
            unsafe { ShowWindow(self.state.hwnd.get(), SW_SHOWNA) };
        }
        Ok(())
    }

    /// Closes the editor and keeps its window for the instance that replaces `plugin`.
    pub fn detach(&mut self, plugin: &mut dyn HostedPlugin) {
        let _context = DpiContext::enter(self.state.compat);
        plugin.close_editor();
    }

    fn attach(&mut self, plugin: &mut dyn HostedPlugin) -> Result<(), Failure> {
        let hwnd = self.state.hwnd.get();
        self.state.synced.set(None);
        let frame = Rc::clone(&self.state);
        let resize: ResizeRequest =
            Box::new(move |width, height| frame.resize_exactly(width, height));
        // SAFETY: close(), detach() and tick() detach the plugin before the native parent is
        // destroyed.
        let view = unsafe { plugin.open_editor(self.state.surface.get(), resize) }
            .map_err(|error| error.failure())?;
        let EditorView::Embedded { width, height } = view else {
            self.floating = true;
            // SAFETY: window calls take the handle by value; `hwnd` is this editor's window, alive
            // until the drop.
            unsafe { ShowWindow(hwnd, SW_HIDE) };
            return Ok(());
        };
        self.floating = false;
        // Only the resize frame follows the editor; the window keeps its visible, minimized and
        // maximized state, which a reattached editor must not change.
        // SAFETY: window calls take the handle by value; `hwnd` is this editor's window, alive
        // until the drop.
        let style = unsafe { GetWindowLongW(hwnd, GWL_STYLE) } as u32;
        let style = if plugin.editor_can_resize() {
            style | WS_THICKFRAME | WS_MAXIMIZEBOX
        } else {
            style & !(WS_THICKFRAME | WS_MAXIMIZEBOX)
        };
        // SAFETY: window calls take the handle by value; `hwnd` is this editor's window, alive
        // until the drop.
        unsafe { SetWindowLongW(hwnd, GWL_STYLE, style as i32) };
        if !plugin.editor_can_resize() {
            self.state.unmaximize();
        }
        if !self.state.resize(width, height) {
            let error = window_error(io::Error::last_os_error());
            plugin.close_editor();
            return Err(error);
        }
        // SAFETY: window calls take the handle by value; `hwnd` is this editor's window, alive
        // until the drop.
        self.state.scale.set(Some(unsafe { GetDpiForWindow(hwnd) }));
        // Some editors restore their preferred size asynchronously after attaching.
        // Negotiate at monitor DPI first, then request the user's zoom once.
        self.state.base.set((0, 0));
        if self.state.zoom.get() > 100 && !self.state.compat {
            self.state.initial_zoom.set(Some(
                std::time::Instant::now() + std::time::Duration::from_millis(220),
            ));
        }
        self.update_scale(plugin);
        // Algunos editores restauran su tamaño después de abrir y de aplicar el zoom.
        self.state.fit_at.set(Some(
            std::time::Instant::now() + std::time::Duration::from_millis(300),
        ));
        Ok(())
    }

    // Windows puede limitar el marco antes de que el plugin acepte otro tamaño.
    // Comparamos el tamaño solicitado con el área útil en el mismo contexto DPI.
    fn fit_on_open(&self, plugin: &mut dyn HostedPlugin) {
        use windows_sys::Win32::Graphics::Gdi::{
            GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
        };
        let hwnd = self.state.hwnd.get();
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let mut outer = RECT::default();
        let mut client = RECT::default();
        // SAFETY: ambas ventanas pertenecen al hilo del editor y los RECT son locales.
        unsafe {
            if IsZoomed(hwnd) != 0
                || IsIconic(hwnd) != 0
                || GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut info)
                    == 0
                || GetWindowRect(hwnd, &mut outer) == 0
                || GetClientRect(self.state.surface.get(), &mut client) == 0
            {
                return;
            }
        }
        let work = info.rcWork;
        let max_w = work.right - work.left - (outer.right - outer.left - client.right);
        let max_h = work.bottom - work.top - (outer.bottom - outer.top - client.bottom);
        let actual = self.state.size.get();
        let (w, h) = plugin
            .editor_size()
            .filter(|&(w, h)| i64::from(w) > i64::from(max_w) || i64::from(h) > i64::from(max_h))
            .unwrap_or(actual);
        if max_w <= 0 || max_h <= 0 || w == 0 || h == 0 {
            return;
        }
        let scale = (max_w as f64 / w as f64).min(max_h as f64 / h as f64);
        if scale < 1. && plugin.editor_can_resize() {
            let width = (w as f64 * scale).floor().max(1.) as u32;
            let height = (h as f64 * scale).floor().max(1.) as u32;
            if let Some((w, h)) = plugin.resize_editor(width, height) {
                self.state.resize(w, h);
            }
        }
    }
    fn update_scale(&self, plugin: &mut dyn HostedPlugin) {
        let Some(dpi) = self.state.scale.take() else {
            return;
        };
        let zoom = if self.state.compat || self.state.initial_zoom.get().is_some() {
            100
        } else {
            self.state.zoom.get()
        };
        let base = self.state.base.get();
        let accepted = plugin.set_editor_scale(f64::from(dpi) * f64::from(zoom) / 9600.);
        if let Some((width, height)) = accepted {
            self.state.resize(width, height);
        }
        if base != (0, 0) && plugin.editor_can_resize() && !self.state.compat {
            let wanted = (
                base.0.saturating_mul(zoom) / 100,
                base.1.saturating_mul(zoom) / 100,
            );
            let actual = self.state.size.get();
            if (actual.0.abs_diff(wanted.0) > 4 || actual.1.abs_diff(wanted.1) > 4)
                && let Some((w, h)) = plugin.resize_editor(wanted.0, wanted.1)
            {
                self.state.resize(w, h);
            }
        }
        // A fixed-size view can implement its own controls without supporting
        // arbitrary host zoom. Offer only the working compatibility switch then.
        if self.state.compat || (accepted.is_none() && !plugin.editor_can_resize()) {
            unsafe {
                let view = GetSubMenu(self.state.presets.menu(), 3);
                if GetMenuItemCount(view) == 6 {
                    for _ in 0..5 {
                        DeleteMenu(view, 0, MF_BYPOSITION);
                    }
                }
            }
        }
    }

    /// Shows the editor and brings its window to the front, as the foreground window with
    /// `activate`. A floating editor is asked to show its own window.
    pub fn show(&mut self, plugin: &mut dyn HostedPlugin, activate: bool) {
        self.state.closed.set(false);
        if self.floating || self.hidden {
            plugin.set_editor_visible(true);
        }
        self.hidden = false;
        if !self.floating {
            self.bring_to_front(activate);
        }
    }

    /// Hides the editor without closing it.
    pub fn hide(&mut self, plugin: &mut dyn HostedPlugin) {
        if self.hidden {
            return;
        }
        self.hidden = true;
        plugin.set_editor_visible(false);
        if !self.floating {
            // SAFETY: window calls take the handle by value; `hwnd` is this editor's window, alive
            // until the drop.
            unsafe { ShowWindow(self.state.hwnd.get(), SW_HIDE) };
        }
    }

    /// Editors with several native drawing surfaces initialize them on first show.
    /// Keep that first paint out of the compositor until siblings have painted.
    fn present(&self, activate: bool) {
        use windows_sys::Win32::Graphics::Gdi::{RDW_ALLCHILDREN, RDW_UPDATENOW, RedrawWindow};
        let hwnd = self.state.hwnd.get();
        if !multi_surface(hwnd) {
            self.bring_to_front(activate);
            return;
        }
        let cloaked = cloak(hwnd, true);
        // SAFETY: the attached window belongs to this thread. Only service pending
        // damage, without invalidating surfaces the plugin has already drawn.
        unsafe {
            ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            RedrawWindow(
                hwnd,
                null_mut(),
                null_mut(),
                RDW_UPDATENOW | RDW_ALLCHILDREN,
            );
        }
        if cloaked {
            cloak(hwnd, false);
        }
        self.bring_to_front(activate);
    }

    fn bring_to_front(&self, activate: bool) {
        let hwnd = self.state.hwnd.get();
        // SAFETY: window calls take the handle by value; `hwnd` is this editor's window, alive
        // until the drop.
        let iconic = unsafe { IsIconic(hwnd) } != 0;
        if !activate {
            // Restored or shown, and raised over the other windows, without activating it: the
            // foreground window keeps the keyboard.
            // SAFETY: window calls take the handle by value; `hwnd` is this editor's window, alive
            // until the drop.
            unsafe {
                ShowWindow(hwnd, if iconic { SW_SHOWNOACTIVATE } else { SW_SHOWNA });
                SetWindowPos(
                    hwnd,
                    HWND_TOP,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
            }
            return;
        }
        // SAFETY: window calls take the handle by value; `hwnd` is this editor's window, alive
        // until the drop.
        unsafe {
            ShowWindow(hwnd, if iconic { SW_RESTORE } else { SW_SHOW });
            SetForegroundWindow(hwnd);
        }
    }

    pub fn is_open(&self) -> bool {
        !self.hidden && !self.state.closed.get()
    }

    pub fn tick(&mut self, plugin: &mut dyn HostedPlugin) -> bool {
        let _context = DpiContext::enter(self.state.compat);
        if self.state.closed.replace(false) {
            // Preserve the peer, editor state and A/B while this rack slot is loaded.
            self.hide(plugin);
            return true;
        }
        // A floating editor sizes its own window; a hidden one is followed once shown again.
        if self.floating || self.hidden {
            return true;
        }
        // Switch DPI before plugin initialization, including renderer worker threads.
        if self.state.presets.pending.get() == 4105 {
            self.state.presets.pending.set(0);
            if !self.state.presets.busy()
                && let Some(path) = scale_path(plugin)
                && let Some(dir) = path.parent()
                && std::fs::create_dir_all(dir).is_ok()
                && std::fs::write(
                    path,
                    if self.state.compat {
                        "native"
                    } else {
                        "windows"
                    },
                )
                .is_ok()
            {
                self.hide(plugin);
            }
            return true;
        }
        if self
            .state
            .initial_zoom
            .get()
            .is_some_and(|t| std::time::Instant::now() >= t)
        {
            self.state.initial_zoom.set(None);
            let dpi = unsafe { GetDpiForWindow(self.state.hwnd.get()) };
            // Some plugins persist their own window size. Use the original baseline
            // so the same zoom is not multiplied again on each reopen.
            let base = match self.state.saved_base.get() {
                Some((w, h, original)) if dpi == original => (w, h),
                _ => self.state.size.get(),
            };
            self.state.base.set(base);
            self.state.scale.set(Some(dpi));
        }
        let action = self.state.presets.pending.get();
        if (4106..=4109).contains(&action) {
            self.state.presets.pending.set(0);
            let zoom = [100, 125, 150, 200][action - 4106];
            if self.state.base.get() == (0, 0) {
                self.state.base.set(self.state.size.get());
            }
            self.state.initial_zoom.set(None);
            self.state.zoom.set(zoom);
            unsafe {
                let hwnd = self.state.hwnd.get();
                self.state.scale.set(Some(GetDpiForWindow(hwnd)));
                let view = GetSubMenu(self.state.presets.menu(), 3);
                for id in 4106..=4109 {
                    CheckMenuItem(
                        view,
                        id,
                        MF_BYCOMMAND
                            | if id == action as u32 {
                                MF_CHECKED
                            } else {
                                MF_UNCHECKED
                            },
                    );
                }
            }
            if let Some(path) = scale_path(plugin) {
                if let Some(dir) = path.parent() {
                    let _ = std::fs::create_dir_all(dir);
                }
                let (w, h) = self.state.base.get();
                let dpi = unsafe { GetDpiForWindow(self.state.hwnd.get()) };
                let _ =
                    std::fs::write(path.with_extension("zoom"), format!("{zoom} {w} {h} {dpi}"));
            }
        }
        self.state.presets.tick(self.state.hwnd.get(), plugin);
        self.update_scale(plugin);
        if self
            .state
            .fit_at
            .get()
            .is_some_and(|t| std::time::Instant::now() >= t)
        {
            self.state.fit_at.set(None);
            self.fit_on_open(plugin);
        }
        self.follow(plugin);
        self.state.fit_frame();
        true
    }

    /// Offers the editor the size the window's client area has, when the editor has another,
    /// and gives the window the size the editor took.
    fn follow(&self, plugin: &mut dyn HostedPlugin) {
        let hwnd = self.state.hwnd.get();
        // SAFETY: window calls take the handle by value; `hwnd` is this editor's window, alive
        // until the drop.
        if unsafe { IsIconic(hwnd) } != 0 {
            return;
        }
        let mut rect = RECT::default();
        // SAFETY: window calls take the handle by value; `hwnd` is this editor's window, alive
        // until the drop. `rect` is a local.
        if unsafe { GetClientRect(self.state.surface.get(), &mut rect) } != 0 {
            let dragged = (
                (rect.right - rect.left) as u32,
                (rect.bottom - rect.top) as u32,
            );
            if dragged != self.state.size.get() {
                let accepted = if plugin.editor_can_resize() {
                    plugin.resize_editor(dragged.0, dragged.1)
                } else {
                    None
                };
                // Refused user resizes must restore the last size the plugin accepted.
                let accepted = accepted.unwrap_or(self.state.size.get());
                if accepted != dragged {
                    // A maximized window the editor cannot fill is restored to its size.
                    self.state.unmaximize();
                    self.state.resize(accepted.0, accepted.1);
                } else {
                    self.state.size.set(accepted);
                    self.state.presets.reflow(hwnd, accepted.0);
                }
            }
        }
    }

    /// Asks the editor to take `width` by `height` physical pixels, as a user dragging its
    /// window there would, and gives the window the size it took, as far as the system lets it;
    /// `None` when the editor keeps its own size, as a hidden or floating editor and one that
    /// takes no host sizes do.
    pub fn resize(
        &mut self,
        plugin: &mut dyn HostedPlugin,
        width: u32,
        height: u32,
    ) -> Option<(u32, u32)> {
        let _context = DpiContext::enter(self.state.compat);
        if self.floating || self.hidden || !plugin.editor_can_resize() {
            return None;
        }
        let accepted = plugin.resize_editor(width, height)?;
        self.state.unmaximize();
        self.state.resize(accepted.0, accepted.1);
        // The system keeps a window between its smallest and largest sizes, which `resize`
        // records: the editor is offered the size the window got.
        let got = self.state.size.get();
        if got == accepted {
            return Some(accepted);
        }
        let Some(taken) = plugin.resize_editor(got.0, got.1) else {
            return Some(accepted);
        };
        if taken != got {
            self.state.resize(taken.0, taken.1);
        }
        Some(taken)
    }

    pub fn close(self, plugin: &mut dyn HostedPlugin) {
        let _context = DpiContext::enter(self.state.compat);
        plugin.close_editor();
    }
}

impl Drop for EditorWindow {
    fn drop(&mut self) {
        // The editor has already detached; its parent and the WndProc state can now be freed.
        // SAFETY: the window this value created, destroyed once.
        unsafe { DestroyWindow(self.state.hwnd.get()) };
    }
}

fn multi_surface(hwnd: HWND) -> bool {
    unsafe extern "system" fn visit(_: HWND, data: LPARAM) -> i32 {
        // SAFETY: EnumChildWindows calls this synchronously with our local counter.
        let count = unsafe { &mut *(data as *mut usize) };
        *count += 1;
        i32::from(*count < 5)
    }
    let mut count = 0usize;
    unsafe {
        EnumChildWindows(hwnd, Some(visit), (&mut count as *mut usize) as LPARAM);
    }
    count >= 5
}

fn cloak(hwnd: HWND, enabled: bool) -> bool {
    #[link(name = "dwmapi")]
    unsafe extern "system" {
        fn DwmSetWindowAttribute(hwnd: HWND, attr: u32, value: *const i32, size: u32) -> i32;
    }
    // SAFETY: DWMWA_CLOAK takes one BOOL and only affects our top-level window.
    unsafe { DwmSetWindowAttribute(hwnd, 13, &i32::from(enabled), 4) >= 0 }
}

fn window_error(error: io::Error) -> Failure {
    Failure::new(FailureKind::Host, format!("{EDITOR_WINDOW}: {error}"))
}

fn register() -> io::Result<()> {
    static REGISTERED: OnceLock<Result<(), i32>> = OnceLock::new();
    let result = REGISTERED.get_or_init(|| {
        let class = WNDCLASSW {
            style: CS_DBLCLKS,
            lpfnWndProc: Some(window_proc),
            // SAFETY: a null module name asks for the current executable's handle.
            hInstance: unsafe { GetModuleHandleW(null_mut()) },
            // SAFETY: loads a system cursor by its constant ID.
            hCursor: unsafe { LoadCursorW(null_mut(), IDC_ARROW) },
            lpszClassName: CLASS,
            ..Default::default()
        };
        // SAFETY: `class` names a static class name and a valid window procedure.
        if unsafe { RegisterClassW(&class) } == 0 {
            Err(io::Error::last_os_error().raw_os_error().unwrap())
        } else {
            Ok(())
        }
    });
    result.map_err(io::Error::from_raw_os_error)
}

/// The window procedure of the editor window class.
///
/// # Safety
///
/// Win32 calls it for a window of the class, whose `GWLP_USERDATA` is null or the window's live
/// [`WindowState`], with the message's pointers valid as the message describes.
unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: Win32 supplies these message-specific pointers. The EditorWindow retains the
    // WindowState through DestroyWindow. Only Cells are changed, including during reentrancy.
    unsafe {
        if message == WM_NCCREATE {
            let create = &*(lparam as *const CREATESTRUCTW);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, create.lpCreateParams as isize);
        }
        let state = (GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const WindowState).as_ref();
        if let Some(state) = state {
            match message {
                WM_NCCALCSIZE
                    if GetWindowLongW(hwnd, GWL_STYLE) as u32 & WS_THICKFRAME != 0
                        && IsZoomed(hwnd) == 0
                        && IsIconic(hwnd) == 0 =>
                {
                    // RECT también es el primer campo de NCCALCSIZE_PARAMS.
                    let rect = lparam as *mut RECT;
                    let top = (*rect).top;
                    DefWindowProcW(hwnd, message, wparam, lparam);
                    (*rect).top = top;
                    return 0;
                }
                WM_SIZE if wparam != SIZE_MINIMIZED as usize && !state.surface.get().is_null() => {
                    let width = (lparam & 0xffff) as i32;
                    let top = presets::Bar::height(hwnd);
                    let height = (((lparam >> 16) & 0xffff) as i32 - top).max(1);
                    state.presets.reflow(hwnd, width as u32);
                    SetWindowPos(
                        state.surface.get(),
                        null_mut(),
                        0,
                        top,
                        width,
                        height,
                        SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                    windows_sys::Win32::Graphics::Gdi::InvalidateRect(hwnd, null_mut(), 0);
                    return 0;
                }
                WM_PAINT if !state.presets.menu().is_null() => {
                    state.presets.paint(hwnd);
                    return 0;
                }
                WM_NCHITTEST => {
                    let hit = DefWindowProcW(hwnd, message, wparam, lparam);
                    if hit == HTCLIENT as isize {
                        let mut pt = windows_sys::Win32::Foundation::POINT {
                            x: lparam as i16 as i32,
                            y: (lparam >> 16) as i16 as i32,
                        };
                        windows_sys::Win32::Graphics::Gdi::ScreenToClient(hwnd, &mut pt);
                        // Conserva el ajuste de altura en el borde ahora cliente.
                        if pt.y < (4 * GetDpiForWindow(hwnd) as i32 / 96).max(1)
                            && GetWindowLongW(hwnd, GWL_STYLE) as u32 & WS_THICKFRAME != 0
                            && IsZoomed(hwnd) == 0
                        {
                            return HTTOP as isize;
                        }
                        if pt.y < presets::Bar::title_height(hwnd)
                            && state.presets.hit(hwnd, pt.x, pt.y) != 4114
                        {
                            return HTCAPTION as isize;
                        }
                    }
                    return hit;
                }
                WM_CTLCOLORSTATIC => {
                    if let Some(brush) = state.presets.tip_color(wparam as _, lparam as _) {
                        return brush;
                    }
                }
                WM_TIMER if wparam == 0x4d54 => {
                    state.presets.show_hover(hwnd);
                    return 0;
                }
                0x8072 => {
                    state.presets.sync(hwnd, wparam, lparam as i32);
                    return 0;
                }
                WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_LBUTTONDBLCLK | WM_CAPTURECHANGED | WM_CANCELMODE => {
                    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
                        TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
                    };
                    let id =
                        state
                            .presets
                            .hit(hwnd, lparam as i16 as i32, (lparam >> 16) as i16 as i32);
                    if state.presets.pointer(hwnd, message, id, (lparam >> 16) as i16 as i32) {
                        return 0;
                    }
                    if message == WM_MOUSEMOVE {
                        let mut track = TRACKMOUSEEVENT {
                            cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                            dwFlags: TME_LEAVE,
                            hwndTrack: hwnd,
                            dwHoverTime: 0,
                        };
                        TrackMouseEvent(&mut track);
                        state.presets.hover(hwnd, id);
                    } else if matches!(message, WM_LBUTTONDOWN | WM_LBUTTONDBLCLK) {
                        state.presets.activate(hwnd, id);
                    } else {
                        return DefWindowProcW(hwnd, message, wparam, lparam);
                    }
                    return 0;
                }
                0x02A3 => {
                    state.presets.hover(hwnd, 0);
                    return 0;
                }
                WM_SYSCOMMAND if wparam & 0xfff0 == SC_KEYMENU as usize => {
                    state
                        .presets
                        .activate(hwnd, if lparam == 118 { 2 } else { 1 });
                    return 0;
                }
                WM_MEASUREITEM | WM_DRAWITEM if wparam == 0 && lparam != 0 => {
                    if state.presets.draw(hwnd, message, lparam) {
                        return 1;
                    }
                }
                WM_INITMENUPOPUP if wparam as HMENU == GetSubMenu(state.presets.menu(), 0) => {
                    state.presets.populate(wparam as HMENU);
                    return 0;
                }
                WM_COMMAND
                    if lparam == 0
                        && ((4101..=4109).contains(&wparam) || (4200..60000).contains(&wparam)) =>
                {
                    state.presets.pending.set(wparam);
                    return 0;
                }
                0x8071 => {
                    state.presets.sidechain(hwnd, wparam);
                    return 0;
                }
                0x8070 => {
                    state.presets.bypass(hwnd, wparam != 0);
                    return 0;
                }
                WM_CLOSE => {
                    state.presets.hover(hwnd, 0);
                    state.presets.tip(hwnd, 0);
                    state.closed.set(true);
                    ShowWindow(hwnd, SW_HIDE);
                    return 0;
                }
                // Activating the window gives keyboard focus back to the editor inside it.
                WM_SETFOCUS => {
                    let child = GetWindow(state.surface.get(), GW_CHILD);
                    if !child.is_null() {
                        SetFocus(child);
                        return 0;
                    }
                }
                WM_DPICHANGED => {
                    state.base.set((0, 0));
                    state.scale.set(Some((wparam & 0xffff) as u32));
                    let rect = &*(lparam as *const RECT);
                    SetWindowPos(
                        hwnd,
                        null_mut(),
                        rect.left,
                        rect.top,
                        rect.right - rect.left,
                        rect.bottom - rect.top,
                        SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                    return 0;
                }
                _ => {}
            }
        }
        DefWindowProcW(hwnd, message, wparam, lparam)
    }
}

#[cfg(test)]
#[path = "windows/tests.rs"]
mod tests;
