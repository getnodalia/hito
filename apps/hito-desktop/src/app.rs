//! The app: which screen is showing, the replies coming back from the network, and the actions
//! the screens ask for. Drawing lives in `signin.rs`, `view.rs`, `pages.rs`, `detail.rs`,
//! `dialogs.rs` and `backstage.rs`; they read the state and return [`Action`]s, which this file
//! carries out after the frame is drawn.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use hito_client::{Client, ClientError, Realtime, RealtimeEvent, Secure};
use hito_core::{Attachment, Recurrence, Repeat, Role};
use hito_core::{
    CommentId, IntegrationId, MilestoneId, Priority, ProjectId, Status, TaskId, TokenId, UserId,
    WorkspaceId,
};
use hito_protocol::{
    ActivityKind, ChecklistItem, CreateInviteRequest, CreateWebhookRequest, ErrorCode,
    MilestoneContent, MoveTaskRequest, RegisterRequest, ServerInfo, SessionResponse, Task,
    TaskContent,
};
use nodalia_theme::creator::Look;
use nodalia_theme::for_egui::{self, Appearance};
use nodalia_theme::{Accent, Mode};

use crate::dialogs::Dialog;
use crate::i18n::{self, tr, trf};
use crate::model::{Connection, Effect, Model, Opened, Page, Tab};
use crate::net::{self, Net, Reply, TaskFields};
use crate::settings::{self, SavedSession, Settings, Theme, WindowControls};
use crate::templates::Kind;
use crate::{backstage, chrome, dates, signin, view};

const TOAST_SECONDS: f64 = 6.0;
/// At most one "task assigned to you" notification in this many seconds.
#[cfg(target_os = "linux")]
const NOTIFY_EVERY: f64 = 30.0;

pub struct App {
    pub net: Net,
    pub dir: Option<PathBuf>,
    pub settings: Settings,
    pub screen: Screen,
    pub toasts: Vec<Toast>,
    applied: Option<(Theme, bool, bool, bool, u16)>,
    decorated: Option<bool>,
    updates: crate::updates::Runtime,
    #[cfg(target_os = "linux")]
    menu: Option<crate::linux_menu::GlobalMenu>,
}

#[allow(clippy::large_enum_variant)]
pub enum Screen {
    SignIn(signin::Form),
    /// Checking a saved session.
    Restoring,
    Main(Box<Main>),
}

pub struct Toast {
    pub text: String,
    pub until: f64,
}

/// The pages drawn over the whole window: for now only Home (start a project from a template,
/// recent projects). Preferences, shortcuts and About are dialogs, as in the rest of the suite.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Backstage {
    Home,
}

/// The open task's fields as they are being edited, saved together.
#[derive(Clone, Debug, PartialEq)]
pub struct Editor {
    pub id: TaskId,
    pub project: ProjectId,
    /// False while this device has no key to open the task: nothing can be edited.
    pub readable: bool,
    pub title: String,
    pub description: String,
    pub labels: String,
    pub checklist: Vec<ChecklistItem>,
    pub new_item: String,
    pub status: Status,
    pub priority: Priority,
    pub assignee: Option<UserId>,
    pub milestone: Option<MilestoneId>,
    pub due: String,
    /// The day work starts (`YYYY-MM-DD`), for the timeline.
    pub start: String,
    /// Effort in points, as typed.
    pub estimate: String,
    /// The tasks this one waits for.
    pub blocked_by: Vec<TaskId>,
    /// The task chosen in the "add a blocker" list.
    pub blocker_pick: Option<TaskId>,
    /// How often the task comes back; `None` when it does not.
    pub repeat: Option<Repeat>,
    /// Steps between two occurrences, as typed.
    pub repeat_interval: String,
    /// The last day a new occurrence may fall on (`YYYY-MM-DD`); empty repeats for ever.
    pub repeat_until: String,
    /// Files attached to the task.
    pub attachments: Vec<Attachment>,
    /// Attached files taken off the task: deleted from the server once the task is saved.
    pub removed_files: Vec<i64>,
    /// Files being encrypted and uploaded now.
    pub uploading: u32,
    pub dirty: bool,
    pub saving: bool,
}

impl Editor {
    pub fn of(task: &Task, content: Option<&TaskContent>) -> Editor {
        let c = content.cloned().unwrap_or_default();
        Editor {
            id: task.id,
            project: task.project_id,
            readable: content.is_some(),
            title: c.title,
            description: c.description,
            labels: c.labels.join(", "),
            checklist: c.checklist,
            new_item: String::new(),
            status: task.status,
            priority: task.priority,
            assignee: task.assignee_id,
            milestone: task.milestone_id,
            due: task.due_at.map(dates::date_text).unwrap_or_default(),
            start: c.start_at.map(dates::date_text).unwrap_or_default(),
            estimate: c.estimate.map(|e| e.to_string()).unwrap_or_default(),
            blocked_by: c.blocked_by,
            blocker_pick: None,
            repeat: c.recurrence.map(|r| r.every),
            repeat_interval: c
                .recurrence
                .map_or_else(|| "1".to_string(), |r| r.interval.to_string()),
            repeat_until: c
                .recurrence
                .and_then(|r| r.until)
                .and_then(dates::date_of_day)
                .map(|d| d.format("%Y-%m-%d").to_string())
                .unwrap_or_default(),
            attachments: c.attachments,
            removed_files: Vec::new(),
            uploading: 0,
            dirty: false,
            saving: false,
        }
    }

    /// The text to seal, or what is wrong with the planning fields.
    pub fn content(&self) -> Result<TaskContent, &'static str> {
        let estimate = match self.estimate.trim() {
            "" => None,
            n => Some(
                n.parse::<u32>()
                    .map_err(|_| tr("Write the estimate as a whole number."))?,
            ),
        };
        let start_at =
            dates::parse_start(&self.start).ok_or(tr("Write the date as YYYY-MM-DD."))?;
        let recurrence = self.recurrence()?;
        Ok(TaskContent {
            title: self.title.trim().to_string(),
            description: self.description.clone(),
            labels: split_labels(&self.labels),
            checklist: self.checklist.clone(),
            estimate,
            start_at,
            blocked_by: self.blocked_by.clone(),
            recurrence,
            attachments: self.attachments.clone(),
        })
    }

    /// How the task repeats, or what is wrong with the fields that say so.
    pub fn recurrence(&self) -> Result<Option<Recurrence>, &'static str> {
        recurrence_of(self.repeat, &self.repeat_interval, &self.repeat_until)
    }

    /// The fields to save, or what is wrong with them.
    pub fn fields(&self) -> Result<TaskFields, &'static str> {
        let due_at = dates::parse_date(&self.due).ok_or(tr("Write the date as YYYY-MM-DD."))?;
        Ok(TaskFields {
            status: self.status,
            priority: self.priority,
            assignee: self.assignee,
            milestone: self.milestone,
            due_at,
        })
    }
}

/// How a task repeats from what was chosen and typed, or what is wrong with it.
pub fn recurrence_of(
    every: Option<Repeat>,
    interval: &str,
    until: &str,
) -> Result<Option<Recurrence>, &'static str> {
    let Some(every) = every else {
        return Ok(None);
    };
    let interval = match interval.trim().parse::<u32>() {
        Ok(n) if (1..=hito_core::recur::INTERVAL_MAX).contains(&n) => n,
        _ => return Err(tr("Write how often it repeats as a number from 1 to 99.")),
    };
    let until = match until.trim() {
        "" => None,
        text => {
            let date = chrono::NaiveDate::parse_from_str(text, "%Y-%m-%d")
                .map_err(|_| tr("Write the date as YYYY-MM-DD."))?;
            Some(i64::from(chrono::Datelike::num_days_from_ce(&date)) - 719_163)
        }
    };
    Ok(Some(Recurrence {
        every,
        interval,
        until,
    }))
}

/// Labels typed as one line, separated by commas.
pub fn split_labels(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for l in text.split(',').map(str::trim).filter(|l| !l.is_empty()) {
        if !out.iter().any(|o| o == l) {
            out.push(l.to_string());
        }
    }
    out
}

