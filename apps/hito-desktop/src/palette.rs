// SPDX-License-Identifier: MIT OR Apache-2.0
//! The command palette (Ctrl+K): one box that runs a command, jumps to a project or opens a task.

use egui::{pos2, vec2, CornerRadius, FontId, Key, Modifiers, Sense, Ui};
use hito_core::{ProjectId, TaskId};
use nodalia_theme::creator::Look;
use nodalia_theme::font_size;
use nodalia_theme::for_egui::color;

use crate::app::{Action, Main};
use crate::dialogs::{self, Dialog};
use crate::i18n::tr;
use crate::model::{Page, Tab};
use crate::pages::status_name;

/// Rows one list shows; more is noise, and typing narrows it.
const MAX_TASKS: usize = 8;
const MAX_PROJECTS: usize = 6;

/// What picking a row does, and how it reads.
struct Item {
    label: String,
    /// The shortcut for a command, or where a task lives.
    hint: String,
    kind: &'static str,
    actions: Vec<Action>,
}

fn command(label: &str, hint: &str, action: Action) -> Item {
    Item {
        label: label.to_string(),
        hint: hint.to_string(),
        kind: "",
        actions: vec![action],
    }
}

fn key_hint(suffix: &str) -> String {
    let command = if cfg!(target_os = "macos") {
        "⌘"
    } else {
        "Ctrl"
    };
    format!("{command}+{suffix}")
}

/// Whether every word of `query` appears in `text` (case-insensitive).
fn hit(text: &str, query: &str) -> bool {
    let text = text.to_lowercase();
    query
        .split_whitespace()
        .all(|w| text.contains(&w.to_lowercase()))
}

fn items(main: &Main, query: &str) -> Vec<Item> {
    let mut out: Vec<Item> = Vec::new();
    let in_project = match main.page {
        Page::Project(id) => Some(id),
        _ => None,
    };
    let can_add = main
        .model
        .current_projects()
        .iter()
        .any(|p| main.can_edit(p.id));

    let mut commands: Vec<Item> = Vec::new();
    if can_add {
        commands.push(command(
            tr("New task"),
            &key_hint("N"),
            Action::NewTaskDialog,
        ));
    }
    if main
        .model
        .current_workspace()
        .is_some_and(|w| w.role.can_create_project())
    {
        commands.push(command(
            tr("New project"),
            "",
            Action::Dialog(Dialog::new_project()),
        ));
    }
    commands.push(command(
        tr("Overview"),
        "",
        Action::ShowPage(Page::Overview),
    ));
    commands.push(command(tr("My tasks"), "", Action::ShowPage(Page::MyTasks)));
    if in_project.is_some() {
        let tabs = [
            (tr("Board"), Tab::Board, "1"),
            (tr("List"), Tab::List, "2"),
            (tr("Milestones"), Tab::Milestones, "3"),
            (tr("Timeline"), Tab::Timeline, "4"),
            (tr("Insights"), Tab::Insights, "5"),
            (tr("Activity"), Tab::Activity, "6"),
        ];
        for (name, tab, n) in tabs {
            commands.push(command(
                &format!("{} · {}", tr("Go to"), name),
                &key_hint(n),
                Action::ShowTab(tab),
            ));
        }
    }
    commands.push(command(
        tr("Invite people"),
        "",
        Action::Dialog(Dialog::invite()),
    ));
    commands.push(command(
        tr("API tokens and webhooks"),
        "",
        Action::OpenIntegrations,
    ));
    commands.push(command(
        tr("Workspace settings"),
        "",
        Action::OpenWorkspaceSettings,
    ));
    commands.push(command(tr("Account"), "", Action::OpenAccount));
    commands.push(command(tr("Refresh"), "F5", Action::Refresh));
    commands.push(command(
        tr("Preferences"),
        &key_hint(","),
        Action::Dialog(Dialog::Preferences),
    ));
    commands.push(command(
        tr("Keyboard shortcuts"),
        "",
        Action::Dialog(Dialog::Shortcuts),
    ));

    let mut projects: Vec<Item> = main
        .model
        .current_projects()
        .iter()
        .filter(|p| !p.archived && (query.is_empty() || hit(&p.name, query)))
        .take(MAX_PROJECTS)
        .map(|p| Item {
            label: p.name.clone(),
            hint: String::new(),
            kind: "project",
            actions: vec![Action::ShowPage(Page::Project(p.id))],
        })
        .collect();

    let mut tasks: Vec<Item> = Vec::new();
    if !query.is_empty() {
        let mut found: Vec<(TaskId, ProjectId)> = Vec::new();
        for board in main.model.boards.values() {
            for t in &board.tasks {
                if let Some(title) = main.model.title(t.id) {
                    if hit(title, query) {
                        found.push((t.id, t.project_id));
                    }
                }
            }
        }
        found.sort_by_key(|(id, _)| id.0);
        for (id, project) in found.into_iter().take(MAX_TASKS) {
            let Some(task) = main.model.task(id) else {
                continue;
            };
            let project_name = main
                .model
                .project(project)
                .map(|p| p.name.as_str())
                .unwrap_or("");
            tasks.push(Item {
                label: main.model.title(id).unwrap_or("").to_string(),
                hint: format!("{} · {}", project_name, status_name(task.status)),
                kind: "task",
                actions: vec![
                    Action::ShowPage(Page::Project(project)),
                    Action::OpenTask(id),
                ],
            });
        }
    }

    if query.is_empty() {
        out.append(&mut commands);
        out.append(&mut projects);
    } else {
        out.append(&mut tasks);
        out.append(&mut projects);
        out.extend(commands.into_iter().filter(|c| hit(&c.label, query)));
    }
    out
}

