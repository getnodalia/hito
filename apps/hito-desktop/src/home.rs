// SPDX-License-Identifier: MIT OR Apache-2.0
//! Home: the workspace at a glance, as islands over the window. A head with the numbers that
//! matter, the projects with their health, the milestones ahead and who carries what; beside
//! them, what is due soon and what happened lately.

use egui::{
    pos2, vec2, Align, Color32, CornerRadius, Layout, Rect, RichText, Sense, Shape, Stroke, Ui,
    UiBuilder,
};
use hito_core::{Progress, Status};
use hito_protocol::Project;
use nodalia_theme::creator::{self as cr, Look};
use nodalia_theme::enterprise::{self as ent, shell};
use nodalia_theme::font_size;
use nodalia_theme::for_egui::color;

use crate::app::{Action, Main};
use crate::dates;
use crate::dialogs::Dialog;
use crate::i18n::{tr, trf};
use crate::model::Page;
use crate::pages::{self, muted};
use crate::summary::{self, Health};
use crate::widgets::{avatar, chip, icon};

/// Below this width everything is one column.
const TWO_COLUMNS: f32 = 700.0;
/// Below this width the head's numbers go under the greeting.
const HEAD_IN_A_ROW: f32 = 940.0;
const GAP: f32 = ent::layout::GAP;

pub fn show(ui: &mut Ui, main: &Main, look: &Look, area: Rect, actions: &mut Vec<Action>) {
    let wide_head = area.width() >= HEAD_IN_A_ROW;
    let head_height = if wide_head { 104.0 } else { 160.0 };
    let head = Rect::from_min_size(area.min, vec2(area.width(), head_height));
    ent::island(ui, look, head, "home-head", |ui| {
        header(ui, main, look, wide_head)
    });
    let rest = Rect::from_min_max(pos2(area.left(), head.bottom() + GAP), area.max);
    if rest.width() < TWO_COLUMNS {
        ent::island(ui, look, rest, "home-all", |ui| {
            scroll(ui, "home-all", |ui| {
                projects(ui, main, look, actions);
                divider(ui, look);
                due_soon(ui, main, look, actions);
                divider(ui, look);
                milestones(ui, main, look, actions);
                divider(ui, look);
                workload(ui, main, look);
                divider(ui, look);
                activity(ui, main, look, actions);
            });
        });
        return;
    }
    let side = (rest.width() * 0.38).clamp(290.0, 440.0);
    let left = rest.with_max_x(rest.right() - side - GAP);
    let right = rest.with_min_x(left.right() + GAP);
    ent::island(ui, look, left, "home-main", |ui| {
        scroll(ui, "home-main", |ui| {
            projects(ui, main, look, actions);
            divider(ui, look);
            milestones(ui, main, look, actions);
            divider(ui, look);
            workload(ui, main, look);
        });
    });
    let split = right.top() + (right.height() * 0.56).floor();
    ent::island(ui, look, right.with_max_y(split), "home-soon", |ui| {
        scroll(ui, "home-soon", |ui| due_soon(ui, main, look, actions));
    });
    ent::island(
        ui,
        look,
        right.with_min_y(split + GAP),
        "home-activity",
        |ui| {
            scroll(ui, "home-activity", |ui| activity(ui, main, look, actions));
        },
    );
}

/// An island's content: padded, scrolling when it is long.
fn scroll(ui: &mut Ui, salt: &str, add: impl FnOnce(&mut Ui)) {
    let height = ui.available_height();
    egui::ScrollArea::vertical()
        .id_salt(salt)
        .auto_shrink([false, false])
        .max_height(height)
        .show(ui, |ui| {
            egui::Frame::NONE
                .inner_margin(egui::Margin::symmetric(16, 14))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    add(ui);
                });
        });
}

fn divider(ui: &mut Ui, look: &Look) {
    ui.add_space(12.0);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter()
        .rect_filled(rect, 0.0, color(look.palette.border_subtle));
    ui.add_space(12.0);
}

