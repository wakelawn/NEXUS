//! Main-thread native UI. GTK owns the widget tree; App retains only borrowed
//! handles until gtk_main returns. UI callbacks never deliver real approvals.
use crate::animations::Spring;
use crate::live::{Feed, Snapshot};
use crate::options::Options;
use nexus_core::demo::{Demo, Scenario};
use nexus_core::state::{Decision, Island, ReviewStatus, Status, Task};
use nexus_platform::linux::{self, Desktop, gtk::*};
use nexus_platform::placement::WorkArea;
use std::cell::RefCell;
use std::f64::consts::FRAC_PI_2;
use std::ffi::{CStr, CString, c_int, c_void};
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

struct UI {
    window: *mut Widget,
    root: *mut Widget,
    heading: *mut Widget,
    primary: *mut Widget,
    status: *mut Widget,
    progress: *mut Widget,
    activity: *mut Widget,
    reveal: *mut Widget,
    body: *mut Widget,
    dashboard: *mut Widget,
    tasks: *mut Widget,
    review: *mut Widget,
    facts: *mut Widget,
    payload: *mut Widget,
    arguments: *mut Widget,
    metadata: *mut Widget,
    approve: *mut Widget,
    deny: *mut Widget,
    dismiss: *mut Widget,
}

struct App {
    live: Option<Feed>,
    ui: UI,
    desktop: Desktop,
    area: WorkArea,
    monitor: Option<i32>,
    offset: i32,
    reduced_motion: bool,
    start: Instant,
    demo: Demo,
    dashboard_open: bool,
    details_open: bool,
    panel_open: bool,
    visible_request: Option<(u64, u64)>,
    timer: Option<u32>,
    ticking: bool,
    last_frame: Option<i64>,
    last_size: (i32, i32),
    current_state: Option<Island>,
    width: Spring,
    width_goal: f64,
    radius: Spring,
    height: Spring,
    opacity: Spring,
    progress: Spring,
    pop: Spring,
}

pub fn run(options: Options) -> Result<(), String> {
    // SAFETY: All GTK calls and signals run on this process's main thread.
    unsafe {
        if gtk_init_check(null_mut(), null_mut()) == 0 {
            return Err("GTK could not connect to a desktop display".into());
        }
        let compatibility = linux::select_display(options.companion);
        let window = gtk_window_new(0);
        let desktop = linux::configure(
            window,
            options.companion,
            compatibility,
            options.monitor,
            options.offset,
        );
        gtk_window_set_title(window, c"NEXUS".as_ptr());
        gtk_window_set_focus_on_map(window, 0);
        gtk_window_set_resizable(window, 1);
        gtk_widget_set_name(window, c"nexus".as_ptr());
        if !desktop.is_overlay() {
            class(window, c"companion", true);
        }
        let area = if desktop.positions_window() {
            linux::workarea(window, options.monitor)
        } else {
            WorkArea::default()
        };
        let provider = gtk_css_provider_new();
        let css = include_str!("theme.css");
        let loaded = gtk_css_provider_load_from_data(
            provider,
            css.as_ptr().cast(),
            css.len() as isize,
            null_mut(),
        );
        if loaded == 0 {
            g_object_unref(provider);
            return Err("could not load the built-in GTK stylesheet".into());
        }
        gtk_style_context_add_provider_for_screen(gtk_widget_get_screen(window), provider, 800);
        g_object_unref(provider);

        let ui = build(window, desktop, options.live);
        let live = if options.live {
            Some(Feed::start().map_err(|error| error.to_string())?)
        } else {
            None
        };
        let mut system_animations: c_int = 1;
        let settings = gtk_settings_get_default();
        if !settings.is_null() {
            g_object_get(
                settings,
                c"gtk-enable-animations".as_ptr(),
                &mut system_animations as *mut c_int,
                null::<std::ffi::c_char>(),
            );
        }
        let mut app = App {
            live,
            ui,
            desktop,
            area,
            monitor: options.monitor,
            offset: options.offset,
            reduced_motion: options.reduced_motion || system_animations == 0,
            start: Instant::now(),
            demo: Demo::default(),
            dashboard_open: false,
            details_open: false,
            panel_open: false,
            visible_request: None,
            timer: None,
            ticking: false,
            last_frame: None,
            last_size: (0, 0),
            current_state: None,
            width: Spring::new(188.0),
            width_goal: 188.0,
            radius: Spring::new(18.0),
            height: Spring::new(44.0),
            opacity: Spring::new(1.0),
            progress: Spring::new(0.0),
            pop: Spring::new(0.0),
        };
        if let Some(scenario) = options.scenario {
            app.demo.start(scenario, Duration::ZERO);
        }
        gtk_widget_show_all(app.ui.root);
        // Select the first keyboard control without requesting desktop focus.
        gtk_window_set_focus(window, app.ui.heading);
        app.refresh();
        app.geometry();
        app.place(app.last_size.0);
        if let Some(feed) = &mut app.live {
            // G_IO_IN | G_IO_ERR | G_IO_HUP.
            feed.source = Some(g_unix_fd_add(
                feed.fd(),
                1 | 8 | 16,
                live_changed,
                null_mut(),
            ));
        }
        APP.with(|slot| {
            slot.replace(Some(app));
        });
        signal(window, c"destroy", destroy as *const c_void, null_mut());
        signal(
            window,
            c"size-allocate",
            allocate as *const c_void,
            null_mut(),
        );
        if desktop.is_overlay() {
            signal(window, c"draw", draw as *const c_void, null_mut());
        }
        if desktop.positions_window() {
            let screen = gtk_widget_get_screen(window).cast();
            signal(
                screen,
                c"monitors-changed",
                display_changed as *const c_void,
                null_mut(),
            );
            signal(
                screen,
                c"size-changed",
                display_changed as *const c_void,
                null_mut(),
            );
        }
        gtk_widget_show(window);
        gtk_main();
        APP.with(|slot| {
            if let Some(app) = slot.take() {
                for source in [app.timer, app.live.and_then(|feed| feed.source)]
                    .into_iter()
                    .flatten()
                {
                    g_source_remove(source);
                }
            }
        });
    }
    Ok(())
}

