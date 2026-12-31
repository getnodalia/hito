//! The centre of the window: My tasks, and a project with its views (Board, List, Milestones,
//! Timeline, Insights, Activity). Home is in `home.rs`, the pages across projects in `agenda.rs`.

use egui::{
    pos2, vec2, Align, Color32, CornerRadius, Layout, Margin, Rect, RichText, Sense, Stroke, Ui,
    UiBuilder,
};
use hito_core::{Priority, ProjectId, Status};
use hito_protocol::{Activity, ActivityKind, Task};
use nodalia_theme::creator::{self as cr, layout, Look};
use nodalia_theme::enterprise::{self as ent, shell};
use nodalia_theme::font_size;
use nodalia_theme::for_egui::color;

use crate::app::{Action, Main};
use crate::dates;
use crate::dialogs::Dialog;
use crate::i18n::{tr, trf};
use crate::model::{Page, Tab};
use crate::view::empty_state;
use crate::widgets::{
    avatar, chip, fact, icon, icon_button, priority_ink, progress_bar, status_colors,
};

pub fn show(ui: &mut Ui, main: &mut Main, look: &Look, _now: f64, actions: &mut Vec<Action>) {
    let mut full = ui.max_rect().shrink2(vec2(20.0, 16.0));
    full.max.x -= 14.0;
    ui.scope_builder(UiBuilder::new().max_rect(full), |ui| {
        // The floating scroll bar goes in the margin kept for it, not over the cards.
        ui.spacing_mut().scroll.bar_outer_margin = -8.0;
        if main.model.current_workspace().is_none() {
            no_workspace(ui, look, actions);
            return;
        }
        match main.page {
            // Home draws islands of its own (`home.rs`).
            Page::Overview => {}
            Page::Agenda => crate::agenda::agenda(ui, main, look, actions),
            Page::Activity => crate::agenda::activity(ui, main, look, actions),
            Page::Overdue | Page::Unassigned => {
                crate::agenda::saved(ui, main, look, main.page, actions);
            }
            Page::MyTasks => my_tasks(ui, main, look, actions),
            // Its own islands too: see `project`.
            Page::Project(_) => {}
        }
    });
}

// --- Names -------------------------------------------------------------------------------------

pub fn status_name(status: Status) -> &'static str {
    match status {
        Status::Todo => tr("To do"),
        Status::InProgress => tr("In progress"),
        Status::InReview => tr("In review"),
        Status::Done => tr("Done"),
    }
}

pub fn priority_name(priority: Priority) -> &'static str {
    match priority {
        Priority::Low => tr("Low"),
        Priority::Normal => tr("Normal"),
        Priority::High => tr("High"),
        Priority::Urgent => tr("Urgent"),
    }
}

/// One line of the activity log: who did what.
pub fn activity_line(kind: ActivityKind, who: &str) -> String {
    match kind {
        ActivityKind::ProjectCreated => trf("{} created the project", &[who]),
        ActivityKind::ProjectUpdated => trf("{} changed the project", &[who]),
        ActivityKind::ProjectArchived => trf("{} archived the project", &[who]),
        ActivityKind::MilestoneCreated => trf("{} added a milestone", &[who]),
        ActivityKind::MilestoneUpdated => trf("{} changed a milestone", &[who]),
        ActivityKind::MilestoneDeleted => trf("{} deleted a milestone", &[who]),
        ActivityKind::MilestoneReached => tr("A milestone was reached").to_string(),
        ActivityKind::TaskCreated => trf("{} added a task", &[who]),
        ActivityKind::TaskUpdated => trf("{} changed a task", &[who]),
        ActivityKind::TaskMoved => trf("{} moved a task", &[who]),
        ActivityKind::TaskAssigned => trf("{} assigned a task", &[who]),
        ActivityKind::TaskCompleted => trf("{} completed a task", &[who]),
        ActivityKind::TaskReopened => trf("{} reopened a task", &[who]),
        ActivityKind::TaskDeleted => trf("{} deleted a task", &[who]),
        ActivityKind::CommentAdded => trf("{} commented on a task", &[who]),
    }
}

/// The text shown for a task this device cannot open yet.
pub fn sealed_title() -> &'static str {
    tr("Waiting for this project's keys")
}

/// Whether a task matches the filter typed in the top bar (title or a label, any case).
pub fn matches(main: &Main, task: &Task) -> bool {
    if !main.filters.passes(main, task) {
        return false;
    }
    let query = main.search.trim().to_lowercase();
    if query.is_empty() {
        return true;
    }
    main.model.task_text.get(&task.id).is_some_and(|c| {
        c.title.to_lowercase().contains(&query)
            || c.labels.iter().any(|l| l.to_lowercase().contains(&query))
    })
}