fn title(ui: &mut Ui, look: &Look, text: &str) {
    ui.label(
        RichText::new(text)
            .size(font_size::LARGE)
            .strong()
            .color(color(look.palette.text_primary)),
    );
}

/// A title with something at its right.
fn titled(ui: &mut Ui, look: &Look, text: &str, end: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.set_min_height(30.0);
        title(ui, look, text);
        ui.with_layout(Layout::right_to_left(Align::Center), end);
    });
    ui.add_space(6.0);
}

fn header(ui: &mut Ui, main: &Main, look: &Look, in_a_row: bool) {
    let p = &look.palette;
    let model = &main.model;
    let now = dates::now_ms();
    let mine = model.open_my_tasks();
    let due = mine
        .iter()
        .filter(|r| r.task.due_at.is_some_and(|d| dates::days_until(d) <= 7))
        .count();
    let projects: Vec<&Project> = summary::active(model).collect();
    let overdue: u32 = projects.iter().map(|p| p.overdue).sum();
    let total = projects.iter().fold(Progress::default(), |acc, p| {
        let pr = model.progress(p);
        Progress {
            total: acc.total.saturating_add(pr.total),
            done: acc.done.saturating_add(pr.done),
        }
    });
    let tiles = [
        (
            "check-square",
            mine.len().to_string(),
            tr("Open tasks for you"),
            None,
        ),
        (
            "warning",
            overdue.to_string(),
            tr("Overdue"),
            (overdue > 0).then(|| color(p.status_danger_fg)),
        ),
        (
            "folder",
            projects.len().to_string(),
            tr("Active projects"),
            None,
        ),
        (
            "chart-bar",
            format!("{} %", total.percent()),
            tr("Done"),
            None,
        ),
    ];
    let greeting = |ui: &mut Ui| {
        ui.label(
            RichText::new(trf("Hello, {}", &[&model.me.display_name]))
                .size(22.0)
                .strong()
                .color(color(p.text_primary)),
        );
        let day = dates::short(now);
        let week = trf("Due this week: {}", &[&due.to_string()]);
        muted(ui, look, &format!("{day} · {week}"));
    };
    let inner = ui.max_rect().shrink2(vec2(16.0, 12.0));
    let (words, numbers) = if in_a_row {
        let width = (inner.width() * 0.62).min(620.0);
        (
            inner.with_max_x(inner.right() - width - GAP),
            inner.with_min_x(inner.right() - width),
        )
    } else {
        (
            inner.with_max_y(inner.top() + 56.0),
            inner.with_min_y(inner.top() + 62.0),
        )
    };
    ui.scope_builder(UiBuilder::new().max_rect(words), |ui| {
        ui.add_space(if in_a_row { 14.0 } else { 0.0 });
        greeting(ui);
    });
    let count = tiles.len() as f32;
    let width = ((numbers.width() - GAP * (count - 1.0)) / count).max(0.0);
    for (i, (glyph, value, label, ink)) in tiles.into_iter().enumerate() {
        let rect = Rect::from_min_size(
            pos2(numbers.left() + (width + GAP) * i as f32, numbers.top()),
            vec2(width, numbers.height()),
        );
        ui.painter()
            .rect_filled(rect, CornerRadius::same(12), color(p.surface_sunken));
        let mut tile = ui.new_child(
            UiBuilder::new()
                .max_rect(rect.shrink2(vec2(12.0, 8.0)))
                .layout(Layout::top_down(Align::Min))
                .id_salt(("home-tile", i)),
        );
        tile.spacing_mut().item_spacing.y = 4.0;
        tile.horizontal(|ui| {
            ui.label(
                RichText::new(value)
                    .size(font_size::HEADLINE)
                    .strong()
                    .color(ink.unwrap_or(color(p.text_primary))),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                icon(ui, glyph, 18.0, ink.unwrap_or(color(p.accent_text)));
            });
        });
        tile.add(
            egui::Label::new(
                RichText::new(label)
                    .size(font_size::SMALL)
                    .color(color(p.text_secondary)),
            )
            .truncate()
            .selectable(false),
        );
    }
}

