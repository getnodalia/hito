//! Two-step verification in the Account dialog: turn it on with an authenticator app, keep the
//! recovery codes, get new ones, turn it off. Requests run on the network runtime and come back
//! as `Reply::Mfa*`; this module only draws and keeps the dialog's state.

use egui::{vec2, RichText, Sense, Ui};
use hito_protocol::{MfaSetup, MfaStatus};
use nodalia_theme::creator::{self as cr, Look};
use nodalia_theme::font_size;
use nodalia_theme::for_egui::color;

use crate::administration::{heading, note, password_field, warning};
use crate::app::Action;
use crate::dialogs::{field, label};
use crate::i18n::{tr, trf};

#[derive(Clone, Debug, Default)]
pub enum Stage {
    #[default]
    Overview,
    /// Asking the password before a new secret is made.
    Password,
    /// Showing the secret; waiting for the first code.
    Scan(MfaSetup),
    /// The recovery codes, shown once.
    Codes(Vec<String>),
    /// The password and a code, to turn it off.
    TurningOff,
    /// A code, to replace the recovery codes.
    NewCodes,
}

#[derive(Clone, Debug, Default)]
pub struct TwoStep {
    pub status: Option<MfaStatus>,
    pub stage: Stage,
    pub password: String,
    pub code: String,
    pub busy: bool,
    pub error: Option<String>,
}

impl TwoStep {
    /// Back to the overview, with nothing typed left behind.
    fn reset(&mut self, stage: Stage) {
        self.stage = stage;
        self.password.clear();
        self.code.clear();
        self.error = None;
    }

    pub fn loaded(&mut self, result: hito_client::Result<MfaStatus>) {
        match result {
            Ok(status) => self.status = Some(status),
            Err(e) => self.error = Some(describe(&e)),
        }
    }

    pub fn setup(&mut self, result: hito_client::Result<MfaSetup>) {
        self.busy = false;
        match result {
            Ok(setup) => {
                self.reset(Stage::Scan(setup));
            }
            Err(e) => self.error = Some(describe(&e)),
        }
    }

    /// The recovery codes arrived: the factor is on (or the codes were replaced).
    pub fn codes(&mut self, result: hito_client::Result<hito_protocol::MfaRecoveryCodes>) {
        self.busy = false;
        match result {
            Ok(codes) => {
                let left = u32::try_from(codes.recovery_codes.len()).unwrap_or(u32::MAX);
                self.status = Some(MfaStatus {
                    enabled: true,
                    recovery_codes_left: left,
                });
                self.reset(Stage::Codes(codes.recovery_codes));
            }
            Err(e) => self.error = Some(describe(&e)),
        }
    }

    pub fn disabled(&mut self, result: hito_client::Result<()>) {
        self.busy = false;
        match result {
            Ok(()) => {
                self.status = Some(MfaStatus {
                    enabled: false,
                    recovery_codes_left: 0,
                });
                self.reset(Stage::Overview);
            }
            Err(e) => self.error = Some(describe(&e)),
        }
    }
}

fn describe(e: &hito_client::ClientError) -> String {
    use hito_protocol::ErrorCode;
    match e.code() {
        Some(ErrorCode::Unauthenticated) => tr("The password is not right.").to_string(),
        Some(ErrorCode::Invalid) => {
            tr("That code is not valid. Check the time on this computer and try again.").to_string()
        }
        Some(ErrorCode::RateLimited) => tr("Too many attempts. Wait a minute.").to_string(),
        _ => crate::i18n::explain(e),
    }
}