pub(crate) fn heading(ui: &mut Ui, look: &Look, text: &str) {
    ui.label(
        RichText::new(text)
            .size(font_size::HEADLINE)
            .strong()
            .color(color(look.palette.text_primary)),
    );
}

pub(crate) fn subheading(ui: &mut Ui, look: &Look, text: &str) {
    ui.add_space(14.0);
    ui.label(
        RichText::new(text)
            .size(font_size::LARGE)
            .strong()
            .color(color(look.palette.text_primary)),
    );
    ui.add_space(6.0);
}

pub(crate) fn muted(ui: &mut Ui, look: &Look, text: &str) {
    ui.label(
        RichText::new(text)
            .size(font_size::SMALL)
            .color(color(look.palette.text_secondary)),
    );
}

fn no_workspace(ui: &mut Ui, look: &Look, actions: &mut Vec<Action>) {
    empty_state(
        ui,
        look,
        "users",
        tr("Create a workspace for your company, or join one with an invitation code."),
    );
    ui.add_space(16.0);
    ui.vertical_centered(|ui| {
        ui.horizontal(|ui| {
            ui.add_space((ui.available_width() - 330.0).max(0.0) / 2.0);
            if cr::primary_button(ui, look, tr("Create a workspace"), true).clicked() {
                actions.push(Action::Dialog(Dialog::CreateWorkspace {
                    name: String::new(),
                }));
            }
            if cr::secondary_button(ui, look, tr("Join a workspace"), true).clicked() {
                actions.push(Action::Dialog(Dialog::JoinWorkspace {
                    code: String::new(),
                }));
            }
        });
    });
}

// --- Grouping by date ----------------------------------------------------------------------------

pub(crate) fn due_titles() -> [&'static str; 5] {
    [
        tr("Overdue"),
        tr("Today"),
        tr("This week"),
        tr("Later"),
        tr("No date"),
    ]
}

/// Which of [`due_titles`] an open thing due at `due` belongs to.
pub(crate) fn due_group(due: Option<i64>, now: i64) -> usize {
    match due {
        Some(d) if d < now => 0,
        Some(d) if dates::days_until(d) <= 0 => 1,
        Some(d) if dates::days_until(d) <= 7 => 2,
        Some(_) => 3,
        None => 4,
    }
}

// --- My tasks ------------------------------------------------------------------------------------

fn my_tasks(ui: &mut Ui, main: &Main, look: &Look, actions: &mut Vec<Action>) {
    heading(ui, look, tr("My tasks"));
    muted(
        ui,
        look,
        tr("Everything assigned to you, in every project."),
    );
    ui.add_space(8.0);
    if !main.model.my_tasks_loaded {
        ui.spinner();
        return;
    }
    let list: Vec<_> = main
        .model
        .open_my_tasks()
        .into_iter()
        .filter(|r| matches(main, &r.task))
        .collect();
    if list.is_empty() {
        empty_state(
            ui,
            look,
            "success",
            tr("Nothing assigned to you is open. Well done."),
        );
        return;
    }
    let now = dates::now_ms();
    let titles = due_titles();
    egui::ScrollArea::vertical()
        .id_salt("page-my-tasks")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for (i, title) in titles.iter().enumerate() {
                let rows: Vec<_> = list
                    .iter()
                    .filter(|r| due_group(r.task.due_at, now) == i)
                    .collect();
                if rows.is_empty() {
                    continue;
                }
                subheading(ui, look, title);
                for r in rows {
                    task_row(ui, main, look, &r.task, Some(&r.project_name), actions);
                }
            }
        });
}

/// One task as a row: a done checkbox, the title, its project, the due date and the assignee.
pub(crate) fn task_row(
    ui: &mut Ui,
    main: &Main,
    look: &Look,
    task: &Task,
    project: Option<&str>,
    actions: &mut Vec<Action>,
) {
    task_row_with(ui, main, look, task, project, true, actions);
}

