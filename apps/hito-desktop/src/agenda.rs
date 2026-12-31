// SPDX-License-Identifier: MIT OR Apache-2.0
//! The pages across every project: the agenda (milestones and tasks by date), the newest
//! activity, and the saved views of what is overdue or has nobody.

use egui::{RichText, Ui};
use hito_protocol::{Milestone, Project, Task};
use nodalia_theme::creator::Look;
use nodalia_theme::font_size;
use nodalia_theme::for_egui::color;

use crate::app::{Action, Main};
use crate::dates;
use crate::i18n::{tr, trf};
use crate::model::Page;
use crate::pages::{self, heading, muted, subheading};
use crate::summary;
use crate::view::empty_state;

/// Something with a date on the agenda.
enum Entry<'a> {
    Task(&'a Project, &'a Task),
    Milestone(&'a Project, &'a Milestone),
}

impl Entry<'_> {
    fn due(&self) -> Option<i64> {
        match self {
            Entry::Task(_, t) => t.due_at,
            Entry::Milestone(_, m) => m.due_at,
        }
    }
}

/// Whether some project's board is still on its way.
fn loading(main: &Main) -> bool {
    summary::active(&main.model)
        .take(summary::BOARDS)
        .any(|p| !main.model.board(p.id).is_some_and(|b| b.loaded))
}

fn head(ui: &mut Ui, main: &Main, look: &Look, title: &str, about: &str) {
    heading(ui, look, title);
    muted(ui, look, about);
    ui.add_space(8.0);
    if loading(main) {
        ui.spinner();
    }
}

fn list<'a>(ui: &mut Ui, salt: &str, add: impl FnOnce(&mut Ui) + 'a) {
    egui::ScrollArea::vertical()
        .id_salt(salt)
        .auto_shrink([false, false])
        .show(ui, add);
}

pub fn agenda(ui: &mut Ui, main: &Main, look: &Look, actions: &mut Vec<Action>) {
    head(
        ui,
        main,
        look,
        tr("Agenda"),
        tr("Milestones and tasks of every project, by date."),
    );
    let mut entries: Vec<Entry<'_>> = summary::dated(&main.model)
        .into_iter()
        .filter(|(_, t)| pages::matches(main, t))
        .map(|(p, t)| Entry::Task(p, t))
        .collect();
    entries.extend(
        summary::upcoming(&main.model)
            .into_iter()
            .map(|(p, m)| Entry::Milestone(p, m)),
    );
    // Milestones before the tasks of their day.
    entries.sort_by_key(|e| (e.due(), matches!(e, Entry::Task(..))));
    if entries.is_empty() {
        if !loading(main) {
            empty_state(ui, look, "calendar", tr("Nothing has a date yet."));
        }
        return;
    }
    let now = dates::now_ms();
    list(ui, "page-agenda", |ui| {
        for (i, title) in pages::due_titles().iter().enumerate() {
            let mut rows = entries
                .iter()
                .filter(|e| pages::due_group(e.due(), now) == i)
                .peekable();
            if rows.peek().is_none() {
                continue;
            }
            subheading(ui, look, title);
            for entry in rows {
                match entry {
                    Entry::Task(project, task) => {
                        pages::task_row(ui, main, look, task, Some(&project.name), actions);
                    }
                    Entry::Milestone(project, milestone) => {
                        milestone_row(ui, main, look, project, milestone, actions);
                    }
                }
            }
        }
    });
}

fn milestone_row(
    ui: &mut Ui,
    main: &Main,
    look: &Look,
    project: &Project,
    milestone: &Milestone,
    actions: &mut Vec<Action>,
) {
    let p = &look.palette;
    let name = main
        .model
        .milestone_name(milestone.id)
        .unwrap_or(pages::sealed_title());
    let detail = trf(
        "{} of {} done",
        &[
            &milestone.progress.done.to_string(),
            &milestone.progress.total.to_string(),
        ],
    );
    let detail = format!("{} · {detail}", project.name);
    let date = milestone.due_at.map(dates::short).unwrap_or_default();
    let row = nodalia_theme::enterprise::shell::list_row(
        ui,
        look,
        ("milestone", milestone.id.0),
        "flag",
        name,
        &detail,
        |ui| {
            ui.label(
                RichText::new(&date)
                    .size(font_size::SMALL)
                    .color(color(p.text_secondary)),
            );
        },
    );
    if row.clicked() {
        actions.push(Action::ShowPage(Page::Project(project.id)));
    }
}

pub fn activity(ui: &mut Ui, main: &Main, look: &Look, actions: &mut Vec<Action>) {
    head(
        ui,
        main,
        look,
        tr("Activity"),
        tr("What happened lately in every project."),
    );
    let entries = summary::activity(&main.model, 150);
    if entries.is_empty() {
        if !loading(main) {
            empty_state(ui, look, "history", tr("Nothing has happened here yet."));
        }
        return;
    }
    list(ui, "page-all-activity", |ui| {
        for a in entries {
            pages::activity_row(ui, main, look, a, actions);
        }
    });
}

/// The overdue or unassigned view.
pub fn saved(ui: &mut Ui, main: &Main, look: &Look, view: Page, actions: &mut Vec<Action>) {
    let overdue = view == Page::Overdue;
    let (title, about, none) = if overdue {
        (
            tr("Overdue"),
            tr("Open tasks past their date, in every project."),
            tr("Nothing is overdue."),
        )
    } else {
        (
            tr("Unassigned"),
            tr("Open tasks nobody has, in every project."),
            tr("Every open task has someone."),
        )
    };
    head(ui, main, look, title, about);
    let rows = if overdue {
        summary::overdue(&main.model, dates::now_ms())
    } else {
        summary::unassigned(&main.model)
    };
    let rows: Vec<_> = rows
        .into_iter()
        .filter(|(_, t)| pages::matches(main, t))
        .collect();
    if rows.is_empty() {
        if !loading(main) {
            empty_state(ui, look, "success", none);
        }
        return;
    }
    list(
        ui,
        if overdue {
            "page-overdue"
        } else {
            "page-unassigned"
        },
        |ui| {
            for (project, task) in rows {
                pages::task_row(ui, main, look, task, Some(&project.name), actions);
            }
        },
    );
}