/// The signed-in state.
pub struct Main {
    pub client: Client,
    /// This device's end-to-end encryption: every task is sealed and opened through it.
    pub secure: Secure,
    pub model: Model,
    pub realtime: Option<Realtime>,
    pub page: Page,
    pub tab: Tab,
    /// The page the first workspace opens on, from Preferences; the overview after that.
    pub start_page: Page,
    /// The task in the detail panel.
    pub task: Option<TaskId>,
    pub editor: Option<Editor>,
    pub comment: String,
    /// Unsent titles in each column's "Add a task" field.
    pub quick_add: HashMap<(ProjectId, Status), String>,
    /// The board and timeline show their filters.
    pub filters_open: bool,
    pub search: String,
    pub focus_search: bool,
    /// Narrowing and ordering of the open project's tasks.
    pub filters: crate::filters::Filters,
    pub dialog: Option<Dialog>,
    /// The page of Preferences on screen.
    pub pane: &'static str,
    /// The projects list on the overview shows the archived ones too.
    pub all_projects: bool,
    /// The project opened last, where "Projects" on the rail goes back to.
    pub last_project: Option<ProjectId>,
    pub backstage: Option<Backstage>,
    /// The card being dragged on the board.
    pub drag: Option<TaskId>,
    /// Projects being loaded.
    pub loading: HashSet<ProjectId>,
    /// Things to tell the person, shown as toasts.
    pub notices: Vec<String>,
    #[cfg(target_os = "linux")]
    last_notification: Option<f64>,
}