/// `show_status` is off where the heading already says it (a list grouped by status).
fn task_row_with(
    ui: &mut Ui,
    main: &Main,
    look: &Look,
    task: &Task,
    project: Option<&str>,
    show_status: bool,
    actions: &mut Vec<Action>,
) {
    let p = &look.palette;
    let selected = main.task == Some(task.id);
    // In a narrow column the chips go on a second line instead of over the title.
    let compact = ui.available_width() < 560.0;
    let (rect, response) = ui.allocate_exact_size(
        vec2(ui.available_width(), if compact { 54.0 } else { 36.0 }),
        Sense::click(),
    );
    let fill = if selected {
        color(p.accent_subtle)
    } else if response.hovered() {
        color(p.control_bg_hover)
    } else {
        Color32::TRANSPARENT
    };
    ui.painter()
        .rect_filled(rect, CornerRadius::same(layout::CONTROL_RADIUS), fill);
    let mut child = ui.new_child(
        UiBuilder::new()
            .max_rect(rect.shrink2(vec2(8.0, 0.0)))
            .layout(Layout::left_to_right(Align::Center)),
    );
    let ui = &mut child;
    let mut done = task.status.is_done();
    let editable = main.can_edit(task.project_id);
    let check = ui
        .add_enabled(editable, egui::Checkbox::without_text(&mut done))
        .on_hover_text(tr("Mark as done"));
    if check.changed() {
        actions.push(Action::MoveTask {
            id: task.id,
            status: if done { Status::Done } else { Status::Todo },
        });
    }
    let title = main.model.title(task.id).unwrap_or(sealed_title());
    let mut text = RichText::new(title).color(color(if done {
        p.text_tertiary
    } else {
        p.text_primary
    }));
    if done {
        text = text.strikethrough();
    }
    if compact {
        crate::widgets::trailing(ui, |ui| {
            if let Some(user) = task.assignee_id {
                let name = main.model.name_of(user).unwrap_or("?");
                avatar(ui, look, user.0, name, 22.0, None);
            }
        });
        // `trailing` reserved nothing, so the text block stops short of the avatar by hand.
        let block = (rect.width() - 8.0 - 26.0 - 8.0 - 22.0 - 12.0).max(80.0);
        let mut text_ui = ui.new_child(
            UiBuilder::new()
                .max_rect(Rect::from_min_size(
                    pos2(rect.left() + 8.0 + 26.0, rect.top() + 6.0),
                    vec2(block, rect.height() - 8.0),
                ))
                .layout(Layout::top_down(Align::Min)),
        );
        let ui = &mut text_ui;
        ui.spacing_mut().item_spacing.y = 3.0;
        ui.add(egui::Label::new(text).truncate().selectable(false));
        ui.horizontal(|ui| {
            ui.spacing_mut().interact_size.y = 20.0;
            ui.spacing_mut().item_spacing.x = 6.0;
            if let Some(project) = project {
                ui.add(
                    egui::Label::new(
                        RichText::new(project)
                            .size(font_size::SMALL)
                            .color(color(p.text_secondary)),
                    )
                    .truncate(),
                );
            }
            if show_status {
                let (fg, bg) = status_colors(look, task.status);
                chip(ui, status_name(task.status), fg, bg);
            }
            due_chip(ui, look, task);
            plan_chips(ui, main, look, task);
        });
    } else {
        ui.add(egui::Label::new(text).truncate().selectable(false));
        crate::widgets::trailing(ui, |ui| {
            if let Some(user) = task.assignee_id {
                let name = main.model.name_of(user).unwrap_or("?");
                avatar(ui, look, user.0, name, 22.0, None);
            }
            due_chip(ui, look, task);
            plan_chips(ui, main, look, task);
            if show_status {
                let (fg, bg) = status_colors(look, task.status);
                chip(ui, status_name(task.status), fg, bg);
            }
            if let Some(project) = project {
                muted(ui, look, project);
            }
        });
    }
    if response.clicked() && !check.clicked() {
        actions.push(Action::OpenTask(task.id));
    }
}

/// A task's estimate and, while it waits for something, a "Blocked" chip.
fn plan_chips(ui: &mut Ui, main: &Main, look: &Look, task: &Task) {
    let p = &look.palette;
    if main.model.is_blocked(task.id) {
        chip(
            ui,
            tr("Blocked"),
            color(p.status_warning_fg),
            color(p.status_warning_bg),
        );
    }
    if let Some(points) = main.model.task_text.get(&task.id).and_then(|c| c.estimate) {
        chip(
            ui,
            &trf("{} pt", &[&points.to_string()]),
            color(p.text_secondary),
            color(p.control_bg_hover),
        );
    }
}

fn due_chip(ui: &mut Ui, look: &Look, task: &Task) {
    let p = &look.palette;
    let Some(due) = task.due_at else {
        return;
    };
    let late = hito_core::task::overdue(task.status, Some(due), dates::now_ms());
    let (fg, bg) = if late {
        (color(p.status_danger_fg), color(p.status_danger_bg))
    } else {
        (color(p.text_secondary), color(p.control_bg_hover))
    };
    chip(ui, &dates::short(due), fg, bg);
}

// --- A project -------------------------------------------------------------------------------------