unsafe fn build(window: *mut Widget, desktop: Desktop, live: bool) -> UI {
    unsafe {
        let root = gtk_box_new(1, 0);
        gtk_widget_set_margin_start(root, 4);
        gtk_widget_set_margin_end(root, 4);
        gtk_widget_set_margin_top(root, 1);
        gtk_widget_set_margin_bottom(root, 4);
        gtk_container_add(window, root);
        let heading = gtk_button_new();
        gtk_widget_set_name(heading, c"island".as_ptr());
        gtk_widget_set_tooltip_text(heading, c"Open or close the task dashboard".as_ptr());
        signal(
            heading,
            c"clicked",
            interact as *const c_void,
            action_data(Action::Toggle),
        );
        pack(root, heading);
        let line = gtk_box_new(0, 9);
        gtk_container_add(heading, line);
        let glyph = label(c"◈", c"glyph");
        pack(line, glyph);
        let primary = label(c"NEXUS", c"primary");
        gtk_label_set_ellipsize(primary, 3);
        gtk_box_pack_start(line, primary, 1, 1, 0);
        let activity = gtk_spinner_new();
        gtk_widget_set_name(activity, c"activity".as_ptr());
        gtk_widget_set_size_request(activity, 12, 12);
        pack(line, activity);
        let status = label(c"Demo", c"status");
        pack(line, status);

        let progress = gtk_progress_bar_new();
        pack(root, progress);
        let reveal = gtk_revealer_new();
        // Geometry is animated by the Rust spring; the revealer clips its child.
        gtk_revealer_set_transition_type(reveal, 5);
        pack(root, reveal);
        let body = gtk_box_new(1, 0);
        gtk_widget_set_name(body, c"body".as_ptr());
        gtk_container_add(reveal, body);

        let dashboard = gtk_box_new(1, 8);
        pack(body, dashboard);
        let tasks = wrapped_label(c"panel");
        if live {
            let scroller = gtk_scrolled_window_new(null_mut(), null_mut());
            gtk_scrolled_window_set_policy(scroller, 2, 1);
            gtk_widget_set_size_request(scroller, -1, 230);
            gtk_container_add(scroller, tasks);
            pack(dashboard, scroller);
        } else {
            pack(dashboard, tasks);
            pack(dashboard, label(c"SIMULATE", c"section"));
            let actions = gtk_box_new(0, 6);
            pack(dashboard, actions);
            button(actions, c"Run tasks", Action::Run);
            button(actions, c"Review request", Action::Review);
            button(actions, c"Disconnect", Action::Disconnect);
            let failures = gtk_box_new(0, 6);
            pack(dashboard, failures);
            button(failures, c"Expiry", Action::Expire);
            button(failures, c"Malformed", Action::Malformed);
            button(failures, c"Policy block", Action::Blocked);
        }
        let utility = gtk_box_new(0, 8);
        pack(dashboard, utility);
        let backend = label(c"", c"backend");
        set_text(backend, desktop.label());
        class(backend, c"muted", true);
        gtk_box_pack_start(utility, backend, 1, 1, 0);
        button(utility, c"Quit", Action::Quit);

        let review = gtk_box_new(1, 9);
        pack(body, review);
        let scroller = gtk_scrolled_window_new(null_mut(), null_mut());
        gtk_scrolled_window_set_policy(scroller, 2, 1);
        gtk_scrolled_window_set_overlay_scrolling(scroller, 0);
        gtk_scrolled_window_set_min_content_height(scroller, 230);
        gtk_scrolled_window_set_max_content_height(scroller, 352);
        gtk_scrolled_window_set_propagate_natural_height(scroller, 1);
        pack(review, scroller);
        let review_body = gtk_box_new(1, 8);
        gtk_container_add(scroller, review_body);
        let facts = wrapped_label(c"facts");
        let payload = gtk_box_new(1, 5);
        gtk_widget_set_name(payload, c"panel".as_ptr());
        pack(review_body, payload);
        pack(payload, label(c"ORIGINAL MOCK ARGUMENTS", c"section"));
        let arguments = wrapped_label(c"payload");
        gtk_label_set_selectable(arguments, 1);
        pack(payload, arguments);
        pack(review_body, facts);
        let metadata = wrapped_label(c"details");
        class(metadata, c"muted", true);
        pack(review_body, metadata);

        let decisions = gtk_box_new(0, 6);
        pack(review, decisions);
        button(decisions, c"View details", Action::Details);
        let deny = button(decisions, c"Deny", Action::Deny);
        gtk_widget_set_name(deny, c"deny".as_ptr());
        let approve = button(decisions, c"Approve once", Action::Approve);
        gtk_widget_set_name(approve, c"approve".as_ptr());
        let dismiss = button(decisions, c"Done", Action::Dismiss);
        UI {
            window,
            root,
            heading,
            primary,
            status,
            progress,
            activity,
            reveal,
            body,
            dashboard,
            tasks,
            review,
            facts,
            payload,
            arguments,
            metadata,
            approve,
            deny,
            dismiss,
        }
    }
}