/// Whether the text in the bar's search finds a project.
fn found(main: &Main, project: &Project) -> bool {
    let query = main.search.trim().to_lowercase();
    query.is_empty() || project.name.to_lowercase().contains(&query)
}

fn projects(ui: &mut Ui, main: &Main, look: &Look, actions: &mut Vec<Action>) {
    let all = main.all_projects;
    let model = &main.model;
    titled(ui, look, tr("Projects"), |ui| {
        ui.allocate_ui_with_layout(vec2(170.0, 34.0), Layout::top_down(Align::Min), |ui| {
            ui.set_width(170.0);
            let tabs = [tr("Active"), tr("All")];
            if let Some(i) = shell::tabs(ui, look, &tabs, usize::from(all)) {
                actions.push(Action::AllProjects(i == 1));
            }
        });
    });
    let list: Vec<&Project> = model
        .current_projects()
        .iter()
        .filter(|p| (all || !p.archived) && found(main, p))
        .collect();
    if list.is_empty() {
        muted(ui, look, tr("No projects yet."));
        if model
            .current_workspace()
            .is_some_and(|w| w.role.can_create_project())
            && cr::primary_button(ui, look, tr("New project"), true).clicked()
        {
            actions.push(Action::Dialog(Dialog::new_project()));
        }
    }
    for project in list {
        if project_row(ui, main, look, project).clicked() {
            actions.push(Action::ShowPage(Page::Project(project.id)));
        }
    }
}

fn health_chip(ui: &mut Ui, look: &Look, health: Health) {
    let p = &look.palette;
    let (text, fg, bg) = match health {
        Health::Overdue(n) => (
            trf("Overdue: {}", &[&n.to_string()]),
            p.status_danger_fg,
            p.status_danger_bg,
        ),
        Health::AtRisk => (
            tr("At risk").to_string(),
            p.status_warning_fg,
            p.status_warning_bg,
        ),
        Health::OnTrack => (
            tr("On track").to_string(),
            p.status_success_fg,
            p.status_success_bg,
        ),
    };
    chip(ui, &text, color(fg), color(bg));
}