pub fn show(
    ui: &mut Ui,
    main: &Main,
    look: &Look,
    query: &mut String,
    selected: &mut usize,
    actions: &mut Vec<Action>,
    close: &mut bool,
) {
    let p = &look.palette;
    let before = query.clone();
    dialogs::field(
        ui,
        look,
        query,
        tr("Type a command, a project or a task"),
        true,
    );
    if *query != before {
        *selected = 0;
    }
    let list = items(main, query);
    let (down, up, enter) = ui.input_mut(|i| {
        (
            i.consume_key(Modifiers::NONE, Key::ArrowDown),
            i.consume_key(Modifiers::NONE, Key::ArrowUp),
            i.consume_key(Modifiers::NONE, Key::Enter),
        )
    });
    if !list.is_empty() {
        if down {
            *selected = (*selected + 1) % list.len();
        }
        if up {
            *selected = (*selected + list.len() - 1) % list.len();
        }
    }
    *selected = (*selected).min(list.len().saturating_sub(1));
    ui.add_space(8.0);
    if list.is_empty() {
        ui.label(
            egui::RichText::new(tr("Nothing matches."))
                .size(font_size::SMALL)
                .color(color(p.text_secondary)),
        );
        return;
    }
    let mut chosen: Option<usize> = if enter { Some(*selected) } else { None };
    egui::ScrollArea::vertical()
        .id_salt("palette-list")
        .max_height(340.0)
        .show(ui, |ui| {
            let mut group = "?";
            for (i, item) in list.iter().enumerate() {
                if item.kind != group {
                    group = item.kind;
                    let heading = match group {
                        "project" => tr("Projects"),
                        "task" => tr("Tasks"),
                        _ => tr("Commands"),
                    };
                    ui.add_space(if i == 0 { 0.0 } else { 6.0 });
                    ui.label(
                        egui::RichText::new(heading)
                            .size(font_size::SMALL)
                            .color(color(p.text_secondary)),
                    );
                    ui.add_space(2.0);
                }
                let height = 32.0;
                let (rect, response) =
                    ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click());
                let active = i == *selected;
                if response.hovered() && ui.input(|s| s.pointer.delta() != egui::Vec2::ZERO) {
                    *selected = i;
                }
                if active {
                    ui.painter()
                        .rect_filled(rect, CornerRadius::same(8), color(p.accent_subtle));
                    ui.scroll_to_rect(rect, None);
                }
                ui.painter().text(
                    pos2(rect.min.x + 10.0, rect.center().y),
                    egui::Align2::LEFT_CENTER,
                    truncate(&item.label, 48),
                    FontId::proportional(font_size::BODY),
                    color(p.text_primary),
                );
                if !item.hint.is_empty() {
                    ui.painter().text(
                        pos2(rect.max.x - 10.0, rect.center().y),
                        egui::Align2::RIGHT_CENTER,
                        truncate(&item.hint, 32),
                        FontId::proportional(font_size::SMALL),
                        color(p.text_secondary),
                    );
                }
                if response.clicked() {
                    chosen = Some(i);
                }
            }
        });
    if let Some(i) = chosen {
        if let Some(item) = list.get(i) {
            *close = true;
            actions.extend(item.actions.iter().cloned());
        }
    }
}

fn truncate(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let cut: String = text.chars().take(max.saturating_sub(1)).collect();
    format!("{cut}…")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_word_must_match_in_any_order() {
        assert!(hit("Record the demo video", "demo rec"));
        assert!(hit("Record the demo video", "  VIDEO "));
        assert!(!hit("Record the demo video", "demo audio"));
        assert!(hit("anything", ""));
    }

    #[test]
    fn long_labels_are_cut_on_a_character_boundary() {
        assert_eq!(truncate("short", 10), "short");
        assert_eq!(truncate("áéíóúáéíóú", 5), "áéíó…");
    }
}
