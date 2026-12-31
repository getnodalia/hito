//! The task panel: every field of the open task, saved together, its checklist and its
//! comments. A task this device cannot open yet is shown read-only until the keys arrive.

use egui::{Align, Layout, RichText, Ui};
use hito_core::roles::can_delete_comment;
use std::collections::HashMap;

use hito_core::{Repeat, TaskId};
use hito_protocol::ChecklistItem;
use nodalia_theme::creator::{self as cr, Look};
use nodalia_theme::font_size;
use nodalia_theme::for_egui::color;

use crate::app::{Action, Main};
use crate::dates;
use crate::dialogs::{area, assignees, field, label, milestones, pick, priorities, statuses};
use crate::i18n::{tr, trf};
use crate::pages::{sealed_title, status_name};
use crate::widgets::{avatar, chip, icon, icon_button, progress_bar, status_colors};

/// The height kept at the foot of the panel for saving what has been changed.
const FOOT: f32 = 52.0;

pub fn show(ui: &mut Ui, main: &mut Main, look: &Look, actions: &mut Vec<Action>) {
    let mut inner = ui.max_rect().shrink2(egui::vec2(16.0, 12.0));
    // Room for the floating scroll bar beside the fields.
    inner.max.x -= 8.0;
    ui.scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| {
        // The floating scroll bar goes in that room, not over the comments.
        ui.spacing_mut().scroll.bar_outer_margin = -8.0;
        panel(ui, main, look, actions)
    });
}

fn panel(ui: &mut Ui, main: &mut Main, look: &Look, actions: &mut Vec<Action>) {
    let p = &look.palette;
    let Some(id) = main.task else {
        return;
    };
    if main.model.task(id).is_none() {
        actions.push(Action::CloseTask);
        return;
    }
    let editable = main
        .editor
        .as_ref()
        .is_some_and(|e| e.readable && main.can_edit(e.project));

    let status = main.editor.as_ref().map(|e| e.status);
    ui.horizontal(|ui| {
        match status {
            Some(status) if editable => {
                let (ink, fill) = status_colors(look, status);
                chip(ui, status_name(status), ink, fill);
            }
            _ => {
                ui.label(
                    RichText::new(tr("Task"))
                        .size(font_size::SMALL)
                        .strong()
                        .color(color(p.text_secondary)),
                );
            }
        }
        crate::widgets::trailing(ui, |ui| {
            if icon_button(ui, look, "close", tr("Close"), false).clicked() {
                actions.push(Action::CloseTask);
            }
            if editable && icon_button(ui, look, "delete", tr("Delete task"), false).clicked() {
                actions.push(Action::AskDeleteTask(id));
            }
        });
    });
    ui.add_space(4.0);

    let unsaved = editable && main.editor.as_ref().is_some_and(|e| e.dirty || e.saving);
    let height = (ui.available_height() - if unsaved { FOOT } else { 0.0 }).max(0.0);
    egui::ScrollArea::vertical()
        .id_salt("task-detail")
        .auto_shrink([false, false])
        .max_height(height)
        .show(ui, |ui| {
            fields(ui, main, look, editable, actions);
            ui.add_space(16.0);
            comments(ui, main, look, actions);
        });
    if unsaved {
        save_row(ui, main, look, actions);
    }
    if editable && ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::S)) {
        actions.push(Action::SaveTask);
    }
}

/// Save what was changed; it stays at the foot of the panel while there is something to save.
fn save_row(ui: &mut Ui, main: &Main, look: &Look, actions: &mut Vec<Action>) {
    let Some(editor) = main.editor.as_ref() else {
        return;
    };
    ui.separator();
    ui.horizontal(|ui| {
        let ok = editor.dirty && !editor.saving && !editor.title.trim().is_empty();
        let text = if editor.saving {
            tr("Saving…")
        } else {
            tr("Save")
        };
        if cr::primary_button(ui, look, text, ok).clicked() {
            actions.push(Action::SaveTask);
        }
        if !editor.saving {
            ui.label(
                RichText::new(tr("Unsaved changes"))
                    .size(font_size::SMALL)
                    .color(color(look.palette.text_secondary)),
            );
        }
    });
}

