//! Native Win32 simulator. Task IPC and real agent permissions remain Linux-only.
use crate::animations::Spring;
use crate::options::Options;
use nexus_core::demo::{Demo, Scenario};
use nexus_core::state::{Decision, Island, ReviewStatus};
use nexus_platform::placement::WorkArea;
use nexus_platform::windows::{self, ffi::*};
use std::cell::RefCell;
use std::io;
use std::ptr::{null, null_mut, without_provenance_mut};
use std::time::{Duration, Instant};

mod paint;

const FRAME_TIMER: usize = 1;
const MODEL_TIMER: usize = 2;
const WS_POPUP: u32 = 0x8000_0000;
const WS_OVERLAPPEDWINDOW: u32 = 0x00CF_0000;
const SWP_NOACTIVATE: u32 = 0x0010;

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

#[derive(Clone, Copy)]
enum Action {
    Toggle,
    Run,
    Review,
    Expire,
    Approve,
    Deny,
    Done,
    Quit,
}

struct App {
    window: Handle,
    area: WorkArea,
    monitor: Option<i32>,
    offset: i32,
    companion: bool,
    reduce: bool,
    acrylic: bool,
    dpi: u32,
    start: Instant,
    frame: Option<Instant>,
    width: Spring,
    height: Spring,
    corner: Spring,
    dashboard: bool,
    scroll: i32,
    focus: usize,
    demo: Demo,
}

pub fn run(options: Options) -> Result<(), String> {
    if options.live {
        return Err(
            "Windows supports the native simulator only; live task monitoring is not available"
                .into(),
        );
    }
    // SAFETY: all HWNDs and their callbacks live on this message-loop thread.
    unsafe {
        SetProcessDpiAwarenessContext(without_provenance_mut((-4_isize) as usize));
        let area = windows::monitor_workarea(options.monitor)
            .ok_or("could not find a usable Windows monitor")?;
        let class_name = wide("NexusIsland");
        let title = wide("NEXUS");
        let instance = GetModuleHandleW(null());
        let class = WindowClass {
            size: size_of::<WindowClass>() as u32,
            style: 0,
            procedure: window_proc,
            class_extra: 0,
            window_extra: 0,
            instance,
            icon: null_mut(),
            cursor: LoadCursorW(null_mut(), std::ptr::without_provenance(32512)), // IDC_ARROW
            background: null_mut(),
            menu: null(),
            class_name: class_name.as_ptr(),
            small_icon: null_mut(),
        };
        if RegisterClassExW(&class) == 0 {
            return Err(io::Error::last_os_error().to_string());
        }
        let (x, y) = area
            .top_center(188, options.offset)
            .ok_or("empty monitor work area")?;
        let (style, extended) = if options.companion {
            (WS_OVERLAPPEDWINDOW, 0)
        } else {
            (WS_POPUP, 0x0080) // WS_EX_TOOLWINDOW, kept off the taskbar.
        };
        let window = CreateWindowExW(
            extended,
            class_name.as_ptr(),
            title.as_ptr(),
            style,
            x,
            y,
            188,
            44,
            null_mut(),
            null_mut(),
            instance,
            null_mut(),
        );
        if window.is_null() {
            return Err(io::Error::last_os_error().to_string());
        }
        let mut app = App {
            window,
            area,
            monitor: options.monitor,
            offset: options.offset,
            companion: options.companion,
            reduce: options.reduced_motion || !windows::animations_enabled(),
            acrylic: !options.companion && windows::request_acrylic(window),
            dpi: GetDpiForWindow(window).max(96),
            start: Instant::now(),
            frame: None,
            width: Spring::new(188.0),
            height: Spring::new(44.0),
            corner: Spring::new(22.0),
            dashboard: false,
            scroll: 0,
            focus: 0,
            demo: Demo::default(),
        };
        if let Some(scenario) = options.scenario {
            app.demo.start(scenario, Duration::ZERO);
        }
        app.refresh();
        app.layout();
        APP.with(|slot| slot.replace(Some(app)));
        ShowWindow(window, 4); // SW_SHOWNOACTIVATE
        let mut message = Message::default();
        loop {
            match GetMessageW(&mut message, null_mut(), 0, 0) {
                -1 => {
                    DestroyWindow(window);
                    APP.with(|slot| slot.take());
                    return Err(io::Error::last_os_error().to_string());
                }
                0 => break,
                _ => {
                    TranslateMessage(&message);
                    DispatchMessageW(&message);
                }
            }
        }
        APP.with(|slot| slot.take());
    }
    Ok(())
}

