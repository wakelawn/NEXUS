//! Small GTK 3 ABI surface. Libraries use their stable Linux runtime SONAMEs.
//! Widgets are owned by GTK; no object may be used after its owning window closes.
use std::ffi::{c_char, c_double, c_int, c_uint, c_ulong, c_void};

#[repr(C)]
pub struct Widget {
    _private: [u8; 0],
}

pub use crate::placement::WorkArea as Rect;

pub type Source = unsafe extern "C" fn(*mut c_void) -> c_int;
pub type FdSource = unsafe extern "C" fn(c_int, c_uint, *mut c_void) -> c_int;
pub type Tick = unsafe extern "C" fn(*mut Widget, *mut c_void, *mut c_void) -> c_int;

#[link(name = "libgtk-3.so.0", kind = "dylib", modifiers = "+verbatim")]
unsafe extern "C" {
    pub fn gtk_init_check(argc: *mut c_int, argv: *mut *mut *mut c_char) -> c_int;
    pub fn gtk_main();
    pub fn gtk_main_quit();
    pub fn gtk_window_new(kind: c_int) -> *mut Widget;
    pub fn gtk_window_set_title(window: *mut Widget, title: *const c_char);
    pub fn gtk_window_set_decorated(window: *mut Widget, decorated: c_int);
    pub fn gtk_window_set_keep_above(window: *mut Widget, above: c_int);
    pub fn gtk_window_set_skip_taskbar_hint(window: *mut Widget, skip: c_int);
    pub fn gtk_window_set_focus_on_map(window: *mut Widget, focus: c_int);
    pub fn gtk_window_set_focus(window: *mut Widget, focus: *mut Widget);
    pub fn gtk_window_set_resizable(window: *mut Widget, resizable: c_int);
    pub fn gtk_window_resize(window: *mut Widget, width: c_int, height: c_int);
    pub fn gtk_window_move(window: *mut Widget, x: c_int, y: c_int);
    pub fn gtk_container_add(container: *mut Widget, widget: *mut Widget);
    pub fn gtk_box_new(orientation: c_int, spacing: c_int) -> *mut Widget;
    pub fn gtk_box_pack_start(
        box_: *mut Widget,
        child: *mut Widget,
        expand: c_int,
        fill: c_int,
        padding: c_uint,
    );
    pub fn gtk_button_new() -> *mut Widget;
    pub fn gtk_button_new_with_label(label: *const c_char) -> *mut Widget;
    pub fn gtk_label_new(text: *const c_char) -> *mut Widget;
    pub fn gtk_label_set_text(label: *mut Widget, text: *const c_char);
    pub fn gtk_label_set_xalign(label: *mut Widget, alignment: f32);
    pub fn gtk_label_set_ellipsize(label: *mut Widget, mode: c_int);
    pub fn gtk_label_set_line_wrap(label: *mut Widget, wrap: c_int);
    pub fn gtk_label_set_line_wrap_mode(label: *mut Widget, mode: c_int);
    pub fn gtk_label_set_max_width_chars(label: *mut Widget, width: c_int);
    pub fn gtk_label_set_selectable(label: *mut Widget, selectable: c_int);
    pub fn gtk_spinner_new() -> *mut Widget;
    pub fn gtk_spinner_start(spinner: *mut Widget);
    pub fn gtk_spinner_stop(spinner: *mut Widget);
    pub fn gtk_settings_get_default() -> *mut c_void;
    pub fn gtk_progress_bar_new() -> *mut Widget;
    pub fn gtk_progress_bar_set_fraction(bar: *mut Widget, fraction: c_double);
    pub fn gtk_revealer_new() -> *mut Widget;
    pub fn gtk_revealer_set_transition_type(revealer: *mut Widget, kind: c_int);
    pub fn gtk_revealer_set_transition_duration(revealer: *mut Widget, duration_ms: c_uint);
    pub fn gtk_revealer_set_reveal_child(revealer: *mut Widget, reveal: c_int);
    pub fn gtk_revealer_get_child_revealed(widget: *mut Widget) -> c_int;
    pub fn gtk_revealer_get_reveal_child(widget: *mut Widget) -> c_int;
    pub fn gtk_scrolled_window_new(horizontal: *mut c_void, vertical: *mut c_void) -> *mut Widget;
    pub fn gtk_scrolled_window_set_policy(window: *mut Widget, horizontal: c_int, vertical: c_int);
    pub fn gtk_scrolled_window_set_overlay_scrolling(window: *mut Widget, overlay: c_int);
    pub fn gtk_scrolled_window_set_min_content_height(window: *mut Widget, height: c_int);
    pub fn gtk_scrolled_window_set_max_content_height(window: *mut Widget, height: c_int);
    pub fn gtk_scrolled_window_set_propagate_natural_height(window: *mut Widget, propagate: c_int);
    pub fn gtk_widget_set_name(widget: *mut Widget, name: *const c_char);
    pub fn gtk_widget_set_size_request(widget: *mut Widget, width: c_int, height: c_int);
    pub fn gtk_widget_set_sensitive(widget: *mut Widget, sensitive: c_int);
    pub fn gtk_widget_set_visible(widget: *mut Widget, visible: c_int);
    pub fn gtk_widget_set_opacity(widget: *mut Widget, opacity: c_double);
    pub fn gtk_widget_set_tooltip_text(widget: *mut Widget, text: *const c_char);
    pub fn gtk_widget_set_app_paintable(widget: *mut Widget, paintable: c_int);
    pub fn gtk_widget_set_visual(widget: *mut Widget, visual: *mut c_void);
    pub fn gtk_widget_show_all(widget: *mut Widget);
    pub fn gtk_widget_show(widget: *mut Widget);
    pub fn gtk_widget_destroy(widget: *mut Widget);
    pub fn gtk_widget_set_margin_start(widget: *mut Widget, margin: c_int);
    pub fn gtk_widget_set_margin_end(widget: *mut Widget, margin: c_int);
    pub fn gtk_widget_set_margin_top(widget: *mut Widget, margin: c_int);
    pub fn gtk_widget_set_margin_bottom(widget: *mut Widget, margin: c_int);
    pub fn gtk_widget_queue_draw(widget: *mut Widget);
    pub fn gtk_widget_get_screen(widget: *mut Widget) -> *mut c_void;
    pub fn gtk_widget_get_display(widget: *mut Widget) -> *mut c_void;
    pub fn gtk_widget_get_window(widget: *mut Widget) -> *mut c_void;
    pub fn gtk_widget_get_allocated_width(widget: *mut Widget) -> c_int;
    pub fn gtk_widget_get_allocated_height(widget: *mut Widget) -> c_int;
    pub fn gtk_widget_get_preferred_height(
        widget: *mut Widget,
        minimum: *mut c_int,
        natural: *mut c_int,
    );
    pub fn gtk_widget_add_tick_callback(
        widget: *mut Widget,
        callback: Tick,
        data: *mut c_void,
        notify: *const c_void,
    ) -> c_uint;
    pub fn gtk_widget_get_style_context(widget: *mut Widget) -> *mut c_void;
    pub fn gtk_style_context_add_class(context: *mut c_void, name: *const c_char);
    pub fn gtk_style_context_remove_class(context: *mut c_void, name: *const c_char);
    pub fn gtk_style_context_add_provider_for_screen(
        screen: *mut c_void,
        provider: *mut c_void,
        priority: c_uint,
    );
    pub fn gtk_css_provider_new() -> *mut c_void;
    pub fn gtk_css_provider_load_from_data(
        provider: *mut c_void,
        data: *const c_char,
        length: isize,
        error: *mut *mut c_void,
    ) -> c_int;
}