impl App {
    unsafe fn refresh(&mut self) {
        let now = self.start.elapsed();
        self.demo.advance(now);
        let state = match &self.live {
            None => self.demo.island(self.dashboard_open),
            Some(_) if self.dashboard_open => Island::LiveDashboard,
            Some(feed) => match &feed.current {
                Snapshot::Connecting | Snapshot::Connected { count: 0, .. } => Island::LiveIdle,
                Snapshot::Connected { count, .. } => Island::LiveActive(*count),
                Snapshot::Disconnected(_) => Island::LiveOffline,
            },
        };
        let changed = self.current_state != Some(state);
        self.current_state = Some(state);
        let (title, status, style, width, height, radius, task) = match state {
            Island::Idle => (
                "NEXUS".to_string(),
                "Demo".to_string(),
                c"neutral",
                188.0,
                44.0,
                18.0,
                None,
            ),
            Island::LiveIdle => (
                "NEXUS".into(),
                "Tasks".into(),
                c"neutral",
                188.0,
                44.0,
                18.0,
                None,
            ),
            Island::LiveActive(count) => (
                "Managed tasks".into(),
                format!("{count} running"),
                c"active",
                300.0,
                56.0,
                24.0,
                None,
            ),
            Island::LiveOffline => (
                "Task monitor".into(),
                "Disconnected".into(),
                c"error",
                300.0,
                48.0,
                22.0,
                None,
            ),
            Island::LiveDashboard => (
                "Managed tasks".into(),
                "Local".into(),
                c"neutral",
                468.0,
                48.0,
                22.0,
                None,
            ),
            Island::Dashboard => (
                "Tasks".into(),
                "Demo".into(),
                c"neutral",
                430.0,
                48.0,
                22.0,
                None,
            ),
            Island::Review => (
                "Permission review".into(),
                self.demo.review().map_or_else(
                    || "Mock request".into(),
                    |(review, _, _, _)| format!("Mock · {} risk", review.risk),
                ),
                c"review",
                468.0,
                48.0,
                22.0,
                None,
            ),
            Island::Locked => (
                "Approval locked".into(),
                "Mock request".into(),
                c"error",
                468.0,
                48.0,
                22.0,
                None,
            ),
            Island::Active(id)
            | Island::Multiple { primary: id, .. }
            | Island::Success(id)
            | Island::Error(id) => {
                let Some(task) = self.demo.tasks().iter().find(|task| task.id == id) else {
                    return;
                };
                let elapsed = elapsed_label(task.elapsed(now));
                let (right, color, width) = match state {
                    Island::Multiple { more, .. } => {
                        (format!("+{more}  ·  {elapsed}"), c"active", 360.0)
                    }
                    Island::Success(_) => (format!("✓  {elapsed}  ·  exit 0"), c"success", 368.0),
                    Island::Error(_) => (format!("!  {elapsed}  ·  exit 1"), c"error", 368.0),
                    _ => (format!("•  {elapsed}"), c"active", 324.0),
                };
                (
                    format!("{} · {}", task.agent, task.name),
                    right,
                    color,
                    width,
                    56.0,
                    24.0,
                    Some(task),
                )
            }
        };
        let progress = task.and_then(|task| task.progress);
        let review = self.demo.review();
        self.panel_open =
            matches!(state, Island::Dashboard | Island::LiveDashboard) || review.is_some();
        self.width_goal = if self.area.width > 0 {
            f64::min(width, f64::from(self.area.width))
        } else {
            width
        };
        self.height.target = height;
        self.radius.target = radius;
        self.progress.target = progress.map_or(0.0, |value| f64::from(value) / 100.0);
        if changed && !self.reduced_motion {
            self.opacity.value = 0.36;
        }

        unsafe {
            for class_name in [c"neutral", c"active", c"success", c"error", c"review"] {
                class(self.ui.heading, class_name, class_name == style);
            }
            set_text(self.ui.primary, &title);
            set_text(self.ui.status, &status);
            gtk_widget_set_visible(self.ui.progress, i32::from(progress.is_some()));
            let spinning = !self.reduced_motion
                && matches!(
                    state,
                    Island::Active(_) | Island::Multiple { .. } | Island::LiveActive(_)
                );
            gtk_widget_set_visible(self.ui.activity, i32::from(spinning));
            if spinning {
                gtk_spinner_start(self.ui.activity);
            } else {
                gtk_spinner_stop(self.ui.activity);
            }
            gtk_widget_set_visible(self.ui.dashboard, i32::from(review.is_none()));
            gtk_widget_set_visible(self.ui.review, i32::from(review.is_some()));
            if self.dashboard_open && review.is_none() {
                let text = match self.live.as_ref().map(|feed| &feed.current) {
                    None => {
                        let lines = self
                            .demo
                            .tasks()
                            .iter()
                            .map(|task| task_line(task, now))
                            .collect::<Vec<_>>();
                        if lines.is_empty() {
                            "No tasks yet".into()
                        } else {
                            lines.join("\n\n")
                        }
                    }
                    Some(Snapshot::Connecting) => "Connecting to the local task service…".into(),
                    Some(Snapshot::Disconnected(error)) => format!(
                        "Task service disconnected\n{error}\n\nReopen the monitor to reconnect."
                    ),
                    Some(Snapshot::Connected {
                        active, history, ..
                    }) => format!(
                        "ACTIVE\n{}\n\nRECENT\n{}",
                        if active.is_empty() {
                            "No running tasks"
                        } else {
                            active.trim_end()
                        },
                        if history.is_empty() {
                            "No completed tasks"
                        } else {
                            history.trim_end()
                        },
                    ),
                };
                set_text(self.ui.tasks, &text);
            }
            if let Some((review, key, state, expiry)) = review {
                let awaiting = state == ReviewStatus::Awaiting;
                self.visible_request = awaiting.then_some((key.session, key.request));
                let status = state.label();
                let remaining = expiry.saturating_sub(now).as_millis().div_ceil(1000);
                let validity = if awaiting {
                    format!("{status} · {remaining}s to decide")
                } else {
                    status.into()
                };
                set_text(
                    self.ui.facts,
                    &format!(
                        "{validity}\n\n{} · {}\n\nWorking directory: {}\nTarget: {}\nScope: {}\n\nReason: {}\nSandbox: {}\n\nRisk: {} — {}",
                        review.agent,
                        review.action,
                        review.cwd,
                        review.targets,
                        review.scope,
                        review.reason,
                        review.sandbox,
                        review.risk,
                        review.risk_reason,
                    ),
                );
                set_text(self.ui.arguments, review.arguments);
                set_text(
                    self.ui.metadata,
                    &format!(
                        "Session {} / request {}\nSimulation only. No process or permission is changed.",
                        key.session, key.request
                    ),
                );
                gtk_widget_set_visible(self.ui.metadata, i32::from(self.details_open));
                gtk_widget_set_visible(self.ui.payload, 1);
                for button in [self.ui.approve, self.ui.deny] {
                    gtk_widget_set_sensitive(button, i32::from(awaiting));
                }
                gtk_widget_set_visible(self.ui.dismiss, i32::from(!awaiting));
            } else {
                self.visible_request = None;
            }
            gtk_revealer_set_transition_duration(
                self.ui.reveal,
                if self.reduced_motion { 0 } else { 200 },
            );
            self.update_panel();
            if self.reduced_motion {
                self.snap();
                self.update_panel();
                self.pop.snap();
                self.geometry();
            } else {
                if !self.ticking {
                    self.ticking = true;
                    self.last_frame = None;
                    gtk_widget_add_tick_callback(self.ui.window, tick, null_mut(), null());
                }
            }
            self.reschedule(now);
        }
    }