/// A project in the middle: its header on an island, then the board's columns on islands of their
/// own, or the chosen view on one.
pub fn project(
    ui: &mut Ui,
    main: &mut Main,
    look: &Look,
    rect: Rect,
    id: ProjectId,
    actions: &mut Vec<Action>,
) {
    let builder = UiBuilder::new()
        .max_rect(rect)
        .id_salt("project")
        .layout(Layout::top_down(Align::Min));
    ui.scope_builder(builder, |ui| {
        ui.spacing_mut().item_spacing.y = ent::layout::GAP;
        cr::island(look)
            .inner_margin(Margin::symmetric(16, 12))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 8.0;
                project_header(ui, main, look, id, actions);
            });
        let rest = ui.available_rect_before_wrap();
        let ready = main.model.board(id).is_some();
        if ready && main.tab == Tab::Board {
            board_view(ui, main, look, id, actions);
            return;
        }
        ent::island(ui, look, rest, "project-view", |ui| {
            let mut inner = ui.max_rect().shrink(16.0);
            inner.max.x -= 8.0;
            ui.scope_builder(UiBuilder::new().max_rect(inner), |ui| {
                // The floating scroll bar goes in the margin kept for it, not over the rows.
                ui.spacing_mut().scroll.bar_outer_margin = -8.0;
                if !ready {
                    ui.spinner();
                    return;
                }
                match main.tab {
                    Tab::Board => {}
                    Tab::List => list_view(ui, main, look, id, actions),
                    Tab::Milestones => milestones_view(ui, main, look, id, actions),
                    Tab::Timeline => crate::timeline::show(ui, main, look, id, actions),
                    Tab::Insights => crate::insights::show(ui, main, look, id, actions),
                    Tab::Activity => activity_view(ui, main, look, id, actions),
                }
            });
        });
    });
}

fn project_header(
    ui: &mut Ui,
    main: &mut Main,
    look: &Look,
    id: ProjectId,
    actions: &mut Vec<Action>,
) {
    let p = &look.palette;
    let Some(project) = main.model.project(id).cloned() else {
        ui.spinner();
        return;
    };
    let progress = main.model.progress(&project);
    let manages = main
        .role_in(id)
        .is_some_and(|r| r != hito_core::Role::Guest);
    let description = main
        .model
        .description_text
        .get(&id)
        .cloned()
        .unwrap_or_default();
    let row = vec2(ui.available_width(), 32.0);
    ui.allocate_ui_with_layout(row, Layout::right_to_left(Align::Center), |ui| {
        if manages && icon_button(ui, look, "settings", tr("Project settings"), false).clicked() {
            actions.push(Action::Dialog(Dialog::ProjectSettings {
                id,
                name: project.name.clone(),
                description: description.clone(),
                archived: project.archived,
            }));
        }
        ui.add_space(4.0);
        ui.label(
            RichText::new(format!("{} %", progress.percent()))
                .size(font_size::SMALL)
                .strong(),
        );
        let bar = (ui.available_width() * 0.2).clamp(48.0, 140.0);
        ui.scope(|ui| progress_bar(ui, look, progress, bar, false))
            .response
            .on_hover_text(trf(
                "{} of {} tasks done",
                &[&progress.done.to_string(), &progress.total.to_string()],
            ));
        ui.add_space(8.0);
        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
            icon(ui, "folder", 20.0, color(p.accent_text));
            let name = RichText::new(&project.name)
                .font(egui::FontId::new(
                    font_size::TITLE + 4.0,
                    look.strong.clone(),
                ))
                .color(color(p.text_primary));
            ui.add(egui::Label::new(name).truncate());
            if project.archived {
                chip(
                    ui,
                    tr("Archived"),
                    color(p.text_secondary),
                    color(p.control_bg_hover),
                );
            }
            if !description.is_empty() && ui.available_width() > 120.0 {
                ui.add_space(8.0);
                ui.add(
                    egui::Label::new(
                        RichText::new(&description)
                            .size(font_size::SMALL)
                            .color(color(p.text_tertiary)),
                    )
                    .truncate(),
                );
            }
        });
    });
    if main.model.waiting_for_keys(id) {
        egui::Frame::NONE
            .fill(color(p.status_warning_bg))
            .corner_radius(CornerRadius::same(layout::CONTROL_RADIUS))
            .inner_margin(Margin::symmetric(12, 8))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    icon(ui, "key", 16.0, color(p.status_warning_fg));
                    ui.label(
                        RichText::new(tr("This device does not have this project's keys yet. They arrive when a teammate with access opens Hito."))
                            .color(color(p.status_warning_fg)),
                    );
                });
            });
    }
    let filterable = matches!(main.tab, Tab::Board | Tab::Timeline);
    let tabs = [
        (Tab::Board, tr("Board")),
        (Tab::List, tr("List")),
        (Tab::Milestones, tr("Milestones")),
        (Tab::Timeline, tr("Timeline")),
        (Tab::Insights, tr("Insights")),
        (Tab::Activity, tr("Activity")),
    ];
    let button = if filterable { 96.0 } else { 0.0 };
    let width = (ui.available_width() - button).min(600.0);
    // Equal segments while their names fit; in a narrow page each tab takes its own width.
    let segmented = width >= 500.0;
    let row = |ui: &mut Ui| {
        if segmented {
            let selected = tabs.iter().position(|(t, _)| *t == main.tab).unwrap_or(0);
            let names: Vec<&str> = tabs.iter().map(|(_, n)| *n).collect();
            let picked = ui
                .allocate_ui(vec2(width, 34.0), |ui| {
                    shell::tabs(ui, look, &names, selected)
                })
                .inner;
            if let Some((tab, _)) = picked.and_then(|i| tabs.get(i)) {
                actions.push(Action::ShowTab(*tab));
            }
        } else {
            for (tab, label) in tabs {
                if cr::tab(ui, look, label, main.tab == tab).clicked() {
                    actions.push(Action::ShowTab(tab));
                }
            }
        }
        if filterable {
            let mut filter = |ui: &mut Ui| {
                if cr::secondary_button(ui, look, tr("Filter"), true).clicked() {
                    main.filters_open = !main.filters_open;
                }
            };
            if segmented {
                crate::widgets::trailing(ui, filter);
            } else {
                filter(ui);
            }
        }
    };
    if segmented {
        ui.horizontal(row);
    } else {
        ui.horizontal_wrapped(row);
    }
    // The list groups and sorts with the same bar, so it keeps it in sight.
    let show_bar =
        main.tab == Tab::List || (filterable && (main.filters_open || main.filters.active()));
    if show_bar && main.model.board(id).is_some() {
        crate::filters::bar(ui, main, look, id, main.tab == Tab::List);
    }
}