/// A project on Home: its name and description, how it is doing, its progress, who works on it
/// and the date of its next milestone. Narrow lists drop the bar, then the faces.
fn project_row(ui: &mut Ui, main: &Main, look: &Look, project: &Project) -> egui::Response {
    let p = &look.palette;
    let model = &main.model;
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 54.0), Sense::click());
    let radius = CornerRadius::same(cr::layout::CONTROL_RADIUS);
    if response.hovered() {
        ui.painter()
            .rect_filled(rect, radius, color(p.control_bg_hover));
    }
    if response.has_focus() {
        ui.painter().rect_stroke(
            rect,
            radius,
            Stroke::new(2.0, color(p.border_focus)),
            egui::StrokeKind::Inside,
        );
    }
    let cell = |ui: &mut Ui, from: f32, width: f32, id: &str| {
        ui.new_child(
            UiBuilder::new()
                .max_rect(Rect::from_min_size(
                    pos2(from, rect.top()),
                    vec2(width, rect.height()),
                ))
                .layout(Layout::left_to_right(Align::Center))
                .id_salt((id, project.id.0)),
        )
    };
    let wide = rect.width();
    let mut right = rect.right() - 6.0;
    let progress = model.progress(project);
    if wide >= 520.0 {
        right -= 80.0;
        if let Some(at) = summary::next_date(model, project) {
            let mut ui = cell(ui, right, 80.0, "home-date");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                muted(ui, look, &dates::short(at));
            });
        }
        right -= 8.0;
    }
    if wide >= 640.0 {
        right -= 62.0;
        let mut ui = cell(ui, right, 62.0, "home-people");
        ui.spacing_mut().item_spacing.x = -6.0;
        for user in summary::people_on(model, project).into_iter().take(3) {
            let name = model.name_of(user).unwrap_or("?");
            avatar(&mut ui, look, user.0, name, 24.0, None);
        }
        right -= 8.0;
    }
    right -= 44.0;
    cell(ui, right, 44.0, "home-percent").add(
        egui::Label::new(
            RichText::new(format!("{} %", progress.percent()))
                .strong()
                .color(color(p.text_primary)),
        )
        .selectable(false),
    );
    right -= 6.0;
    if wide >= 700.0 {
        right -= 96.0;
        let mut ui = cell(ui, right, 90.0, "home-bar");
        crate::widgets::bar(&mut ui, look, progress);
        right -= 8.0;
    }
    right -= 96.0;
    let mut chip_ui = cell(ui, right, 96.0, "home-health");
    health_chip(
        &mut chip_ui,
        look,
        summary::health(model, project, dates::now_ms()),
    );

    let mut glyph = cell(ui, rect.left() + 6.0, 22.0, "home-glyph");
    icon(
        &mut glyph,
        if project.archived {
            "archive"
        } else {
            "folder"
        },
        18.0,
        color(if project.archived {
            p.text_tertiary
        } else {
            p.accent_text
        }),
    );
    let left = rect.left() + 34.0;
    let width = (right - left - 8.0).max(40.0);
    let mut name = ui.new_child(
        UiBuilder::new()
            .max_rect(Rect::from_min_size(
                pos2(left, rect.top()),
                vec2(width, rect.height()),
            ))
            .layout(Layout::top_down(Align::Min))
            .id_salt(("home-name", project.id.0)),
    );
    name.spacing_mut().item_spacing.y = 0.0;
    let description = model
        .description_text
        .get(&project.id)
        .map_or("", String::as_str);
    name.add_space(if description.is_empty() { 18.0 } else { 9.0 });
    name.add(
        egui::Label::new(
            RichText::new(&project.name)
                .strong()
                .color(color(p.text_primary)),
        )
        .truncate()
        .selectable(false),
    );
    if !description.is_empty() {
        let first = description.lines().next().unwrap_or_default();
        name.add(
            egui::Label::new(
                RichText::new(first)
                    .size(font_size::SMALL)
                    .color(color(p.text_secondary)),
            )
            .truncate()
            .selectable(false),
        );
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &project.name));
    response
}

