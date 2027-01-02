// SPDX-License-Identifier: MIT OR Apache-2.0
//! The filter bar of a project's board, list and timeline: who, priority, label, overdue and
//! blocked tasks, plus how the list is grouped and sorted. Everything is decided on this device
//! after the tasks are opened, because the server cannot read what people wrote.

use egui::{RichText, Ui};
use hito_core::{Priority, UserId};
use hito_protocol::Task;
use nodalia_theme::creator::Look;
use nodalia_theme::font_size;
use nodalia_theme::for_egui::color;

use crate::app::Main;
use crate::dates;
use crate::i18n::tr;
use crate::pages::priority_name;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Who {
    #[default]
    Anyone,
    Me,
    Nobody,
    User(UserId),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Group {
    #[default]
    Status,
    Assignee,
    Priority,
    Milestone,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sort {
    /// The order of the board.
    #[default]
    Manual,
    Priority,
    Due,
    Estimate,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Filters {
    pub who: Who,
    pub priority: Option<Priority>,
    pub label: Option<String>,
    pub overdue: bool,
    pub blocked: bool,
    pub group: Group,
    pub sort: Sort,
}

impl Filters {
    /// Whether anything narrows the tasks shown (grouping and sorting do not).
    pub fn active(&self) -> bool {
        self.who != Who::Anyone
            || self.priority.is_some()
            || self.label.is_some()
            || self.overdue
            || self.blocked
    }

    pub fn clear(&mut self) {
        *self = Filters {
            group: self.group,
            sort: self.sort,
            ..Filters::default()
        };
    }

    /// Whether `task` passes every filter that is on.
    pub fn passes(&self, main: &Main, task: &Task) -> bool {
        let who = match self.who {
            Who::Anyone => true,
            Who::Me => task.assignee_id == Some(main.model.me.id),
            Who::Nobody => task.assignee_id.is_none(),
            Who::User(u) => task.assignee_id == Some(u),
        };
        who && self.priority.is_none_or(|p| task.priority == p)
            && self.label.as_ref().is_none_or(|l| {
                main.model
                    .task_text
                    .get(&task.id)
                    .is_some_and(|c| c.labels.contains(l))
            })
            && (!self.overdue
                || hito_core::task::overdue(task.status, task.due_at, dates::now_ms()))
            && (!self.blocked || main.model.is_blocked(task.id))
    }
}

/// How many points a list of tasks adds up to (tasks without an estimate count nothing).
pub fn points<'a>(main: &Main, tasks: impl IntoIterator<Item = &'a Task>) -> u32 {
    tasks
        .into_iter()
        .filter_map(|t| main.model.task_text.get(&t.id).and_then(|c| c.estimate))
        .fold(0u32, u32::saturating_add)
}

/// Sort `tasks` in place by `sort`; `Manual` keeps the order given.
pub fn sort_tasks(main: &Main, tasks: &mut [&Task], sort: Sort) {
    match sort {
        Sort::Manual => {}
        Sort::Priority => tasks.sort_by_key(|t| std::cmp::Reverse(t.priority)),
        Sort::Due => tasks.sort_by_key(|t| t.due_at.unwrap_or(i64::MAX)),
        Sort::Estimate => tasks.sort_by_key(|t| {
            std::cmp::Reverse(
                main.model
                    .task_text
                    .get(&t.id)
                    .and_then(|c| c.estimate)
                    .unwrap_or(0),
            )
        }),
    }
}

fn combo<T: Clone + PartialEq>(
    ui: &mut Ui,
    id: &str,
    value: &mut T,
    options: &[(T, String)],
    width: f32,
) -> bool {
    let before = value.clone();
    let current = options
        .iter()
        .find(|(v, _)| v == value)
        .map(|(_, n)| n.clone())
        .unwrap_or_else(|| "…".to_string());
    egui::ComboBox::from_id_salt(id)
        .selected_text(current)
        .width(width)
        .show_ui(ui, |ui| {
            for (v, name) in options {
                ui.selectable_value(value, v.clone(), name.as_str());
            }
        });
    *value != before
}

/// The bar. `grouping` adds the group and sort pickers (the list view uses them).
pub fn bar(
    ui: &mut Ui,
    main: &mut Main,
    look: &Look,
    project: hito_core::ProjectId,
    grouping: bool,
) {
    let p = &look.palette;
    let mut who_options = vec![
        (Who::Anyone, tr("Any assignee").to_string()),
        (Who::Me, tr("Me").to_string()),
        (Who::Nobody, tr("Unassigned").to_string()),
    ];
    for m in main.model.current_members() {
        if m.role != hito_core::Role::Guest && m.user.id != main.model.me.id {
            who_options.push((Who::User(m.user.id), m.user.display_name.clone()));
        }
    }
    let mut priorities = vec![(None, tr("Any priority").to_string())];
    priorities.extend(
        Priority::ALL
            .iter()
            .rev()
            .map(|p| (Some(*p), priority_name(*p).to_string())),
    );
    let mut labels: Vec<String> = main
        .model
        .board(project)
        .map(|b| {
            b.tasks
                .iter()
                .filter_map(|t| main.model.task_text.get(&t.id))
                .flat_map(|c| c.labels.iter().cloned())
                .collect()
        })
        .unwrap_or_default();
    labels.sort();
    labels.dedup();
    let mut label_options = vec![(None, tr("Any label").to_string())];
    label_options.extend(labels.into_iter().map(|l| (Some(l.clone()), l)));

    let f = &mut main.filters;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        combo(ui, "filter-who", &mut f.who, &who_options, 120.0);
        combo(ui, "filter-priority", &mut f.priority, &priorities, 110.0);
        if label_options.len() > 1 {
            combo(ui, "filter-label", &mut f.label, &label_options, 110.0);
        }
        if ui.selectable_label(f.overdue, tr("Overdue")).clicked() {
            f.overdue = !f.overdue;
        }
        if ui
            .selectable_label(f.blocked, tr("Blocked tasks"))
            .clicked()
        {
            f.blocked = !f.blocked;
        }
        if f.active() && ui.link(tr("Clear filters")).clicked() {
            f.clear();
        }
        if grouping {
            // Grouping and sorting start a line of their own rather than split a label from its
            // list.
            if ui.available_size_before_wrap().x < 420.0 {
                ui.end_row();
            } else {
                ui.add_space(12.0);
            }
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(tr("Group by"))
                        .size(font_size::SMALL)
                        .color(color(p.text_secondary)),
                );
                let groups = [
                    (Group::Status, tr("Status").to_string()),
                    (Group::Assignee, tr("Assignee").to_string()),
                    (Group::Priority, tr("Priority").to_string()),
                    (Group::Milestone, tr("Milestone").to_string()),
                ];
                combo(ui, "list-group", &mut f.group, &groups, 100.0);
                ui.label(
                    RichText::new(tr("Sort"))
                        .size(font_size::SMALL)
                        .color(color(p.text_secondary)),
                );
                let sorts = [
                    (Sort::Manual, tr("Board order").to_string()),
                    (Sort::Priority, tr("Priority").to_string()),
                    (Sort::Due, tr("Due date").to_string()),
                    (Sort::Estimate, tr("Estimate").to_string()),
                ];
                combo(ui, "list-sort", &mut f.sort, &sorts, 100.0);
            });
        }
    });
}