// --- Board -----------------------------------------------------------------------------------------

fn board_view(ui: &mut Ui, main: &mut Main, look: &Look, id: ProjectId, actions: &mut Vec<Action>) {
    let p = &look.palette;
    let editable = main.can_edit(id);
    let area = ui.available_rect_before_wrap();
    let gap = ent::layout::GAP;
    let width = ((area.width() - 1.0 - gap * 3.0) / 4.0).max(176.0);
    let pointer = ui.ctx().pointer_interact_pos();
    let released = ui.input(|i| i.pointer.any_released());
    let mut drop_target: Option<Status> = None;

    egui::ScrollArea::horizontal()
        .id_salt(("board", id.0))
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for status in Status::ALL {
                    let column_rect =
                        Rect::from_min_size(ui.cursor().min, vec2(width, area.height()));
                    let hovered =
                        main.drag.is_some() && pointer.is_some_and(|pos| column_rect.contains(pos));
                    if hovered {
                        drop_target = Some(status);
                    }
                    let fill = if hovered {
                        color(p.accent_subtle)
                    } else {
                        color(p.surface_sunken)
                    };
                    let builder = UiBuilder::new()
                        .max_rect(column_rect)
                        .layout(Layout::top_down(Align::Min));
                    ui.scope_builder(builder, |ui| {
                        egui::Frame::NONE
                            .fill(fill)
                            .corner_radius(CornerRadius::same(layout::ISLAND_RADIUS))
                            .stroke(Stroke::new(1.0, color(p.border_subtle)))
                            .inner_margin(Margin::same(7))
                            .show(ui, |ui| {
                                ui.set_min_size(column_rect.size() - vec2(16.0, 16.0));
                                ui.set_max_width(width - 16.0);
                                column(ui, main, look, id, status, editable, actions);
                            });
                    });
                }
            });
        });

    if let Some(dragged) = main.drag {
        if released {
            if let Some(status) = drop_target {
                actions.push(Action::MoveTask {
                    id: dragged,
                    status,
                });
            }
            main.drag = None;
        } else if let Some(pos) = pointer {
            // The card follows the pointer.
            let title = main
                .model
                .title(dragged)
                .unwrap_or(sealed_title())
                .to_string();
            let painter = ui.ctx().layer_painter(egui::LayerId::new(
                egui::Order::Tooltip,
                egui::Id::unique("hito-drag"),
            ));
            let rect = Rect::from_min_size(pos + vec2(-20.0, -14.0), vec2(width - 24.0, 40.0));
            painter.rect_filled(rect, CornerRadius::same(10), color(p.surface_panel));
            painter.rect_stroke(
                rect,
                CornerRadius::same(10),
                Stroke::new(1.5, color(p.accent_default)),
                egui::StrokeKind::Inside,
            );
            painter.text(
                rect.left_center() + vec2(10.0, 0.0),
                egui::Align2::LEFT_CENTER,
                title,
                egui::FontId::proportional(font_size::BODY),
                color(p.text_primary),
            );
        }
    }
}

