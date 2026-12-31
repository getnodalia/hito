// SPDX-License-Identifier: MIT OR Apache-2.0
//! Insights: how a project is going, worked out on this device from its opened tasks: what is
//! open, late or blocked, the burndown of the last thirty days, the pace of the last eight
//! weeks with a forecast, the workload of each person and where tasks stand.

use egui::{
    pos2, vec2, Color32, CornerRadius, FontId, Margin, Rect, RichText, Sense, Shape, Stroke, Ui,
};
use hito_core::plan::{self, DAY_MS};
use hito_core::{ProjectId, Status, UserId};
use hito_protocol::Task;
use nodalia_theme::creator::{self as cr, Look};
use nodalia_theme::font_size;
use nodalia_theme::for_egui::color;

use crate::app::{Action, Main};
use crate::dates;
use crate::i18n::{tr, trf};
use crate::pages::status_name;
use crate::view::empty_state;
use crate::widgets::{avatar, status_colors};

pub fn show(
    ui: &mut Ui,
    main: &mut Main,
    look: &Look,
    project: ProjectId,
    _actions: &mut Vec<Action>,
) {
    let Some(board) = main.model.board(project) else {
        return;
    };
    if board.tasks.is_empty() {
        empty_state(
            ui,
            look,
            "list",
            tr("Insights appear once the project has tasks."),
        );
        return;
    }
    let tasks: Vec<&Task> = board.tasks.iter().collect();
    let now = dates::now_ms();
    let off = dates::utc_offset_ms();
    let open: Vec<&&Task> = tasks.iter().filter(|t| !t.status.is_done()).collect();
    let overdue = open
        .iter()
        .filter(|t| hito_core::task::overdue(t.status, t.due_at, now))
        .count();
    let blocked = open.iter().filter(|t| main.model.is_blocked(t.id)).count();
    let estimate = |t: &Task| {
        main.model
            .task_text
            .get(&t.id)
            .and_then(|c| c.estimate)
            .unwrap_or(0)
    };
    let points_left: u32 = open
        .iter()
        .map(|t| estimate(t))
        .fold(0, u32::saturating_add);
    let points_total: u32 = tasks
        .iter()
        .map(|t| estimate(t))
        .fold(0, u32::saturating_add);
    let completed: Vec<i64> = tasks.iter().filter_map(|t| t.completed_at).collect();
    let weekly = plan::completed_per_week(&completed, now, 8);
    let done_this_week = weekly.last().copied().unwrap_or(0);
    let lifetimes: Vec<(i64, Option<i64>)> = tasks
        .iter()
        .map(|t| (t.created_at, t.completed_at.filter(|_| t.status.is_done())))
        .collect();
    let burndown = plan::open_by_day(&lifetimes, now, 30, off);

    let width = ui.available_width();
    egui::ScrollArea::vertical()
        .id_salt(("insights", project.0))
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let points = if points_total > 0 {
                format!("{points_left} / {points_total}")
            } else {
                "–".to_string()
            };
            let p = &look.palette;
            figures(
                ui,
                look,
                &[
                    (open.len().to_string(), tr("Open tasks"), None),
                    (
                        overdue.to_string(),
                        tr("Overdue"),
                        (overdue > 0).then_some(color(p.status_danger_fg)),
                    ),
                    (
                        blocked.to_string(),
                        tr("Blocked tasks"),
                        (blocked > 0).then_some(color(p.status_warning_fg)),
                    ),
                    (points, tr("Points left"), None),
                    (
                        done_this_week.to_string(),
                        tr("Done this week"),
                        Some(color(p.status_success_fg)),
                    ),
                ],
            );
            ui.add_space(14.0);

            let half = ((width - 10.0) / 2.0).max(280.0);
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                panel(
                    ui,
                    look,
                    half,
                    192.0,
                    tr("Open tasks, last 30 days"),
                    |ui| {
                        line_chart(ui, look, &burndown);
                    },
                );
                panel(ui, look, half, 192.0, tr("Tasks done per week"), |ui| {
                    bar_chart(ui, look, &weekly);
                    let average = weekly.iter().sum::<u32>() as f32 / weekly.len().max(1) as f32;
                    forecast(ui, look, open.len(), average, now);
                });
            });
            ui.add_space(10.0);
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                panel(ui, look, half, 220.0, tr("Workload"), |ui| {
                    workload(ui, main, look, &tasks);
                });
                panel(ui, look, half, 220.0, tr("Where tasks stand"), |ui| {
                    standing(ui, look, &tasks);
                });
            });
            ui.add_space(12.0);
        });
}