    unsafe fn update_panel(&mut self) {
        unsafe {
            let revealed = gtk_revealer_get_child_revealed(self.ui.reveal) != 0;
            let revealing = gtk_revealer_get_reveal_child(self.ui.reveal) != 0;
            // Let the content retreat vertically before contracting width.
            // Otherwise GTK's child minimum width can make the capsule snap.
            if self.panel_open || !revealed || self.reduced_motion {
                self.width.target = self.width_goal;
            }
            let expose = self.panel_open
                && (self.reduced_motion || revealing || self.width.value >= self.width_goal - 64.0);
            self.pop.target = if expose { 1.0 } else { 0.0 };
            if expose {
                gtk_widget_set_visible(self.ui.reveal, 1);
                gtk_revealer_set_reveal_child(self.ui.reveal, 1);
            } else {
                gtk_revealer_set_reveal_child(self.ui.reveal, 0);
                if !revealed || self.reduced_motion {
                    gtk_widget_set_visible(self.ui.reveal, 0);
                }
            }
        }
    }

    fn snap(&mut self) {
        for spring in [
            &mut self.width,
            &mut self.radius,
            &mut self.height,
            &mut self.opacity,
            &mut self.progress,
            &mut self.pop,
        ] {
            spring.snap();
        }
    }

    unsafe fn geometry(&mut self) {
        let width = self.width.value.round() as i32;
        let mut natural = 0;
        unsafe {
            gtk_widget_set_size_request(
                self.ui.heading,
                -1,
                (self.height.value.round() as i32 - 8).max(28),
            );
            gtk_widget_get_preferred_height(self.ui.root, null_mut(), &mut natural);
            let size = (width, natural.max(44));
            if self.last_size != size {
                self.last_size = size;
                if matches!(self.desktop, Desktop::WaylandLayer) {
                    // Layer-shell sizes are compositor-negotiated. Set a
                    // requisition then ask GTK to size to that requisition.
                    gtk_widget_set_size_request(self.ui.root, (width - 8).max(1), -1);
                    gtk_window_resize(self.ui.window, 1, 1);
                } else {
                    gtk_window_resize(self.ui.window, size.0, size.1);
                }
            }
            gtk_widget_set_opacity(self.ui.primary, self.opacity.value.clamp(0.0, 1.0));
            gtk_widget_set_opacity(self.ui.body, self.pop.value.clamp(0.0, 1.0));
            gtk_progress_bar_set_fraction(self.ui.progress, self.progress.value.clamp(0.0, 1.0));
            gtk_widget_queue_draw(self.ui.window);
        }
    }