fn fields(ui: &mut Ui, main: &mut Main, look: &Look, editable: bool, actions: &mut Vec<Action>) {
    let p = &look.palette;
    let assignee_options = assignees(main);
    let Some(project) = main.editor.as_ref().map(|e| e.project) else {
        return;
    };
    let milestone_options = milestones(main, project);
    let (blocker_options, titles, cycle_graph) = blocker_choices(main, project);
    let Some(editor) = main.editor.as_mut() else {
        return;
    };
    let blocker_options: Vec<(TaskId, String)> = blocker_options
        .into_iter()
        .filter(|(t, _)| *t != editor.id && !editor.blocked_by.contains(t))
        .collect();
    if !editor.readable {
        ui.horizontal(|ui| {
            icon(ui, "lock", 18.0, color(p.text_secondary));
            ui.label(
                RichText::new(sealed_title())
                    .strong()
                    .color(color(p.text_primary)),
            );
        });
        ui.label(
            RichText::new(tr("Another member's device shares them as soon as it is online. Nothing here can be read or changed until then."))
                .size(font_size::SMALL)
                .color(color(p.text_secondary)),
        );
        return;
    }
    let before = editor.clone();

    ui.add_enabled_ui(editable, |ui| {
        ui.add(
            egui::TextEdit::multiline(&mut editor.title)
                .frame(egui::Frame::NONE)
                .font(egui::FontId::new(font_size::TITLE, look.strong.clone()))
                .desired_rows(1)
                .desired_width(ui.available_width()),
        );
        ui.separator();
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            prop(ui, look, tr("Status"), |ui| {
                pick(ui, "task-status", &mut editor.status, &statuses());
            });
            prop(ui, look, tr("Priority"), |ui| {
                pick(ui, "task-priority", &mut editor.priority, &priorities());
            });
            prop(ui, look, tr("Assignee"), |ui| {
                pick(ui, "task-assignee", &mut editor.assignee, &assignee_options);
            });
            prop(ui, look, tr("Milestone"), |ui| {
                pick(
                    ui,
                    "task-milestone",
                    &mut editor.milestone,
                    &milestone_options,
                );
            });
            prop(ui, look, tr("Start date"), |ui| {
                field(ui, look, &mut editor.start, "YYYY-MM-DD", false);
            });
            prop(ui, look, tr("Due date"), |ui| {
                field(ui, look, &mut editor.due, "YYYY-MM-DD", false);
            });
            prop(ui, look, tr("Estimate (points)"), |ui| {
                field(ui, look, &mut editor.estimate, "0", false);
            });
        });
        ui.separator();
        if dates::parse_date(&editor.due).is_none() || dates::parse_start(&editor.start).is_none() {
            ui.label(
                RichText::new(tr("Write the date as YYYY-MM-DD."))
                    .size(font_size::SMALL)
                    .color(color(p.status_danger_fg)),
            );
        }
        if !editor.estimate.trim().is_empty() && editor.estimate.trim().parse::<u32>().is_err() {
            ui.label(
                RichText::new(tr("Write the estimate as a whole number."))
                    .size(font_size::SMALL)
                    .color(color(p.status_danger_fg)),
            );
        }
        repeat_controls(ui, look, editor);
        let own_id = editor.id;
        blockers(
            ui,
            look,
            &blocker_options,
            &titles,
            &mut editor.blocked_by,
            &mut editor.blocker_pick,
            own_id,
            &cycle_graph,
        );
        label(ui, look, tr("Labels"));
        field(ui, look, &mut editor.labels, tr("design, backend"), false);
        label(ui, look, tr("Description"));
        area(
            ui,
            look,
            &mut editor.description,
            tr("Add details, links or notes"),
            4,
        );

        label(ui, look, tr("Checklist"));
        if !editor.checklist.is_empty() {
            let done = editor.checklist.iter().filter(|i| i.done).count() as u32;
            let total = editor.checklist.len() as u32;
            progress_bar(ui, look, hito_core::Progress { done, total }, 0.0, true);
        }
        let mut remove = None;
        for (i, item) in editor.checklist.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                ui.checkbox(&mut item.done, "");
                crate::widgets::trailing(ui, |ui| {
                    if icon_button(ui, look, "close", tr("Remove"), false).clicked() {
                        remove = Some(i);
                    }
                    ui.add(
                        egui::TextEdit::singleline(&mut item.text)
                            .frame(egui::Frame::NONE)
                            .align(egui::Align2::LEFT_CENTER)
                            .desired_width(ui.available_width()),
                    );
                });
            });
        }
        if let Some(i) = remove {
            editor.checklist.remove(i);
        }
        let r = field(ui, look, &mut editor.new_item, tr("Add an item"), false);
        if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            let text = editor.new_item.trim().to_string();
            if !text.is_empty() {
                editor.checklist.push(ChecklistItem { text, done: false });
                editor.new_item.clear();
                r.request_focus();
            }
        }
    });

    attachments(ui, look, editor, editable, actions);

    let changed = editor.title != before.title
        || editor.description != before.description
        || editor.labels != before.labels
        || editor.checklist != before.checklist
        || editor.status != before.status
        || editor.priority != before.priority
        || editor.assignee != before.assignee
        || editor.milestone != before.milestone
        || editor.due != before.due
        || editor.start != before.start
        || editor.estimate != before.estimate
        || editor.blocked_by != before.blocked_by
        || editor.repeat != before.repeat
        || editor.repeat_interval != before.repeat_interval
        || editor.repeat_until != before.repeat_until
        || editor.attachments != before.attachments;
    if changed {
        editor.dirty = true;
    }
}

