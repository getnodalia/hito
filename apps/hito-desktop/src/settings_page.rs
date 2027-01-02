// SPDX-License-Identifier: MIT OR Apache-2.0
//! Settings as a page of the window: a sidebar with everything that can be set, and the chosen
//! page beside it. The forms are the same ones the dialogs drew, so what they do is unchanged.

use egui::Ui;
use nodalia_theme::creator::{self as cr, Look};
use nodalia_theme::enterprise::shell::{self, SettingsEntry};

use crate::app::{Action, Main};
use crate::dialogs::{self, Dialog};
use crate::i18n::tr;
use crate::settings::Settings;

/// The dialogs that are pages of the settings rather than windows over the app.
pub fn is_page(dialog: &Dialog) -> bool {
    matches!(
        dialog,
        Dialog::Preferences | Dialog::Account(_) | Dialog::Workspace(_) | Dialog::Integrations(_)
    )
}

/// Whether the settings are on screen.
pub fn open(main: &Main) -> bool {
    main.dialog.as_ref().is_some_and(is_page)
}

/// The sidebar entry that stands for a page.
fn selected_of(dialog: &Dialog, pane: &'static str) -> &'static str {
    match dialog {
        Dialog::Account(_) => "profile",
        Dialog::Workspace(_) => "workspace",
        Dialog::Integrations(_) => "integrations",
        _ => pane,
    }
}

type Entry = (&'static str, &'static str, &'static str);

/// The groups of the sidebar: title, then each entry's id, name and icon.
fn groups(in_workspace: bool) -> Vec<(&'static str, Vec<Entry>)> {
    let panes = crate::prefs::panes();
    let computer = panes
        .iter()
        .copied()
        .filter(|(id, ..)| *id != "account")
        .collect();
    let mut account = vec![("profile", tr("Profile and security"), "user")];
    account.extend(panes.iter().copied().filter(|(id, ..)| *id == "account"));
    let mut out = vec![
        (tr("This computer"), computer),
        (tr("Your account"), account),
    ];
    if in_workspace {
        out.push((
            tr("Workspace"),
            vec![
                ("workspace", tr("General"), "settings"),
                ("integrations", tr("API tokens and webhooks"), "branch"),
            ],
        ));
    }
    out
}

pub fn sidebar(ui: &mut Ui, main: &Main, look: &Look, actions: &mut Vec<Action>) {
    shell::side_title(ui, look, tr("Settings"), None);
    let owned: Vec<(&str, Vec<SettingsEntry<'_>>)> =
        groups(main.model.current_workspace().is_some())
            .into_iter()
            .map(|(title, entries)| {
                let entries = entries
                    .into_iter()
                    .map(|(id, label, icon)| SettingsEntry { id, label, icon })
                    .collect();
                (title, entries)
            })
            .collect();
    let listed: Vec<(&str, &[SettingsEntry<'_>])> =
        owned.iter().map(|(t, e)| (*t, e.as_slice())).collect();
    let on = main
        .dialog
        .as_ref()
        .map_or(main.pane, |d| selected_of(d, main.pane));
    let clicked = egui::ScrollArea::vertical()
        .id_salt("settings-sidebar")
        .auto_shrink([false, false])
        .show(ui, |ui| shell::settings_nav(ui, look, &listed, on))
        .inner;
    match clicked {
        None => {}
        Some("profile") => actions.push(Action::OpenAccount),
        Some("workspace") => actions.push(Action::OpenWorkspaceSettings),
        Some("integrations") => actions.push(Action::OpenIntegrations),
        Some(pane) => {
            if let Some((id, ..)) = crate::prefs::panes().iter().find(|(id, ..)| *id == pane) {
                actions.push(Action::ShowPane(id));
            }
        }
    }
}

fn subtitle_of(page: &str) -> &'static str {
    match page {
        "appearance" => tr("How Hito looks on this computer."),
        "projects" => tr("What you see when Hito opens."),
        "notifications" => tr("When this computer tells you about your work."),
        "language" => tr("The language of the interface, and how times and dates are written."),
        "account" => tr("Your session on this computer."),
        "profile" => tr("Your name, password, second factor and devices."),
        "workspace" => tr("The workspace's name and the people in it."),
        "integrations" => tr("How other services read and hear about your projects."),
        _ => "",
    }
}

/// The chosen page. It is the same column whatever it holds, so nothing moves or changes size
/// from one page to the next.
pub fn page(
    ui: &mut Ui,
    main: &mut Main,
    settings: &mut Settings,
    look: &Look,
    actions: &mut Vec<Action>,
) {
    let Some(mut dialog) = main.dialog.take() else {
        return;
    };
    let which = selected_of(&dialog, main.pane);
    let title = groups(true)
        .iter()
        .flat_map(|(_, entries)| entries)
        .find(|(id, ..)| *id == which)
        .map_or(tr("Settings"), |(_, label, _)| *label);
    let mut close = false;
    shell::page(ui, look, which, title, subtitle_of(which), |ui| {
        shell::card(ui, look, |ui| {
            if matches!(dialog, Dialog::Preferences) {
                crate::prefs::show(ui, main.pane, settings, look, actions);
            } else {
                dialogs::body(ui, main, look, &mut dialog, actions, &mut close);
            }
        });
    });
    if close {
        actions.push(Action::CloseDialog);
    }
    // An action may replace the page this frame (it is applied after drawing).
    main.dialog = Some(dialog);
}

/// "Done" in the bar: back to the work.
pub fn done(ui: &mut Ui, look: &Look, actions: &mut Vec<Action>) {
    if cr::primary_button(ui, look, tr("Done"), true).clicked() {
        actions.push(Action::CloseDialog);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_entry_has_an_icon_in_the_set_and_a_page() {
        let groups = groups(true);
        let entries: Vec<Entry> = groups.into_iter().flat_map(|(_, e)| e).collect();
        for (id, label, icon) in &entries {
            assert!(nodalia_theme::icons::get(icon).is_some(), "{id}: {icon}");
            assert!(!label.is_empty(), "{id}");
            assert!(!subtitle_of(id).is_empty(), "{id}");
        }
        // Ids tell the pages apart.
        let mut ids: Vec<&str> = entries.iter().map(|e| e.0).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), entries.len());
    }

    #[test]
    fn every_section_of_the_rail_has_an_icon_in_the_set() {
        for s in crate::view::Section::ALL {
            assert!(nodalia_theme::icons::get(s.icon()).is_some(), "{s:?}");
        }
        for icon in ["flag", "warning", "user"] {
            assert!(nodalia_theme::icons::get(icon).is_some(), "{icon}");
        }
    }
}