/// A secret in groups of four, easier to type.
fn group(secret: &str) -> String {
    secret
        .as_bytes()
        .chunks(4)
        .map(|c| String::from_utf8_lossy(c).into_owned())
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn show(ui: &mut Ui, look: &Look, state: &mut TwoStep, actions: &mut Vec<Action>) {
    let p = &look.palette;
    heading(ui, look, tr("Two-step verification"));
    if let Some(error) = &state.error {
        warning(ui, look, error);
    }
    let Some(status) = state.status.clone() else {
        note(ui, look, tr("Loading…"));
        return;
    };
    match state.stage.clone() {
        Stage::Overview => {
            if status.enabled {
                note(
                    ui,
                    look,
                    &trf(
                        "On. Signing in asks for a code from your authenticator app. Recovery codes left: {}.",
                        &[&status.recovery_codes_left.to_string()],
                    ),
                );
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if cr::secondary_button(ui, look, tr("New recovery codes…"), true).clicked() {
                        state.reset(Stage::NewCodes);
                    }
                    if cr::secondary_button(ui, look, tr("Turn off…"), true).clicked() {
                        state.reset(Stage::TurningOff);
                    }
                });
            } else {
                note(
                    ui,
                    look,
                    tr("Ask for a code from an authenticator app when signing in, as well as the password. Turning it on signs your other devices out."),
                );
                ui.add_space(6.0);
                if cr::primary_button(ui, look, tr("Turn on…"), true).clicked() {
                    state.reset(Stage::Password);
                }
            }
        }
        Stage::Password => {
            label(ui, look, tr("Password"));
            let r = password_field(ui, look, &mut state.password);
            let ready = !state.password.is_empty() && !state.busy;
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if (cr::primary_button(ui, look, tr("Continue"), ready).clicked() || enter) && ready
                {
                    state.busy = true;
                    actions.push(Action::MfaSetup(state.password.clone()));
                }
                if cr::secondary_button(ui, look, tr("Cancel"), true).clicked() {
                    state.reset(Stage::Overview);
                }
            });
        }
        Stage::Scan(setup) => {
            note(
                ui,
                look,
                tr("Scan this code with an authenticator app (any app that supports TOTP), or type the key. Then enter the six digits it shows."),
            );
            ui.add_space(6.0);
            ui.vertical_centered(|ui| qr(ui, &setup.uri, 180.0));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(group(&setup.secret))
                        .monospace()
                        .size(font_size::SMALL)
                        .color(color(p.text_primary)),
                );
                if ui.small_button(tr("Copy")).clicked() {
                    actions.push(Action::Copy(setup.secret.clone()));
                }
            });
            label(ui, look, tr("Code from your authenticator app"));
            let r = field(ui, look, &mut state.code, "123456", false);
            let ready = state.code.trim().len() >= 6 && !state.busy;
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if (cr::primary_button(ui, look, tr("Turn on"), ready).clicked() || enter) && ready
                {
                    state.busy = true;
                    actions.push(Action::MfaEnable(state.code.trim().to_string()));
                }
                if cr::secondary_button(ui, look, tr("Cancel"), true).clicked() {
                    state.reset(Stage::Overview);
                }
            });
        }
        Stage::Codes(codes) => {
            note(
                ui,
                look,
                tr("Keep these recovery codes somewhere safe. Each one signs you in once if you lose your authenticator app. They are shown only now."),
            );
            ui.add_space(6.0);
            egui::Grid::new("mfa-recovery-codes")
                .num_columns(2)
                .spacing(vec2(16.0, 4.0))
                .show(ui, |ui| {
                    for pair in codes.chunks(2) {
                        for code in pair {
                            ui.label(RichText::new(code).monospace().color(color(p.text_primary)));
                        }
                        ui.end_row();
                    }
                });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if cr::secondary_button(ui, look, tr("Copy"), true).clicked() {
                    actions.push(Action::Copy(codes.join("\n")));
                }
                if cr::primary_button(ui, look, tr("Done"), true).clicked() {
                    state.reset(Stage::Overview);
                }
            });
        }
        Stage::TurningOff => {
            warning(
                ui,
                look,
                tr("Without it, anyone with your password can sign in."),
            );
            label(ui, look, tr("Password"));
            password_field(ui, look, &mut state.password);
            label(ui, look, tr("Code from your authenticator app"));
            let r = field(ui, look, &mut state.code, "123456", false);
            let ready = !state.password.is_empty() && state.code.trim().len() >= 6 && !state.busy;
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if (cr::primary_button(ui, look, tr("Turn off"), ready).clicked() || enter) && ready
                {
                    state.busy = true;
                    actions.push(Action::MfaDisable {
                        password: state.password.clone(),
                        code: state.code.trim().to_string(),
                    });
                }
                if cr::secondary_button(ui, look, tr("Cancel"), true).clicked() {
                    state.reset(Stage::Overview);
                }
            });
        }
        Stage::NewCodes => {
            note(
                ui,
                look,
                tr("The old recovery codes stop working. Enter a code from your authenticator app."),
            );
            label(ui, look, tr("Code from your authenticator app"));
            let r = field(ui, look, &mut state.code, "123456", false);
            let ready = state.code.trim().len() >= 6 && !state.busy;
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if (cr::primary_button(ui, look, tr("Make new codes"), ready).clicked() || enter)
                    && ready
                {
                    state.busy = true;
                    actions.push(Action::MfaNewCodes(state.code.trim().to_string()));
                }
                if cr::secondary_button(ui, look, tr("Cancel"), true).clicked() {
                    state.reset(Stage::Overview);
                }
            });
        }
    }
}

/// Draw `text` as a QR code, dark on a light square whatever the theme (scanners need it).
fn qr(ui: &mut Ui, text: &str, size: f32) {
    let Ok(code) = qrcode::QrCode::new(text.as_bytes()) else {
        return;
    };
    let width = code.width();
    let quiet = 2;
    let cells = width + quiet * 2;
    let (rect, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 8.0, egui::Color32::WHITE);
    let cell = size / cells as f32;
    for (i, c) in code.to_colors().iter().enumerate() {
        if *c == qrcode::Color::Dark {
            let (x, y) = (i % width + quiet, i / width + quiet);
            let min = rect.min + vec2(x as f32 * cell, y as f32 * cell);
            painter.rect_filled(
                egui::Rect::from_min_size(min, vec2(cell + 0.5, cell + 0.5)),
                0.0,
                egui::Color32::BLACK,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secrets_are_grouped_in_fours() {
        assert_eq!(group("ABCDEFGHIJ"), "ABCD EFGH IJ");
        assert_eq!(group(""), "");
    }

    #[test]
    fn turning_on_ends_on_the_codes_and_off_returns_to_the_overview() {
        let mut s = TwoStep {
            status: Some(MfaStatus {
                enabled: false,
                recovery_codes_left: 0,
            }),
            password: "secret".into(),
            code: "123456".into(),
            busy: true,
            ..TwoStep::default()
        };
        s.codes(Ok(hito_protocol::MfaRecoveryCodes {
            recovery_codes: vec!["a".into(), "b".into()],
        }));
        assert!(matches!(s.stage, Stage::Codes(ref c) if c.len() == 2));
        assert!(s.status.as_ref().is_some_and(|m| m.enabled));
        assert!(s.password.is_empty() && s.code.is_empty() && !s.busy);
        s.disabled(Ok(()));
        assert!(matches!(s.stage, Stage::Overview));
        assert!(s.status.as_ref().is_some_and(|m| !m.enabled));
    }
}