fn column(
    ui: &mut Ui,
    main: &mut Main,
    look: &Look,
    id: ProjectId,
    status: Status,
    editable: bool,
    actions: &mut Vec<Action>,
) {
    let tasks: Vec<Task> = main
        .model
        .column(id, status)
        .into_iter()
        .filter(|t| matches(main, t))
        .cloned()
        .collect();
    let key = (id, status);
    let field = egui::Id::unique(("hito-quick-add", id.0, status.as_str()));
    ui.horizontal(|ui| {
        ui.set_min_height(28.0);
        let (ink, _) = status_colors(look, status);
        let (dot, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
        ui.painter().circle_filled(dot.center(), 4.0, ink);
        ui.label(RichText::new(status_name(status)).strong());
        muted(ui, look, &tasks.len().to_string());
        if editable {
            crate::widgets::trailing(ui, |ui| {
                if icon_button(ui, look, "plus", tr("Add a task"), false).clicked() {
                    main.quick_add.entry(key).or_default();
                    ui.memory_mut(|m| m.request_focus(field));
                }
            });
        }
    });
    ui.add_space(2.0);
    if let Some(text) = main.quick_add.get_mut(&key).filter(|_| editable) {
        let response = cr::field_frame(look)
            .inner_margin(Margin::symmetric(8, 0))
            .show(ui, |ui| {
                ui.add(
                    egui::TextEdit::singleline(text)
                        .id(field)
                        .frame(egui::Frame::NONE)
                        .align(egui::Align2::LEFT_CENTER)
                        .hint_text(tr("Add a task"))
                        .desired_width(ui.available_width()),
                )
            })
            .inner;
        if response.lost_focus() {
            if ui.input(|i| i.key_pressed(egui::Key::Enter)) && !text.trim().is_empty() {
                actions.push(Action::QuickAdd(id, status));
                response.request_focus();
            } else if text.trim().is_empty() {
                main.quick_add.remove(&key);
            }
        }
        ui.add_space(6.0);
    }
    egui::ScrollArea::vertical()
        .id_salt(("column", id.0, status.as_str()))
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for task in &tasks {
                card(ui, main, look, task, editable, actions);
                ui.add_space(6.0);
            }
        });
}

fn card(
    ui: &mut Ui,
    main: &mut Main,
    look: &Look,
    task: &Task,
    editable: bool,
    actions: &mut Vec<Action>,
) {
    let p = &look.palette;
    let selected = main.task == Some(task.id);
    let dragging = main.drag == Some(task.id);
    let content = main.model.task_text.get(&task.id);
    let frame = egui::Frame::NONE
        .fill(color(p.surface_panel))
        .corner_radius(CornerRadius::same(10))
        .stroke(Stroke::new(
            if selected { 1.5 } else { 1.0 },
            color(if selected {
                p.accent_default
            } else {
                p.border_subtle
            }),
        ))
        .inner_margin(Margin::same(10));
    let inner = frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        // NDL's tall controls would double the height of every row of chips.
        ui.spacing_mut().interact_size.y = 20.0;
        ui.spacing_mut().item_spacing = vec2(6.0, 4.0);
        if dragging {
            ui.set_opacity(0.4);
        }
        let title = content.map_or(sealed_title(), |c| c.title.as_str());
        ui.add(
            egui::Label::new(RichText::new(title).color(color(if content.is_some() {
                p.text_primary
            } else {
                p.text_tertiary
            })))
            .wrap()
            .selectable(false),
        );
        let important = matches!(task.priority, Priority::High | Priority::Urgent);
        let labels = content.map_or(&[][..], |c| c.labels.as_slice());
        if important || !labels.is_empty() {
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                for l in labels {
                    chip(ui, l, color(p.accent_text), color(p.accent_subtle));
                }
                if important {
                    chip(
                        ui,
                        priority_name(task.priority),
                        priority_ink(look, task.priority),
                        color(p.control_bg_hover),
                    );
                }
            });
        }
        ui.add_space(4.0);
        ui.horizontal_top(|ui| {
            let assignee = task.assignee_id;
            let kept = if assignee.is_some() { 26.0 } else { 0.0 };
            let width = (ui.available_width() - kept).max(0.0);
            ui.vertical(|ui| {
                ui.set_width(width);
                ui.horizontal_wrapped(|ui| card_facts(ui, main, look, task));
            });
            if let Some(user) = assignee {
                let name = main.model.name_of(user).unwrap_or("?");
                avatar(ui, look, user.0, name, 20.0, None);
            }
        });
    });
    let sense = if editable {
        Sense::click_and_drag()
    } else {
        Sense::click()
    };
    let response = ui.interact(
        inner.response.rect,
        ui.make_persistent_id(("card", task.id.0)),
        sense,
    );
    if response.drag_started() {
        main.drag = Some(task.id);
    }
    if response.clicked() {
        actions.push(Action::OpenTask(task.id));
    }
    if response.hovered() && main.drag.is_none() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
}