#[link(name = "libgdk-3.so.0", kind = "dylib", modifiers = "+verbatim")]
unsafe extern "C" {
    pub fn gdk_display_get_default() -> *mut c_void;
    pub fn gdk_display_get_default_screen(display: *mut c_void) -> *mut c_void;
    pub fn gdk_display_open(name: *const c_char) -> *mut c_void;
    pub fn gdk_display_close(display: *mut c_void);
    pub fn gdk_display_manager_get() -> *mut c_void;
    pub fn gdk_display_manager_set_default_display(manager: *mut c_void, display: *mut c_void);
    pub fn gdk_x11_screen_get_window_manager_name(screen: *mut c_void) -> *const c_char;
    pub fn gdk_x11_display_get_xdisplay(display: *mut c_void) -> *mut c_void;
    pub fn gdk_x11_window_get_xid(window: *mut c_void) -> c_ulong;
    pub fn gdk_x11_get_xatom_by_name_for_display(
        display: *mut c_void,
        name: *const c_char,
    ) -> c_ulong;
    pub fn gdk_window_get_scale_factor(window: *mut c_void) -> c_int;
    pub fn gdk_window_set_opaque_region(window: *mut c_void, region: *mut c_void);
    pub fn gdk_x11_display_get_type() -> usize;
    pub fn gdk_wayland_display_get_type() -> usize;
    pub fn gdk_screen_get_rgba_visual(screen: *mut c_void) -> *mut c_void;
    pub fn gdk_screen_is_composited(screen: *mut c_void) -> c_int;
    pub fn gdk_display_get_n_monitors(display: *mut c_void) -> c_int;
    pub fn gdk_display_get_primary_monitor(display: *mut c_void) -> *mut c_void;
    pub fn gdk_display_get_monitor(display: *mut c_void, index: c_int) -> *mut c_void;
    pub fn gdk_display_get_monitor_at_point(
        display: *mut c_void,
        x: c_int,
        y: c_int,
    ) -> *mut c_void;
    pub fn gdk_display_get_default_seat(display: *mut c_void) -> *mut c_void;
    pub fn gdk_seat_get_pointer(seat: *mut c_void) -> *mut c_void;
    pub fn gdk_device_get_position(
        device: *mut c_void,
        screen: *mut *mut c_void,
        x: *mut c_int,
        y: *mut c_int,
    );
    pub fn gdk_monitor_get_workarea(monitor: *mut c_void, rect: *mut Rect);
    pub fn gdk_window_input_shape_combine_region(
        window: *mut c_void,
        region: *mut c_void,
        x: c_int,
        y: c_int,
    );
    pub fn gdk_frame_clock_get_frame_time(clock: *mut c_void) -> i64;
}