impl App {
    fn state(&self) -> Island {
        self.demo.island(self.dashboard)
    }

    fn px(&self, logical: i32) -> i32 {
        ((i64::from(logical) * i64::from(self.dpi) + 48) / 96) as i32
    }

    unsafe fn refresh(&mut self) {
        let now = self.start.elapsed();
        self.demo.advance(now);
        let (width, height, corner) = match self.state() {
            Island::Idle => (188.0, 44.0, 22.0),
            Island::Dashboard => (420.0, 272.0, 23.0),
            Island::Review | Island::Locked => (468.0, 392.0, 24.0),
            _ => (336.0, 54.0, 25.0),
        };
        let scale = f64::from(self.dpi) / 96.0;
        self.width.target = f64::min(width, f64::from(self.area.width) / scale);
        self.height.target = f64::min(
            height,
            f64::from((self.area.height - self.px(self.offset)).max(44)) / scale,
        );
        self.corner.target = corner;
        unsafe {
            KillTimer(self.window, MODEL_TIMER);
            let review_tick = self.demo.review().and_then(|(_, _, status, _)| {
                (status == ReviewStatus::Awaiting).then_some(now + Duration::from_secs(1))
            });
            if let Some(next) = self
                .demo
                .next_update(now)
                .into_iter()
                .chain(review_tick)
                .min()
            {
                let delay = next
                    .saturating_sub(now)
                    .as_millis()
                    .clamp(10, u128::from(u32::MAX)) as u32;
                SetTimer(self.window, MODEL_TIMER, delay, null());
            }
            let moving = self.width.value != self.width.target
                || self.height.value != self.height.target
                || self.corner.value != self.corner.target;
            if self.reduce {
                self.width.snap();
                self.height.snap();
                self.corner.snap();
                self.layout();
            } else if moving && self.frame.is_none() {
                self.frame = Some(Instant::now());
                SetTimer(self.window, FRAME_TIMER, 16, null());
            }
            InvalidateRect(self.window, null(), 0);
        }
    }

    unsafe fn layout(&self) {
        let width = self.px(self.width.value.round() as i32);
        let height = self.px(self.height.value.round() as i32);
        unsafe {
            if self.companion {
                SetWindowPos(
                    self.window,
                    null_mut(),
                    0,
                    0,
                    width,
                    height,
                    SWP_NOACTIVATE | 0x0002 | 0x0004,
                );
                return;
            }
            let Some((x, y)) = self.area.top_center(width, self.px(self.offset)) else {
                return;
            };
            SetWindowPos(
                self.window,
                without_provenance_mut(usize::MAX),
                x,
                y,
                width,
                height,
                SWP_NOACTIVATE,
            );
            let diameter = self.px(self.corner.value.round() as i32 * 2);
            let region = CreateRoundRectRgn(0, 0, width + 1, height + 1, diameter, diameter);
            if !region.is_null() && SetWindowRgn(self.window, region, 1) == 0 {
                DeleteObject(region);
            }
        }
    }

    fn buttons(&self, width: i32, height: i32) -> Vec<(Rect, &'static str, Action)> {
        if height < self.px(106) {
            return Vec::new();
        }
        let items: &[(&str, Action)] = match self.state() {
            Island::Dashboard => &[
                ("Run tasks", Action::Run),
                ("Review", Action::Review),
                ("Expiry", Action::Expire),
                ("Quit", Action::Quit),
            ],
            Island::Review | Island::Locked => match self.demo.review() {
                Some((_, _, ReviewStatus::Awaiting, _)) => {
                    &[("Deny", Action::Deny), ("Approve once", Action::Approve)]
                }
                _ => &[("Done", Action::Done)],
            },
            _ => return Vec::new(),
        };
        let margin = self.px(14);
        let gap = self.px(6);
        let count = items.len() as i32;
        let button_width = (width - 2 * margin - (count - 1) * gap) / count;
        items
            .iter()
            .enumerate()
            .map(|(index, &(label, action))| {
                let left = margin + index as i32 * (button_width + gap);
                (
                    Rect {
                        left,
                        top: height - self.px(43),
                        right: left + button_width,
                        bottom: height - self.px(12),
                    },
                    label,
                    action,
                )
            })
            .collect()
    }