/// The last row of a card: its dates and counts.
fn card_facts(ui: &mut Ui, main: &Main, look: &Look, task: &Task) {
    let p = &look.palette;
    due_chip(ui, look, task);
    if main.model.is_blocked(task.id) {
        chip(
            ui,
            tr("Blocked"),
            color(p.status_warning_fg),
            color(p.status_warning_bg),
        );
    }
    let content = main.model.task_text.get(&task.id);
    if let Some(points) = content.and_then(|c| c.estimate) {
        muted(ui, look, &trf("{} pt", &[&points.to_string()]));
    }
    if let Some(c) = content {
        if !c.checklist.is_empty() {
            let done = c.checklist.iter().filter(|i| i.done).count();
            fact(ui, look, "check", &format!("{done}/{}", c.checklist.len()));
        }
        if c.recurrence.is_some() {
            icon(ui, "repeat", 12.0, color(p.text_secondary));
        }
        if !c.attachments.is_empty() {
            fact(ui, look, "attach", &c.attachments.len().to_string());
        }
    }
    if task.comment_count > 0 {
        fact(ui, look, "comment", &task.comment_count.to_string());
    }
}

// --- List ------------------------------------------------------------------------------------------

fn list_view(ui: &mut Ui, main: &Main, look: &Look, id: ProjectId, actions: &mut Vec<Action>) {
    use crate::filters::{points, sort_tasks, Group};
    let Some(board) = main.model.board(id) else {
        return;
    };
    // Every task that passes, in board order (column by column), then grouped.
    let mut all: Vec<&Task> = Vec::new();
    for status in Status::ALL {
        all.extend(
            main.model
                .column(id, status)
                .into_iter()
                .filter(|t| matches(main, t)),
        );
    }
    let mut groups: Vec<(String, Vec<&Task>)> = Vec::new();
    match main.filters.group {
        Group::Status => {
            for status in Status::ALL {
                let rows: Vec<&Task> = all.iter().copied().filter(|t| t.status == status).collect();
                groups.push((status_name(status).to_string(), rows));
            }
        }
        Group::Priority => {
            for priority in Priority::ALL.iter().rev() {
                let rows: Vec<&Task> = all
                    .iter()
                    .copied()
                    .filter(|t| t.priority == *priority)
                    .collect();
                groups.push((priority_name(*priority).to_string(), rows));
            }
        }
        Group::Assignee => {
            let mut people: Vec<Option<hito_core::UserId>> = Vec::new();
            for t in &all {
                if !people.contains(&t.assignee_id) {
                    people.push(t.assignee_id);
                }
            }
            people.sort_by_key(|u| u.map(|u| main.model.name_of(u).unwrap_or("?").to_lowercase()));
            // Unassigned last.
            people.sort_by_key(|u| u.is_none());
            for person in people {
                let name = person.map_or_else(
                    || tr("Unassigned").to_string(),
                    |u| main.model.name_of(u).unwrap_or("?").to_string(),
                );
                let rows: Vec<&Task> = all
                    .iter()
                    .copied()
                    .filter(|t| t.assignee_id == person)
                    .collect();
                groups.push((name, rows));
            }
        }
        Group::Milestone => {
            for m in &board.milestones {
                let name = main
                    .model
                    .milestone_name(m.id)
                    .unwrap_or(sealed_title())
                    .to_string();
                let rows: Vec<&Task> = all
                    .iter()
                    .copied()
                    .filter(|t| t.milestone_id == Some(m.id))
                    .collect();
                groups.push((name, rows));
            }
            let rows: Vec<&Task> = all
                .iter()
                .copied()
                .filter(|t| t.milestone_id.is_none())
                .collect();
            groups.push((tr("No milestone").to_string(), rows));
        }
    }
    egui::ScrollArea::vertical()
        .id_salt(("list", id.0))
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let mut any = false;
            for (name, mut rows) in groups {
                if rows.is_empty() {
                    continue;
                }
                any = true;
                sort_tasks(main, &mut rows, main.filters.sort);
                let pts = points(main, rows.iter().copied());
                let mut heading = format!("{name} · {}", rows.len());
                if pts > 0 {
                    heading.push_str(&format!(" · {}", trf("{} pt", &[&pts.to_string()])));
                }
                subheading(ui, look, &heading);
                for task in rows {
                    let by_status = main.filters.group == Group::Status;
                    task_row_with(ui, main, look, task, None, !by_status, actions);
                }
            }
            if !any {
                let text = if main.filters.active() || !main.search.trim().is_empty() {
                    tr("No task matches these filters.")
                } else {
                    tr("No tasks here yet.")
                };
                empty_state(ui, look, "list", text);
            }
        });
}