/// The next milestones of every project on one line, soonest first.
fn milestones(ui: &mut Ui, main: &Main, look: &Look, actions: &mut Vec<Action>) {
    let p = &look.palette;
    titled(ui, look, tr("Upcoming milestones"), |_| {});
    let list = summary::upcoming(&main.model);
    if list.is_empty() {
        muted(ui, look, tr("No milestone with a date is waiting."));
        return;
    }
    let shown = ((ui.available_width() / 130.0).floor() as usize).clamp(1, 5);
    let list: Vec<_> = list.into_iter().take(shown).collect();
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 82.0), Sense::hover());
    let width = rect.width() / list.len().max(1) as f32;
    let line = rect.top() + 26.0;
    ui.painter().line_segment(
        [pos2(rect.left(), line), pos2(rect.right(), line)],
        Stroke::new(2.0, color(p.border_subtle)),
    );
    let now = dates::now_ms();
    for (i, (project, milestone)) in list.into_iter().enumerate() {
        let column = Rect::from_min_size(
            pos2(rect.left() + width * i as f32, rect.top()),
            vec2(width, rect.height()),
        );
        let name = main
            .model
            .milestone_name(milestone.id)
            .unwrap_or(pages::sealed_title());
        let late = milestone.due_at.is_some_and(|d| d < now);
        let tone: Color32 = color(if late {
            p.status_danger_fg
        } else if summary::health(&main.model, project, now) == Health::AtRisk {
            p.status_warning_fg
        } else {
            p.accent_default
        });
        let centre = pos2(column.left() + 6.0, line);
        ui.painter().add(Shape::convex_polygon(
            vec![
                centre + vec2(0.0, -7.0),
                centre + vec2(7.0, 0.0),
                centre + vec2(0.0, 7.0),
                centre + vec2(-7.0, 0.0),
            ],
            tone,
            Stroke::NONE,
        ));
        let id = egui::Id::unique(("home-milestone", milestone.id.0));
        let response = ui.interact(column, id, Sense::click());
        let mut child = ui.new_child(
            UiBuilder::new()
                .max_rect(column.with_max_x(column.right() - 6.0))
                .layout(Layout::top_down(Align::Min))
                .id_salt(("home-milestone-text", milestone.id.0)),
        );
        child.spacing_mut().item_spacing.y = 0.0;
        muted(
            &mut child,
            look,
            &milestone.due_at.map(dates::short).unwrap_or_default(),
        );
        child.add_space((column.top() + 38.0 - child.cursor().top()).max(0.0));
        child.add(
            egui::Label::new(
                RichText::new(name)
                    .strong()
                    .size(font_size::SMALL)
                    .color(color(p.text_primary)),
            )
            .truncate()
            .selectable(false),
        );
        child.add(
            egui::Label::new(
                RichText::new(&project.name)
                    .size(font_size::SMALL)
                    .color(color(p.text_secondary)),
            )
            .truncate()
            .selectable(false),
        );
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
        if response
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
        {
            actions.push(Action::ShowPage(Page::Project(project.id)));
        }
    }
}

/// Open tasks per member of the workspace.
fn workload(ui: &mut Ui, main: &Main, look: &Look) {
    let p = &look.palette;
    titled(ui, look, tr("Team workload"), |ui| {
        muted(ui, look, tr("Open tasks"));
    });
    let list = summary::workload(&main.model);
    let most = list.iter().map(|(_, _, n)| *n).max().unwrap_or(0).max(1);
    for (user, name, count) in list.into_iter().take(8) {
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::hover());
        let mut row = ui.new_child(
            UiBuilder::new()
                .max_rect(rect)
                .layout(Layout::left_to_right(Align::Center))
                .id_salt(("home-load", user.0)),
        );
        avatar(&mut row, look, user.0, &name, 24.0, None);
        let names = (rect.width() * 0.34).clamp(80.0, 170.0);
        row.allocate_ui_with_layout(
            vec2(names, rect.height()),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.set_width(names);
                ui.add(
                    egui::Label::new(RichText::new(&name).color(color(p.text_primary)))
                        .truncate()
                        .selectable(false),
                );
            },
        );
        let start = rect.left() + 24.0 + names + 16.0;
        let end = rect.right() - 30.0;
        let track = Rect::from_min_max(
            pos2(start, rect.center().y - 3.0),
            pos2(end.max(start), rect.center().y + 3.0),
        );
        ui.painter()
            .rect_filled(track, CornerRadius::same(3), color(p.control_bg_hover));
        if count > 0 {
            let mut done = track;
            done.set_width((track.width() * count as f32 / most as f32).max(6.0));
            ui.painter()
                .rect_filled(done, CornerRadius::same(3), color(p.accent_default));
        }
        ui.painter().text(
            pos2(rect.right(), rect.center().y),
            egui::Align2::RIGHT_CENTER,
            count.to_string(),
            egui::FontId::proportional(font_size::SMALL),
            color(p.text_secondary),
        );
    }
}

/// The open tasks of the workspace that are due within a fortnight, late ones first.
fn due_soon(ui: &mut Ui, main: &Main, look: &Look, actions: &mut Vec<Action>) {
    titled(ui, look, tr("Due soon"), |ui| {
        if ui.link(tr("See all")).clicked() {
            actions.push(Action::ShowPage(Page::Agenda));
        }
    });
    let list: Vec<_> = summary::dated(&main.model)
        .into_iter()
        .filter(|(_, t)| t.due_at.is_some_and(|d| dates::days_until(d) <= 14))
        .filter(|(_, t)| pages::matches(main, t))
        .take(8)
        .collect();
    if list.is_empty() {
        muted(ui, look, tr("Nothing is due in the next two weeks."));
    }
    for (project, task) in list {
        due_row(ui, main, look, &project.name, task, actions);
    }
}

