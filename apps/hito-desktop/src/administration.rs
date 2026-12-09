//! Running a workspace and keeping an account: the two dialogs behind "Workspace settings" and
//! "Account". Everything dangerous asks twice (a second click, or typing a name), and the server
//! checks every rule again, so this only decides what to offer.

use egui::{RichText, Ui};
use hito_core::roles::{can_remove_member, can_set_role};
use hito_core::{Role, UserId, WorkspaceId};
use nodalia_theme::creator::{self as cr, Look};
use nodalia_theme::font_size;
use nodalia_theme::for_egui::color;

use crate::app::{Action, Main};
use crate::dialogs::{field, label};
use crate::i18n::{tr, trf};
use crate::widgets;

/// The workspace settings dialog's own state.
#[derive(Clone, Debug, Default)]
pub struct WorkspaceForm {
    /// The new name, filled from the workspace the first time it is drawn.
    pub name: String,
    pub seeded: bool,
    /// A member whose removal waits for the second click.
    pub removing: Option<UserId>,
    pub leaving: bool,
    pub deleting: bool,
    /// What is typed to confirm deleting the workspace.
    pub confirm_name: String,
}

/// The account dialog's own state. Each section keeps its own password field, so one typed for
/// a harmless change is never sent with a dangerous one.
#[derive(Clone, Debug, Default)]
pub struct AccountForm {
    pub display_name: String,
    pub current: String,
    pub new_password: String,
    pub sessions_password: String,
    pub deleting: bool,
    pub delete_password: String,
    pub delete_username: String,
    pub two_step: crate::two_step::TwoStep,
}

impl AccountForm {
    pub fn new(display_name: &str) -> AccountForm {
        AccountForm {
            display_name: display_name.to_string(),
            ..AccountForm::default()
        }
    }
}

pub fn role_name(role: Role) -> &'static str {
    match role {
        Role::Owner => tr("Owner"),
        Role::Admin => tr("Admin"),
        Role::Member => tr("Member"),
        Role::Guest => tr("Guest"),
    }
}

/// A compact role drop-down for one member. Returns whether the choice changed.
fn role_picker(ui: &mut Ui, user: UserId, value: &mut Role, options: &[(Role, String)]) -> bool {
    let before = *value;
    egui::ComboBox::from_id_salt(("role", user.0))
        .selected_text(role_name(*value))
        .width(120.0)
        .show_ui(ui, |ui| {
            for (role, name) in options {
                ui.selectable_value(value, *role, name.as_str());
            }
        });
    *value != before
}

pub(crate) fn heading(ui: &mut Ui, look: &Look, text: &str) {
    ui.add_space(14.0);
    ui.label(
        RichText::new(text)
            .size(font_size::BODY)
            .strong()
            .color(color(look.palette.text_primary)),
    );
}

pub(crate) fn note(ui: &mut Ui, look: &Look, text: &str) {
    ui.label(
        RichText::new(text)
            .size(font_size::SMALL)
            .color(color(look.palette.text_secondary)),
    );
}

pub(crate) fn warning(ui: &mut Ui, look: &Look, text: &str) {
    ui.label(
        RichText::new(text)
            .size(font_size::SMALL)
            .color(color(look.palette.status_danger_fg)),
    );
}

pub(crate) fn password_field(ui: &mut Ui, look: &Look, text: &mut String) -> egui::Response {
    cr::field_frame(look)
        .inner_margin(egui::Margin::symmetric(8, 0))
        .show(ui, |ui| {
            ui.add(
                egui::TextEdit::singleline(text)
                    .password(true)
                    .frame(egui::Frame::NONE)
                    .align(egui::Align2::LEFT_CENTER)
                    .desired_width(ui.available_width()),
            )
        })
        .inner
}

// --- Workspace --------------------------------------------------------------------------------

