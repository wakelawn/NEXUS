//! GTK/GDK capabilities and monitor selection, in GTK logical coordinates.
pub mod gtk;
mod layer_shell;

use crate::placement::WorkArea;
use gtk::*;
use std::ffi::{CStr, CString, c_int, c_ulong, c_void};
use std::os::unix::ffi::OsStrExt;
use std::ptr::null_mut;

#[derive(Clone, Copy, Debug)]
pub enum Desktop {
    X11Overlay { compatibility: bool, blur: bool },
    WaylandLayer,
    X11Companion,
    WaylandCompanion,
    ForcedCompanion,
    OtherCompanion,
}

impl Desktop {
    pub fn is_overlay(self) -> bool {
        matches!(self, Self::X11Overlay { .. } | Self::WaylandLayer)
    }

    pub fn positions_window(self) -> bool {
        matches!(self, Self::X11Overlay { .. })
    }

    pub fn backdrop_blur(self) -> bool {
        matches!(self, Self::X11Overlay { blur: true, .. })
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::X11Overlay {
                compatibility: true,
                ..
            } => "XWayland · top edge",
            Self::X11Overlay { .. } => "X11 · top edge",
            Self::WaylandLayer => "Wayland · top edge",
            Self::X11Companion => "X11 companion · no compositing",
            Self::WaylandCompanion => "Wayland companion · placement managed by compositor",
            Self::ForcedCompanion => "Companion window",
            Self::OtherCompanion => "Desktop companion",
        }
    }
}

/// # Safety
/// Call on GTK's main thread after initialization and before creating widgets.
pub unsafe fn select_display(companion: bool) -> bool {
    if companion || std::env::var_os("GDK_BACKEND").is_some_and(|value| !value.is_empty()) {
        return false;
    }
    unsafe {
        let current = gdk_display_get_default();
        if !is_wayland(current) || layer_shell::supported().is_some() {
            return false;
        }
        let Some(name) = std::env::var_os("DISPLAY").filter(|value| !value.is_empty()) else {
            return false;
        };
        // Only use the session's local compatibility server. Do not silently
        // open remote X11 connections based on a forwarded DISPLAY value.
        if !name.as_bytes().starts_with(b":") {
            return false;
        }
        let Ok(name) = CString::new(name.as_bytes()) else {
            return false;
        };
        let display = gdk_display_open(name.as_ptr());
        if display.is_null() {
            return false;
        }
        if !is_x11(display) || !composited(gdk_display_get_default_screen(display)) {
            gdk_display_close(display);
            return false;
        }
        gdk_display_manager_set_default_display(gdk_display_manager_get(), display);
        true
    }
}

/// # Safety
/// Call on GTK's main thread with a live, not-yet-realized GtkWindow.
pub unsafe fn configure(
    window: *mut Widget,
    companion: bool,
    compatibility: bool,
    monitor: Option<i32>,
    offset: i32,
) -> Desktop {
    if companion {
        return Desktop::ForcedCompanion;
    }
    unsafe {
        let screen = gtk_widget_get_screen(window);
        let display = gtk_widget_get_display(window);
        if is_wayland(display) {
            if let Some(shell) = layer_shell::supported() {
                let output =
                    monitor.map_or(null_mut(), |index| select_monitor(display, Some(index)));
                shell.dock(window, offset, output);
                style_overlay(window, screen);
                return Desktop::WaylandLayer;
            }
            return Desktop::WaylandCompanion;
        }
        if !is_x11(display) {
            return Desktop::OtherCompanion;
        }
        if !composited(screen) {
            return Desktop::X11Companion;
        }
        style_overlay(window, screen);
        gtk_window_set_keep_above(window, 1);
        gtk_window_set_skip_taskbar_hint(window, 1);
        let wm = gdk_x11_screen_get_window_manager_name(screen);
        let blur = !wm.is_null() && CStr::from_ptr(wm).to_bytes().starts_with(b"KWin");
        Desktop::X11Overlay {
            compatibility,
            blur,
        }
    }
}

unsafe fn is_wayland(display: *mut c_void) -> bool {
    !display.is_null()
        && unsafe { g_type_check_instance_is_a(display, gdk_wayland_display_get_type()) != 0 }
}

unsafe fn is_x11(display: *mut c_void) -> bool {
    !display.is_null()
        && unsafe { g_type_check_instance_is_a(display, gdk_x11_display_get_type()) != 0 }
}

unsafe fn composited(screen: *mut c_void) -> bool {
    unsafe {
        !gdk_screen_get_rgba_visual(screen).is_null() && gdk_screen_is_composited(screen) != 0
    }
}

unsafe fn style_overlay(window: *mut Widget, screen: *mut c_void) {
    unsafe {
        let visual = gdk_screen_get_rgba_visual(screen);
        if !visual.is_null() {
            gtk_widget_set_visual(window, visual);
        }
        gtk_widget_set_app_paintable(window, 1);
        gtk_window_set_decorated(window, 0);
    }
}