    unsafe fn place(&self, width: i32) {
        if self.desktop.positions_window()
            && let Some((x, y)) = self.area.top_center(width, self.offset)
        {
            unsafe { gtk_window_move(self.ui.window, x, y) };
        }
    }

    unsafe fn reschedule(&mut self, now: Duration) {
        unsafe {
            if let Some(timer) = self.timer.take() {
                g_source_remove(timer);
            }
            let next = self
                .demo
                .next_update(now)
                .into_iter()
                .chain(self.visible_request.map(|_| now + Duration::from_secs(1)))
                .min();
            if let Some(next) = next {
                let delay = next.saturating_sub(self.start.elapsed());
                let ms = delay
                    .as_millis()
                    .saturating_add(1)
                    .clamp(1, u128::from(u32::MAX)) as u32;
                self.timer = Some(g_timeout_add(ms, wake, null_mut()));
            }
        }
    }
}

fn elapsed_label(duration: Duration) -> String {
    let seconds = duration.as_secs();
    format!("{:02}:{:02}", seconds / 60, seconds % 60)
}

fn task_line(task: &Task, now: Duration) -> String {
    let status = match task.status {
        Status::Running => task
            .progress
            .map_or_else(|| "Running".into(), |value| format!("Running · {value}%")),
        Status::Succeeded => "Succeeded · exit 0".into(),
        Status::Failed(code) => {
            format!("Failed · exit {code}\nMock diagnostic: one fixture test failed.")
        }
    };
    format!(
        "{} · {}\n{status} · {}",
        task.agent,
        task.name,
        elapsed_label(task.elapsed(now))
    )
}