/// Something a screen asked for.
#[derive(Clone, Debug)]
pub enum Action {
    /// "Check for updates…" in the main menu.
    CheckForUpdates,
    SelectWorkspace(WorkspaceId),
    ShowPage(Page),
    ShowTab(Tab),
    OpenTask(TaskId),
    CloseTask,
    SaveTask,
    /// Save one field change at once (status from a checkbox, a dragged card).
    MoveTask {
        id: TaskId,
        status: Status,
    },
    AskDeleteTask(TaskId),
    DeleteTask(TaskId),
    QuickAdd(ProjectId, Status),
    CreateTask {
        project: ProjectId,
        title: String,
        status: Status,
        priority: Priority,
        assignee: Option<UserId>,
        milestone: Option<MilestoneId>,
        due_at: Option<i64>,
    },
    PostComment,
    DeleteComment(CommentId),
    /// Pick files, encrypt them and attach them to the open task.
    AttachFiles,
    /// Download, decrypt and save an attached file.
    SaveAttachment(Attachment),
    CreateProject {
        name: String,
        description: String,
        template: Kind,
    },
    SaveProject {
        id: ProjectId,
        name: String,
        description: String,
        archived: bool,
    },
    SetGuest {
        project: ProjectId,
        user: UserId,
        allowed: bool,
    },
    SaveMilestone {
        project: ProjectId,
        id: Option<MilestoneId>,
        name: String,
        description: String,
        due_at: Option<i64>,
    },
    DeleteMilestone(MilestoneId),
    CreateWorkspace(String),
    JoinWorkspace(String),
    CreateInvite {
        guest: bool,
        hours: u32,
        uses: u32,
    },
    OpenIntegrations,
    OpenWorkspaceSettings,
    OpenAccount,
    RenameWorkspace {
        id: WorkspaceId,
        name: String,
    },
    SetMemberRole {
        ws: WorkspaceId,
        user: UserId,
        role: Role,
    },
    RemoveMember {
        ws: WorkspaceId,
        user: UserId,
    },
    LeaveWorkspace(WorkspaceId),
    DeleteWorkspace {
        ws: WorkspaceId,
        name: String,
    },
    SaveProfile(String),
    ChangePassword {
        current: String,
        new: String,
    },
    RevokeOtherSessions(String),
    MfaSetup(String),
    MfaEnable(String),
    MfaDisable {
        password: String,
        code: String,
    },
    MfaNewCodes(String),
    DeleteAccount {
        password: String,
        username: String,
    },
    CreateToken(String),
    RevokeToken(TokenId),
    CreateWebhook {
        name: String,
        url: String,
        project: Option<ProjectId>,
        events: Vec<ActivityKind>,
        secret: String,
    },
    DeleteWebhook(IntegrationId),
    OlderActivity(ProjectId),
    Refresh,
    Dialog(Dialog),
    CloseDialog,
    ShowPane(&'static str),
    AllProjects(bool),
    Backstage(Option<Backstage>),
    NewTaskDialog,
    Logout,
    Quit,
    SettingsChanged,
    /// Put text on the clipboard and say so.
    Copy(String),
    // Sign-in screen.
    CheckServer,
    SignIn,
}

impl Action {
    /// The action behind a global-menu item.
    pub fn from_menu(id: &str) -> Option<Action> {
        Some(match id {
            "new-task" => Action::NewTaskDialog,
            "new-project" => Action::Dialog(Dialog::new_project()),
            "home" => Action::Backstage(Some(Backstage::Home)),
            "preferences" => Action::Dialog(Dialog::Preferences),
            "shortcuts" => Action::Dialog(Dialog::Shortcuts),
            "about" => Action::Dialog(Dialog::About),
            "updates" => Action::CheckForUpdates,
            "overview" => Action::ShowPage(Page::Overview),
            "my-tasks" => Action::ShowPage(Page::MyTasks),
            "board" => Action::ShowTab(Tab::Board),
            "list" => Action::ShowTab(Tab::List),
            "milestones" => Action::ShowTab(Tab::Milestones),
            "timeline" => Action::ShowTab(Tab::Timeline),
            "insights" => Action::ShowTab(Tab::Insights),
            "activity" => Action::ShowTab(Tab::Activity),
            "palette" => Action::Dialog(Dialog::Palette {
                query: String::new(),
                selected: 0,
            }),
            "refresh" => Action::Refresh,
            "integrations" => Action::OpenIntegrations,
            "workspace-settings" => Action::OpenWorkspaceSettings,
            "account" => Action::OpenAccount,
            "logout" => Action::Logout,
            "quit" => Action::Quit,
            _ => return None,
        })
    }
}

fn start_page(page: settings::StartPage) -> Page {
    match page {
        settings::StartPage::Overview => Page::Overview,
        settings::StartPage::MyTasks => Page::MyTasks,
    }
}

fn project_tab(view: settings::ProjectView) -> Tab {
    use settings::ProjectView as V;
    match view {
        V::Board => Tab::Board,
        V::List => Tab::List,
        V::Milestones => Tab::Milestones,
        V::Timeline => Tab::Timeline,
        V::Insights => Tab::Insights,
        V::Activity => Tab::Activity,
    }
}

/// The interface's fonts: Nodalia Arco (Arco Mono for code), with egui's own behind them for the
/// signs they lack.
fn fonts() -> egui::FontDefinitions {
    let mut fonts = egui::FontDefinitions::default();
    nodalia_arco::install!(egui, fonts, UI);
    fonts
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> std::io::Result<App> {
        cc.egui_ctx.set_fonts(fonts());
        let dir = settings::dir();
        let settings = Settings::load(dir.as_deref());
        i18n::set(settings.language.unwrap_or_else(i18n::Lang::system));
        dates::set(settings.twelve_hours, settings.date_format);
        let net = Net::new(cc.egui_ctx.clone())?;
        let mut app = App {
            net,
            dir,
            screen: Screen::SignIn(signin::Form::new(&settings)),
            settings,
            toasts: Vec::new(),
            applied: None,
            decorated: None,
            updates: crate::updates::Runtime::default(),
            #[cfg(target_os = "linux")]
            menu: crate::linux_menu::install(
                &cc.egui_ctx,
                std::env::var_os("WAYLAND_DISPLAY").is_some_and(|d| !d.is_empty()),
            ),
        };
        app.apply_appearance(&cc.egui_ctx);
        app.updates.start(false);
        if let Some(saved) = settings::load_session(app.dir.as_deref()) {
            app.restore(saved);
        } else {
            app.check_server();
        }
        Ok(app)
    }

    pub fn ndl_controls(&self) -> bool {
        chrome::draws_frame(self.settings.window_controls == WindowControls::Nodalia)
    }

    /// The colours to draw with, following the system theme when asked to.
    pub fn look(&self, ctx: &egui::Context) -> (Look, Mode) {
        let mode = mode_for(
            ctx.theme() == egui::Theme::Dark,
            self.settings.high_contrast,
        );
        (Look::new(mode.palette_with(Accent::Hito)), mode)
    }

    fn apply_appearance(&mut self, ctx: &egui::Context) {
        let key = (
            self.settings.theme,
            self.settings.high_contrast,
            self.settings.reduced_motion,
            self.settings.compact,
            self.settings.ui_scale,
        );
        if self.applied == Some(key) {
            return;
        }
        self.applied = Some(key);
        ctx.set_zoom_factor(self.settings.zoom());
        let appearance = |dark: bool| Appearance {
            mode: mode_for(dark, self.settings.high_contrast),
            accent: Accent::Hito,
            reduced_motion: self.settings.reduced_motion,
            density: if self.settings.compact {
                nodalia_theme::Density::COMPACT
            } else {
                nodalia_theme::Density::REGULAR
            },
        };
        match self.settings.theme {
            Theme::System => for_egui::apply_system(ctx, &appearance(false)),
            Theme::Light => for_egui::apply(ctx, &appearance(false)),
            Theme::Dark => for_egui::apply(ctx, &appearance(true)),
        }
    }

    pub fn toast(&mut self, text: impl Into<String>, now: f64) {
        self.toasts.push(Toast {
            text: text.into(),
            until: now + TOAST_SECONDS,
        });
        if self.toasts.len() > 4 {
            self.toasts.remove(0);
        }
    }

    fn save_settings(&mut self, now: f64) {
        if let Err(e) = self.settings.save(self.dir.as_deref()) {
            tracing::warn!(error = %e, "could not save the settings");
            self.toast(crate::i18n::explain_io(&e), now);
        }
    }

    // --- Sign-in -------------------------------------------------------------------------------

    fn restore(&mut self, saved: SavedSession) {
        let client = match hito_client::parse_server_url(&saved.server).and_then(Client::new) {
            Ok(c) => c.with_token(saved.token),
            Err(_) => {
                settings::forget_session(self.dir.as_deref());
                return;
            }
        };
        self.screen = Screen::Restoring;
        let dir = self.dir.clone();
        self.net.run(async move {
            let result = async {
                let user = client.me().await?;
                let path = settings::device_path(dir.as_deref(), client.base().as_str(), user.id);
                let secure = Secure::open(&client, user.id, path).await?;
                Ok((client, user, secure))
            }
            .await;
            Reply::Restored(result)
        });
    }

    fn check_server(&mut self) {
        let Screen::SignIn(form) = &mut self.screen else {
            return;
        };
        let address = form.server.trim().to_string();
        if address.is_empty() || form.info_for == address {
            return;
        }
        form.info_for = address.clone();
        form.info = None;
        let Ok(client) = hito_client::parse_server_url(&address).and_then(Client::new) else {
            return;
        };
        self.net
            .run(async move { Reply::ServerInfo(address, client.server_info().await) });
    }

    fn sign_in(&mut self) {
        let Screen::SignIn(form) = &mut self.screen else {
            return;
        };
        if form.busy {
            return;
        }
        let client = match hito_client::parse_server_url(&form.server).and_then(Client::new) {
            Ok(c) => c,
            Err(e) => {
                form.error = Some(crate::i18n::explain(&e));
                return;
            }
        };
        form.busy = true;
        form.error = None;
        let username = form.username.trim().to_lowercase();
        let password = form.password.clone();
        let code = form.code.trim().to_string();
        let (totp, recovery_code) = match (form.mfa, form.use_recovery) {
            (false, _) => (None, None),
            (true, false) => (Some(code), None),
            (true, true) => (None, Some(code)),
        };
        // A device kept on disk only when the session is: otherwise it lives as long as the window.
        let dir = self.settings.remember.then(|| self.dir.clone()).flatten();
        let secured = move |client: Client, session: SessionResponse| async move {
            let path =
                settings::device_path(dir.as_deref(), client.base().as_str(), session.user.id);
            let secure = Secure::open(&client, session.user.id, path).await?;
            Ok((client, session, secure))
        };
        if form.register {
            let request = RegisterRequest {
                username,
                display_name: form.display_name.trim().to_string(),
                password,
                invite_code: Some(form.invite.trim().to_string()).filter(|c| !c.is_empty()),
            };
            self.net.run(async move {
                let result = match client.register(&request).await {
                    Ok((client, session)) => secured(client, session).await,
                    Err(e) => Err(e),
                };
                Reply::SignedIn(result)
            });
        } else {
            self.net.run(async move {
                let request = hito_protocol::LoginRequest {
                    username,
                    password,
                    totp,
                    recovery_code,
                };
                let result = match client.login_with(&request).await {
                    Ok((client, session)) => secured(client, session).await,
                    Err(e) => Err(e),
                };
                Reply::SignedIn(result)
            });
        }
    }

    fn enter(
        &mut self,
        client: Client,
        secure: Secure,
        me: hito_protocol::User,
        remember_token: Option<String>,
        now: f64,
    ) {
        if let Some(token) = remember_token {
            let saved = SavedSession {
                server: client.base().to_string(),
                token,
            };
            if self.settings.remember {
                if let Err(e) = settings::save_session(self.dir.as_deref(), &saved) {
                    self.toast(crate::i18n::explain_io(&e), now);
                }
            } else {
                settings::forget_session(self.dir.as_deref());
            }
        }
        let realtime = self.net.realtime(&client, &secure);
        let fetch = client.clone();
        self.net
            .run(async move { Reply::Workspaces(fetch.workspaces().await) });
        let my = secure.clone();
        self.net
            .run(async move { Reply::MyTasks(net::my_tasks(&my).await) });
        self.screen = Screen::Main(Box::new(Main {
            client,
            secure,
            model: Model::new(me),
            realtime: Some(realtime),
            page: start_page(self.settings.start_page),
            start_page: start_page(self.settings.start_page),
            tab: project_tab(self.settings.project_view),
            task: None,
            editor: None,
            comment: String::new(),
            quick_add: HashMap::new(),
            filters_open: false,
            search: String::new(),
            focus_search: false,
            filters: crate::filters::Filters::default(),
            dialog: None,
            pane: "appearance",
            all_projects: false,
            last_project: None,
            backstage: None,
            drag: None,
            loading: HashSet::new(),
            notices: Vec::new(),
            #[cfg(target_os = "linux")]
            last_notification: None,
        }));
    }

    fn sign_out(&mut self, notice: Option<&str>) {
        settings::forget_session(self.dir.as_deref());
        let mut form = signin::Form::new(&self.settings);
        form.notice = notice.map(str::to_string);
        self.screen = Screen::SignIn(form);
        self.check_server();
    }

    // --- Replies -------------------------------------------------------------------------------

    pub fn handle_replies(&mut self, now: f64) {
        for reply in self.net.poll() {
            self.handle(reply, now);
        }
    }

    fn handle(&mut self, reply: Reply, now: f64) {
        match reply {
            Reply::ServerInfo(address, result) => {
                if let Screen::SignIn(form) = &mut self.screen {
                    if form.info_for == address {
                        form.info = Some(result.map_err(|e| crate::i18n::explain(&e)));
                    }
                }
            }
            Reply::SignedIn(result) => match result {
                Ok((client, session, secure)) => {
                    if let Screen::SignIn(form) = &self.screen {
                        self.settings.server = form.server.trim().to_string();
                        self.settings.username = session.user.username.clone();
                        self.save_settings(now);
                    }
                    self.enter(client, secure, session.user, Some(session.token), now);
                }
                Err(e) => {
                    if let Screen::SignIn(form) = &mut self.screen {
                        form.busy = false;
                        if e.code() == Some(hito_protocol::ErrorCode::MfaRequired) {
                            // The password was right: keep it and ask for the second factor.
                            form.error = form.mfa.then(|| {
                                tr("That code is not valid. Check the time on this computer and try again.")
                                    .to_string()
                            });
                            form.mfa = true;
                            form.code.clear();
                        } else {
                            form.error = Some(crate::i18n::explain(&e));
                            form.password.clear();
                        }
                    }
                }
            },
            Reply::Restored(result) => match result {
                Ok((client, user, secure)) => self.enter(client, secure, user, None, now),
                Err(e) if e.is_unauthenticated() => {
                    self.sign_out(Some(tr("Signed out. Sign in again.")))
                }
                Err(e) => {
                    let mut form = signin::Form::new(&self.settings);
                    form.error = Some(crate::i18n::explain(&e));
                    self.screen = Screen::SignIn(form);
                }
            },
            Reply::LoggedOut => {}
            Reply::AccountDeleted(result) => match result {
                Ok(()) => {
                    if let Screen::Main(main) = &mut self.screen {
                        if let Some(rt) = main.realtime.take() {
                            rt.close();
                        }
                        if let Some(path) = settings::device_path(
                            self.dir.as_deref(),
                            main.client.base().as_str(),
                            main.model.me.id,
                        ) {
                            Secure::wipe(&path);
                        }
                    }
                    self.sign_out(Some(tr("Your account was deleted.")));
                }
                Err(e) => self.toast(crate::i18n::explain(&e), now),
            },
            other => {
                let notify = self.settings.notifications;
                let Screen::Main(main) = &mut self.screen else {
                    return;
                };
                let result = main.handle(&self.net, other, now, notify);
                let notices = std::mem::take(&mut main.notices);
                for text in notices {
                    self.toast(text, now);
                }
                if let Err(e) = result {
                    if e.is_unauthenticated() {
                        self.sign_out(Some(tr("Signed out. Sign in again.")));
                    } else {
                        self.toast(crate::i18n::explain(&e), now);
                    }
                }
            }
        }
    }

    // --- Actions -------------------------------------------------------------------------------

    pub fn act(&mut self, ctx: &egui::Context, actions: Vec<Action>, now: f64) {
        for action in actions {
            match action {
                Action::CheckServer => self.check_server(),
                Action::SignIn => self.sign_in(),
                Action::Copy(text) => {
                    ctx.copy_text(text);
                    self.toast(tr("Copied."), now);
                }
                Action::Quit => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                Action::CheckForUpdates => self.updates.start(true),
                Action::SettingsChanged => {
                    i18n::set(self.settings.language.unwrap_or_else(i18n::Lang::system));
                    dates::set(self.settings.twelve_hours, self.settings.date_format);
                    self.apply_appearance(ctx);
                    if !self.settings.remember {
                        settings::forget_session(self.dir.as_deref());
                    } else if let Screen::Main(main) = &self.screen {
                        if let Some(token) = main.client.token() {
                            let saved = SavedSession {
                                server: main.client.base().to_string(),
                                token: token.to_string(),
                            };
                            let _ = settings::save_session(self.dir.as_deref(), &saved);
                        }
                    }
                    self.save_settings(now);
                }
                Action::Logout => {
                    if let Screen::Main(main) = &mut self.screen {
                        if let Some(rt) = main.realtime.take() {
                            rt.close();
                        }
                        let client = main.client.clone();
                        // Logging out ends this device: its keys go too.
                        if let Some(path) = settings::device_path(
                            self.dir.as_deref(),
                            client.base().as_str(),
                            main.model.me.id,
                        ) {
                            Secure::wipe(&path);
                        }
                        self.net.run(async move {
                            let _ = client.logout().await;
                            Reply::LoggedOut
                        });
                    }
                    self.sign_out(None);
                }
                other => {
                    if let Screen::Main(main) = &mut self.screen {
                        main.act(&self.net, other, now);
                        let notices = std::mem::take(&mut main.notices);
                        for text in notices {
                            self.toast(text, now);
                        }
                    }
                }
            }
        }
    }
}

fn mode_for(dark: bool, high_contrast: bool) -> Mode {
    match (dark, high_contrast) {
        (false, false) => Mode::Light,
        (true, false) => Mode::Dark,
        (false, true) => Mode::LightHc,
        (true, true) => Mode::DarkHc,
    }
}

impl Main {
    fn handle(
        &mut self,
        net: &Net,
        reply: Reply,
        now: f64,
        notify: bool,
    ) -> Result<(), ClientError> {
        let result = self.handle_reply(net, reply, now, notify);
        // Once per session: new projects would silently be classical otherwise.
        if std::mem::take(&mut self.model.downgrade_unseen) {
            self.notices.push(
                tr("This server stopped accepting post-quantum keys it accepted before. New projects will not be protected until it is fixed.")
                    .to_owned(),
            );
        }
        result
    }

