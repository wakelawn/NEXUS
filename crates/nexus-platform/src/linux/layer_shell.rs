//! Optional GTK 3 integration. Loading the distro-provided library at runtime
//! keeps the ordinary GTK build working on desktops without layer-shell.
use super::gtk::Widget;
use std::ffi::{c_char, c_int, c_void};
use std::sync::OnceLock;

static SHELL: OnceLock<Option<LayerShell>> = OnceLock::new();

pub(super) struct LayerShell {
    supported: unsafe extern "C" fn() -> c_int,
    version: unsafe extern "C" fn() -> c_uint,
    init: unsafe extern "C" fn(*mut Widget),
    layer: unsafe extern "C" fn(*mut Widget, c_int),
    anchor: unsafe extern "C" fn(*mut Widget, c_int, c_int),
    margin: unsafe extern "C" fn(*mut Widget, c_int, c_int),
    exclusive_zone: unsafe extern "C" fn(*mut Widget, c_int),
    keyboard: unsafe extern "C" fn(*mut Widget, c_int),
    monitor: unsafe extern "C" fn(*mut Widget, *mut c_void),
}

use std::ffi::c_uint;

unsafe extern "C" {
    fn dlopen(name: *const c_char, flags: c_int) -> *mut c_void;
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
    fn dlclose(handle: *mut c_void) -> c_int;
}

pub(super) unsafe fn supported() -> Option<&'static LayerShell> {
    let shell = SHELL.get_or_init(load).as_ref()?;
    // SAFETY: GTK has a default display and the function is the GTK3 ABI.
    (unsafe { (shell.supported)() } != 0).then_some(shell)
}

fn load() -> Option<LayerShell> {
    // SAFETY: load one standard SONAME, and only call known exported symbols
    // with their declared signatures. Keep the handle open for the process.
    unsafe {
        let handle = dlopen(c"libgtk-layer-shell.so.0".as_ptr(), 2); // RTLD_NOW | RTLD_LOCAL
        if handle.is_null() {
            return None;
        }
        macro_rules! symbol {
            ($name:literal, $ty:ty) => {{
                let pointer = dlsym(handle, concat!($name, "\0").as_ptr().cast());
                if pointer.is_null() {
                    dlclose(handle);
                    return None;
                }
                std::mem::transmute::<*mut c_void, $ty>(pointer)
            }};
        }
        Some(LayerShell {
            supported: symbol!("gtk_layer_is_supported", unsafe extern "C" fn() -> c_int),
            version: symbol!(
                "gtk_layer_get_protocol_version",
                unsafe extern "C" fn() -> c_uint
            ),
            init: symbol!(
                "gtk_layer_init_for_window",
                unsafe extern "C" fn(*mut Widget)
            ),
            layer: symbol!(
                "gtk_layer_set_layer",
                unsafe extern "C" fn(*mut Widget, c_int)
            ),
            anchor: symbol!(
                "gtk_layer_set_anchor",
                unsafe extern "C" fn(*mut Widget, c_int, c_int)
            ),
            margin: symbol!(
                "gtk_layer_set_margin",
                unsafe extern "C" fn(*mut Widget, c_int, c_int)
            ),
            exclusive_zone: symbol!(
                "gtk_layer_set_exclusive_zone",
                unsafe extern "C" fn(*mut Widget, c_int)
            ),
            keyboard: symbol!(
                "gtk_layer_set_keyboard_mode",
                unsafe extern "C" fn(*mut Widget, c_int)
            ),
            monitor: symbol!(
                "gtk_layer_set_monitor",
                unsafe extern "C" fn(*mut Widget, *mut c_void)
            ),
        })
    }
}

impl LayerShell {
    pub(super) unsafe fn dock(&self, window: *mut Widget, offset: i32, monitor: *mut c_void) {
        // SAFETY: the caller supplies an unrealized GtkWindow on a supported
        // Wayland display and a monitor from that display (or null).
        unsafe {
            (self.init)(window);
            (self.layer)(window, 2); // GTK_LAYER_SHELL_LAYER_TOP
            (self.anchor)(window, 2, 1); // Top only: the protocol centers horizontally.
            (self.margin)(window, 2, offset);
            (self.exclusive_zone)(window, 0); // Respect existing panels without reserving new space.
            (self.monitor)(window, monitor);
            (self.keyboard)(window, if (self.version)() >= 4 { 2 } else { 0 });
        }
    }
}