#[repr(usize)]
#[derive(Clone, Copy)]
enum Action {
    Toggle = 1,
    Run,
    Review,
    Disconnect,
    Expire,
    Malformed,
    Blocked,
    Details,
    Approve,
    Deny,
    Dismiss,
    Quit,
}

fn action_data(action: Action) -> *mut c_void {
    std::ptr::without_provenance_mut(action as usize)
}

unsafe extern "C" fn interact(_: *mut Widget, data: *mut c_void) {
    APP.with(|slot| {
        let mut slot = slot.borrow_mut();
        let Some(app) = slot.as_mut() else { return };
        let now = app.start.elapsed();
        match data.addr() {
            n if n == Action::Quit as usize => {
                // Quit does not reroute or resolve an in-flight request.
                unsafe { gtk_widget_destroy(app.ui.window) };
                return;
            }
            n if n == Action::Toggle as usize => {
                if app.demo.review().is_none() {
                    app.dashboard_open = !app.dashboard_open;
                }
            }
            n if n == Action::Details as usize => app.details_open = !app.details_open,
            n if n == Action::Dismiss as usize => app.demo.dismiss_review(),
            n if n == Action::Approve as usize || n == Action::Deny as usize => {
                if let Some((session, id)) = app.visible_request {
                    let decision = if n == Action::Approve as usize {
                        Decision::ApproveOnce
                    } else {
                        Decision::Deny
                    };
                    app.demo.decide(session, id, decision, now);
                }
            }
            n => {
                let scenario = match n {
                    n if n == Action::Run as usize => Scenario::Run,
                    n if n == Action::Review as usize => Scenario::Review,
                    n if n == Action::Disconnect as usize => Scenario::Disconnect,
                    n if n == Action::Expire as usize => Scenario::Expire,
                    n if n == Action::Malformed as usize => Scenario::Malformed,
                    n if n == Action::Blocked as usize => Scenario::Blocked,
                    _ => return,
                };
                app.dashboard_open = scenario != Scenario::Run;
                app.details_open = false;
                app.demo.start(scenario, now);
            }
        }
        unsafe { app.refresh() };
    });
}

unsafe extern "C" fn destroy(_: *mut Widget, _: *mut c_void) {
    unsafe { gtk_main_quit() };
}