pub fn workspace(
    ui: &mut Ui,
    main: &Main,
    look: &Look,
    form: &mut WorkspaceForm,
    actions: &mut Vec<Action>,
    close: &mut bool,
) {
    let Some(ws) = main.model.current_workspace() else {
        note(ui, look, tr("Pick a workspace first."));
        return;
    };
    let (id, role) = (ws.id, ws.role);
    if !form.seeded {
        form.name = ws.name.clone();
        form.seeded = true;
    }

    let can_rename = role.is_admin();
    let changed = can_rename && form.name.trim() != ws.name && !form.name.trim().is_empty();
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(tr("Name"))
                .size(font_size::SMALL)
                .color(color(look.palette.text_secondary)),
        );
        widgets::trailing(ui, |ui| {
            if can_rename && cr::primary_button(ui, look, tr("Rename"), changed).clicked() {
                actions.push(Action::RenameWorkspace {
                    id,
                    name: form.name.trim().to_string(),
                });
            }
        });
    });
    if can_rename {
        let r = field(ui, look, &mut form.name, "", false);
        if changed && r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            actions.push(Action::RenameWorkspace {
                id,
                name: form.name.trim().to_string(),
            });
        }
    } else {
        ui.label(RichText::new(&ws.name).color(color(look.palette.text_primary)));
        note(
            ui,
            look,
            tr("Only owners and admins can rename the workspace."),
        );
    }

    heading(ui, look, tr("People"));
    members(ui, main, look, id, role, form, actions);

    heading(ui, look, tr("Leave or delete"));
    let owners = main
        .model
        .current_members()
        .iter()
        .filter(|m| m.role == Role::Owner)
        .count();
    leave(
        ui,
        look,
        id,
        role == Role::Owner && owners <= 1,
        form,
        actions,
        close,
    );
    if role == Role::Owner {
        delete(ui, look, id, &ws.name, form, actions);
    }
}

fn members(
    ui: &mut Ui,
    main: &Main,
    look: &Look,
    ws: WorkspaceId,
    my_role: Role,
    form: &mut WorkspaceForm,
    actions: &mut Vec<Action>,
) {
    let me = main.model.me.id;
    let roles = [Role::Owner, Role::Admin, Role::Member, Role::Guest];
    ui.add_space(4.0);
    for m in main.model.current_members().to_vec() {
        ui.horizontal(|ui| {
            widgets::avatar(ui, look, m.user.id.0, &m.user.display_name, 28.0, None);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.label(
                    RichText::new(if m.user.id == me {
                        trf("{} (you)", &[&m.user.display_name])
                    } else {
                        m.user.display_name.clone()
                    })
                    .color(color(look.palette.text_primary)),
                );
                ui.label(
                    RichText::new(format!("@{}", m.user.username))
                        .size(font_size::SMALL)
                        .color(color(look.palette.text_secondary)),
                );
            });
            widgets::trailing(ui, |ui| {
                // The rightmost control goes first: the removal, then the role beside it.
                if m.user.id != me && can_remove_member(my_role, m.role) {
                    if form.removing == Some(m.user.id) {
                        if cr::secondary_button(ui, look, tr("Keep"), true).clicked() {
                            form.removing = None;
                        }
                        if cr::primary_button(ui, look, tr("Really remove"), true).clicked() {
                            actions.push(Action::RemoveMember {
                                ws,
                                user: m.user.id,
                            });
                            form.removing = None;
                        }
                    } else if cr::secondary_button(ui, look, tr("Remove"), true).clicked() {
                        form.removing = Some(m.user.id);
                    }
                }
                // Roles: offered only for what the server would let this person do.
                let options: Vec<(Role, String)> = roles
                    .iter()
                    .filter(|r| **r == m.role || can_set_role(my_role, m.role, **r))
                    .map(|r| (*r, role_name(*r).to_string()))
                    .collect();
                if m.user.id != me && options.len() > 1 && form.removing != Some(m.user.id) {
                    let mut chosen = m.role;
                    if role_picker(ui, m.user.id, &mut chosen, &options) {
                        actions.push(Action::SetMemberRole {
                            ws,
                            user: m.user.id,
                            role: chosen,
                        });
                    }
                } else if form.removing != Some(m.user.id) {
                    note(ui, look, role_name(m.role));
                }
            });
        });
        ui.add_space(4.0);
    }
}

fn leave(
    ui: &mut Ui,
    look: &Look,
    ws: WorkspaceId,
    sole_owner: bool,
    form: &mut WorkspaceForm,
    actions: &mut Vec<Action>,
    close: &mut bool,
) {
    if sole_owner {
        note(
            ui,
            look,
            tr("You are the only owner. Make someone else an owner, or delete the workspace."),
        );
        return;
    }
    note(
        ui,
        look,
        tr("You lose access to its projects. Someone has to invite you again."),
    );
    ui.add_space(6.0);
    if form.leaving {
        ui.horizontal(|ui| {
            if cr::primary_button(ui, look, tr("Really leave"), true).clicked() {
                actions.push(Action::LeaveWorkspace(ws));
                *close = true;
            }
            if cr::secondary_button(ui, look, tr("Stay"), true).clicked() {
                form.leaving = false;
            }
        });
    } else if cr::secondary_button(ui, look, tr("Leave workspace"), true).clicked() {
        form.leaving = true;
    }
}