/// The figures at the top, in as many equal columns as fit the page.
fn figures(ui: &mut Ui, look: &Look, list: &[(String, &str, Option<Color32>)]) -> Rect {
    const GAP: f32 = 10.0;
    const LEAST: f32 = 132.0;
    let width = ui.available_width();
    let fit = ((width + GAP) / (LEAST + GAP)).floor() as usize;
    let columns = fit.clamp(1, list.len().max(1));
    let each = (width - GAP * (columns - 1) as f32) / columns as f32;
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = vec2(GAP, GAP);
        for row in list.chunks(columns) {
            ui.horizontal(|ui| {
                for (value, label, tint) in row {
                    figure(ui, look, each, value, label, *tint);
                }
            });
        }
    })
    .response
    .rect
}

fn figure(ui: &mut Ui, look: &Look, width: f32, value: &str, label: &str, tint: Option<Color32>) {
    let p = &look.palette;
    cr::island(look)
        .fill(color(p.surface_window))
        .inner_margin(Margin::symmetric(14, 12))
        .show(ui, |ui| {
            ui.set_width(width - 28.0);
            ui.vertical(|ui| {
                ui.label(
                    RichText::new(value)
                        .size(font_size::TITLE)
                        .strong()
                        .color(tint.unwrap_or(color(p.text_primary))),
                );
                ui.label(
                    RichText::new(label)
                        .size(font_size::SMALL)
                        .color(color(p.text_secondary)),
                );
            });
        });
}

/// `height` is the least inner height, so the two panels of a row end on the same line.
fn panel(
    ui: &mut Ui,
    look: &Look,
    width: f32,
    height: f32,
    title: &str,
    body: impl FnOnce(&mut Ui),
) {
    let p = &look.palette;
    cr::island(look)
        .fill(color(p.surface_window))
        .inner_margin(Margin::symmetric(14, 12))
        .show(ui, |ui| {
            ui.set_width(width - 28.0);
            ui.set_min_height(height);
            ui.vertical(|ui| {
                ui.label(RichText::new(title).strong().color(color(p.text_primary)));
                ui.add_space(8.0);
                body(ui);
            });
        });
}

/// A filled line over `values`, the last point marked.
fn line_chart(ui: &mut Ui, look: &Look, values: &[u32]) {
    let p = &look.palette;
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 150.0), Sense::hover());
    let painter = ui.painter_at(rect);
    let max = values.iter().copied().max().unwrap_or(1).max(1) as f32;
    let top = rect.min.y + 8.0;
    let bottom = rect.max.y - 20.0;
    let left = rect.min.x + 28.0;
    let right = rect.max.x - 8.0;
    let grid = color(p.border_subtle);
    let small = FontId::proportional(font_size::SMALL);
    for step in 0..=2 {
        let y = bottom - (bottom - top) * step as f32 / 2.0;
        painter.line_segment([pos2(left, y), pos2(right, y)], Stroke::new(1.0, grid));
        painter.text(
            pos2(rect.min.x, y),
            egui::Align2::LEFT_CENTER,
            format!("{}", (max * step as f32 / 2.0).round() as u32),
            small.clone(),
            color(p.text_tertiary),
        );
    }
    if values.len() < 2 {
        return;
    }
    let point = |i: usize, v: u32| {
        pos2(
            left + (right - left) * i as f32 / (values.len() - 1) as f32,
            bottom - (bottom - top) * v as f32 / max,
        )
    };
    let pts: Vec<_> = values
        .iter()
        .enumerate()
        .map(|(i, v)| point(i, *v))
        .collect();
    // The area under the line, drawn column by column so it stays convex.
    for w in pts.windows(2) {
        if let [a, b] = w {
            painter.add(Shape::convex_polygon(
                vec![*a, *b, pos2(b.x, bottom), pos2(a.x, bottom)],
                color(p.accent_subtle),
                Stroke::NONE,
            ));
        }
    }
    painter.add(Shape::line(
        pts.clone(),
        Stroke::new(2.0, color(p.accent_default)),
    ));
    if let Some(last) = pts.last() {
        painter.circle_filled(*last, 4.0, color(p.accent_default));
    }
    painter.text(
        pos2(left, rect.max.y),
        egui::Align2::LEFT_BOTTOM,
        trf("{} days ago", &[&(values.len() - 1).to_string()]),
        small.clone(),
        color(p.text_tertiary),
    );
    painter.text(
        pos2(right, rect.max.y),
        egui::Align2::RIGHT_BOTTOM,
        tr("Today"),
        small,
        color(p.text_tertiary),
    );
}