unsafe extern "C" fn display_changed(_: *mut c_void, _: *mut c_void) {
    APP.with(|slot| {
        let Ok(mut slot) = slot.try_borrow_mut() else {
            return;
        };
        let Some(app) = slot.as_mut() else { return };
        unsafe {
            app.area = linux::workarea(app.ui.window, app.monitor);
            app.refresh();
            app.place(allocation(app.ui.window).0);
        }
    });
}

unsafe extern "C" fn live_changed(_: c_int, _: u32, _: *mut c_void) -> c_int {
    APP.with(|slot| {
        let mut slot = slot.borrow_mut();
        let Some(app) = slot.as_mut() else { return 0 };
        let Some(feed) = app.live.as_mut() else {
            return 0;
        };
        let keep = feed.drain();
        if !keep {
            feed.source = None;
        }
        unsafe { app.refresh() };
        i32::from(keep)
    })
}

unsafe extern "C" fn wake(_: *mut c_void) -> c_int {
    APP.with(|slot| {
        if let Some(app) = slot.borrow_mut().as_mut() {
            app.timer = None;
            unsafe { app.refresh() };
        }
    });
    0
}

unsafe extern "C" fn tick(_: *mut Widget, clock: *mut c_void, _: *mut c_void) -> c_int {
    APP.with(|slot| {
        let mut slot = slot.borrow_mut();
        let Some(app) = slot.as_mut() else { return 0 };
        let time = unsafe { gdk_frame_clock_get_frame_time(clock) };
        let delta = app.last_frame.replace(time).map_or(0.0, |last| {
            time.saturating_sub(last).max(0) as f64 / 1_000_000.0
        });
        let mut moving = false;
        for spring in [
            &mut app.width,
            &mut app.radius,
            &mut app.height,
            &mut app.opacity,
            &mut app.progress,
            &mut app.pop,
        ] {
            moving |= spring.advance(delta);
        }
        unsafe {
            app.update_panel();
            app.geometry();
            if app.desktop.is_overlay() {
                let (width, height) = allocation(app.ui.window);
                linux::shape(app.ui.window, app.desktop, width, height, app.radius.value);
            }
            moving |= gtk_revealer_get_child_revealed(app.ui.reveal)
                != gtk_revealer_get_reveal_child(app.ui.reveal);
            moving |= app.width.value != app.width.target || app.pop.value != app.pop.target;
        }
        app.ticking = moving;
        i32::from(moving)
    })
}

unsafe extern "C" fn allocate(window: *mut Widget, rect: *const Rect, _: *mut c_void) {
    APP.with(|slot| {
        let Ok(slot) = slot.try_borrow() else { return };
        let Some(app) = slot.as_ref() else { return };
        if app.desktop.is_overlay() {
            unsafe {
                let rect = &*rect;
                app.place(rect.width);
                linux::shape(
                    window,
                    app.desktop,
                    rect.width,
                    rect.height,
                    app.radius.value,
                );
            }
        }
    });
}