fn due_row(
    ui: &mut Ui,
    main: &Main,
    look: &Look,
    project: &str,
    task: &hito_protocol::Task,
    actions: &mut Vec<Action>,
) {
    let p = &look.palette;
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 48.0), Sense::click());
    if response.hovered() || main.task == Some(task.id) {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(cr::layout::CONTROL_RADIUS),
            color(p.control_bg_hover),
        );
    }
    let mut row = ui.new_child(
        UiBuilder::new()
            .max_rect(rect.shrink2(vec2(4.0, 0.0)))
            .layout(Layout::left_to_right(Align::Center))
            .id_salt(("home-due", task.id.0)),
    );
    let mut done = false;
    let check = row
        .add_enabled(
            main.can_edit(task.project_id),
            egui::Checkbox::without_text(&mut done),
        )
        .on_hover_text(tr("Mark as done"));
    if check.changed() && done {
        actions.push(Action::MoveTask {
            id: task.id,
            status: Status::Done,
        });
    }
    let mut ink = (p.text_secondary, p.control_bg_hover);
    if let Some(due) = task.due_at {
        if hito_core::task::overdue(task.status, Some(due), dates::now_ms()) {
            ink = (p.status_danger_fg, p.status_danger_bg);
        } else if dates::days_until(due) <= 3 {
            ink = (p.status_warning_fg, p.status_warning_bg);
        }
    }
    let mut end = ui.new_child(
        UiBuilder::new()
            .max_rect(rect.shrink2(vec2(4.0, 0.0)))
            .layout(Layout::right_to_left(Align::Center))
            .id_salt(("home-due-end", task.id.0)),
    );
    if let Some(user) = task.assignee_id {
        let name = main.model.name_of(user).unwrap_or("?");
        avatar(&mut end, look, user.0, name, 24.0, None);
    }
    if let Some(due) = task.due_at {
        chip(&mut end, &dates::short(due), color(ink.0), color(ink.1));
    }
    let left = rect.left() + 34.0;
    let width = (end.min_rect().left() - left - 8.0).max(40.0);
    let mut words = ui.new_child(
        UiBuilder::new()
            .max_rect(Rect::from_min_size(
                pos2(left, rect.top() + 6.0),
                vec2(width, rect.height() - 8.0),
            ))
            .layout(Layout::top_down(Align::Min))
            .id_salt(("home-due-words", task.id.0)),
    );
    words.spacing_mut().item_spacing.y = 0.0;
    let title = main.model.title(task.id).unwrap_or(pages::sealed_title());
    words.add(
        egui::Label::new(RichText::new(title).color(color(p.text_primary)))
            .truncate()
            .selectable(false),
    );
    words.add(
        egui::Label::new(
            RichText::new(project)
                .size(font_size::SMALL)
                .color(color(p.text_secondary)),
        )
        .truncate()
        .selectable(false),
    );
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, title));
    if response.clicked() && !check.clicked() {
        actions.push(Action::OpenTask(task.id));
    }
}

fn activity(ui: &mut Ui, main: &Main, look: &Look, actions: &mut Vec<Action>) {
    titled(ui, look, tr("Activity"), |ui| {
        if ui.link(tr("See all")).clicked() {
            actions.push(Action::ShowPage(Page::Activity));
        }
    });
    let list = summary::activity(&main.model, 12);
    if list.is_empty() {
        muted(ui, look, tr("Nothing has happened here yet."));
    }
    for a in list {
        pages::activity_row(ui, main, look, a, actions);
    }
}