fn bar_chart(ui: &mut Ui, look: &Look, values: &[u32]) {
    let p = &look.palette;
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 130.0), Sense::hover());
    let painter = ui.painter_at(rect);
    let max = values.iter().copied().max().unwrap_or(1).max(1) as f32;
    let n = values.len().max(1) as f32;
    let slot = rect.width() / n;
    let bottom = rect.max.y - 18.0;
    let small = FontId::proportional(font_size::SMALL);
    for (i, v) in values.iter().enumerate() {
        let h = (bottom - rect.min.y - 16.0) * *v as f32 / max;
        let x = rect.min.x + slot * i as f32 + slot * 0.2;
        let bar = Rect::from_min_max(pos2(x, bottom - h), pos2(x + slot * 0.6, bottom));
        let last = i + 1 == values.len();
        painter.rect_filled(
            bar,
            CornerRadius::same(4),
            if last {
                color(p.accent_default)
            } else {
                color(p.accent_default).gamma_multiply(0.45)
            },
        );
        painter.text(
            pos2(bar.center().x, bar.min.y - 3.0),
            egui::Align2::CENTER_BOTTOM,
            v.to_string(),
            small.clone(),
            color(p.text_secondary),
        );
        let weeks_ago = values.len() - 1 - i;
        painter.text(
            pos2(bar.center().x, rect.max.y),
            egui::Align2::CENTER_BOTTOM,
            if weeks_ago == 0 {
                tr("Now").to_string()
            } else {
                format!("−{weeks_ago}")
            },
            small.clone(),
            color(p.text_tertiary),
        );
    }
}

/// When the open tasks run out at the average pace of the last weeks.
fn forecast(ui: &mut Ui, look: &Look, open: usize, per_week: f32, now: i64) {
    let p = &look.palette;
    ui.add_space(6.0);
    let text = if open == 0 {
        tr("Nothing is open.").to_string()
    } else if per_week <= 0.0 {
        tr("Nothing was finished in these weeks, so there is no pace to forecast from.").to_string()
    } else {
        let weeks = open as f32 / per_week;
        let at = now.saturating_add((weeks * 7.0 * DAY_MS as f32) as i64);
        trf(
            "At {} tasks a week, the {} open ones are done around {}.",
            &[
                &format!("{per_week:.1}"),
                &open.to_string(),
                &dates::short(at),
            ],
        )
    };
    ui.label(
        RichText::new(text)
            .size(font_size::SMALL)
            .color(color(p.text_secondary)),
    );
}