/// # Safety
/// Call on GTK's main thread with a live widget. An absent monitor index
/// selects the monitor under the pointer, with primary/first as fallbacks.
pub unsafe fn workarea(window: *mut Widget, index: Option<i32>) -> WorkArea {
    unsafe {
        let monitor = select_monitor(gtk_widget_get_display(window), index);
        let mut area = WorkArea::default();
        if !monitor.is_null() {
            gdk_monitor_get_workarea(monitor, &mut area);
        }
        area
    }
}

unsafe fn select_monitor(display: *mut c_void, index: Option<i32>) -> *mut c_void {
    unsafe {
        let mut monitor = null_mut();
        if let Some(index) = index {
            if (0..gdk_display_get_n_monitors(display)).contains(&index) {
                monitor = gdk_display_get_monitor(display, index);
            }
        } else {
            let seat = gdk_display_get_default_seat(display);
            if !seat.is_null() {
                let pointer = gdk_seat_get_pointer(seat);
                if !pointer.is_null() {
                    let (mut x, mut y) = (0, 0);
                    gdk_device_get_position(pointer, null_mut(), &mut x, &mut y);
                    monitor = gdk_display_get_monitor_at_point(display, x, y);
                }
            }
        }
        if monitor.is_null() {
            monitor = gdk_display_get_primary_monitor(display);
        }
        if monitor.is_null() && gdk_display_get_n_monitors(display) > 0 {
            monitor = gdk_display_get_monitor(display, 0);
        }
        monitor
    }
}

/// # Safety
/// Call on GTK's main thread with a live GtkWindow, and the capabilities
/// previously returned by configure() for the same window.
pub unsafe fn shape(window: *mut Widget, desktop: Desktop, width: i32, height: i32, radius: f64) {
    const INSET: i32 = 4;
    const TOP: i32 = 1;
    let inner_width = width - 2 * INSET;
    let inner_height = height - INSET - TOP;
    if inner_width <= 0 || inner_height <= 0 {
        return;
    }
    let radius = radius.clamp(0.0, f64::from(inner_height.min(inner_width)) / 2.0);
    unsafe {
        let surface = gtk_widget_get_window(window);
        if surface.is_null() {
            return;
        }
        let region = cairo_region_create();
        let mut blur = Vec::new();
        let scale = gdk_window_get_scale_factor(surface);
        let mut add = |rect: Rect| {
            if rect.width > 0 && rect.height > 0 {
                cairo_region_union_rectangle(region, &rect);
                if desktop.backdrop_blur() {
                    blur.extend(
                        [rect.x, rect.y, rect.width, rect.height]
                            .map(|value| c_ulong::from((value * scale) as u32)),
                    );
                }
            }
        };
        let cap = radius.ceil() as i32;
        for row in 0..cap {
            let dy = (radius - f64::from(row) - 0.5).max(0.0);
            let cut = (radius - (radius * radius - dy * dy).sqrt()).ceil() as i32;
            for y in [TOP + row, height - INSET - 1 - row] {
                add(Rect {
                    x: INSET + cut,
                    y,
                    width: inner_width - 2 * cut,
                    height: 1,
                });
            }
        }
        add(Rect {
            x: INSET,
            y: TOP + cap,
            width: inner_width,
            height: inner_height - 2 * cap,
        });
        gdk_window_input_shape_combine_region(surface, region, 0, 0);
        gdk_window_set_opaque_region(surface, null_mut());
        cairo_region_destroy(region);
        if !blur.is_empty() {
            request_kwin_blur(window, surface, &blur);
        }
    }
}

#[link(name = "libX11.so.6", kind = "dylib", modifiers = "+verbatim")]
unsafe extern "C" {
    fn XChangeProperty(
        display: *mut c_void,
        window: c_ulong,
        property: c_ulong,
        type_: c_ulong,
        format: c_int,
        mode: c_int,
        data: *const u8,
        items: c_int,
    ) -> c_int;
}

unsafe fn request_kwin_blur(window: *mut Widget, surface: *mut c_void, rectangles: &[c_ulong]) {
    // KWin reads CARDINAL rectangles in device pixels from our own window.
    // No screenshot, wallpaper capture, input injection or private shell API.
    unsafe {
        let display = gtk_widget_get_display(window);
        let atom = gdk_x11_get_xatom_by_name_for_display(
            display,
            c"_KDE_NET_WM_BLUR_BEHIND_REGION".as_ptr(),
        );
        XChangeProperty(
            gdk_x11_display_get_xdisplay(display),
            gdk_x11_window_get_xid(surface),
            atom,
            6,
            32,
            0,
            rectangles.as_ptr().cast(),
            rectangles.len() as c_int,
        );
    }
}
