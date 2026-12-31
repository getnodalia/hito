// SPDX-License-Identifier: MIT OR Apache-2.0
//! Preferences: one page of the settings per subject, drawn with the suite's shared rows
//! ([`office_prefs`]). Every row writes to [`Settings`]; the app applies and saves them when
//! something changed.

use egui::Ui;
use nodalia_theme::creator;
use nodalia_theme::for_egui::color;
use nodalia_theme::office::{self, Look};
use nodalia_theme::office_prefs as rows;

use crate::app::Action;
use crate::chrome;
use crate::i18n::{tr, Lang};
use crate::settings::{
    DateFormat, ProjectView, Settings, StartPage, Theme, WindowControls, UI_SCALES,
};

/// The pages of the preferences: id, name and icon.
pub fn panes() -> Vec<(&'static str, &'static str, &'static str)> {
    vec![
        ("appearance", tr("Appearance"), "palette"),
        ("projects", tr("Projects"), "folder"),
        #[cfg(target_os = "linux")]
        ("notifications", tr("Notifications"), "bell"),
        ("language", tr("Language and time"), "globe"),
        ("account", tr("Sign-in"), "lock"),
    ]
}

pub fn show(
    ui: &mut Ui,
    pane: &str,
    settings: &mut Settings,
    look: &creator::Look,
    actions: &mut Vec<Action>,
) {
    let before = settings.clone();
    let look = Look::new(look.palette);
    match pane {
        "projects" => projects(ui, settings, &look),
        #[cfg(target_os = "linux")]
        "notifications" => notifications(ui, settings, &look),
        "language" => language(ui, settings, &look),
        "account" => account(ui, settings, &look),
        _ => appearance(ui, settings, &look),
    }
    if *settings != before {
        actions.push(Action::SettingsChanged);
    }
}

/// One of `options` from its name in the drop-down, or `current` when nothing was picked.
fn choice<T: Copy + PartialEq>(
    ui: &mut Ui,
    look: &Look,
    label: &str,
    current: &mut T,
    options: &[(T, &str)],
) {
    let ids: Vec<String> = (0..options.len()).map(|i| i.to_string()).collect();
    let list: Vec<(&str, &str)> = ids
        .iter()
        .zip(options)
        .map(|(id, (_, name))| (id.as_str(), *name))
        .collect();
    let at = options
        .iter()
        .position(|(value, _)| value == current)
        .and_then(|i| ids.get(i))
        .map_or("", String::as_str);
    if let Some(picked) = rows::dropdown_row(ui, look, label, label, at, &list) {
        if let Some((value, _)) = picked.parse().ok().and_then(|i: usize| options.get(i)) {
            *current = *value;
        }
    }
}

fn appearance(ui: &mut Ui, settings: &mut Settings, look: &Look) {
    office::settings(ui, "appearance", |ui| {
        let current = match settings.theme {
            Theme::System => "system",
            Theme::Light => "light",
            Theme::Dark => "dark",
        };
        let names = [tr("System"), tr("Light"), tr("Dark")];
        if let Some(theme) = rows::theme_row(ui, look, tr("Theme"), current, names) {
            settings.theme = match theme {
                "light" => Theme::Light,
                "dark" => Theme::Dark,
                _ => Theme::System,
            };
        }
        let sizes = UI_SCALES.map(|s| (s, format!("{s} %")));
        let sizes: Vec<(u16, &str)> = sizes.iter().map(|(s, name)| (*s, name.as_str())).collect();
        choice(
            ui,
            look,
            tr("Interface size"),
            &mut settings.ui_scale,
            &sizes,
        );
        if chrome::NDL_CONTROLS_POSSIBLE {
            choice(
                ui,
                look,
                tr("Window buttons"),
                &mut settings.window_controls,
                &[
                    (WindowControls::Nodalia, tr("Nodalia")),
                    (WindowControls::System, tr("The desktop's own")),
                ],
            );
        }
    });
    if nodalia_app_icon::installed(ui.ctx()) {
        let code = crate::i18n::current().code();
        ui.add_space(12.0);
        ui.label(
            egui::RichText::new(nodalia_app_icon::texts(code).title)
                .font(egui::FontId::new(13.5, look.regular.clone()))
                .color(color(look.palette.text_primary)),
        );
        ui.add_space(4.0);
        nodalia_app_icon::preferences(ui, code);
    }
    ui.add_space(12.0);
    rows::toggle(
        ui,
        look,
        tr("Compact layout"),
        Some(tr("Less room between rows and controls.")),
        &mut settings.compact,
    );
    rows::toggle(
        ui,
        look,
        tr("High contrast"),
        None,
        &mut settings.high_contrast,
    );
    rows::toggle(
        ui,
        look,
        tr("Reduce motion"),
        Some(tr("Panels and lists change at once, with no animation.")),
        &mut settings.reduced_motion,
    );
}