    fn handle_reply(
        &mut self,
        net: &Net,
        reply: Reply,
        now: f64,
        notify: bool,
    ) -> Result<(), ClientError> {
        match reply {
            Reply::Workspaces(result) => {
                if let Some(pick) = self.model.set_workspaces(result?) {
                    self.select_workspace(net, pick);
                }
            }
            Reply::WorkspaceOpened(result) => {
                let ws = result?;
                self.dialog = None;
                let id = ws.id;
                let mut list = self.model.workspaces.clone();
                if !list.iter().any(|w| w.id == id) {
                    list.push(ws);
                }
                self.model.set_workspaces(list);
                self.select_workspace(net, id);
            }
            Reply::Projects(ws, result) => {
                let (list, opened) = result?;
                self.model.absorb(opened);
                self.model.set_projects(ws, list);
                if self.model.workspace == Some(ws) {
                    self.load_dashboard(net);
                }
            }
            Reply::Members(ws, result) => self.model.set_members(ws, result?),
            Reply::Board(id, result) => {
                self.loading.remove(&id);
                match result {
                    Ok((loaded, opened)) => {
                        self.model.absorb(opened);
                        self.model.set_board(
                            loaded.project,
                            loaded.tasks,
                            loaded.milestones,
                            loaded.activity,
                        );
                        self.refresh_editor();
                    }
                    Err(e) if e.code() == Some(ErrorCode::NotFound) => {
                        if self.page == Page::Project(id) {
                            self.page = Page::Overview;
                        }
                        self.notices
                            .push(tr("That project is no longer available.").to_string());
                    }
                    Err(e) => return Err(e),
                }
            }
            Reply::OlderActivity(id, result) => {
                let (list, opened) = result?;
                self.model.absorb(opened);
                self.model.add_older_activity(id, list);
            }
            Reply::MyTasks(result) => {
                let (list, opened) = result?;
                self.model.absorb(opened);
                self.model.set_my_tasks(list);
            }
            Reply::Comments(task, result) => {
                let (list, opened) = result?;
                self.model.absorb(opened);
                self.model.set_comments(task, list);
            }
            Reply::ProjectSaved(result) => {
                let (project, opened) = result?;
                self.dialog = None;
                self.model.absorb(opened);
                let id = project.id;
                let ws = project.workspace_id;
                let mut list = self.model.projects.get(&ws).cloned().unwrap_or_default();
                list.retain(|p| p.id != id);
                list.push(project);
                self.model.set_projects(ws, list);
                self.show_page(net, Page::Project(id));
                self.load_board(net, id);
            }
            Reply::TaskSaved(result) => {
                let (task, opened) = match result {
                    Ok(r) => r,
                    Err(e) => {
                        if let Some(editor) = &mut self.editor {
                            editor.saving = false;
                        }
                        return Err(e);
                    }
                };
                self.model.absorb(opened);
                let id = task.id;
                let effects = self.model.upsert_task(task);
                self.run_effects(net, effects, now, false);
                let mut removed = Vec::new();
                if let Some(editor) = &mut self.editor {
                    if editor.id == id && editor.saving {
                        editor.saving = false;
                        editor.dirty = false;
                        removed = std::mem::take(&mut editor.removed_files);
                    }
                }
                if !removed.is_empty() {
                    // The task no longer points at these files: they can go.
                    let client = self.client.clone();
                    net.run(async move {
                        for file in removed {
                            let _ = client.delete_file(file).await;
                        }
                        Reply::Done(Ok(()))
                    });
                }
                self.refresh_editor();
            }
            Reply::MilestoneSaved(result) => {
                let (milestone, opened) = result?;
                self.dialog = None;
                self.model.absorb(opened);
                self.model.upsert_milestone(milestone);
            }
            Reply::CommentPosted(result) => {
                let (comment, opened) = result?;
                self.model.absorb(opened);
                self.model.add_comment(comment);
            }
            Reply::Invite(result) => {
                let invite = result?;
                if let Some(Dialog::Invite { invite: slot, .. }) = &mut self.dialog {
                    *slot = Some(invite);
                }
            }
            Reply::Tokens(result) => self.model.tokens = result?,
            Reply::TokenCreated(result) => {
                let created = result?;
                self.model.tokens.push(created.info);
                if let Some(Dialog::Integrations(d)) = &mut self.dialog {
                    d.secret = Some(created.token);
                    d.token_name.clear();
                }
            }
            Reply::Webhooks(result) => self.model.webhooks = result?,
            Reply::WebhookCreated(result) => {
                let created = result?;
                self.model.webhooks.push(created.webhook);
                if let Some(Dialog::Integrations(d)) = &mut self.dialog {
                    d.secret = Some(created.secret);
                    d.hook_name.clear();
                    d.hook_url.clear();
                    d.hook_secret.clear();
                }
            }
            Reply::Done(result) => result?,
            Reply::WorkspaceRenamed(result) => {
                // Asking for a password again answers "unauthenticated" when it is wrong, which
                // must never sign this person out: these replies report instead of returning.
                match result {
                    Ok(ws) => {
                        let mut list = self.model.workspaces.clone();
                        if let Some(slot) = list.iter_mut().find(|w| w.id == ws.id) {
                            *slot = ws;
                        }
                        self.model.set_workspaces(list);
                        if let Some(Dialog::Workspace(form)) = &mut self.dialog {
                            form.seeded = false;
                        }
                        self.notices.push(tr("Workspace renamed.").to_string());
                    }
                    Err(e) => self.notices.push(crate::i18n::explain(&e)),
                }
            }
            Reply::MembersChanged(ws, result) => match result {
                Ok(()) => self.load_members(net, ws),
                Err(e) => {
                    self.notices.push(crate::i18n::explain(&e));
                    self.load_members(net, ws);
                }
            },
            Reply::WorkspaceGone(result) => match result {
                Ok(()) => {
                    self.dialog = None;
                    let client = self.client.clone();
                    net.run(async move { Reply::Workspaces(client.workspaces().await) });
                }
                Err(e) => self.notices.push(crate::i18n::explain(&e)),
            },
            Reply::ProfileSaved(result) => match result {
                Ok(user) => {
                    self.model.me = user;
                    let ids: Vec<_> = self.model.workspaces.iter().map(|w| w.id).collect();
                    for ws in ids {
                        self.load_members(net, ws);
                    }
                    self.notices.push(tr("Name saved.").to_string());
                }
                Err(e) => self.notices.push(crate::i18n::explain(&e)),
            },
            Reply::PasswordChanged(result) => match result {
                Ok(()) => {
                    if let Some(Dialog::Account(form)) = &mut self.dialog {
                        form.current.clear();
                        form.new_password.clear();
                    }
                    self.notices
                        .push(tr("Password changed. Other devices were signed out.").to_string());
                }
                Err(e) => self.notices.push(crate::i18n::explain(&e)),
            },
            Reply::SessionsRevoked(result) => match result {
                Ok(()) => {
                    if let Some(Dialog::Account(form)) = &mut self.dialog {
                        form.sessions_password.clear();
                    }
                    self.notices
                        .push(tr("Signed out of your other devices.").to_string());
                }
                Err(e) => self.notices.push(crate::i18n::explain(&e)),
            },
            Reply::MfaStatus(result) => {
                if let Some(Dialog::Account(form)) = &mut self.dialog {
                    form.two_step.loaded(result);
                }
            }
            Reply::MfaSetup(result) => {
                if let Some(Dialog::Account(form)) = &mut self.dialog {
                    form.two_step.setup(result);
                }
            }
            Reply::MfaCodes(result) => {
                if let Some(Dialog::Account(form)) = &mut self.dialog {
                    form.two_step.codes(result);
                }
            }
            Reply::MfaDisabled(result) => {
                if let Some(Dialog::Account(form)) = &mut self.dialog {
                    form.two_step.disabled(result);
                }
            }
            // Handled by the app, which owns the sign-in screen.
            Reply::AccountDeleted(_) => {}
            Reply::Recurred(result) => {
                let (task, opened) = result?;
                let (title, due) = (
                    opened
                        .tasks
                        .iter()
                        .find(|(id, _)| *id == task.id)
                        .map(|(_, c)| c.title.clone())
                        .unwrap_or_default(),
                    task.due_at,
                );
                self.model.absorb(opened);
                let effects = self.model.upsert_task(task);
                self.run_effects(net, effects, now, false);
                self.notices.push(match due {
                    Some(at) => trf("Next: “{}”, due {}.", &[&title, &dates::short(at)]),
                    None => trf("Next: “{}” is on the board.", &[&title]),
                });
            }
            Reply::Attached(task, result) => {
                let attached = match result {
                    Ok(a) => a,
                    Err(e) => {
                        if let Some(editor) = self.editor.as_mut().filter(|e| e.id == task) {
                            editor.uploading = editor.uploading.saturating_sub(1);
                        }
                        return Err(e);
                    }
                };
                match self.editor.as_mut().filter(|e| e.id == task) {
                    Some(editor) => {
                        editor.uploading = editor.uploading.saturating_sub(1);
                        for a in attached {
                            if editor.attachments.len()
                                < hito_core::limits::ATTACHMENTS_PER_TASK_MAX
                            {
                                editor.attachments.push(a);
                            } else {
                                // Over the limit: the upload is not wanted.
                                let client = self.client.clone();
                                net.run(
                                    async move { Reply::Done(client.delete_file(a.file).await) },
                                );
                            }
                        }
                        editor.dirty = true;
                    }
                    None => {
                        // The task was closed before the upload finished: nothing refers to
                        // these files, so they are not kept.
                        let client = self.client.clone();
                        net.run(async move {
                            for a in attached {
                                let _ = client.delete_file(a.file).await;
                            }
                            Reply::Done(Ok(()))
                        });
                    }
                }
            }
            Reply::AttachmentSaved(name, result) => {
                if result? {
                    self.notices.push(trf("Saved {}.", &[&name]));
                }
            }
            Reply::Stale(project) => {
                if let Some(editor) = &mut self.editor {
                    editor.saving = false;
                    editor.dirty = false;
                }
                self.notices.push(
                    tr("Someone changed this task while you were editing it. It shows their version now.")
                        .to_string(),
                );
                self.load_board(net, project);
            }
            Reply::KeysArrived(project) => {
                if self.model.board(project).is_some() {
                    self.load_board(net, project);
                }
                if self
                    .model
                    .my_tasks
                    .iter()
                    .any(|r| r.task.project_id == project)
                {
                    self.load_my_tasks(net);
                }
            }
            #[cfg(target_os = "linux")]
            Reply::NotificationUnavailable => self
                .notices
                .push(tr("Notifications are not available on this desktop.").to_string()),
            Reply::Realtime(event, opened) => {
                self.model.absorb(opened);
                self.realtime(net, event, now, notify);
            }
            Reply::ServerInfo(..) | Reply::SignedIn(_) | Reply::Restored(_) | Reply::LoggedOut => {}
        }
        Ok(())
    }

