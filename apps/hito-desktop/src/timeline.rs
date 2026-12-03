// SPDX-License-Identifier: MIT OR Apache-2.0
//! The Timeline: a project's tasks as bars on a calendar, grouped under their milestones, with
//! the days they cover, how far each is, what waits for what, and a line for today. Everything is
//! drawn from the opened tasks on this device; the server never sees a start date or a blocker.

use chrono::Datelike;
use egui::{pos2, vec2, CornerRadius, FontId, Rect, Sense, Shape, Stroke, Ui};
use hito_core::plan::{self, DAY_MS};
use hito_core::{ProjectId, TaskId};
use hito_protocol::Task;
use nodalia_theme::creator::Look;
use nodalia_theme::font_size;
use nodalia_theme::for_egui::color;

use crate::app::{Action, Main};
use crate::dates;
use crate::i18n::tr;
use crate::pages::{matches, sealed_title};
use crate::view::empty_state;
use crate::widgets::status_colors;

const LABEL_W: f32 = 250.0;
const HEADER_H: f32 = 44.0;
const ROW_H: f32 = 32.0;
const BAR_H: f32 = 18.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Zoom {
    Days,
    Weeks,
    Months,
}

impl Zoom {
    fn pixels_per_day(self) -> f32 {
        match self {
            Zoom::Days => 30.0,
            Zoom::Weeks => 13.0,
            Zoom::Months => 4.5,
        }
    }
}

/// One line of the chart.
enum Line {
    Milestone {
        name: String,
        due: Option<i64>,
        reached: bool,
    },
    Task {
        task: Task,
        title: Option<String>,
        start: i64,
        end: i64,
        scheduled: bool,
        done_fraction: f32,
    },
}