unsafe extern "C" fn draw(window: *mut Widget, context: *mut c_void, _: *mut c_void) -> c_int {
    APP.with(|slot| {
        let Ok(slot) = slot.try_borrow() else { return };
        let Some(app) = slot.as_ref() else { return };
        unsafe {
            let (width, height) = allocation(window);
            let (width, height) = (f64::from(width) - 9.0, f64::from(height) - 6.0);
            if width <= 1.0 || height <= 1.0 {
                return;
            }
            let color = match app.current_state {
                Some(Island::Success(_)) => (0.20, 0.83, 0.60),
                Some(Island::Error(_) | Island::Locked) => (0.97, 0.44, 0.44),
                Some(Island::Review) => (0.98, 0.75, 0.14),
                _ => (1.0, 1.0, 1.0),
            };
            cairo_save(context);
            cairo_set_operator(context, 1); // SOURCE clears previous transparent pixels.
            cairo_set_source_rgba(context, 0.0, 0.0, 0.0, 0.0);
            cairo_paint(context);
            cairo_set_operator(context, 2); // OVER
            let openness = app.pop.value.clamp(0.0, 1.0);
            // A feathered shadow and a translucent tint provide depth even
            // when the compositor cannot blur what is behind the capsule.
            for spread in [3.5, 2.5, 1.5, 0.5] {
                rounded(
                    context,
                    4.5 - spread,
                    1.5,
                    width + 2.0 * spread,
                    height + spread,
                    app.radius.value + spread,
                );
                cairo_set_source_rgba(context, 0.0, 0.0, 0.0, 0.05 + openness * 0.025);
                cairo_fill(context);
            }
            rounded(context, 4.5, 1.5, width, height, app.radius.value);
            let translucency = if app.desktop.backdrop_blur() {
                0.20
            } else {
                0.05
            };
            let alpha = 0.98 - openness * translucency;
            let tint = cairo_pattern_create_linear(0.0, 1.5, 0.0, height);
            let highlight = 0.045 + openness * 0.055;
            cairo_pattern_add_color_stop_rgba(
                tint,
                0.0,
                highlight,
                highlight,
                highlight + 0.013,
                alpha,
            );
            cairo_pattern_add_color_stop_rgba(tint, 1.0, 0.028, 0.028, 0.033, alpha);
            cairo_set_source(context, tint);
            cairo_pattern_destroy(tint);
            cairo_fill_preserve(context);
            cairo_set_source_rgba(context, color.0, color.1, color.2, 0.20);
            cairo_set_line_width(context, 1.0);
            cairo_stroke(context);
            cairo_restore(context);
        }
    });
    0 // Continue to GTK's native drawing of the children.
}

unsafe fn rounded(context: *mut c_void, x: f64, y: f64, width: f64, height: f64, radius: f64) {
    let radius = radius.min(width.min(height) / 2.0);
    let (left, right) = (x + radius, x + width - radius);
    let (top, bottom) = (y + radius, y + height - radius);
    unsafe {
        cairo_new_path(context);
        cairo_arc(context, right, top, radius, -FRAC_PI_2, 0.0);
        cairo_arc(context, right, bottom, radius, 0.0, FRAC_PI_2);
        cairo_arc(context, left, bottom, radius, FRAC_PI_2, 2.0 * FRAC_PI_2);
        cairo_arc(context, left, top, radius, 2.0 * FRAC_PI_2, 3.0 * FRAC_PI_2);
        cairo_close_path(context);
    }
}

unsafe fn allocation(window: *mut Widget) -> (i32, i32) {
    unsafe {
        (
            gtk_widget_get_allocated_width(window),
            gtk_widget_get_allocated_height(window),
        )
    }
}

unsafe fn label(text: &CStr, name: &CStr) -> *mut Widget {
    unsafe {
        let label = gtk_label_new(text.as_ptr());
        gtk_widget_set_name(label, name.as_ptr());
        gtk_label_set_xalign(label, 0.0);
        label
    }
}

unsafe fn wrapped_label(name: &CStr) -> *mut Widget {
    unsafe {
        let label = label(c"", name);
        gtk_label_set_line_wrap(label, 1);
        gtk_label_set_line_wrap_mode(label, 2); // PANGO_WRAP_WORD_CHAR
        gtk_label_set_max_width_chars(label, 50);
        label
    }
}

unsafe fn set_text(label: *mut Widget, text: &str) {
    if let Ok(text) = CString::new(text) {
        unsafe { gtk_label_set_text(label, text.as_ptr()) };
    }
}

unsafe fn pack(box_: *mut Widget, child: *mut Widget) {
    unsafe { gtk_box_pack_start(box_, child, 0, 1, 0) };
}

unsafe fn button(container: *mut Widget, text: &CStr, action: Action) -> *mut Widget {
    unsafe {
        let button = gtk_button_new_with_label(text.as_ptr());
        signal(
            button,
            c"clicked",
            interact as *const c_void,
            action_data(action),
        );
        pack(container, button);
        button
    }
}

unsafe fn signal(widget: *mut Widget, name: &CStr, callback: *const c_void, data: *mut c_void) {
    unsafe { g_signal_connect_data(widget, name.as_ptr(), callback, data, null(), 0) };
}

unsafe fn class(widget: *mut Widget, name: &CStr, enabled: bool) {
    unsafe {
        let context = gtk_widget_get_style_context(widget);
        if enabled {
            gtk_style_context_add_class(context, name.as_ptr());
        } else {
            gtk_style_context_remove_class(context, name.as_ptr());
        }
    }
}