    fn realtime(&mut self, net: &Net, event: RealtimeEvent, now: f64, notify: bool) {
        match event {
            RealtimeEvent::Connecting { .. } => self.model.connection = Connection::Connecting,
            RealtimeEvent::Connected { reconnected, .. } => {
                self.model.connection = Connection::Connected;
                if reconnected {
                    self.catch_up(net);
                }
            }
            RealtimeEvent::Disconnected { retry_in, .. } => {
                self.model.connection = Connection::Retrying(retry_in.as_secs().max(1));
            }
            RealtimeEvent::AuthRejected => {
                let client = self.client.clone();
                // The next reply carries the "signed out" error and ends the session.
                net.run(async move { Reply::Done(client.me().await.map(|_| ())) });
            }
            RealtimeEvent::Event(event) => {
                let effects = self.model.apply(event);
                self.run_effects(net, effects, now, notify);
                self.refresh_editor();
            }
        }
    }

    /// After a reconnection, everything on screen may be out of date.
    fn catch_up(&mut self, net: &Net) {
        let client = self.client.clone();
        net.run(async move { Reply::Workspaces(client.workspaces().await) });
        if let Some(ws) = self.model.workspace {
            self.load_projects(net, ws);
        }
        match self.page {
            Page::Project(id) => self.load_board(net, id),
            Page::MyTasks => {}
            // Across projects, what is on screen comes from every board.
            Page::Overview | Page::Agenda | Page::Activity | Page::Overdue | Page::Unassigned => {
                let loaded: Vec<ProjectId> = crate::summary::active(&self.model)
                    .map(|p| p.id)
                    .filter(|id| self.model.board(*id).is_some())
                    .collect();
                for id in loaded {
                    self.load_board(net, id);
                }
            }
        }
        self.load_my_tasks(net);
    }