/// How often the task comes back: a picker, and for most choices how many steps apart and until
/// when. Completing the task makes the next one.
fn repeat_controls(ui: &mut Ui, look: &Look, editor: &mut crate::app::Editor) {
    let p = &look.palette;
    let options: Vec<(Option<Repeat>, String)> = vec![
        (None, tr("Does not repeat").to_string()),
        (Some(Repeat::Daily), tr("Every day").to_string()),
        (Some(Repeat::Weekdays), tr("Every weekday").to_string()),
        (Some(Repeat::Weekly), tr("Every week").to_string()),
        (Some(Repeat::Monthly), tr("Every month").to_string()),
        (Some(Repeat::Yearly), tr("Every year").to_string()),
    ];
    label(ui, look, tr("Repeat"));
    pick(ui, "task-repeat", &mut editor.repeat, &options);
    let Some(every) = editor.repeat else {
        return;
    };
    ui.columns(2, |cols| {
        if every != Repeat::Weekdays {
            let unit = match every {
                Repeat::Daily => tr("days"),
                Repeat::Weekly => tr("weeks"),
                Repeat::Monthly => tr("months"),
                _ => tr("years"),
            };
            label(&mut cols[0], look, &trf("Every (in {})", &[unit]));
            field(&mut cols[0], look, &mut editor.repeat_interval, "1", false);
        }
        label(&mut cols[1], look, tr("Repeat until"));
        field(
            &mut cols[1],
            look,
            &mut editor.repeat_until,
            "YYYY-MM-DD",
            false,
        );
    });
    if let Err(problem) = editor.recurrence() {
        ui.label(
            RichText::new(problem)
                .size(font_size::SMALL)
                .color(color(p.status_danger_fg)),
        );
    } else {
        ui.label(
            RichText::new(tr("Completing the task makes the next one."))
                .size(font_size::SMALL)
                .color(color(p.text_secondary)),
        );
    }
}

/// The files attached to the task: save one, take one off, or attach more. Files are encrypted
/// on this device; the server holds only ciphertext.
fn attachments(
    ui: &mut Ui,
    look: &Look,
    editor: &mut crate::app::Editor,
    editable: bool,
    actions: &mut Vec<Action>,
) {
    let p = &look.palette;
    ui.add_space(8.0);
    label(
        ui,
        look,
        &trf("Attachments ({})", &[&editor.attachments.len().to_string()]),
    );
    let mut remove = None;
    for (i, a) in editor.attachments.iter().enumerate() {
        ui.horizontal(|ui| {
            icon(ui, "file", 16.0, color(p.text_secondary));
            let name = ui.add(
                egui::Label::new(RichText::new(&a.name).color(color(p.text_primary))).truncate(),
            );
            name.on_hover_text(hito_core::attachment::human_size(a.size));
            crate::widgets::trailing(ui, |ui| {
                if editable && icon_button(ui, look, "close", tr("Remove"), false).clicked() {
                    remove = Some(i);
                }
                if icon_button(ui, look, "save", tr("Save file"), false).clicked() {
                    actions.push(Action::SaveAttachment(a.clone()));
                }
                ui.label(
                    RichText::new(hito_core::attachment::human_size(a.size))
                        .size(font_size::SMALL)
                        .color(color(p.text_secondary)),
                );
            });
        });
    }
    if let Some(i) = remove {
        let gone = editor.attachments.remove(i);
        editor.removed_files.push(gone.file);
    }
    if editable {
        ui.horizontal(|ui| {
            let room = editor.attachments.len() < hito_core::limits::ATTACHMENTS_PER_TASK_MAX;
            let busy = editor.uploading > 0;
            if cr::secondary_button(ui, look, tr("Attach files"), room && !busy).clicked()
                && room
                && !busy
            {
                actions.push(Action::AttachFiles);
            }
            if busy {
                ui.add(egui::Spinner::new().size(16.0));
                ui.label(
                    RichText::new(tr("Encrypting and uploading…"))
                        .size(font_size::SMALL)
                        .color(color(p.text_secondary)),
                );
            }
        });
    }
}