fn milestones_view(
    ui: &mut Ui,
    main: &Main,
    look: &Look,
    id: ProjectId,
    actions: &mut Vec<Action>,
) {
    let p = &look.palette;
    let editable = main.can_edit(id);
    if editable && cr::primary_button(ui, look, tr("New milestone"), true).clicked() {
        actions.push(Action::Dialog(Dialog::milestone(id, None, "", "", None)));
    }
    ui.add_space(8.0);
    let Some(board) = main.model.board(id) else {
        return;
    };
    if board.milestones.is_empty() {
        empty_state(
            ui,
            look,
            "flag",
            tr("Milestones mark the points that matter: a delivery, a launch, a review."),
        );
        return;
    }
    let now = dates::now_ms();
    egui::ScrollArea::vertical()
        .id_salt(("milestones", id.0))
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for m in &board.milestones {
                let progress = main.model.milestone_progress(m);
                let content = main.model.milestone_text.get(&m.id);
                let name = content.map_or(sealed_title(), |c| c.name.as_str());
                cr::island(look)
                    .fill(color(p.surface_window))
                    .inner_margin(Margin::symmetric(14, 10))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            let reached = progress.complete();
                            icon(
                                ui,
                                if reached { "success" } else { "flag" },
                                18.0,
                                color(if reached {
                                    p.status_success_fg
                                } else {
                                    p.accent_text
                                }),
                            );
                            ui.label(
                                RichText::new(name)
                                    .strong()
                                    .size(font_size::LARGE)
                                    .color(color(p.text_primary)),
                            );
                            if let Some(due) = m.due_at {
                                let late = !progress.complete() && due < now;
                                let (fg, bg) = if late {
                                    (p.status_danger_fg, p.status_danger_bg)
                                } else {
                                    (p.text_secondary, p.control_bg_hover)
                                };
                                chip(ui, &dates::short(due), color(fg), color(bg));
                            }
                            crate::widgets::trailing(ui, |ui| {
                                if editable {
                                    if icon_button(
                                        ui,
                                        look,
                                        "delete",
                                        tr("Delete milestone"),
                                        false,
                                    )
                                    .clicked()
                                    {
                                        actions.push(Action::Dialog(
                                            Dialog::ConfirmDeleteMilestone { id: m.id },
                                        ));
                                    }
                                    if content.is_some()
                                        && icon_button(
                                            ui,
                                            look,
                                            "edit",
                                            tr("Edit milestone"),
                                            false,
                                        )
                                        .clicked()
                                    {
                                        let c = content.cloned().unwrap_or_default();
                                        actions.push(Action::Dialog(Dialog::milestone(
                                            id,
                                            Some(m.id),
                                            &c.name,
                                            &c.description,
                                            m.due_at,
                                        )));
                                    }
                                }
                            });
                        });
                        if let Some(c) = content {
                            if !c.description.is_empty() {
                                ui.label(
                                    RichText::new(&c.description).color(color(p.text_secondary)),
                                );
                            }
                        }
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            progress_bar(ui, look, progress, 260.0, true);
                            muted(
                                ui,
                                look,
                                &trf(
                                    "{} of {} tasks done",
                                    &[&progress.done.to_string(), &progress.total.to_string()],
                                ),
                            );
                        });
                    });
                ui.add_space(8.0);
            }
        });
}

// --- Activity --------------------------------------------------------------------------------------

fn activity_view(ui: &mut Ui, main: &Main, look: &Look, id: ProjectId, actions: &mut Vec<Action>) {
    let Some(board) = main.model.board(id) else {
        return;
    };
    if board.activity.is_empty() {
        empty_state(ui, look, "history", tr("Nothing has happened here yet."));
        return;
    }
    egui::ScrollArea::vertical()
        .id_salt(("activity", id.0))
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for a in &board.activity {
                activity_row(ui, main, look, a, actions);
            }
            if board.more_activity {
                ui.add_space(8.0);
                if cr::secondary_button(ui, look, tr("Show older activity"), true).clicked() {
                    actions.push(Action::OlderActivity(id));
                }
            }
        });
}

pub(crate) fn activity_row(
    ui: &mut Ui,
    main: &Main,
    look: &Look,
    a: &Activity,
    actions: &mut Vec<Action>,
) {
    let p = &look.palette;
    ui.horizontal(|ui| {
        let who = a
            .actor
            .as_ref()
            .map_or(tr("Someone"), |u| u.display_name.as_str());
        let seed = a.actor.as_ref().map_or(0, |u| u.id.0);
        avatar(ui, look, seed, who, 28.0, None);
        ui.add_space(6.0);
        ui.vertical(|ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(activity_line(a.kind, who)).color(color(p.text_primary)));
                if let Some(subject) = main.model.subject_text.get(&a.id) {
                    let task = a.task_id.filter(|t| main.model.task(*t).is_some());
                    let text = RichText::new(subject).strong().color(color(p.accent_text));
                    match task {
                        Some(t) => {
                            if ui.link(text).clicked() {
                                actions.push(Action::OpenTask(t));
                            }
                        }
                        None => {
                            ui.label(text);
                        }
                    }
                }
            });
            muted(ui, look, &dates::when(a.at));
        });
    });
    ui.add_space(8.0);
}