    #[cfg_attr(not(target_os = "linux"), allow(unused_variables))]
    fn run_effects(&mut self, net: &Net, effects: Vec<Effect>, now: f64, notify: bool) {
        for effect in effects {
            match effect {
                Effect::RefreshWorkspaces => {
                    let client = self.client.clone();
                    net.run(async move { Reply::Workspaces(client.workspaces().await) });
                }
                Effect::RefreshMembers(ws) => self.load_members(net, ws),
                Effect::RefreshMyTasks => self.load_my_tasks(net),
                Effect::AssignedToMe => {
                    #[cfg(target_os = "linux")]
                    if notify
                        && self
                            .last_notification
                            .is_none_or(|t| now - t > NOTIFY_EVERY)
                    {
                        self.last_notification = Some(now);
                        net.notify(tr("A task was assigned to you."));
                    }
                }
            }
        }
    }

    /// Put the open task's latest copy in the editor, unless the person is changing it.
    fn refresh_editor(&mut self) {
        let Some(id) = self.task else {
            return;
        };
        let Some(task) = self.model.task(id) else {
            if self
                .model
                .board(self.editor.as_ref().map_or(ProjectId(0), |e| e.project))
                .is_some()
            {
                // Deleted while open.
                self.task = None;
                self.editor = None;
            }
            return;
        };
        let fresh = Editor::of(task, self.model.task_text.get(&id));
        match &self.editor {
            Some(e) if e.id == id && (e.dirty || e.saving) => {}
            Some(e) if e.id == id && *e == fresh => {}
            _ => self.editor = Some(fresh),
        }
    }

    fn load_projects(&self, net: &Net, ws: WorkspaceId) {
        let secure = self.secure.clone();
        net.run(async move { Reply::Projects(ws, net::projects(&secure, ws).await) });
    }

    fn load_members(&self, net: &Net, ws: WorkspaceId) {
        let client = self.client.clone();
        net.run(async move { Reply::Members(ws, client.members(ws).await) });
    }

    fn load_board(&mut self, net: &Net, id: ProjectId) {
        if !self.loading.insert(id) {
            return;
        }
        let secure = self.secure.clone();
        net.run(async move { Reply::Board(id, net::board(&secure, id).await) });
    }

    fn load_my_tasks(&self, net: &Net) {
        let secure = self.secure.clone();
        net.run(async move { Reply::MyTasks(net::my_tasks(&secure).await) });
    }

    fn select_workspace(&mut self, net: &Net, ws: WorkspaceId) {
        self.model.workspace = Some(ws);
        self.page = std::mem::replace(&mut self.start_page, Page::Overview);
        self.task = None;
        self.editor = None;
        self.last_project = None;
        self.load_projects(net, ws);
        self.load_members(net, ws);
    }

    fn show_page(&mut self, net: &Net, page: Page) {
        if self.page != page {
            self.task = None;
            self.editor = None;
            self.filters.clear();
        }
        self.page = page;
        self.backstage = None;
        match page {
            Page::Project(id) => {
                if self.model.board(id).is_none() {
                    self.load_board(net, id);
                }
                // A guest's project may live in another workspace.
                if let Some(ws) = self.model.project(id).map(|p| p.workspace_id) {
                    if !self.model.members.contains_key(&ws) {
                        self.load_members(net, ws);
                    }
                }
            }
            Page::MyTasks => self.load_my_tasks(net),
            Page::Overview | Page::Agenda | Page::Activity | Page::Overdue | Page::Unassigned => {
                self.load_dashboard(net);
            }
        }
        if let Page::Project(id) = page {
            self.last_project = Some(id);
        }
    }

    /// The pages across projects need their boards: load the ones not here yet.
    fn load_dashboard(&mut self, net: &Net) {
        if matches!(self.page, Page::Project(_) | Page::MyTasks) {
            return;
        }
        let missing: Vec<ProjectId> = crate::summary::active(&self.model)
            .take(crate::summary::BOARDS)
            .map(|p| p.id)
            .filter(|id| self.model.board(*id).is_none())
            .collect();
        for id in missing {
            self.load_board(net, id);
        }
    }

    /// The project new things go to: the one on screen.
    pub fn current_project(&self) -> Option<ProjectId> {
        match self.page {
            Page::Project(id) => Some(id),
            _ => None,
        }
    }

    /// This person's role in the workspace a project belongs to.
    pub fn role_in(&self, project: ProjectId) -> Option<Role> {
        let ws = self.model.project(project)?.workspace_id;
        self.model
            .workspaces
            .iter()
            .find(|w| w.id == ws)
            .map(|w| w.role)
    }

    /// Whether this person may change tasks in `project` (not a guest, not archived).
    pub fn can_edit(&self, project: ProjectId) -> bool {
        let archived = self.model.project(project).is_some_and(|p| p.archived);
        self.role_in(project)
            .is_some_and(|r| hito_core::roles::can_edit_project(r, archived))
    }