fn comments(ui: &mut Ui, main: &mut Main, look: &Look, actions: &mut Vec<Action>) {
    let p = &look.palette;
    let Some(editor) = &main.editor else {
        return;
    };
    let (id, project) = (editor.id, editor.project);
    let list = main.model.comments.get(&id).cloned().unwrap_or_default();
    ui.label(
        RichText::new(trf("Comments ({})", &[&list.len().to_string()]))
            .strong()
            .color(color(p.text_primary)),
    );
    ui.add_space(6.0);
    let role = main.role_in(project);
    let me = main.model.me.id;
    for c in &list {
        ui.horizontal_top(|ui| {
            avatar(ui, look, c.author.id.0, &c.author.display_name, 24.0, None);
            egui::Frame::NONE
                .fill(color(p.surface_sunken))
                .corner_radius(egui::CornerRadius::same(10))
                .inner_margin(egui::Margin::symmetric(10, 6))
                .show(ui, |ui| {
                    ui.vertical(|ui| {
                        ui.set_width(ui.available_width());
                        let deletable =
                            role.is_some_and(|r| can_delete_comment(me, c.author.id, r));
                        let when = dates::when(c.created_at);
                        let (_, delete) =
                            comment_head(ui, look, &c.author.display_name, &when, deletable);
                        if delete.is_some_and(|d| d.clicked()) {
                            actions.push(Action::DeleteComment(c.id));
                        }
                        let text = main.model.comment_text.get(&c.id);
                        let ink = if text.is_some() {
                            p.text_primary
                        } else {
                            p.text_tertiary
                        };
                        ui.label(
                            RichText::new(text.map(String::as_str).unwrap_or(sealed_title()))
                                .color(color(ink)),
                        );
                    });
                });
        });
        ui.add_space(4.0);
    }
    let archived = main.model.project(project).is_some_and(|p| p.archived);
    let guest_added = main
        .model
        .project(project)
        .is_some_and(|p| p.guests.contains(&me));
    let can_comment = editor.readable
        && role.is_some_and(|r| hito_core::roles::can_comment(r, guest_added, archived));
    if !can_comment {
        return;
    }
    area(ui, look, &mut main.comment, tr("Write a comment"), 2);
    ui.horizontal(|ui| {
        let ok = !main.comment.trim().is_empty();
        if cr::secondary_button(ui, look, tr("Comment"), ok).clicked() && ok {
            actions.push(Action::PostComment);
        }
    });
}

/// Who wrote a comment and when, with its delete button. Returns where the text and the button went.
fn comment_head(
    ui: &mut Ui,
    look: &Look,
    name: &str,
    when: &str,
    deletable: bool,
) -> (egui::Rect, Option<egui::Response>) {
    let p = &look.palette;
    ui.horizontal(|ui| {
        // The button takes its place first, so the text never runs under it.
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let delete =
                deletable.then(|| icon_button(ui, look, "delete", tr("Delete comment"), false));
            // Name over date: the panel is too narrow to hold both on one line.
            let text = ui.with_layout(Layout::top_down(Align::LEFT), |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                let author = RichText::new(name).strong().color(color(p.text_primary));
                ui.add(egui::Label::new(author).truncate());
                ui.label(
                    RichText::new(when)
                        .size(font_size::SMALL)
                        .color(color(p.text_secondary)),
                );
            });
            (text.response.rect, delete)
        })
        .inner
    })
    .inner
}