#[link(name = "libgobject-2.0.so.0", kind = "dylib", modifiers = "+verbatim")]
unsafe extern "C" {
    pub fn g_type_check_instance_is_a(instance: *mut c_void, type_: usize) -> c_int;
    pub fn g_object_get(object: *mut c_void, first: *const c_char, ...);
    pub fn g_object_unref(object: *mut c_void);
    pub fn g_signal_connect_data(
        instance: *mut Widget,
        signal: *const c_char,
        handler: *const c_void,
        data: *mut c_void,
        destroy: *const c_void,
        flags: c_uint,
    ) -> c_ulong;
}

#[link(name = "libglib-2.0.so.0", kind = "dylib", modifiers = "+verbatim")]
unsafe extern "C" {
    pub fn g_timeout_add(interval_ms: c_uint, callback: Source, data: *mut c_void) -> c_uint;
    pub fn g_source_remove(tag: c_uint) -> c_int;
    pub fn g_unix_fd_add(
        fd: c_int,
        condition: c_uint,
        callback: FdSource,
        data: *mut c_void,
    ) -> c_uint;
}

#[link(name = "libcairo.so.2", kind = "dylib", modifiers = "+verbatim")]
unsafe extern "C" {
    pub fn cairo_region_create() -> *mut c_void;
    pub fn cairo_region_union_rectangle(region: *mut c_void, rectangle: *const Rect) -> c_int;
    pub fn cairo_region_destroy(region: *mut c_void);
    pub fn cairo_save(context: *mut c_void);
    pub fn cairo_restore(context: *mut c_void);
    pub fn cairo_set_operator(context: *mut c_void, operator: c_int);
    pub fn cairo_set_source_rgba(context: *mut c_void, r: f64, g: f64, b: f64, a: f64);
    pub fn cairo_paint(context: *mut c_void);
    pub fn cairo_new_path(context: *mut c_void);
    pub fn cairo_arc(context: *mut c_void, x: f64, y: f64, radius: f64, start: f64, end: f64);
    pub fn cairo_close_path(context: *mut c_void);
    pub fn cairo_fill(context: *mut c_void);
    pub fn cairo_pattern_create_linear(x0: f64, y0: f64, x1: f64, y1: f64) -> *mut c_void;
    pub fn cairo_pattern_add_color_stop_rgba(
        pattern: *mut c_void,
        offset: f64,
        r: f64,
        g: f64,
        b: f64,
        a: f64,
    );
    pub fn cairo_set_source(context: *mut c_void, pattern: *mut c_void);
    pub fn cairo_pattern_destroy(pattern: *mut c_void);
    pub fn cairo_fill_preserve(context: *mut c_void);
    pub fn cairo_set_line_width(context: *mut c_void, width: f64);
    pub fn cairo_stroke(context: *mut c_void);
}