    fn act(&mut self, net: &Net, action: Action, _now: f64) {
        match action {
            Action::SelectWorkspace(ws) => self.select_workspace(net, ws),
            Action::ShowPage(page) => self.show_page(net, page),
            Action::ShowTab(tab) => {
                self.tab = tab;
                self.backstage = None;
            }
            Action::OpenTask(id) => {
                let Some(task) = self.model.task(id).cloned() else {
                    return;
                };
                self.task = Some(id);
                self.editor = Some(Editor::of(&task, self.model.task_text.get(&id)));
                self.comment.clear();
                if self.model.board(task.project_id).is_none() {
                    self.load_board(net, task.project_id);
                }
                if !self
                    .model
                    .members
                    .contains_key(&self.workspace_of(task.project_id))
                {
                    self.load_members(net, self.workspace_of(task.project_id));
                }
                let secure = self.secure.clone();
                net.run(async move { Reply::Comments(id, net::comments(&secure, &task).await) });
            }
            Action::CloseTask => {
                self.task = None;
                self.editor = None;
            }
            Action::SaveTask => {
                let Some(editor) = &mut self.editor else {
                    return;
                };
                if !editor.readable || editor.saving {
                    return;
                }
                let fields = match editor.fields() {
                    Ok(f) => f,
                    Err(e) => {
                        self.notices.push(e.to_string());
                        return;
                    }
                };
                let content = match editor.content() {
                    Ok(c) => c,
                    Err(e) => {
                        self.notices.push(e.to_string());
                        return;
                    }
                };
                if let Err(e) = hito_client::secure::checked_task(&content) {
                    self.notices.push(crate::i18n::explain(&e));
                    return;
                }
                let Some(task) = self.model.task(editor.id).cloned() else {
                    return;
                };
                // Completing a task that repeats makes its next occurrence.
                let renewal = (editor.status == Status::Done
                    && task.status != Status::Done
                    && content.recurrence.is_some())
                .then(|| net::Renewal {
                    content: content.clone(),
                    due_at: fields.due_at,
                    fields: net::TaskFields {
                        status: Status::Todo,
                        ..fields.clone()
                    },
                });
                editor.saving = true;
                let secure = self.secure.clone();
                let project = task.project_id;
                net.run_many(async move {
                    let saved = match net::save_task(&secure, &task, content, fields).await {
                        Err(e) if e.code() == Some(ErrorCode::Conflict) => Reply::Stale(project),
                        result => Reply::TaskSaved(result),
                    };
                    net::with_renewal(&secure, project, saved, renewal).await
                });
            }
            Action::MoveTask { id, status } => self.move_task(net, id, status),
            Action::AskDeleteTask(id) => self.dialog = Some(Dialog::ConfirmDeleteTask { id }),
            Action::DeleteTask(id) => {
                self.dialog = None;
                if let Some(project) = self.model.task(id).map(|t| t.project_id) {
                    self.model.remove_task(project, id);
                }
                if self.task == Some(id) {
                    self.task = None;
                    self.editor = None;
                }
                let files: Vec<i64> = self
                    .model
                    .task_text
                    .get(&id)
                    .map(|c| c.attachments.iter().map(|a| a.file).collect())
                    .unwrap_or_default();
                let client = self.client.clone();
                net.run(async move {
                    let deleted = client.delete_task(id).await;
                    if deleted.is_ok() {
                        for file in files {
                            let _ = client.delete_file(file).await;
                        }
                    }
                    Reply::Done(deleted)
                });
            }
            Action::AttachFiles => {
                let Some(editor) = &mut self.editor else {
                    return;
                };
                let room = hito_core::limits::ATTACHMENTS_PER_TASK_MAX
                    .saturating_sub(editor.attachments.len());
                if !editor.readable || room == 0 {
                    return;
                }
                editor.uploading += 1;
                let (task, project) = (editor.id, editor.project);
                let secure = self.secure.clone();
                net.run(async move {
                    net::attach_files(&secure, project, task, room, tr("Attach files")).await
                });
            }
            Action::SaveAttachment(attachment) => {
                let secure = self.secure.clone();
                net.run(
                    async move { net::save_attachment(&secure, attachment, tr("Save file")).await },
                );
            }
            Action::QuickAdd(project, status) => {
                let Some(text) = self.quick_add.get_mut(&(project, status)) else {
                    return;
                };
                let title = text.trim().to_string();
                if title.is_empty() {
                    return;
                }
                text.clear();
                self.create_task(
                    net,
                    project,
                    title,
                    TaskFields {
                        status,
                        priority: Priority::Normal,
                        assignee: None,
                        milestone: None,
                        due_at: None,
                    },
                );
            }
            Action::CreateTask {
                project,
                title,
                status,
                priority,
                assignee,
                milestone,
                due_at,
            } => {
                self.dialog = None;
                self.create_task(
                    net,
                    project,
                    title,
                    TaskFields {
                        status,
                        priority,
                        assignee,
                        milestone,
                        due_at,
                    },
                );
            }
            Action::NewTaskDialog => {
                let project = self
                    .current_project()
                    .filter(|p| self.can_edit(*p))
                    .or_else(|| {
                        self.model
                            .current_projects()
                            .iter()
                            .find(|p| self.can_edit(p.id))
                            .map(|p| p.id)
                    });
                match project {
                    Some(project) => self.dialog = Some(Dialog::new_task(project)),
                    None => self
                        .notices
                        .push(tr("Create a project first, then add its tasks.").to_string()),
                }
            }
            Action::PostComment => {
                let Some(editor) = &self.editor else {
                    return;
                };
                let body = self.comment.trim_end().to_string();
                if body.trim().is_empty() {
                    return;
                }
                if let Err(e) = hito_core::validate::comment_body(&body) {
                    self.notices.push(crate::i18n::explain_validation(&e));
                    return;
                }
                self.comment.clear();
                let (project, task) = (editor.project, editor.id);
                let secure = self.secure.clone();
                net.run(async move {
                    Reply::CommentPosted(net::post_comment(&secure, project, task, &body).await)
                });
            }
            Action::DeleteComment(id) => {
                let client = self.client.clone();
                net.run(async move { Reply::Done(client.delete_comment(id).await) });
            }
            Action::CreateProject {
                name,
                description,
                template,
            } => {
                let Some(ws) = self.model.workspace else {
                    return;
                };
                if let Err(e) = hito_core::validate::project_name(&name) {
                    self.notices.push(crate::i18n::explain_validation(&e));
                    return;
                }
                let secure = self.secure.clone();
                let template = template.contents();
                net.run(async move {
                    Reply::ProjectSaved(
                        net::create_project(&secure, ws, &name, &description, template).await,
                    )
                });
            }
            Action::SaveProject {
                id,
                name,
                description,
                archived,
            } => {
                if let Err(e) = hito_core::validate::project_name(&name) {
                    self.notices.push(crate::i18n::explain_validation(&e));
                    return;
                }
                let secure = self.secure.clone();
                net.run(async move {
                    Reply::ProjectSaved(
                        net::update_project(&secure, id, name, description, archived).await,
                    )
                });
            }
            Action::SetGuest {
                project,
                user,
                allowed,
            } => {
                let secure = self.secure.clone();
                let ws = self.workspace_of(project);
                net.run(async move {
                    let result = secure.client().set_guest(project, user, allowed).await;
                    match result {
                        Ok(()) => Reply::Projects(ws, net::projects(&secure, ws).await),
                        Err(e) => Reply::Done(Err(e)),
                    }
                });
            }
            Action::SaveMilestone {
                project,
                id,
                name,
                description,
                due_at,
            } => {
                let content = MilestoneContent { name, description };
                let secure = self.secure.clone();
                net.run(async move {
                    Reply::MilestoneSaved(
                        net::save_milestone(&secure, project, id, content, due_at).await,
                    )
                });
            }
            Action::DeleteMilestone(id) => {
                self.dialog = None;
                let client = self.client.clone();
                net.run(async move { Reply::Done(client.delete_milestone(id).await) });
            }
            Action::CreateWorkspace(name) => {
                let client = self.client.clone();
                net.run(
                    async move { Reply::WorkspaceOpened(client.create_workspace(&name).await) },
                );
            }
            Action::JoinWorkspace(code) => {
                let client = self.client.clone();
                net.run(
                    async move { Reply::WorkspaceOpened(client.join_workspace(code.trim()).await) },
                );
            }
            Action::CreateInvite { guest, hours, uses } => {
                let Some(ws) = self.model.workspace else {
                    return;
                };
                let client = self.client.clone();
                let request = CreateInviteRequest {
                    max_uses: Some(uses),
                    expires_in_hours: Some(hours),
                    role: Some(if guest { Role::Guest } else { Role::Member }),
                };
                net.run(async move { Reply::Invite(client.create_invite(ws, &request).await) });
            }
            Action::OpenIntegrations => {
                let Some(ws) = self.model.workspace else {
                    return;
                };
                self.dialog = Some(Dialog::integrations());
                let client = self.client.clone();
                net.run(async move { Reply::Tokens(client.tokens().await) });
                let client = self.client.clone();
                if self
                    .model
                    .current_workspace()
                    .is_some_and(|w| w.role.can_manage_integrations())
                {
                    net.run(async move { Reply::Webhooks(client.webhooks(ws).await) });
                }
            }
            Action::OpenWorkspaceSettings => {
                if self.model.workspace.is_some() {
                    self.dialog = Some(Dialog::workspace());
                }
            }
            Action::OpenAccount => {
                self.dialog = Some(Dialog::account(&self.model.me.display_name));
                let client = self.client.clone();
                net.run(async move { Reply::MfaStatus(client.mfa_status().await) });
            }
            Action::MfaSetup(password) => {
                let client = self.client.clone();
                net.run(async move { Reply::MfaSetup(client.mfa_setup(&password).await) });
            }
            Action::MfaEnable(code) => {
                let client = self.client.clone();
                net.run(async move { Reply::MfaCodes(client.mfa_enable(&code).await) });
            }
            Action::MfaDisable { password, code } => {
                let client = self.client.clone();
                net.run(
                    async move { Reply::MfaDisabled(client.mfa_disable(&password, &code).await) },
                );
            }
            Action::MfaNewCodes(code) => {
                let client = self.client.clone();
                net.run(async move { Reply::MfaCodes(client.mfa_new_recovery_codes(&code).await) });
            }
            Action::RenameWorkspace { id, name } => {
                let client = self.client.clone();
                net.run(async move {
                    Reply::WorkspaceRenamed(client.rename_workspace(id, &name).await)
                });
            }
            Action::SetMemberRole { ws, user, role } => {
                let client = self.client.clone();
                net.run(async move {
                    Reply::MembersChanged(
                        ws,
                        client.set_member_role(ws, user, role).await.map(|_| ()),
                    )
                });
            }
            Action::RemoveMember { ws, user } => {
                let client = self.client.clone();
                net.run(
                    async move { Reply::MembersChanged(ws, client.remove_member(ws, user).await) },
                );
            }
            Action::LeaveWorkspace(ws) => {
                let client = self.client.clone();
                let me = self.model.me.id;
                net.run(async move { Reply::WorkspaceGone(client.remove_member(ws, me).await) });
            }
            Action::DeleteWorkspace { ws, name } => {
                let client = self.client.clone();
                net.run(
                    async move { Reply::WorkspaceGone(client.delete_workspace(ws, &name).await) },
                );
            }
            Action::SaveProfile(name) => {
                let client = self.client.clone();
                net.run(async move { Reply::ProfileSaved(client.update_profile(&name).await) });
            }
            Action::ChangePassword { current, new } => {
                let client = self.client.clone();
                net.run(async move {
                    Reply::PasswordChanged(client.change_password(&current, &new).await)
                });
            }
            Action::RevokeOtherSessions(password) => {
                let client = self.client.clone();
                net.run(async move {
                    Reply::SessionsRevoked(client.revoke_other_sessions(&password).await)
                });
            }
            Action::DeleteAccount { password, username } => {
                let client = self.client.clone();
                net.run(async move {
                    Reply::AccountDeleted(client.delete_account(&password, &username).await)
                });
            }
            Action::CreateToken(name) => {
                let client = self.client.clone();
                net.run(async move { Reply::TokenCreated(client.create_token(&name).await) });
            }
            Action::RevokeToken(id) => {
                self.model.tokens.retain(|t| t.id != id);
                let client = self.client.clone();
                net.run(async move { Reply::Done(client.revoke_token(id).await) });
            }
            Action::CreateWebhook {
                name,
                url,
                project,
                events,
                secret,
            } => {
                let Some(ws) = self.model.workspace else {
                    return;
                };
                let client = self.client.clone();
                let request = CreateWebhookRequest {
                    name,
                    url,
                    project_id: project,
                    events,
                    secret: Some(secret).filter(|s| !s.is_empty()),
                };
                net.run(
                    async move { Reply::WebhookCreated(client.create_webhook(ws, &request).await) },
                );
            }
            Action::DeleteWebhook(id) => {
                self.model.webhooks.retain(|w| w.id != id);
                let client = self.client.clone();
                net.run(async move { Reply::Done(client.delete_webhook(id).await) });
            }
            Action::OlderActivity(id) => {
                let before = self
                    .model
                    .board(id)
                    .and_then(|b| b.activity.last())
                    .map(|a| a.id);
                let secure = self.secure.clone();
                net.run(async move {
                    Reply::OlderActivity(id, net::older_activity(&secure, id, before).await)
                });
            }
            Action::Refresh => self.catch_up(net),
            Action::Dialog(dialog) => self.dialog = Some(dialog),
            Action::CloseDialog => self.dialog = None,
            Action::ShowPane(pane) => {
                self.pane = pane;
                self.dialog = Some(Dialog::Preferences);
            }
            Action::AllProjects(all) => self.all_projects = all,
            Action::Backstage(page) => self.backstage = page,
            Action::Logout
            | Action::Quit
            | Action::CheckForUpdates
            | Action::SettingsChanged
            | Action::Copy(_)
            | Action::CheckServer
            | Action::SignIn => {}
        }
    }