/// What a task can wait for: the project's other tasks by title, the title of every task a
/// blocker may refer to, and who waits for whom (to refuse a loop).
#[allow(clippy::type_complexity)]
fn blocker_choices(
    main: &Main,
    project: hito_core::ProjectId,
) -> (
    Vec<(TaskId, String)>,
    HashMap<TaskId, String>,
    HashMap<TaskId, Vec<TaskId>>,
) {
    let mut options = Vec::new();
    let mut titles = HashMap::new();
    let mut graph = HashMap::new();
    if let Some(board) = main.model.board(project) {
        for t in &board.tasks {
            let Some(c) = main.model.task_text.get(&t.id) else {
                continue;
            };
            options.push((t.id, c.title.clone()));
            titles.insert(t.id, c.title.clone());
            graph.insert(t.id, c.blocked_by.clone());
        }
    }
    (options, titles, graph)
}

/// The "Blocked by" list: the tasks this one waits for, and a picker to add another one.
#[allow(clippy::too_many_arguments)]
fn blockers(
    ui: &mut Ui,
    look: &Look,
    options: &[(TaskId, String)],
    titles: &HashMap<TaskId, String>,
    blocked_by: &mut Vec<TaskId>,
    pick_value: &mut Option<TaskId>,
    own: TaskId,
    graph: &HashMap<TaskId, Vec<TaskId>>,
) {
    let p = &look.palette;
    label(ui, look, tr("Blocked by"));
    let mut remove = None;
    for (i, id) in blocked_by.iter().enumerate() {
        ui.horizontal(|ui| {
            icon(ui, "lock", 14.0, color(p.status_warning_fg));
            let name = titles.get(id).map(String::as_str).unwrap_or(sealed_title());
            ui.add(egui::Label::new(RichText::new(name).color(color(p.text_primary))).truncate());
            crate::widgets::trailing(ui, |ui| {
                if icon_button(ui, look, "close", tr("Remove"), false).clicked() {
                    remove = Some(i);
                }
            });
        });
    }
    if let Some(i) = remove {
        blocked_by.remove(i);
    }
    // A task that already waits for this one would close a loop: not offered.
    let choices: Vec<(Option<TaskId>, String)> =
        std::iter::once((None, tr("Add a blocker").to_string()))
            .chain(
                options
                    .iter()
                    .filter(|(t, _)| {
                        !hito_core::plan::would_cycle(own, *t, |x| {
                            graph.get(&x).cloned().unwrap_or_default()
                        })
                    })
                    .map(|(t, n)| (Some(*t), n.clone())),
            )
            .collect();
    if blocked_by.len() < hito_core::limits::BLOCKED_BY_MAX
        && pick(ui, "task-blocker", pick_value, &choices)
    {
        if let Some(t) = pick_value.take() {
            if !blocked_by.contains(&t) {
                blocked_by.push(t);
            }
        }
    }
}

/// One property of the task: its name on the left, its control filling the rest of the row.
fn prop(ui: &mut Ui, look: &Look, name: &str, control: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.spacing_mut().interact_size.y = 30.0;
        let (rect, _) = ui.allocate_exact_size(egui::vec2(104.0, 30.0), egui::Sense::hover());
        ui.painter().text(
            egui::pos2(rect.left(), rect.center().y),
            egui::Align2::LEFT_CENTER,
            name,
            egui::FontId::proportional(font_size::SMALL),
            color(look.palette.text_secondary),
        );
        control(ui);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_comment_header_stays_clear_of_its_delete_button() {
        let look = Look::new(*nodalia_theme::Mode::Dark.palette());
        let ctx = egui::Context::default();
        let mut placed = None;
        for _ in 0..3 {
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                ui.scope(|ui| {
                    // The width a comment has inside the task panel.
                    ui.set_width(240.0);
                    let name = "Marta Iglesias de la Fuente";
                    placed = Some(comment_head(ui, &look, name, "31 Dec 2026, 16:07", true));
                });
            });
            output.textures_delta.clear();
        }
        let (text, delete) = placed.unwrap();
        let delete = delete.unwrap().rect;
        assert!(!text.intersects(delete), "{text:?} overlaps {delete:?}");
        assert!(delete.right() - text.left() <= 241.0, "{text:?} {delete:?}");
    }
}