pub fn show(
    ui: &mut Ui,
    main: &mut Main,
    look: &Look,
    project: ProjectId,
    actions: &mut Vec<Action>,
) {
    let off = dates::utc_offset_ms();
    let now = dates::now_ms();
    let lines = lines(main, project);
    if lines.iter().all(|l| matches!(l, Line::Milestone { .. })) {
        empty_state(
            ui,
            look,
            "list",
            tr("Tasks with a start or due date appear here as bars. Give them dates in the task panel."),
        );
        return;
    }

    let zoom_id = ui.make_persistent_id("timeline-zoom");
    let mut zoom =
        ui.ctx()
            .data_mut(|d| d.get_temp::<u8>(zoom_id))
            .map_or(Zoom::Weeks, |z| match z {
                0 => Zoom::Days,
                2 => Zoom::Months,
                _ => Zoom::Weeks,
            });
    let mut jump = false;
    ui.horizontal(|ui| {
        for (z, name) in [
            (Zoom::Days, tr("Days")),
            (Zoom::Weeks, tr("Weeks")),
            (Zoom::Months, tr("Months")),
        ] {
            if ui.selectable_label(zoom == z, name).clicked() {
                zoom = z;
            }
        }
        if ui.button(tr("Today")).clicked() {
            jump = true;
        }
    });
    ui.ctx().data_mut(|d| {
        d.insert_temp(
            zoom_id,
            match zoom {
                Zoom::Days => 0u8,
                Zoom::Weeks => 1,
                Zoom::Months => 2,
            },
        )
    });
    ui.add_space(6.0);

    // The calendar covers every bar and today, with room around it.
    let mut first = now - 14 * DAY_MS;
    let mut last = now + 42 * DAY_MS;
    for l in &lines {
        match l {
            Line::Task { start, end, .. } => {
                first = first.min(*start - 3 * DAY_MS);
                last = last.max(*end + 7 * DAY_MS);
            }
            Line::Milestone { due: Some(d), .. } => {
                first = first.min(*d - 3 * DAY_MS);
                last = last.max(*d + 7 * DAY_MS);
            }
            Line::Milestone { .. } => {}
        }
    }
    let origin = (first + off).div_euclid(DAY_MS);
    let days = (((last + off).div_euclid(DAY_MS)) - origin + 1).clamp(30, 2_000) as usize;
    let ppd = zoom.pixels_per_day();
    let x_of = |t: i64, left: f32| -> f32 {
        let d = (t + off) as f64 / DAY_MS as f64 - origin as f64;
        left + LABEL_W + (d * f64::from(ppd)) as f32
    };

    let p = &look.palette;
    let total = vec2(
        LABEL_W + days as f32 * ppd,
        HEADER_H + lines.len() as f32 * ROW_H + 8.0,
    );
    let mut scroll = egui::ScrollArea::both()
        .id_salt(("timeline", project.0))
        .auto_shrink([false, false]);
    let seen_id = ui.make_persistent_id(("timeline-seen", project.0));
    let first_time = ui.ctx().data_mut(|d| d.get_temp::<bool>(seen_id)).is_none();
    if first_time || jump {
        ui.ctx().data_mut(|d| d.insert_temp(seen_id, true));
        let today_x = ((now + off) as f64 / DAY_MS as f64 - origin as f64) as f32 * ppd;
        scroll = scroll.horizontal_scroll_offset((today_x - 120.0).max(0.0));
    }
    let mut open: Option<TaskId> = None;
    scroll.show_viewport(ui, |ui, viewport| {
        let (rect, response) = ui.allocate_exact_size(total, Sense::click());
        let painter = ui.painter().clone();
        let left = rect.min.x;
        let sticky_x = rect.min.x + viewport.min.x;
        let sticky_y = rect.min.y + viewport.min.y;
        let row_top = |i: usize| rect.min.y + HEADER_H + i as f32 * ROW_H;
        let chart_right = rect.max.x;

        // Row backgrounds, weekends and the day grid.
        for i in 0..lines.len() {
            if i % 2 == 1 {
                painter.rect_filled(
                    Rect::from_min_max(
                        pos2(left, row_top(i)),
                        pos2(chart_right, row_top(i) + ROW_H),
                    ),
                    CornerRadius::ZERO,
                    color(p.surface_window).gamma_multiply(0.45),
                );
            }
        }
        let visible_from = (viewport.min.x - LABEL_W).max(0.0);
        let first_day = (visible_from / ppd) as i64;
        let last_day = (((viewport.max.x) / ppd) as i64 + 2).min(days as i64);
        let grid = color(p.border_subtle);
        for d in first_day..last_day {
            let day = origin + d;
            let Some(date) = dates::date_of_day(day) else {
                continue;
            };
            let x = left + LABEL_W + d as f32 * ppd;
            let weekend = date.weekday().num_days_from_monday() >= 5;
            if weekend && ppd >= 10.0 {
                painter.rect_filled(
                    Rect::from_min_max(pos2(x, rect.min.y + HEADER_H), pos2(x + ppd, rect.max.y)),
                    CornerRadius::ZERO,
                    color(p.surface_window).gamma_multiply(0.55),
                );
            }
            let monday = date.weekday().num_days_from_monday() == 0;
            if ppd >= 18.0 || (monday && ppd >= 6.0) || date.day() == 1 {
                painter.line_segment(
                    [pos2(x, rect.min.y + HEADER_H), pos2(x, rect.max.y)],
                    Stroke::new(1.0, grid),
                );
            }
        }

        // Today.
        let today_x = x_of(now, left);
        painter.line_segment(
            [
                pos2(today_x, rect.min.y + HEADER_H - 6.0),
                pos2(today_x, rect.max.y),
            ],
            Stroke::new(1.5, color(p.accent_default)),
        );

        // Bars and milestones.
        let mut bar_rects: Vec<(TaskId, Rect)> = Vec::new();
        for (i, line) in lines.iter().enumerate() {
            let cy = row_top(i) + ROW_H / 2.0;
            match line {
                Line::Milestone { due, reached, .. } => {
                    if let Some(due) = due {
                        let x = x_of(*due, left);
                        let r = 7.0;
                        let fill = if *reached {
                            color(p.status_success_fg)
                        } else {
                            color(p.accent_default)
                        };
                        painter.add(Shape::convex_polygon(
                            vec![
                                pos2(x, cy - r),
                                pos2(x + r, cy),
                                pos2(x, cy + r),
                                pos2(x - r, cy),
                            ],
                            fill,
                            Stroke::NONE,
                        ));
                    }
                }
                Line::Task {
                    task,
                    start,
                    end,
                    scheduled,
                    done_fraction,
                    ..
                } => {
                    let x0 = x_of(*start, left);
                    let x1 = x_of(*end, left).max(x0 + 8.0);
                    let bar =
                        Rect::from_min_max(pos2(x0, cy - BAR_H / 2.0), pos2(x1, cy + BAR_H / 2.0));
                    bar_rects.push((task.id, bar));
                    let (fg, _) = status_colors(look, task.status);
                    let late = hito_core::task::overdue(task.status, task.due_at, now);
                    let ink = if late { color(p.status_danger_fg) } else { fg };
                    let alpha = if *scheduled { 0.30 } else { 0.14 };
                    let radius = CornerRadius::same(5);
                    painter.rect_filled(bar, radius, ink.gamma_multiply(alpha));
                    if *done_fraction > 0.0 {
                        let w = (bar.width() * done_fraction).max(6.0);
                        painter.rect_filled(
                            Rect::from_min_size(bar.min, vec2(w.min(bar.width()), bar.height())),
                            radius,
                            ink,
                        );
                    }
                    painter.rect_stroke(
                        bar,
                        radius,
                        Stroke::new(1.0, ink.gamma_multiply(if *scheduled { 0.9 } else { 0.5 })),
                        egui::StrokeKind::Inside,
                    );
                }
            }
        }

        // What waits for what: from the end of a blocker to the start of the task it holds back.
        let find = |id: TaskId| bar_rects.iter().find(|(t, _)| *t == id).map(|(_, r)| *r);
        for (task_id, bar) in &bar_rects {
            for blocker in main.model.blockers_of(*task_id) {
                let Some(from) = find(blocker) else {
                    continue;
                };
                let conflict = from.max.x > bar.min.x;
                let ink = if conflict {
                    color(p.status_danger_fg)
                } else {
                    color(p.text_tertiary)
                };
                let a = pos2(from.max.x, from.center().y);
                let b = pos2(bar.min.x, bar.center().y);
                let mid = (a.x + 8.0).min(b.x - 8.0).max(a.x + 4.0);
                painter.add(Shape::line(
                    vec![
                        a,
                        pos2(a.x + 6.0, a.y),
                        pos2(mid.max(a.x + 6.0), a.y),
                        pos2(mid.max(a.x + 6.0), b.y),
                        b,
                    ],
                    Stroke::new(1.2, ink),
                ));
                painter.add(Shape::convex_polygon(
                    vec![
                        pos2(b.x, b.y),
                        pos2(b.x - 6.0, b.y - 3.5),
                        pos2(b.x - 6.0, b.y + 3.5),
                    ],
                    ink,
                    Stroke::NONE,
                ));
            }
        }

        // The calendar header, held at the top while scrolling.
        let header = Rect::from_min_max(
            pos2(rect.min.x.max(sticky_x), sticky_y),
            pos2(
                chart_right.min(sticky_x + viewport.width()),
                sticky_y + HEADER_H,
            ),
        );
        painter.rect_filled(header, CornerRadius::ZERO, color(p.surface_panel));
        painter.line_segment(
            [header.left_bottom(), header.right_bottom()],
            Stroke::new(1.0, color(p.border_subtle)),
        );
        let small = FontId::proportional(font_size::SMALL);
        for d in first_day..last_day {
            let day = origin + d;
            let Some(date) = dates::date_of_day(day) else {
                continue;
            };
            let x = left + LABEL_W + d as f32 * ppd;
            if date.day() == 1 || d == first_day {
                let text = format!("{} {}", dates::month_short(date.month()), date.year());
                painter.text(
                    pos2(x.max(sticky_x + LABEL_W) + 6.0, sticky_y + 6.0),
                    egui::Align2::LEFT_TOP,
                    text,
                    small.clone(),
                    color(p.text_primary),
                );
                painter.line_segment(
                    [pos2(x, sticky_y + 2.0), pos2(x, sticky_y + 20.0)],
                    Stroke::new(1.0, color(p.border_default)),
                );
            }
            let monday = date.weekday().num_days_from_monday() == 0;
            if ppd >= 18.0 || (monday && ppd >= 10.0) {
                let today = d == ((now + off).div_euclid(DAY_MS) - origin);
                painter.text(
                    pos2(
                        x + if ppd >= 18.0 { ppd / 2.0 } else { 3.0 },
                        sticky_y + 31.0,
                    ),
                    if ppd >= 18.0 {
                        egui::Align2::CENTER_CENTER
                    } else {
                        egui::Align2::LEFT_CENTER
                    },
                    date.day().to_string(),
                    small.clone(),
                    if today {
                        color(p.accent_text)
                    } else {
                        color(p.text_secondary)
                    },
                );
            }
        }

        // Titles, held at the left while scrolling, over the bars that pass beneath.
        let label_rect = Rect::from_min_max(
            pos2(sticky_x, rect.min.y),
            pos2(sticky_x + LABEL_W, rect.max.y),
        );
        painter.rect_filled(label_rect, CornerRadius::ZERO, color(p.surface_panel));
        painter.line_segment(
            [label_rect.right_top(), label_rect.right_bottom()],
            Stroke::new(1.0, color(p.border_subtle)),
        );
        for (i, line) in lines.iter().enumerate() {
            let cy = row_top(i) + ROW_H / 2.0;
            let clip = Rect::from_min_max(
                pos2(sticky_x + 8.0, cy - ROW_H / 2.0),
                pos2(sticky_x + LABEL_W - 8.0, cy + ROW_H / 2.0),
            );
            let text_painter = painter.with_clip_rect(clip.intersect(painter.clip_rect()));
            match line {
                Line::Milestone { name, due, .. } => {
                    let mut text = name.clone();
                    if let Some(due) = due {
                        text = format!("{text} · {}", dates::short(*due));
                    }
                    text_painter.text(
                        pos2(clip.min.x, cy),
                        egui::Align2::LEFT_CENTER,
                        text,
                        FontId::proportional(font_size::BODY),
                        color(p.text_primary),
                    );
                }
                Line::Task { task, title, .. } => {
                    let (fg, _) = status_colors(look, task.status);
                    text_painter.circle_filled(pos2(clip.min.x + 9.0, cy), 3.5, fg);
                    text_painter.text(
                        pos2(clip.min.x + 20.0, cy),
                        egui::Align2::LEFT_CENTER,
                        title.as_deref().unwrap_or(sealed_title()),
                        FontId::proportional(font_size::BODY),
                        color(if title.is_some() {
                            p.text_primary
                        } else {
                            p.text_tertiary
                        }),
                    );
                }
            }
        }
        painter.rect_filled(
            Rect::from_min_size(pos2(sticky_x, sticky_y), vec2(LABEL_W, HEADER_H)),
            CornerRadius::ZERO,
            color(p.surface_panel),
        );
        painter.line_segment(
            [
                pos2(sticky_x, sticky_y + HEADER_H),
                pos2(sticky_x + LABEL_W, sticky_y + HEADER_H),
            ],
            Stroke::new(1.0, color(p.border_subtle)),
        );
        painter.text(
            pos2(sticky_x + 12.0, sticky_y + HEADER_H / 2.0),
            egui::Align2::LEFT_CENTER,
            tr("Task"),
            small,
            color(p.text_secondary),
        );

        // Clicks and the pointer.
        let hover = response.hover_pos();
        let hit = |pos: egui::Pos2| -> Option<TaskId> {
            if pos.x < sticky_x + LABEL_W {
                let i = ((pos.y - rect.min.y - HEADER_H) / ROW_H).floor();
                if i < 0.0 {
                    return None;
                }
                match lines.get(i as usize) {
                    Some(Line::Task { task, .. }) => Some(task.id),
                    _ => None,
                }
            } else {
                bar_rects
                    .iter()
                    .find(|(_, r)| r.expand(2.0).contains(pos))
                    .map(|(t, _)| *t)
            }
        };
        if hover.and_then(hit).is_some() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if response.clicked() {
            if let Some(task) = response.interact_pointer_pos().and_then(hit) {
                open = Some(task);
            }
        }
    });
    if let Some(id) = open {
        actions.push(Action::OpenTask(id));
    }
}