    fn workspace_of(&self, project: ProjectId) -> WorkspaceId {
        self.model
            .project(project)
            .map(|p| p.workspace_id)
            .or(self.model.workspace)
            .unwrap_or(WorkspaceId(0))
    }

    fn create_task(&mut self, net: &Net, project: ProjectId, title: String, fields: TaskFields) {
        let content = TaskContent {
            title,
            ..Default::default()
        };
        if let Err(e) = hito_client::secure::checked_task(&content) {
            self.notices.push(crate::i18n::explain(&e));
            return;
        }
        let secure = self.secure.clone();
        net.run(async move {
            Reply::TaskSaved(net::create_task(&secure, project, content, fields).await)
        });
    }

    /// Move a card to the end of a column, on screen at once and then on the server.
    fn move_task(&mut self, net: &Net, id: TaskId, status: Status) {
        let Some(task) = self.model.task(id).cloned() else {
            return;
        };
        if task.status == status {
            return;
        }
        let after = self
            .model
            .column(task.project_id, status)
            .iter()
            .rev()
            .find(|t| t.id != id)
            .map(|t| (t.id, t.rank));
        let mut moved = task.clone();
        moved.status = status;
        moved.rank = after.map_or(1.0, |(_, r)| r + 1.0);
        self.model.upsert_task(moved);
        if let Some(editor) = &mut self.editor {
            if editor.id == id && !editor.dirty {
                editor.status = status;
            }
        }
        let client = self.client.clone();
        let request = MoveTaskRequest {
            status,
            after: after.map(|(id, _)| id),
            before: None,
        };
        let project = task.project_id;
        // Completing a task that repeats makes its next occurrence.
        let renewal = (status == Status::Done)
            .then(|| self.model.task_text.get(&id))
            .flatten()
            .filter(|c| c.recurrence.is_some())
            .map(|c| net::Renewal {
                content: c.clone(),
                due_at: task.due_at,
                fields: net::TaskFields {
                    status: Status::Todo,
                    priority: task.priority,
                    assignee: task.assignee_id,
                    milestone: task.milestone_id,
                    due_at: task.due_at,
                },
            });
        let secure = self.secure.clone();
        net.run_many(async move {
            let moved = match client.move_task(id, &request).await {
                Ok(task) => Reply::TaskSaved(Ok((task, Opened::default()))),
                Err(e) if e.code() == Some(ErrorCode::NotFound) => Reply::Stale(project),
                Err(e) => Reply::TaskSaved(Err(e)),
            };
            net::with_renewal(&secure, project, moved, renewal).await
        });
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let now = ctx.input(|i| i.time);
        self.handle_replies(now);
        self.apply_appearance(&ctx);
        self.updates.tick(&ctx);

        let decorated = !self.ndl_controls();
        if self.decorated != Some(decorated) {
            if self.decorated.is_some() {
                ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(decorated));
            }
            self.decorated = Some(decorated);
        }

        self.toasts.retain(|t| t.until > now);
        let mut actions = match &mut self.screen {
            Screen::SignIn(_) | Screen::Restoring => signin::show(ui, self),
            Screen::Main(main) if main.backstage.is_some() => backstage::show(ui, self),
            Screen::Main(_) => view::show(ui, self, now),
        };
        #[cfg(target_os = "linux")]
        if let Some(menu) = &self.menu {
            let signed_in = matches!(self.screen, Screen::Main(_));
            for id in menu.take() {
                match Action::from_menu(&id) {
                    Some(Action::Quit) => actions.push(Action::Quit),
                    Some(Action::CheckForUpdates) => actions.push(Action::CheckForUpdates),
                    Some(a) if signed_in => actions.push(a),
                    Some(Action::Backstage(_)) | Some(_) | None => {}
                }
            }
        }
        self.act(&ctx, actions, now);
        self.updates.show(&ctx);

        // Toasts expire on their own: wake up to remove them.
        ctx.request_repaint_after(std::time::Duration::from_secs(1));
    }

    fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        visuals.window_fill.to_normalized_gamma_f32()
    }
}

/// The server's name and registration policy, for the sign-in screen.
pub type ServerCheck = Result<ServerInfo, String>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_are_split_trimmed_and_deduplicated() {
        assert_eq!(
            split_labels(" UX, backend ,,UX "),
            vec!["UX".to_string(), "backend".to_string()]
        );
        assert!(split_labels(" , ").is_empty());
    }

    #[test]
    fn every_menu_item_has_an_action() {
        for (_, items) in crate::menu::tree() {
            for (label, id) in items {
                if label != "-" {
                    assert!(Action::from_menu(id).is_some(), "{id} has no action");
                }
            }
        }
    }
}

#[cfg(test)]
mod recurrence_tests {
    use super::*;

    #[test]
    fn a_repetition_is_read_from_what_was_typed() {
        assert_eq!(recurrence_of(None, "zzz", "zzz"), Ok(None));
        let weekly = recurrence_of(Some(Repeat::Weekly), " 2 ", "2026-12-31")
            .unwrap()
            .unwrap();
        assert_eq!((weekly.every, weekly.interval), (Repeat::Weekly, 2));
        assert_eq!(
            weekly.until,
            Some(hito_core::recur::days_from_civil(2026, 12, 31))
        );
        let for_ever = recurrence_of(Some(Repeat::Daily), "1", "")
            .unwrap()
            .unwrap();
        assert_eq!(for_ever.until, None, "no end date repeats for ever");
    }

    #[test]
    fn nonsense_is_refused_with_a_message() {
        for bad in ["", "0", "100", "-1", "two", "1.5"] {
            assert!(
                recurrence_of(Some(Repeat::Daily), bad, "").is_err(),
                "{bad}"
            );
        }
        assert!(recurrence_of(Some(Repeat::Daily), "1", "tomorrow").is_err());
        assert!(recurrence_of(Some(Repeat::Daily), "1", "2026-02-30").is_err());
    }
}

#[cfg(test)]
mod font_tests {
    #[test]
    fn the_interface_is_drawn_in_nodalia_arco() {
        let fonts = super::fonts();
        for (family, face) in [
            (egui::FontFamily::Proportional, nodalia_arco::UI[0]),
            (egui::FontFamily::Monospace, nodalia_arco::MONO),
        ] {
            let stack = &fonts.families[&family];
            assert_eq!(fonts.font_data[&stack[0]].bytes(), face);
            assert!(stack.len() > 1, "egui's faces stay behind: {stack:?}");
        }
    }
}