fn delete(
    ui: &mut Ui,
    look: &Look,
    ws: WorkspaceId,
    name: &str,
    form: &mut WorkspaceForm,
    actions: &mut Vec<Action>,
) {
    ui.add_space(12.0);
    if !form.deleting {
        if cr::secondary_button(ui, look, tr("Delete workspace…"), true).clicked() {
            form.deleting = true;
        }
        return;
    }
    warning(
        ui,
        look,
        tr("Its projects, tasks and comments are deleted for everyone. This cannot be undone."),
    );
    label(ui, look, &trf("Type “{}” to confirm", &[name]));
    field(ui, look, &mut form.confirm_name, "", true);
    ui.add_space(6.0);
    let ok = form.confirm_name == name;
    ui.horizontal(|ui| {
        if cr::primary_button(ui, look, tr("Delete workspace"), ok).clicked() && ok {
            actions.push(Action::DeleteWorkspace {
                ws,
                name: form.confirm_name.clone(),
            });
        }
        if cr::secondary_button(ui, look, tr("Cancel"), true).clicked() {
            form.deleting = false;
            form.confirm_name.clear();
        }
    });
}

// --- Account ----------------------------------------------------------------------------------

pub fn account(
    ui: &mut Ui,
    main: &Main,
    look: &Look,
    form: &mut AccountForm,
    actions: &mut Vec<Action>,
) {
    let me = &main.model.me;
    note(ui, look, &trf("Signed in as @{}.", &[&me.username]));

    let changed =
        form.display_name.trim() != me.display_name && !form.display_name.trim().is_empty();
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(tr("Display name"))
                .size(font_size::SMALL)
                .color(color(look.palette.text_secondary)),
        );
        widgets::trailing(ui, |ui| {
            if cr::primary_button(ui, look, tr("Save name"), changed).clicked() && changed {
                actions.push(Action::SaveProfile(form.display_name.trim().to_string()));
            }
        });
    });
    let r = field(ui, look, &mut form.display_name, "", false);
    if changed && r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
        actions.push(Action::SaveProfile(form.display_name.trim().to_string()));
    }

    heading(ui, look, tr("Password"));
    label(ui, look, tr("Current password"));
    password_field(ui, look, &mut form.current);
    label(ui, look, tr("New password"));
    let r = password_field(ui, look, &mut form.new_password);
    note(ui, look, tr("At least 10 characters."));
    ui.add_space(6.0);
    let ok = !form.current.is_empty() && form.new_password.chars().count() >= 10;
    widgets::trailing(ui, |ui| {
        let go = cr::primary_button(ui, look, tr("Change password"), ok).clicked();
        let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if ok && (go || enter) {
            actions.push(Action::ChangePassword {
                current: form.current.clone(),
                new: form.new_password.clone(),
            });
        }
    });
    note(ui, look, tr("Changing it signs every other device out."));

    crate::two_step::show(ui, look, &mut form.two_step, actions);

    heading(ui, look, tr("Other devices"));
    note(
        ui,
        look,
        tr("Sign out everywhere else. This device stays signed in."),
    );
    label(ui, look, tr("Password"));
    password_field(ui, look, &mut form.sessions_password);
    ui.add_space(6.0);
    let ok = !form.sessions_password.is_empty();
    widgets::trailing(ui, |ui| {
        if cr::secondary_button(ui, look, tr("Sign out other devices"), ok).clicked() && ok {
            actions.push(Action::RevokeOtherSessions(form.sessions_password.clone()));
        }
    });

    heading(ui, look, tr("Delete account"));
    if !form.deleting {
        note(
            ui,
            look,
            tr("Removes your access for good. Your comments stay, under “Deleted account”."),
        );
        ui.add_space(6.0);
        if cr::secondary_button(ui, look, tr("Delete account…"), true).clicked() {
            form.deleting = true;
        }
        return;
    }
    warning(
        ui,
        look,
        tr("This cannot be undone. If you are the only owner of a workspace, hand it over or delete it first."),
    );
    label(ui, look, tr("Password"));
    password_field(ui, look, &mut form.delete_password);
    label(
        ui,
        look,
        &trf("Type your username (@{}) to confirm", &[&me.username]),
    );
    field(ui, look, &mut form.delete_username, "", false);
    ui.add_space(6.0);
    let ok = !form.delete_password.is_empty() && form.delete_username.trim() == me.username;
    ui.horizontal(|ui| {
        if cr::primary_button(ui, look, tr("Delete my account"), ok).clicked() && ok {
            actions.push(Action::DeleteAccount {
                password: form.delete_password.clone(),
                username: form.delete_username.trim().to_string(),
            });
        }
        if cr::secondary_button(ui, look, tr("Cancel"), true).clicked() {
            form.deleting = false;
            form.delete_password.clear();
            form.delete_username.clear();
        }
    });
}