    fn activate(&mut self, action: Action) -> bool {
        let now = self.start.elapsed();
        match action {
            Action::Toggle => {
                if self.demo.review().is_none() {
                    self.dashboard = !self.dashboard;
                }
            }
            Action::Run | Action::Review | Action::Expire => {
                let scenario = match action {
                    Action::Run => Scenario::Run,
                    Action::Review => Scenario::Review,
                    _ => Scenario::Expire,
                };
                self.dashboard = !matches!(action, Action::Run);
                self.demo.start(scenario, now);
            }
            Action::Approve | Action::Deny => {
                if let Some((_, key, _, _)) = self.demo.review() {
                    let decision = if matches!(action, Action::Approve) {
                        Decision::ApproveOnce
                    } else {
                        Decision::Deny
                    };
                    self.demo.decide(key.session, key.request, decision, now);
                }
            }
            Action::Done => self.demo.dismiss_review(),
            Action::Quit => return true,
        }
        self.focus = 0;
        self.scroll = 0;
        false
    }
}

unsafe extern "system" fn window_proc(
    window: Handle,
    msg: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    if msg == 0x0002 {
        // WM_DESTROY
        unsafe { PostQuitMessage(0) };
        return 0;
    }
    if msg == 0x0014 {
        // WM_ERASEBKGND; the buffered paint covers the client area.
        return 1;
    }
    let handled = APP.with(|slot| {
        let mut slot = slot.try_borrow_mut().ok()?;
        let app = slot.as_mut()?;
        unsafe {
            match msg {
                0x000F => paint::window(app), // WM_PAINT
                0x0113 if wparam == FRAME_TIMER => {
                    let now = Instant::now();
                    let elapsed = app
                        .frame
                        .replace(now)
                        .map_or(0.0, |frame| (now - frame).as_secs_f64());
                    let moving = app.width.advance(elapsed)
                        | app.height.advance(elapsed)
                        | app.corner.advance(elapsed);
                    app.layout();
                    InvalidateRect(window, null(), 0);
                    if !moving {
                        app.frame = None;
                        KillTimer(window, FRAME_TIMER);
                    }
                }
                0x0113 if wparam == MODEL_TIMER => app.refresh(),
                0x007E | 0x001A | 0x02E0 | 0x031E => {
                    // display, work area, DPI, or composition
                    if msg == 0x02E0 {
                        app.dpi = (wparam as u16 as u32).max(96);
                    }
                    if let Some(area) = windows::monitor_workarea(app.monitor) {
                        app.area = area;
                    }
                    if msg == 0x031E {
                        app.acrylic = !app.companion && windows::request_acrylic(window);
                    }
                    app.refresh();
                    app.layout();
                }
                0x0202 | 0x0100 | 0x020A => {
                    // left up, key down, wheel
                    let mut client = Rect::default();
                    GetClientRect(window, &mut client);
                    let buttons = app.buttons(client.right, client.bottom);
                    let action = match msg {
                        0x0202 => {
                            let x = i32::from(lparam as i16);
                            let y = i32::from((lparam >> 16) as i16);
                            if y < app.px(43) {
                                Some(Action::Toggle)
                            } else {
                                buttons
                                    .iter()
                                    .find(|(rect, _, _)| {
                                        x >= rect.left
                                            && x < rect.right
                                            && y >= rect.top
                                            && y < rect.bottom
                                    })
                                    .map(|(_, _, action)| *action)
                            }
                        }
                        0x020A => {
                            let clicks = i32::from((wparam >> 16) as i16) / 120;
                            app.scroll = (app.scroll - clicks * 28).clamp(0, 2000);
                            None
                        }
                        _ => match wparam {
                            0x09 => {
                                app.focus = (app.focus + 1) % (buttons.len() + 1);
                                None
                            }
                            0x0D | 0x20 => {
                                if app.focus == 0 {
                                    Some(Action::Toggle)
                                } else {
                                    buttons.get(app.focus - 1).map(|(_, _, action)| *action)
                                }
                            }
                            0x1B => {
                                if app.demo.review().is_some() {
                                    Some(Action::Done)
                                } else {
                                    Some(Action::Toggle)
                                }
                            }
                            0x26 => {
                                app.scroll = (app.scroll - 28).max(0);
                                None
                            }
                            0x28 => {
                                app.scroll = (app.scroll + 28).min(2000);
                                None
                            }
                            _ => None,
                        },
                    };
                    if let Some(action) = action {
                        if app.activate(action) {
                            DestroyWindow(window);
                        } else {
                            app.refresh();
                        }
                    }
                    InvalidateRect(window, null(), 0);
                }
                _ => return None,
            }
        }
        Some(0)
    });
    handled.unwrap_or_else(|| unsafe { DefWindowProcW(window, msg, wparam, lparam) })
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}