/// "System" and every language, by its own name.
fn languages() -> Vec<(Option<Lang>, &'static str)> {
    std::iter::once((None, tr("System")))
        .chain(Lang::ALL.iter().map(|&l| (Some(l), l.name())))
        .collect()
}

fn language(ui: &mut Ui, settings: &mut Settings, look: &Look) {
    office::settings(ui, "language", |ui| {
        choice(
            ui,
            look,
            tr("Language"),
            &mut settings.language,
            &languages(),
        );
        choice(
            ui,
            look,
            tr("Time format"),
            &mut settings.twelve_hours,
            &[(false, "15:45"), (true, "3:45 PM")],
        );
        choice(
            ui,
            look,
            tr("Date format"),
            &mut settings.date_format,
            &[
                (DateFormat::Words, tr("21 Dec 2026")),
                (DateFormat::DayFirst, "21/12/2026"),
                (DateFormat::MonthFirst, "12/21/2026"),
                (DateFormat::Iso, "2026-12-21"),
            ],
        );
    });
    ui.add_space(6.0);
    office::hint(
        ui,
        look,
        tr("Project templates are written in the language chosen when the project is created."),
    );
}

fn projects(ui: &mut Ui, settings: &mut Settings, look: &Look) {
    office::settings(ui, "projects", |ui| {
        choice(
            ui,
            look,
            tr("Start on"),
            &mut settings.start_page,
            &[
                (StartPage::Overview, tr("Overview")),
                (StartPage::MyTasks, tr("My tasks")),
            ],
        );
        choice(
            ui,
            look,
            tr("Project view"),
            &mut settings.project_view,
            &[
                (ProjectView::Board, tr("Board")),
                (ProjectView::List, tr("List")),
                (ProjectView::Milestones, tr("Milestones")),
                (ProjectView::Timeline, tr("Timeline")),
                (ProjectView::Insights, tr("Insights")),
                (ProjectView::Activity, tr("Activity")),
            ],
        );
    });
    ui.add_space(6.0);
    office::hint(ui, look, tr("Both apply the next time Hito opens."));
}

#[cfg(target_os = "linux")]
fn notifications(ui: &mut Ui, settings: &mut Settings, look: &Look) {
    rows::toggle(
        ui,
        look,
        tr("When a task is assigned to me"),
        Some(tr(
            "Notifications never include a task's title or its project.",
        )),
        &mut settings.notifications,
    );
}

fn account(ui: &mut Ui, settings: &mut Settings, look: &Look) {
    rows::toggle(
        ui,
        look,
        tr("Stay signed in on this computer"),
        Some(tr("When it is off, the session ends when the app closes.")),
        &mut settings.remember,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use nodalia_theme::enterprise::shell::layout::SETTINGS_COLUMN;

    #[test]
    fn no_pane_widens_the_settings_column() {
        let look = creator::Look::new(*nodalia_theme::Mode::Light.palette());
        for (pane, ..) in panes() {
            let ctx = egui::Context::default();
            let mut settings = Settings::default();
            let mut actions = Vec::new();
            let mut size = egui::Vec2::ZERO;
            for _ in 0..3 {
                let input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1176.0, 760.0),
                    )),
                    ..Default::default()
                };
                let mut output = ctx.run_ui(input, |ui| {
                    ui.scope(|ui| {
                        ui.set_width(SETTINGS_COLUMN);
                        show(ui, pane, &mut settings, &look, &mut actions);
                        size = ui.min_rect().size();
                    });
                });
                output.textures_delta.clear();
            }
            assert!(size.x <= SETTINGS_COLUMN + 1.0, "{pane}: {size:?}");
            assert!(size.y > 30.0, "{pane} draws nothing: {size:?}");
            assert!(actions.is_empty(), "{pane} changes settings by itself");
        }
    }
}
