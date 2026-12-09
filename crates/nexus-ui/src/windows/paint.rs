use super::{App, Handle, Paint, Rect, wide};
use nexus_core::state::{Island, ReviewStatus, Status};
use nexus_platform::windows::ffi::*;
use std::ptr::null;

const TEXT: u32 = rgb(244, 244, 247);
const MUTED: u32 = rgb(168, 168, 178);
const BLUE: u32 = rgb(126, 176, 246);
const WORD_WRAP: u32 = 0x10;
const SINGLE_LINE: u32 = 0x20;
const V_CENTER: u32 = 0x04;

pub(super) unsafe fn window(app: &App) {
    unsafe {
        let mut paint = Paint::default();
        let target = BeginPaint(app.window, &mut paint);
        if target.is_null() {
            return;
        }
        let mut rect = Rect::default();
        GetClientRect(app.window, &mut rect);
        if rect.right > 0 && rect.bottom > 0 {
            let dc = CreateCompatibleDC(target);
            let bitmap = CreateCompatibleBitmap(target, rect.right, rect.bottom);
            if !dc.is_null() && !bitmap.is_null() {
                let previous = SelectObject(dc, bitmap);
                content(app, dc, rect);
                BitBlt(target, 0, 0, rect.right, rect.bottom, dc, 0, 0, 0x00CC_0020);
                SelectObject(dc, previous);
            } else {
                content(app, target, rect);
            }
            if !bitmap.is_null() {
                DeleteObject(bitmap);
            }
            if !dc.is_null() {
                DeleteDC(dc);
            }
        }
        EndPaint(app.window, &paint);
    }
}

unsafe fn content(app: &App, dc: Handle, rect: Rect) {
    let dip = |n| app.px(n);
    let now = app.start.elapsed();
    let state = app.state();
    let (title, badge, accent): (&str, String, u32) = match state {
        Island::Dashboard => ("NEXUS", "Task simulator".into(), BLUE),
        Island::Locked => ("Approval locked", "Mock only".into(), rgb(248, 113, 113)),
        Island::Review => ("Permission review", "Mock only".into(), rgb(251, 191, 36)),
        Island::Active(id)
        | Island::Success(id)
        | Island::Error(id)
        | Island::Multiple { primary: id, .. } => {
            let task = app.demo.tasks().iter().find(|task| task.id == id);
            let label = task.map_or("Task", |task| task.name);
            let accent = match state {
                Island::Success(_) => rgb(52, 211, 153),
                Island::Error(_) => rgb(248, 113, 113),
                _ => BLUE,
            };
            let badge = match (state, task) {
                (Island::Multiple { more, .. }, _) => format!("+{more} running"),
                (Island::Success(_), _) => "Completed".into(),
                (Island::Error(_), _) => "Failed".into(),
                (_, Some(task)) => task.progress.map_or_else(
                    || format!("{}s", task.elapsed(now).as_secs()),
                    |progress| format!("{progress}%"),
                ),
                _ => "Running".into(),
            };
            (label, badge, accent)
        }
        _ => ("NEXUS", "Demo".into(), BLUE),
    };
    unsafe {
        if app.acrylic {
            fill(dc, rect, 0);
        } else {
            for step in 0..12 {
                let shade = 18 - step as u8 / 2;
                fill(
                    dc,
                    Rect {
                        left: 0,
                        top: rect.bottom * step / 12,
                        right: rect.right,
                        bottom: rect.bottom * (step + 1) / 12,
                    },
                    rgb(shade, shade, shade + 3),
                );
            }
        }
        SetBkMode(dc, 1); // TRANSPARENT
        let regular = font(dip(14), 400);
        let bold = font(dip(16), 650);
        let original = if regular.is_null() {
            null::<std::ffi::c_void>().cast_mut()
        } else {
            SelectObject(dc, regular)
        };
        let header = Rect {
            left: dip(14),
            top: dip(3),
            right: rect.right - dip(14),
            bottom: dip(42),
        };
        text(dc, "◆", header, accent, SINGLE_LINE | V_CENTER);
        let mut title_rect = header;
        title_rect.left += dip(22);
        title_rect.right -= dip((badge.len() as i32 * 7 + 12).clamp(42, 132));
        if !bold.is_null() && !regular.is_null() {
            SelectObject(dc, bold);
        }
        text(dc, title, title_rect, TEXT, SINGLE_LINE | V_CENTER | 0x8000); // END_ELLIPSIS
        if !regular.is_null() {
            SelectObject(dc, regular);
        }
        text(dc, &badge, header, MUTED, SINGLE_LINE | V_CENTER | 0x02);

        if rect.bottom > dip(106) {
            let viewport = Rect {
                left: dip(14),
                top: dip(51),
                right: rect.right - dip(14),
                bottom: rect.bottom - dip(48),
            };
            let (details, scroll) = match state {
                Island::Dashboard => {
                    let mut tasks = String::new();
                    for task in app.demo.tasks() {
                        let status = match task.status {
                            Status::Running => "Running".into(),
                            Status::Succeeded => "Completed".into(),
                            Status::Failed(code) => format!("Failed · exit {code}"),
                        };
                        if !tasks.is_empty() {
                            tasks.push('\n');
                        }
                        tasks.push_str(&format!(
                            "{} · {} · {}",
                            task.name,
                            status,
                            task.elapsed(now).as_secs().to_string() + "s"
                        ));
                    }
                    if tasks.is_empty() {
                        tasks.push_str("No tasks yet");
                    }
                    (tasks, false)
                }
                Island::Review | Island::Locked => {
                    let details = app.demo.review().map_or_else(String::new, |(review, _, status, _)| {
                        format!(
                            "{}\n\n{}\n{}\n\nOriginal arguments\n{}\n\nWorking directory: {}\nTarget: {}\nScope: {}\nReason: {}\nSandbox: {}\nRisk: {} — {}",
                            if status == ReviewStatus::Awaiting { "Simulation only. No command will run." } else { status.label() },
                            review.agent, review.action, review.arguments, review.cwd, review.targets,
                            review.scope, review.reason, review.sandbox, review.risk, review.risk_reason,
                        )
                    });
                    (details, true)
                }
                _ => (String::new(), false),
            };
            if !details.is_empty() {
                panel(dc, viewport, dip(11), rgb(25, 25, 30), rgb(49, 49, 56));
                let inset = dip(9);
                let mut body = Rect {
                    left: viewport.left + inset,
                    top: viewport.top + inset,
                    right: viewport.right - inset * 2,
                    bottom: viewport.bottom - inset,
                };
                let mut measure = body;
                // DrawText mutates a calculation rectangle; measure with a
                // separate buffer and clamp the scroll to the content length.
                let text_w = wide(&details);
                DrawTextW(
                    dc,
                    text_w.as_ptr(),
                    -1,
                    &mut measure,
                    WORD_WRAP | 0x0400 | 0x0800,
                );
                let max_scroll = (measure.bottom - body.bottom).max(0);
                if scroll {
                    let offset = dip(app.scroll).min(max_scroll);
                    body.top -= offset;
                    if max_scroll > 0 {
                        let marker = viewport.top
                            + inset
                            + (viewport.bottom - viewport.top - 3 * inset) * offset / max_scroll;
                        fill(
                            dc,
                            Rect {
                                left: viewport.right - dip(6),
                                top: marker,
                                right: viewport.right - dip(3),
                                bottom: marker + inset,
                            },
                            MUTED,
                        );
                    }
                }
                let saved = SaveDC(dc);
                if saved != 0 {
                    IntersectClipRect(
                        dc,
                        body.left,
                        viewport.top + inset,
                        body.right,
                        viewport.bottom - inset,
                    );
                    body.bottom = body.top + (measure.bottom - measure.top);
                    text(dc, &details, body, TEXT, WORD_WRAP);
                    RestoreDC(dc, saved);
                }
            }
            for (index, (button, label, _)) in
                app.buttons(rect.right, rect.bottom).into_iter().enumerate()
            {
                panel(
                    dc,
                    button,
                    dip(9),
                    rgb(33, 34, 41),
                    if index + 1 == app.focus {
                        BLUE
                    } else {
                        rgb(60, 61, 71)
                    },
                );
                text(dc, label, button, TEXT, SINGLE_LINE | V_CENTER | 0x01);
            }
        }
        if !original.is_null() {
            SelectObject(dc, original);
        }
        if !regular.is_null() {
            DeleteObject(regular);
        }
        if !bold.is_null() {
            DeleteObject(bold);
        }
    }
}