/// The lines of the chart: a row for each milestone followed by its tasks, then the tasks
/// that belong to none. Tasks within a group go by start date.
fn lines(main: &Main, project: ProjectId) -> Vec<Line> {
    let Some(board) = main.model.board(project) else {
        return Vec::new();
    };
    let make = |t: &Task| -> Line {
        let c = main.model.task_text.get(&t.id);
        let start_at = c.and_then(|c| c.start_at);
        let scheduled = start_at.is_some() || t.due_at.is_some();
        let (start, end) = plan::span(start_at, t.due_at, t.created_at);
        let total = c.map_or(0, |c| c.checklist.len());
        let done_fraction = if t.status.is_done() {
            1.0
        } else if total > 0 {
            c.map_or(0.0, |c| {
                c.checklist.iter().filter(|i| i.done).count() as f32 / total as f32
            })
        } else {
            0.0
        };
        Line::Task {
            task: t.clone(),
            title: c.map(|c| c.title.clone()),
            start,
            end,
            scheduled,
            done_fraction,
        }
    };
    let mut visible: Vec<&Task> = board.tasks.iter().filter(|t| matches(main, t)).collect();
    visible.sort_by_key(|t| {
        plan::span(
            main.model.task_text.get(&t.id).and_then(|c| c.start_at),
            t.due_at,
            t.created_at,
        )
    });
    let mut out = Vec::new();
    for m in &board.milestones {
        let tasks: Vec<&&Task> = visible
            .iter()
            .filter(|t| t.milestone_id == Some(m.id))
            .collect();
        if tasks.is_empty() && main.filters.active() {
            continue;
        }
        out.push(Line::Milestone {
            name: main
                .model
                .milestone_name(m.id)
                .unwrap_or(sealed_title())
                .to_string(),
            due: m.due_at,
            reached: m.reached_at.is_some(),
        });
        out.extend(tasks.into_iter().map(|t| make(t)));
    }
    let loose: Vec<&&Task> = visible
        .iter()
        .filter(|t| t.milestone_id.is_none())
        .collect();
    if !loose.is_empty() {
        if !board.milestones.is_empty() {
            out.push(Line::Milestone {
                name: tr("No milestone").to_string(),
                due: None,
                reached: false,
            });
        }
        out.extend(loose.into_iter().map(|t| make(t)));
    }
    out
}
