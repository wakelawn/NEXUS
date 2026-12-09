//! Win32 monitor work areas, per-monitor DPI and optional DWM acrylic.
pub mod ffi;

use crate::placement::WorkArea;
use ffi::*;
use std::ffi::c_void;
use std::ptr::{null, null_mut};

pub fn monitor_workarea(index: Option<i32>) -> Option<WorkArea> {
    let mut monitor = null_mut();
    unsafe {
        if let Some(index) = index {
            let mut output = MonitorSelection {
                remaining: index,
                monitor,
            };
            EnumDisplayMonitors(
                null_mut(),
                null(),
                select,
                (&mut output as *mut MonitorSelection) as isize,
            );
            monitor = output.monitor;
        }
        if monitor.is_null() {
            let mut cursor = Point::default();
            GetCursorPos(&mut cursor);
            monitor = MonitorFromPoint(cursor, 1); // MONITOR_DEFAULTTOPRIMARY
        }
        let mut info = MonitorInfo {
            size: size_of::<MonitorInfo>() as u32,
            monitor: Rect::default(),
            work: Rect::default(),
            flags: 0,
        };
        if monitor.is_null() || GetMonitorInfoW(monitor, &mut info) == 0 {
            return None;
        }
        let r = info.work;
        Some(WorkArea {
            x: r.left,
            y: r.top,
            width: r.right - r.left,
            height: r.bottom - r.top,
        })
    }
}

struct MonitorSelection {
    remaining: i32,
    monitor: Handle,
}

unsafe extern "system" fn select(monitor: Handle, _: Handle, _: *mut Rect, data: isize) -> i32 {
    // SAFETY: EnumDisplayMonitors is synchronous and receives this stack pointer.
    let output = unsafe { &mut *(data as *mut MonitorSelection) };
    if output.remaining == 0 {
        output.monitor = monitor;
        0
    } else {
        output.remaining -= 1;
        1
    }
}

pub fn animations_enabled() -> bool {
    let mut enabled = 1_u32; // BOOL
    // SAFETY: the query writes one BOOL to enabled; it changes no OS setting.
    unsafe { SystemParametersInfoW(0x1042, 0, (&mut enabled as *mut u32).cast(), 0) };
    enabled != 0
}

/// # Safety
/// Call on the thread owning a live top-level window.
pub unsafe fn request_acrylic(window: Handle) -> bool {
    // Window-local documented Windows 11 attributes. Unsupported builds and
    // composition policies fall back to the painted dark panel.
    unsafe {
        let name: Vec<u16> = "dwmapi.dll\0".encode_utf16().collect();
        let module = LoadLibraryExW(name.as_ptr(), null_mut(), 0x800); // LOAD_LIBRARY_SEARCH_SYSTEM32
        if module.is_null() {
            return false;
        }
        let set = GetProcAddress(module, c"DwmSetWindowAttribute".as_ptr());
        let extend = GetProcAddress(module, c"DwmExtendFrameIntoClientArea".as_ptr());
        if set.is_null() || extend.is_null() {
            FreeLibrary(module);
            return false;
        }
        let set = std::mem::transmute::<
            Handle,
            unsafe extern "system" fn(Handle, u32, *const c_void, u32) -> i32,
        >(set);
        let extend = std::mem::transmute::<
            Handle,
            unsafe extern "system" fn(Handle, *const Margins) -> i32,
        >(extend);
        let set = |attribute, value: i32| {
            set(
                window,
                attribute,
                (&value as *const i32).cast(),
                size_of::<i32>() as u32,
            ) >= 0
        };
        set(20, 1); // DWMWA_USE_IMMERSIVE_DARK_MODE
        if !set(38, 3) {
            // DWMWA_SYSTEMBACKDROP_TYPE / DWMSBT_TRANSIENTWINDOW
            FreeLibrary(module);
            return false;
        }
        let margins = Margins {
            left: -1,
            top: -1,
            right: -1,
            bottom: -1,
        };
        let applied = if extend(window, &margins) >= 0 {
            true
        } else {
            set(38, 1); // DWMSBT_NONE
            false
        };
        FreeLibrary(module);
        applied
    }
}