fn workload(ui: &mut Ui, main: &Main, look: &Look, tasks: &[&Task]) {
    let p = &look.palette;
    let mut people: Vec<(Option<UserId>, u32, u32)> = Vec::new();
    for t in tasks.iter().filter(|t| !t.status.is_done()) {
        let pts = main
            .model
            .task_text
            .get(&t.id)
            .and_then(|c| c.estimate)
            .unwrap_or(0);
        match people.iter_mut().find(|(u, _, _)| *u == t.assignee_id) {
            Some(row) => {
                row.1 += 1;
                row.2 = row.2.saturating_add(pts);
            }
            None => people.push((t.assignee_id, 1, pts)),
        }
    }
    if people.is_empty() {
        ui.label(
            RichText::new(tr("Nothing is open."))
                .size(font_size::SMALL)
                .color(color(p.text_secondary)),
        );
        return;
    }
    people.sort_by_key(|(u, n, _)| (u.is_none(), std::cmp::Reverse(*n)));
    let max = people.iter().map(|(_, n, _)| *n).max().unwrap_or(1).max(1) as f32;
    for (user, count, pts) in people {
        ui.horizontal(|ui| {
            let name = match user {
                Some(u) => {
                    let name = main.model.name_of(u).unwrap_or("?");
                    avatar(ui, look, u.0, name, 22.0, None);
                    name.to_string()
                }
                None => tr("Unassigned").to_string(),
            };
            ui.allocate_ui_with_layout(
                vec2(120.0, 20.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.set_min_size(vec2(120.0, 20.0));
                    ui.add(
                        egui::Label::new(RichText::new(name).color(color(p.text_primary)))
                            .truncate(),
                    );
                },
            );
            let bar_w = (ui.available_width() - 90.0).max(40.0);
            let (rect, _) = ui.allocate_exact_size(vec2(bar_w, 12.0), Sense::hover());
            ui.painter()
                .rect_filled(rect, CornerRadius::same(6), color(p.control_track));
            ui.painter().rect_filled(
                Rect::from_min_size(
                    rect.min,
                    vec2((rect.width() * count as f32 / max).max(6.0), rect.height()),
                ),
                CornerRadius::same(6),
                color(p.accent_default),
            );
            let mut label = count.to_string();
            if pts > 0 {
                label.push_str(&format!(" · {}", trf("{} pt", &[&pts.to_string()])));
            }
            ui.label(
                RichText::new(label)
                    .size(font_size::SMALL)
                    .color(color(p.text_secondary)),
            );
        });
        ui.add_space(2.0);
    }
}

fn standing(ui: &mut Ui, look: &Look, tasks: &[&Task]) {
    let p = &look.palette;
    let total = tasks.len().max(1) as f32;
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 16.0), Sense::hover());
    let mut x = rect.min.x;
    for status in Status::ALL {
        let n = tasks.iter().filter(|t| t.status == status).count();
        if n == 0 {
            continue;
        }
        let w = rect.width() * n as f32 / total;
        let (fg, _) = status_colors(look, status);
        ui.painter().rect_filled(
            Rect::from_min_size(pos2(x, rect.min.y), vec2((w - 2.0).max(2.0), rect.height())),
            CornerRadius::same(4),
            fg,
        );
        x += w;
    }
    ui.add_space(10.0);
    for status in Status::ALL {
        let n = tasks.iter().filter(|t| t.status == status).count();
        let (fg, _) = status_colors(look, status);
        ui.horizontal(|ui| {
            let (dot, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
            ui.painter().circle_filled(dot.center(), 5.0, fg);
            ui.label(RichText::new(status_name(status)).color(color(p.text_primary)));
            crate::widgets::trailing(ui, |ui| {
                ui.label(
                    RichText::new(format!(
                        "{n} · {}%",
                        (n as f32 * 100.0 / total).round() as u32
                    ))
                    .size(font_size::SMALL)
                    .color(color(p.text_secondary)),
                );
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_figures_stay_inside_a_narrow_page() {
        let look = Look::new(*nodalia_theme::Mode::Dark.palette());
        let ctx = egui::Context::default();
        for width in [380.0, 560.0, 762.0, 1200.0] {
            let mut used = 0.0;
            for _ in 0..3 {
                let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                    ui.scope(|ui| {
                        ui.set_width(width);
                        let list = ["8", "1", "4", "33 / 43", "2"]
                            .map(|v| (v.to_string(), "Blocked tasks", None));
                        used = figures(ui, &look, &list).width();
                    });
                });
                output.textures_delta.clear();
            }
            assert!(used <= width + 0.5, "{used} wider than {width}");
            assert!(used >= width - 12.0, "{used} leaves a gap in {width}");
        }
    }
}