const fn rgb(red: u8, green: u8, blue: u8) -> u32 {
    red as u32 | (green as u32) << 8 | (blue as u32) << 16
}

unsafe fn fill(dc: Handle, rect: Rect, color: u32) {
    unsafe {
        let brush = CreateSolidBrush(color);
        if !brush.is_null() {
            FillRect(dc, &rect, brush);
            DeleteObject(brush);
        }
    }
}

unsafe fn panel(dc: Handle, rect: Rect, radius: i32, background: u32, border: u32) {
    unsafe {
        let brush = CreateSolidBrush(background);
        let pen = CreatePen(0, 1, border);
        if !brush.is_null() && !pen.is_null() {
            let old_brush = SelectObject(dc, brush);
            let old_pen = SelectObject(dc, pen);
            RoundRect(
                dc,
                rect.left,
                rect.top,
                rect.right,
                rect.bottom,
                radius * 2,
                radius * 2,
            );
            SelectObject(dc, old_pen);
            SelectObject(dc, old_brush);
        }
        if !pen.is_null() {
            DeleteObject(pen);
        }
        if !brush.is_null() {
            DeleteObject(brush);
        }
    }
}

unsafe fn font(height: i32, weight: i32) -> Handle {
    unsafe {
        CreateFontW(
            -height,
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            1,
            0,
            0,
            5,
            0,
            wide("Segoe UI").as_ptr(),
        )
    }
}

unsafe fn text(dc: Handle, label: &str, mut rect: Rect, color: u32, flags: u32) {
    let label = wide(label);
    unsafe {
        SetTextColor(dc, color);
        DrawTextW(dc, label.as_ptr(), -1, &mut rect, flags | 0x0800); // DT_NOPREFIX
    }
}
