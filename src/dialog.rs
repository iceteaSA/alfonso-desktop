//! A dialog over the window: one at a time, drawn in the layer that is
//! mounted after the window's body, so nothing in the body clips it.
//!
//! The host draws what every dialog shares: a sheet that dims the window, then the
//! dialog's surface, as wide as the dialog asks for and never wider than the
//! window less 16 points at each side, its top a tenth of the window's
//! height down (16 points down when the dialog is too tall for that), never
//! taller than the window less 16 points above and below. A framed dialog
//! supplies its heading, body and key hints; the host keeps the head and foot
//! in sight while the body scrolls.
//!
//! Rune's modal does the rest: the keyboard stays inside the dialog, the
//! window behind takes no press and no key, Escape and a press outside ask to
//! close, and the keyboard goes back to where it was once it closes.
//!
//! A dialog opened from inside another covers it, and the covered one stays
//! in sight beneath it, dimmed and inert (see `stack`).

use alfonso_core::history::Shown;
use rune::{
    Color, Cursor, Cx, El, Key, KeyEvent, Mods, ScrollSpec, Shadow, TextStyle, Tx, col, el, row,
    text,
};

use crate::icons;
use crate::panes::document::notes as document_notes;
use crate::panes::{ask_dialog, commands, device_approvals::dialog as device, run_chart};
use crate::shown::Shown as Tracked;
use crate::source::quick_sessions::area::visit::{At, Visit};
use crate::state::{App, InWindow, Which, WindowId};
use crate::ui::scale::{
    CONTROL_REGULAR, RADIUS_CARD, RADIUS_CONTROL, RADIUS_DIALOG, S4, S6, S8, S10, S12, S16, TEXT,
};
use crate::ui::{REGULAR, SEMIBOLD, icon};

pub(crate) mod add_phone;
pub(crate) mod add_server;
pub(crate) mod agent_scenes;
#[cfg(test)]
mod agent_tests;
pub(crate) mod approve_tools;
mod avatar_picker;
pub(crate) mod budget;
pub(crate) mod call;
pub(crate) mod call_words;
pub(crate) mod choose_model;
pub(crate) mod close_alfonso;
pub(crate) mod command_sheet;
pub(crate) mod connection_rules;
pub(crate) mod context_part;
pub(crate) mod conversation;
pub(crate) mod details;
pub(crate) mod doctor;
pub(crate) mod empty_models;
pub(crate) mod folder_browser;
mod forms;
#[cfg(test)]
mod frame_tests;
pub(crate) mod harness_program;
pub(crate) mod hire;
pub(crate) mod import049;
pub(crate) mod link_question;
pub(crate) mod model;
#[cfg(test)]
mod model_tests;
pub(crate) mod new_room;
pub(crate) mod note;
pub(crate) mod one_holder;
pub(crate) mod own_bot;
pub(crate) mod paid_choice;
pub(crate) mod passkey_file;
pub(crate) mod permission_confirm;
pub(crate) mod permission_review;
pub(crate) mod persona_config;
pub(crate) mod persona_editor;
pub(crate) mod persona_insert;
pub(crate) mod persona_instructions;
pub(crate) mod persona_lists;
pub(crate) mod persona_options;
pub(crate) mod persona_preview;
pub(crate) mod persona_publish;
pub(crate) mod persona_save;
pub(crate) mod plan_change;
pub(crate) mod presence;
/// A full review in "Verify it's you". The module names the hooks its review
/// service uses.
pub(crate) mod presence_review;
pub(crate) mod presence_scenes;
pub(crate) mod recovery_choice;
pub(crate) mod recovery_import;
pub(crate) mod recovery_key;
pub(crate) mod recovery_manage;
pub(crate) mod rename_page;
pub(crate) mod resize;
pub(crate) mod restart;
pub(crate) mod restore;
pub(crate) mod room;
pub(crate) mod run_detail;
pub(crate) mod run_transcript;
pub(crate) mod settings_review;
pub(crate) mod setup;
mod stack;
pub(crate) use stack::level_of;
pub(crate) mod stack_scenes;
#[cfg(test)]
mod stack_tests;
pub(crate) mod step;
pub(crate) mod stop_everything;
pub(crate) mod update;
pub(crate) mod usage_account;
pub(crate) mod words;
pub(crate) mod work;

/// The dialog open over the window. Opening another replaces it.
pub enum Dialog {
    /// A Usage account's limits, saved resets and reading.
    UsageAccount(Box<usage_account::Opened>),
    /// A room's history and message box, opened from a post.
    Room(Box<room::Opened>),
    /// An ask, opened from its card to be read and answered.
    Ask(Box<ask_dialog::Opened>),
    /// A document, opened over its link or the ask showing it.
    Document(Box<crate::panes::document::Opened>),
    /// The window's command list or its workspace picker.
    Commands(Box<commands::Opened>),
    /// A module's preview and run control for a command on one chat.
    CommandSheet(Box<command_sheet::Opened>),
    /// What Alfonsos may do with one of Service Connections' connections,
    /// its rules and what was done in the person's name, from its row in
    /// Sign-ins & keys.
    ConnectionRules(Box<connection_rules::Opened>),
    /// A local check and what it found, independent of the daemon.
    Doctor(Box<doctor::Opened>),
    /// CortexKit's setup run from Settings: its parts, and what it needs now.
    Setup(Box<setup::Opened>),
    /// The person's answer to a device joining or leaving the account.
    DeviceApproval(Box<device::Opened>),
    /// The hosted Alfonso's model and options.
    Model(Box<model::Opened>),
    /// The model for a form that starts or makes a chat, over that form.
    ChooseModel(Box<choose_model::Opened>),
    /// What waits in an Alfonso's newer plan, and Apply now.
    PlanChange(Box<plan_change::Opened>),
    /// What an Alfonso is made of, and the person's changes to it.
    PersonaConfig(Box<persona_config::Opened>),
    /// The name, avatar, persona, project memory and retirement of one Alfonso.
    Details(Box<details::Opened>),
    /// The form that hires an Alfonso, and the steps while it is made.
    Hire(Box<hire::Opened>),
    /// Importing chats and project knowledge from Magic Context 0.49: the
    /// scan, the picks, each project's page, the review and the run.
    Import049(Box<import049::Opened>),
    /// Opens an archive file or brings its Alfonso back on this computer.
    Restore(Box<restore::Opened>),
    /// The held stop of everything the Alfonso's session started.
    StopEverything(Box<stop_everything::Opened>),
    /// A question the person must answer before an irreversible change.
    Confirm(Confirmation),
    /// The service's preview of removing a project or workspace registration.
    RemoveRegistration(Box<crate::panes::projects::removal::Opened>),
    /// The review of removing a project together with a choice of its
    /// records, and then what each service did.
    RemovalReview(Box<crate::panes::projects::removal::review::Hosted>),
    /// The form the person fills out to make a room.
    NewRoom(Box<new_room::Opened>),
    /// A reply to a review note or the reason it won't be fixed.
    Note(Box<note::Opened>),
    /// Creating, replacing or repairing the vault's recovery key, from
    /// Sign-ins & keys.
    RecoveryKey(Box<recovery_key::Opened>),
    /// What the vault's plainly kept recovery key has, with the ways to
    /// copy or replace it, from its row on Sign-ins & keys. It changes
    /// nothing itself.
    RecoveryManage(Box<recovery_manage::Opened>),
    /// Choosing a way to keep a new recovery key, or making a password file.
    RecoveryChoice(Box<recovery_choice::Opened>),
    /// Making a passkey file, a copy of the recovery key a passkey opens,
    /// from Sign-ins & keys.
    PasskeyFile(Box<passkey_file::Opened>),
    /// Taking the recovery key the person's other computers keep onto this
    /// computer, from Sign-ins & keys.
    RecoveryImport(Box<recovery_import::Opened>),
    /// One of an Alfonso's own notes, opened from its row in the Notes pane.
    MagicNote(Box<crate::magic_context::notes::dialog::Opened>),
    /// The field for editing a page's title.
    RenamePage(Box<rename_page::Opened>),
    /// A consult's or campaign's chart with the picked step beside it.
    RunChart(Box<run_chart::Opened>),
    /// A mason's or sidekick's delegated transcript.
    Work(Box<work::Opened>),
    /// One execution of the Runs tab in Analytics, opened from its row.
    RunDetail(Box<run_detail::Opened>),
    /// One run's transcript, opened over that execution's detail.
    RunTranscript(Box<run_transcript::Opened>),
    /// A part of the context shown over a transcript.
    ContextPart(Box<context_part::Opened>),
    /// The full view of one step in a session.
    Step(Box<step::Opened>),
    /// The input and result of a call, and its tool's own view.
    Call(Box<call::Opened>),
    /// The messages two Alfonsos wrote to each other.
    Conversation(Box<conversation::Opened>),
    /// Everything that was said on a voice call.
    CallWords(Box<call_words::Opened>),
    /// The held text that a card in the chat is about.
    Words(Box<words::Opened>),
    /// The review of a change made in a module's settings file outside the
    /// app, with Undo the changes and Approve. What it shows is the app's
    /// one waiting change (`Data::settings_waiting`).
    SettingsChange,
    /// What a direct file edit does. Keep the key of the lock button so
    /// closing the explanation returns the keyboard to the same pane.
    SettingsProtection(String),
    /// The review of turning settings protection on or off for this computer.
    /// What it shows is the app's one review (`Data::settings_approval`);
    /// this holds the key of the button that opened it, which has the
    /// keyboard again once it closes.
    SettingsApproval(String),
    /// The review of a Settings module's draft before it is applied, or its
    /// comparison with the settings saved since, in the window that began
    /// it. It holds only which review or comparison it shows; the plan
    /// stays in the shared review (`settings_review`).
    SettingsReview(Box<settings_review::Opened>),
    /// An Add over a Settings page: a new list item, map entry or table
    /// row filled in away from the draft, and staged whole on Add
    /// (`panes::settings::sheet`).
    SettingsAdd(Box<crate::panes::settings::sheet::Opened>),
    /// Settings' choice of a model for a setting, over the window whose
    /// control opened it. What it picks goes into that window's draft.
    SettingsModel(Box<crate::panes::settings::ModelChoice>),
    /// The review of installing or updating a Catalog package, from the
    /// first frame while this computer checks it to how the choice saved,
    /// with Install (or Update) and Cancel (`panes::catalog::review`).
    CatalogReview(Box<crate::panes::catalog::review::Opened>),
    /// Settings' "Update all…": every listed Catalog package reviewed and
    /// updated together (`panes::catalog::review::update_all`).
    UpdateAll(Box<crate::panes::catalog::review::update_all::Opened>),
    /// Restoring a part of a restore point into a folder, from the Backup &
    /// Restore place, with the folder, Choose… and Restore….
    BackupRestore(Box<crate::panes::backup::dialog::Opened>),
    /// The setup card for a computer other than the one showing the page.
    BackupSetup(Box<crate::panes::backup::setup::Opened>),
    /// A paired computer's folders, browsed from a Projects form or a
    /// workspace's folder row there, with Choose this folder.
    ProjectFolder(Box<crate::panes::projects::BrowseOpened>),
    /// A paired computer's folders, browsed from the form of a quick session
    /// without a project, with Choose this folder.
    QuickFolder(Box<crate::rail::quick_folder::Opened>),
    /// "Confirm it's you": a paired computer asks this computer to confirm
    /// the person is here.
    Presence(Box<presence::Opened>),
    /// Adding a sign-in or a key from Sign-ins & keys: the vault's catalog
    /// to pick from, the forms for other keys, and the step each continues
    /// to.
    AddSignIn(Box<crate::panes::sign_ins::AddOpened>),
    /// Catalog's Add MCP Server…: adding a server by its exact address,
    /// how it is reached, its name and the Alfonsos that may use it, then
    /// its sign-in.
    AddServer(Box<add_server::Opened>),
    /// Approve tools, which Review all… opens in the Catalog's tool area:
    /// the held tools of one connection, ticked and approved together.
    ApproveTools(Box<approve_tools::Opened>),
    /// One of Budgets' dialogs in Analytics: the two rules, or the review
    /// that saves the draft of the spending limits.
    Budget(Box<budget::Opened>),
    /// The review Revoke… opens on a permission shared across computers:
    /// what it covers, the computers to remove it from, and the one press
    /// that sends the removal.
    PermissionReview(Box<permission_review::Opened>),
    /// Confirming permissions that count on several computers and wait for
    /// the person on this one, or lifting a "no" that holds on several.
    PermissionConfirm(Box<permission_confirm::Opened>),
    /// Whether to open a link whose words name another site than its own.
    LinkQuestion(Box<link_question::Opened>),
    /// An ordinary permission with removal consequences to review.
    PermissionNote(Box<crate::panes::permissions::removal_note::Opened>),
    /// Whether to delete the history of answers on one computer.
    DeleteHistory(Box<crate::panes::permissions::history::delete::Opened>),
    /// The standing rule that lets a Fonso send email without asking: who,
    /// through which computer, way of sending and address, to whom, and the
    /// sentence that says what it allows.
    /// Choosing which value of a synced key, sign-in or secret to keep,
    /// when the person's computers saved different values under its name,
    /// from its row on Sign-ins & keys.
    Versions(Box<crate::panes::sign_ins::versions::Opened>),
    /// Choose an account for the preferred order open in this window.
    AccountPick(Box<crate::panes::settings::account_pick::Opened>),
    /// The persona editor, opened on one computer from a persona card in
    /// the Catalog, New persona…, or another caller.
    PersonaEditor(Box<persona_editor::Opened>),
    PersonaDiscard(persona_editor::discard::Question),
    /// Updating this computer: the plan, how far the update is, and how it
    /// ended.
    Update(Box<update::Opened>),
    /// The editor's Add tools, over the editor.
    PersonaLists(Box<persona_lists::Opened>),
    /// The editor's Add option, over the editor.
    PersonaOptions(Box<persona_options::Opened>),
    /// The editor's Insert value, Insert condition and template inputs.
    PersonaInsert(Box<persona_insert::Opened>),
    /// The editor's previews of the persona's instructions.
    PersonaPreview(Box<persona_preview::Opened>),
    /// The review of a private persona's save, the note that it is in use,
    /// and the confirmation that deletes it.
    PersonaSave(Box<persona_save::Opened>),
    /// Preparing a private persona's release and publishing it.
    PersonaPublish(Box<persona_publish::Opened>),
    /// Changing how a saved API key's usage is charged, from the Cost line
    /// of its open row on Sign-ins & keys.
    KeyCost(Box<crate::panes::sign_ins::cost_edit::Opened>),
    /// Whether to delete a quick session, and how that delete ended, from
    /// the actions of its chat.
    QuickDelete(Box<crate::rail::quick_delete::Opened>),
    /// Changing the three personas a computer offers for new quick sessions,
    /// from the form that starts one.
    QuickPersonas(Box<crate::source::quick_sessions::saves::Sheet>),
    /// Whether to restart Alfonso into the version that waits, from
    /// Settings' Updates page, and what came of it when it didn't.
    RestartAlfonso(Box<restart::Opened>),
    /// Installing a program a sign-in or a chat needs, such as Claude Code,
    /// or removing CortexKit's own copy of it.
    HarnessProgram(Box<harness_program::Opened>),
    /// Adding a phone to this computer, from Computers.
    AddPhone(Box<add_phone::Opened>),
    /// Removing a lost computer or phone from the account, from its row in
    /// Computers: the question, how the removal stands, and the keys to
    /// change afterwards.
    AccountRemoval(Box<crate::panes::computers::removal::Opened>),
    /// Whether Fonsos may use a key with a price per use by themselves,
    /// right after it was saved or from a place that keeps the question.
    PaidChoice(Box<paid_choice::Opened>),
}

/// A pane's confirmation before something that cannot be undone.
pub struct Confirmation {
    /// The question naming what will change.
    pub title: String,
    /// What happens if the person confirms. Each line of it is a paragraph
    /// of its own.
    pub detail: std::borrow::Cow<'static, str>,
    /// The words of the button that leaves things as they were.
    pub cancel: &'static str,
    /// The words of the button that makes the change.
    pub confirm: &'static str,
    /// Acts on the confirming button's own press, after the dialog closes.
    pub action: ConfirmPress,
}

/// The confirming button's one action, using the press that reached it.
pub type ConfirmPress = Box<dyn FnOnce(&mut App, &mut Tx)>;

impl Dialog {
    /// How history can show the dialog again, if it can be reopened. A
    /// reading keeps its place here while one of its own forms is open
    /// ([`Self::form_open`]), so opening and closing that form is no step.
    pub(crate) fn reading(&self) -> Option<Shown> {
        match self {
            Self::Ask(opened) => opened.reading(),
            Self::RunChart(opened) => Some(opened.reading()),
            Self::Work(opened) => Some(opened.reading()),
            Self::Call(opened) => opened.reading(),
            Self::Conversation(opened) => Some(opened.reading()),
            Self::CallWords(opened) => Some(opened.reading()),
            Self::Words(opened) => Some(opened.reading()),
            Self::Room(opened) => Some(Shown::Room(opened.request.clone())),
            Self::Document(opened) => Some(opened.reading()),
            Self::Details(opened) => Some(opened.reading()),
            Self::ContextPart(opened) => opened.reading(),
            Self::Step(opened) => opened.reading(),
            Self::MagicNote(opened) => Some(Shown::MagicNote {
                pane: opened.pane,
                home: opened.home.clone(),
                note: opened.id,
            }),
            Self::UsageAccount(opened) => Some(Shown::UsageAccount {
                pane: opened.pane,
                account: opened.id.clone(),
            }),
            Self::PlanChange(opened) => Some(opened.reading()),
            Self::RunDetail(opened) => Some(opened.reading()),
            Self::RunTranscript(opened) => Some(opened.reading()),
            // A list of commands, a form, a question before a change and a
            // review that approves or installs are not readings: going back
            // never opens an unfinished action again.
            Self::Commands(_)
            | Self::CommandSheet(_)
            | Self::ConnectionRules(_)
            | Self::SettingsChange
            | Self::SettingsProtection(_)
            | Self::SettingsApproval(_)
            | Self::SettingsReview(_)
            | Self::SettingsAdd(_)
            | Self::SettingsModel(_)
            | Self::CatalogReview(_)
            | Self::UpdateAll(_)
            | Self::BackupRestore(_)
            | Self::BackupSetup(_)
            | Self::ProjectFolder(_)
            | Self::QuickFolder(_)
            | Self::Setup(_)
            | Self::Update(_)
            | Self::Doctor(_)
            | Self::DeviceApproval(_)
            | Self::Model(_)
            | Self::ChooseModel(_)
            | Self::PersonaConfig(_)
            | Self::Hire(_)
            | Self::Import049(_)
            | Self::Restore(_)
            | Self::StopEverything(_)
            | Self::Confirm(_)
            | Self::RemoveRegistration(_)
            | Self::RemovalReview(_)
            | Self::NewRoom(_)
            | Self::Note(_)
            | Self::RecoveryKey(_)
            | Self::RecoveryManage(_)
            | Self::RecoveryChoice(_)
            | Self::PasskeyFile(_)
            | Self::RecoveryImport(_)
            | Self::Presence(_)
            | Self::AddSignIn(_)
            | Self::AddServer(_)
            | Self::ApproveTools(_)
            | Self::Budget(_)
            | Self::PermissionReview(_)
            | Self::PermissionConfirm(_)
            | Self::LinkQuestion(_)
            | Self::PermissionNote(_)
            | Self::DeleteHistory(_)
            | Self::Versions(_)
            | Self::AccountPick(_)
            | Self::PersonaEditor(_)
            | Self::PersonaDiscard(_)
            | Self::PersonaLists(_)
            | Self::PersonaOptions(_)
            | Self::PersonaInsert(_)
            | Self::PersonaPreview(_)
            | Self::PersonaSave(_)
            | Self::PersonaPublish(_)
            | Self::KeyCost(_)
            | Self::QuickDelete(_)
            | Self::QuickPersonas(_)
            | Self::RestartAlfonso(_)
            | Self::HarnessProgram(_)
            | Self::AddPhone(_)
            | Self::AccountRemoval(_)
            | Self::PaidChoice(_)
            | Self::RenamePage(_) => None,
        }
    }

    /// Whether one of the reading's own forms is open inside it, such as
    /// Rename in an Alfonso's details. Until that form closes the dialog
    /// counts as a form: history waits, so going back never drops what the
    /// person typed, and it is drawn as forms are.
    pub(crate) fn form_open(&self) -> bool {
        match self {
            Self::Details(opened) => opened.form_open(),
            _ => false,
        }
    }

    /// Whether it shows calls of tools with the time each takes.
    pub(crate) fn shows_calls(&self) -> bool {
        matches!(self, Self::Call(_) | Self::Step(_))
    }

    /// Whether history can close the dialog and show it again later
    /// without losing anything: a reading with none of its own forms open. A
    /// quick session's is closed for good, and nothing in it is half done.
    pub(crate) fn at_rest(&self) -> bool {
        (self.reading().is_some() || self.of_visit().is_some()) && !self.form_open()
    }

    /// Whether it is drawn as a reading, with the history's arrows beside it.
    /// A reading's keyboard scope lies on another element than a form's, and
    /// Rune ends every held drag when a new scope opens. So a form that opens
    /// with a drag is drawn as one only once the pointer lets go: otherwise
    /// the drag that opens it is lost.
    fn drawn_as_reading(&self) -> bool {
        (self.reading().is_some() || self.of_visit().is_some())
            && match self {
                Self::Details(opened) => !opened.form_stays(),
                _ => true,
            }
    }

    /// The visit to a quick session whose pane opened the dialog, if one
    /// did. Such a dialog is the visit's: it closes with it, goes in no
    /// page's history, and is never opened again by going back.
    pub(crate) fn of_visit(&self) -> Option<At> {
        match self {
            Self::ContextPart(opened) => opened.at(),
            Self::Step(opened) => opened.at(),
            Self::Call(opened) => opened.at(),
            _ => None,
        }
    }
}

/// What a dialog draws on the host's surface.
pub struct Surface {
    /// How wide the dialog would be, in points; a narrow window takes less.
    pub width: f32,
    /// What a screen reader calls the dialog.
    pub label: String,
    /// What the surface is filled with.
    pub ground: Ground,
    /// How the host frames the content.
    pub chrome: Chrome,
    /// The dialog's content, inside the surface's padding.
    pub body: El,
}

/// A dialog with a shared head and foot around its own content.
pub(crate) struct Frame {
    pub width: f32,
    pub label: String,
    pub ground: Ground,
    pub focus_surface: bool,
    pub scroll: bool,
    pub head: Head,
    pub body: El,
    pub foot: Foot,
}

pub(crate) enum Drawing {
    Unframed(Box<Surface>),
    Framed(Box<Frame>),
}

impl From<Surface> for Drawing {
    fn from(surface: Surface) -> Self {
        Self::Unframed(Box::new(surface))
    }
}

impl From<Frame> for Drawing {
    fn from(frame: Frame) -> Self {
        Self::Framed(Box::new(frame))
    }
}

const FRAME_RADIUS: f32 = RADIUS_DIALOG;
pub(crate) const HEAD: &str = "dialog-head";
pub(crate) const FOOT: &str = "dialog-foot";
/// The button that confirms a [`Confirmation`].
pub(crate) const CONFIRM: &str = "question-confirm";
pub(crate) const FOOT_HEIGHT: f32 = 35.;
/// Room around a foot's buttons, beside them and below them alike.
const FOOT_INSET: f32 = S16;
/// A foot button's height, as `foot_action_with_icon` draws it.
const ACTION_HEIGHT: f32 = CONTROL_REGULAR;
const ESC_HINT: &str = "dialog-esc-hint";
/// On dialogs that used a pinned close button, the existing controls still
/// come before Close when tabbing, even though it now sits in the head.
pub(crate) const BODY_TAB: i32 = 1;

/// The heading and the controls that apply to the whole dialog.
pub(crate) struct Head {
    pub tile: Option<El>,
    title: El,
    pub subtitle: Option<String>,
    pub subtitle_content: Option<El>,
    pub fill: Option<Color>,
    pub commands: Vec<El>,
    pub close_on_return: bool,
    // The ask body has its own Tab stops, including those inside documents.
    // Keep Close last in the tree while reserving its usual place in the head.
    pub close_last: bool,
    two_line_title: bool,
    /// Whether a title allowed two lines takes both, which the caller
    /// measures against the room its commands leave. The head then grows by
    /// a line, so the title and the line under it keep the head's usual room
    /// above and below them.
    title_on_two_lines: bool,
    /// The head is the dialog's own field and nothing else.
    field: bool,
    pub(crate) title_min_width: f32,
    /// An alternate row in place of the title and commands, at the same height.
    pub(crate) title_replacement: Option<El>,
}

/// The height of a head that is only a field.
const FIELD_HEAD: f32 = 48.;
const HEAD_RIGHT: f32 = 10.;
const CLOSE_SIZE: f32 = 28.;
const HEAD_RULE: f32 = 1.;

impl Head {
    /// A head that is only the dialog's own field: no title, no commands and
    /// no close button. For a list the person types into, which Esc and a
    /// press outside the dialog close.
    pub(crate) fn field(content: El) -> Self {
        Self {
            tile: None,
            title: content,
            subtitle: None,
            subtitle_content: None,
            fill: None,
            commands: Vec::new(),
            close_on_return: false,
            close_last: false,
            two_line_title: false,
            title_on_two_lines: false,
            field: true,
            title_min_width: 0.,
            title_replacement: None,
        }
    }

    pub(crate) fn new(s: &App, name: impl Into<String>) -> Self {
        Self {
            tile: None,
            title: frame_text(name, 13., 18., SEMIBOLD, s.palette.ink)
                .role("heading")
                .min_w(0.)
                .shrink()
                .truncate(),
            subtitle: None,
            subtitle_content: None,
            fill: None,
            commands: Vec::new(),
            close_on_return: false,
            close_last: false,
            two_line_title: false,
            title_on_two_lines: false,
            field: false,
            title_min_width: 0.,
            title_replacement: None,
        }
    }

    pub(crate) fn key_title(mut self, key: &'static str) -> Self {
        self.title = self.title.key(key);
        self
    }

    pub(crate) fn title_content(mut self, content: El) -> Self {
        self.title = content;
        self
    }

    pub(crate) fn wrap_title(mut self) -> Self {
        self.two_line_title = true;
        self.title = self.title.wrap().wrap_anywhere().max_lines(2);
        self
    }

    /// Says whether the wrapped title takes its second line; see
    /// [`Self::wrap_title`].
    pub(crate) fn title_on_two_lines(mut self, two: bool) -> Self {
        self.title_on_two_lines = self.two_line_title && two;
        self
    }

    pub(crate) fn height(&self, width: f32) -> f32 {
        if self.field {
            return FIELD_HEAD;
        }
        // One more 18-point line of title.
        let second_line = if self.title_on_two_lines { 18. } else { 0. };
        if (self.subtitle.is_some() || self.subtitle_content.is_some())
            && (width >= 480. || self.two_line_title)
        {
            55. + second_line
        } else if self.tile.is_some() {
            53. + second_line
        } else {
            49. + second_line
        }
    }

    fn close(&self, s: &App) -> El {
        let button = close_button(s);
        if self.close_on_return {
            button.press_on_return()
        } else {
            button
        }
    }

    fn last_close(&self, s: &App, width: f32) -> Option<El> {
        self.close_last.then(|| {
            let top = (self.height(width) - HEAD_RULE - CLOSE_SIZE) / 2.;
            self.close(s).pin(None, Some(top), Some(HEAD_RIGHT), None)
        })
    }

    fn draw(self, s: &App, width: f32) -> El {
        self.draw_with_close(s, width, None)
    }

    fn draw_with_close(self, s: &App, width: f32, close: Option<El>) -> El {
        let p = &s.palette;
        if self.field {
            return row()
                .key(HEAD)
                .w_full()
                .h(FIELD_HEAD)
                .min_h(FIELD_HEAD)
                .min_w(0.)
                .px(S16)
                .gap(S10)
                .center_y()
                .fill(self.fill.unwrap_or(Color::TRANSPARENT))
                .border_sides([0., 0., 1., 0.], p.rule)
                .border_layout()
                .child(self.title);
        }
        let replacing = self.title_replacement.is_some();
        let has_commands = !replacing && !self.commands.is_empty();
        let height = self.height(width);
        let close = close.unwrap_or_else(|| {
            if self.close_last {
                el().size(CLOSE_SIZE, CLOSE_SIZE).a11y_hidden()
            } else {
                self.close(s)
            }
        });
        let subtitle = self.subtitle_content.or_else(|| {
            self.subtitle.map(|line| {
                // A line may name the computer something is on, whose id stays.
                crate::ui::computer_name(s, &line, |part| {
                    frame_text(part, 12., 16., REGULAR, p.ink_3)
                })
            })
        });
        row()
            .key(HEAD)
            .w_full()
            .h(height)
            .min_h(height)
            .min_w(0.)
            .pl(S16)
            .pr(HEAD_RIGHT)
            .py(if self.two_line_title { 0. } else { S10 })
            .gap(S12)
            .center_y()
            .fill(self.fill.unwrap_or(Color::TRANSPARENT))
            .border_sides([0., 0., HEAD_RULE, 0.], p.rule)
            .border_layout()
            .children(self.tile)
            .child(self.title_replacement.unwrap_or_else(|| {
                col()
                    .grow(1.)
                    .min_w(self.title_min_width)
                    .shrink()
                    .child(self.title)
                    .children(subtitle.filter(|_| width >= 480. || self.two_line_title))
            }))
            .children(self.commands.into_iter().filter(|_| !replacing))
            .children(has_commands.then(|| el().size(1., 16.).fill(p.rule).a11y_hidden()))
            .child(close)
    }
}

/// A shortcut's chips and the words describing what it does.
pub(crate) type Hint = (&'static [&'static str], &'static str);

/// A footer action, with its space reserved before shortcut hints are fitted.
pub(crate) struct FootAction {
    control: El,
    width: f32,
}

/// The shortcuts that work here, and the actions or note alongside them.
pub(crate) struct Foot {
    pub hints: Vec<Hint>,
    /// Hints whose words are made for this dialog ("Approve for Workshop"),
    /// drawn after `hints`.
    named_hints: Vec<(&'static [&'static str], String)>,
    pub note: Option<String>,
    pub note_ink: Option<Color>,
    pub note_key: Option<&'static str>,
    /// The note may take a second line beside the foot's buttons rather than
    /// being cut short. Two lines fit in a button's height, so the foot keeps
    /// its height; a foot with no buttons keeps its note on one line.
    pub note_wraps: bool,
    pub actions: Vec<FootAction>,
    /// A control at the foot's start, before the hints, such as a step's
    /// Back.
    pub leading: Option<FootAction>,
    /// A line under the buttons, at their end.
    pub under: Option<String>,
    pub cancel: bool,
    pub fill: Option<Color>,
    bindings: Vec<HintBinding>,
    escape: Option<&'static str>,
    hide_escape_hint: bool,
    /// The room at the foot's two ends.
    inset: f32,
    /// The foot's height where it must be the same with and without buttons.
    height: Option<f32>,
}

struct HintBinding {
    action: &'static str,
    chip: Option<&'static str>,
    bind: Box<dyn Fn(El) -> El>,
}

impl Foot {
    pub(crate) fn new(hints: impl IntoIterator<Item = Hint>) -> Self {
        Self {
            hints: hints.into_iter().collect(),
            named_hints: Vec::new(),
            note: None,
            note_ink: None,
            note_key: None,
            note_wraps: false,
            actions: Vec::new(),
            leading: None,
            under: None,
            cancel: false,
            fill: None,
            bindings: Vec::new(),
            escape: None,
            hide_escape_hint: false,
            inset: FOOT_INSET,
            height: None,
        }
    }

    /// Adds a hint for the keys `keys` whose words name what this dialog
    /// does, after the fixed hints.
    pub(crate) fn named_hint(&mut self, keys: &'static [&'static str], words: String) {
        self.named_hints.push((keys, words));
    }

    pub(crate) fn escape_action(&mut self, words: &'static str) {
        self.escape = Some(words);
    }

    pub(crate) fn hide_escape_hint(&mut self) {
        self.hide_escape_hint = true;
    }

    /// A caution may move out of the scrolling body only if the foot has
    /// room for every word as well as all of its existing controls.
    pub(crate) fn fits_note(&self, width: f32, note: &str) -> bool {
        self.note.is_none()
            && self.hints.is_empty()
            && self.named_hints.is_empty()
            && Self::note_width(note) <= self.note_room(width, self.escape_hint())
    }

    /// The height of a foot with standard actions: the rule above it, then
    /// the buttons and their room.
    pub(crate) const WITH_ACTIONS: f32 = 1. + ACTION_HEIGHT + 2. * FOOT_INSET;

    /// The foot's height with key caps alone or with standard actions.
    pub(crate) fn standard_height(&self) -> f32 {
        if self.actions.is_empty() && self.leading.is_none() {
            FOOT_HEIGHT
        } else {
            Self::WITH_ACTIONS
        }
    }

    pub(crate) fn bind_hint(
        &mut self,
        action: &'static str,
        chip: Option<&'static str>,
        bind: impl Fn(El) -> El + 'static,
    ) {
        self.bindings.push(HintBinding {
            action,
            chip,
            bind: Box::new(bind),
        });
    }

    fn escape_hint(&self) -> Option<Hint> {
        (!self.hide_escape_hint).then_some((
            &["Esc"][..],
            self.escape.unwrap_or(if self.cancel {
                "Cancel"
            } else {
                alfonso_core::panes::ask_dialog::CLOSE
            }),
        ))
    }

    fn note_width(line: &str) -> f32 {
        line_width(line, 12., 16., REGULAR) + S8
    }

    fn note_room(&self, width: f32, esc: Option<Hint>) -> f32 {
        let actions = self
            .actions
            .iter()
            .chain(&self.leading)
            .map(|a| a.width + 8.)
            .sum::<f32>();
        (width - 2. * self.inset - actions - esc.map_or(0., hint_width)).max(0.)
    }

    /// The foot of a dialog that keeps it `height` tall whatever is in it,
    /// `inset` in from its ends.
    pub(crate) fn standing(mut self, s: &App, width: f32, inset: f32, height: f32) -> El {
        self.inset = inset;
        self.height = Some(height);
        self.draw(s, width)
    }

    fn draw(self, s: &App, width: f32) -> El {
        let p = &s.palette;
        let esc = self.escape_hint();
        let available = self.note_room(width, esc);
        let note = self.note.filter(|_| available > 8.);
        let note_width = note
            .as_ref()
            .map_or(0., |line| Self::note_width(line).min(available));
        // Take a suffix: a long hint gives way as a unit, without leaving an
        // orphaned key chip or dropping the hint that closes the dialog.
        let mut remaining = available - note_width;
        let hints: Vec<(&[&str], String)> = self
            .hints
            .iter()
            .map(|&(keys, words)| (keys, words.to_owned()))
            .chain(self.named_hints)
            .collect();
        let mut first = hints.len();
        for (keys, words) in hints.iter().rev() {
            remaining -= hint_width((keys, words.as_str())) + 16.;
            if remaining < 0. {
                break;
            }
            first -= 1;
        }
        let has_actions = !(self.actions.is_empty() && self.leading.is_none());
        let wraps = self.note_wraps && has_actions;
        let note_ink = self.note_ink.unwrap_or(p.ink_3);
        let framed = |foot: El| {
            foot.key(FOOT)
                .fill(self.fill.unwrap_or(Color::TRANSPARENT))
                .border_sides([1., 0., 0., 0.], p.rule)
                .border_layout()
        };
        let line =
            row()
                .w_full()
                .px(self.inset)
                // Buttons keep as much room below them as beside them, so they
                // don't crowd the dialog's bottom corner; a line of key hints
                // alone stays a slim strip.
                .py(if has_actions { FOOT_INSET } else { S8 })
                .center_y()
                .gap(S8)
                .children(self.leading.map(|a| a.control))
                .child(
                    row()
                        .key("dialog-hints")
                        .grow(1.)
                        .min_w(0.)
                        .center_y()
                        .gap(S16)
                        .children(hints.iter().skip(first).map(|(keys, words)| {
                            draw_hint(s, (keys, words.as_str()), &self.bindings)
                        }))
                        .children(esc.map(|hint| draw_hint(s, hint, &[]).key(ESC_HINT))),
                )
                .children(note.map(|line| {
                    // Two wrapped lines together are a button's height.
                    let note = frame_text(
                        line,
                        12.,
                        if wraps { ACTION_HEIGHT / 2. } else { 16. },
                        REGULAR,
                        note_ink,
                    );
                    let note = if wraps {
                        note.wrap().max_lines(2)
                    } else {
                        note.truncate()
                    }
                    .max_w((note_width - 8.).max(0.))
                    .min_w(0.)
                    .shrink();
                    if let Some(key) = self.note_key {
                        note.key(key)
                    } else {
                        note
                    }
                }))
                .children(self.actions.into_iter().map(|a| a.control));
        let line = match self.height {
            Some(height) => line.py(0.).h(height).shrink_by(0.),
            None => line,
        };
        match self.under {
            None => framed(line),
            Some(under) => framed(
                col().w_full().child(line.pb(S8)).child(
                    row()
                        .w_full()
                        .px(FOOT_INSET)
                        .pb(FOOT_INSET)
                        .justify_end()
                        .child(
                            text(under)
                                .font(TEXT)
                                .color(p.ink_3)
                                .min_w(0.)
                                .shrink()
                                .wrap_anywhere(),
                        ),
                ),
            ),
        }
    }
}

pub(crate) fn frame_text(
    value: impl Into<String>,
    size: f32,
    height: f32,
    weight: f32,
    ink: Color,
) -> El {
    text(value.into())
        .font(TextStyle::new(size, weight).lh(height))
        .color(ink)
        .nowrap()
}

pub(crate) fn line_width(value: &str, size: f32, height: f32, weight: f32) -> f32 {
    rune::text::measure(value, &[], TextStyle::new(size, weight).lh(height), None)
        .0
        .ceil()
}

fn hint_width((keys, words): (&[&str], &str)) -> f32 {
    keys.iter()
        .map(|key| crate::ui::key_cap_width(key) + 6.)
        .sum::<f32>()
        + line_width(words, 11., 14., REGULAR)
}

/// One shortcut's chips and words, drawn as a foot's hints are, for a foot
/// that draws its own row.
pub(crate) fn hint_line(s: &App, hint: Hint) -> El {
    draw_hint(s, hint, &[])
}

fn draw_hint(s: &App, (keys, words): (&[&str], &str), bindings: &[HintBinding]) -> El {
    let p = &s.palette;
    let bind = |control: El, chip| {
        if let Some(binding) = bindings
            .iter()
            .find(|b| b.action == words && b.chip == chip)
        {
            (binding.bind)(control)
        } else {
            control
        }
    };
    let hint = row()
        .center_y()
        .gap(S6)
        .children(
            keys.iter()
                .map(|key| bind(crate::ui::key_cap(*key, p), Some(*key))),
        )
        .child(frame_text(words, 11., 14., REGULAR, p.ink_3));
    bind(hint, None)
}

pub(crate) fn head_tile(glyph: &'static rune::Icon, fill: Color, ink: Color) -> El {
    row()
        .size(32., 32.)
        .center()
        .radius(RADIUS_CARD)
        .fill(fill)
        .child(icon(glyph, 16., ink))
        .a11y_hidden()
}

pub(crate) fn head_icon_button(
    s: &App,
    key: &'static str,
    label: &str,
    glyph: &'static rune::Icon,
    disabled: bool,
    press: impl Fn(&mut App, &mut Tx) + Clone + 'static,
) -> El {
    crate::ui::pressable(head_icon_control(s, key, label, glyph, disabled), press)
}

pub(crate) fn head_icon_control(
    s: &App,
    key: &'static str,
    label: &str,
    glyph: &'static rune::Icon,
    disabled: bool,
) -> El {
    let p = &s.palette;
    row()
        .key(key)
        .size(28., 28.)
        .center()
        .radius(RADIUS_CONTROL)
        .role("button")
        .label(label)
        .focusable(!disabled)
        .disabled(disabled)
        .keyboard_focus_only()
        .hover(p.sheet_3)
        .cursor(crate::ui::hand_if(!disabled))
        .child(icon(glyph, 16., if disabled { p.ink_4 } else { p.ink_2 }))
}

pub(crate) use crate::ui::action::Weight;

/// Makes a footer control without choosing what its press authorizes.
pub(crate) fn foot_action(s: &App, key: &'static str, label: &str, weight: Weight) -> FootAction {
    foot_action_with_icon(s, key, label, weight, None)
}

pub(crate) fn foot_action_with_icon(
    s: &App,
    key: &'static str,
    label: &str,
    weight: Weight,
    glyph: Option<&'static rune::Icon>,
) -> FootAction {
    use crate::ui::action::{self, Size};
    let (control, width) = action::draw(&s.palette, label, weight, Size::Form, glyph, 240.);
    FootAction::fixed(control.key(key), width)
}

impl FootAction {
    /// Rune sends pointer-up to the current handler at the pressed path. Keep
    /// the button's name for keyboard focus, but retire its parent whenever
    /// the review changes. Use revision numbers, never the reviewed content.
    pub(crate) fn for_review(
        self,
        opening: u64,
        revision: u64,
        connection: Option<u64>,
        inventory: Option<u64>,
        ready: bool,
    ) -> Self {
        let parent = format!("review-{opening}-{revision}-{connection:?}-{inventory:?}-{ready}");
        self.bind(|control| row().key(parent).child(control))
    }

    pub(crate) fn into_control(self) -> El {
        self.control
    }

    pub(crate) fn fixed(control: El, width: f32) -> Self {
        Self { control, width }
    }

    pub(crate) fn bind(mut self, bind: impl FnOnce(El) -> El) -> Self {
        self.control = bind(self.control);
        self
    }
}

/// What a dialog's surface is filled with. Each dialog paints its own.
pub enum Ground {
    /// The same colour across the whole surface.
    Flat(Color),
    /// `top` at the surface's top edge fading to `bottom` at `end`, a share
    /// of the surface's height, and `bottom` below it.
    Wash { top: Color, bottom: Color, end: f32 },
}

/// The key of the element the whole window is drawn in, whose size is the
/// window's.
const ROOT: &str = "kit-root";

/// The key of a dialog's surface, which a dialog reads its own drawn height
/// from.
pub const SURFACE: &str = "dialog-surface";

/// The key of the button that closes the dialog without taking its action.
pub(crate) const CLOSE_BUTTON: &str = "dialog-close";

/// The room a dialog keeps clear between its surface and the window's
/// edges.
pub(crate) const MARGIN: f32 = S16;

/// The frame of a dialog; its content can also supply its own scroll and focus.
pub struct Chrome {
    /// Clear space between the surface and its body.
    pub padding: f32,
    /// Whether the body scrolls as a whole.
    pub scroll: bool,
    /// Whether the surface, rather than a control inside, takes initial focus.
    pub focus_surface: bool,
}

/// A number for one opening of a dialog. A button takes no press that began
/// on another dialog when its parent is keyed by this. The version of the
/// window's dialog can't serve for that: it also grows when a field only gives
/// the keyboard up, which a press on a button beside it makes it do, and the
/// button is then gone before the pointer comes up.
pub(crate) fn next_opening() -> u64 {
    static OPENINGS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    OPENINGS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1
}

impl App {
    /// The window whose open dialog `sent` recognises as the one that sent
    /// a request. Its reply goes back to that window wherever the keyboard
    /// is now; once that dialog or its window has closed, there is none, and
    /// the reply is dropped rather than shown in another window.
    pub(crate) fn window_with_dialog(&self, sent: impl Fn(&Dialog) -> bool) -> Option<WindowId> {
        self.windows
            .ids()
            .into_iter()
            .find(|&window| self.windows.get(window).dialog.as_ref().is_some_and(&sent))
    }

    /// Opens `dialog` over the window `which`, in place of any dialog open
    /// there now. A dialog one window at most may hold opens only where no
    /// other window holds it; [`App::open_dialog_by`] brings it to the
    /// person when they ask for it.
    pub fn open_dialog(&mut self, which: impl Which, dialog: Dialog) {
        let here = self.windows.id_of(which);
        if dialog
            .held()
            .is_some_and(|held| self.holder_of(&held, here).is_some())
        {
            return;
        }
        self.place_dialog(here, dialog);
    }

    /// Puts `dialog` over the window `which`, in place of any dialog open
    /// there now.
    pub(crate) fn place_dialog(&mut self, which: impl Which, dialog: Dialog) {
        // A card's press waits for its presence request only while the
        // card's dialog stays: another dialog in its place ends the wait.
        self.windows.get_mut(which).gate.drop_presence();
        if matches!(
            self.windows.get(which).dialog.as_ref(),
            Some(Dialog::UsageAccount(_))
        ) {
            self.panes.quotas.clear_confirmation();
        }
        // Replacing the sign-in dialog clears its fields, not a pending sign-in.
        if matches!(
            self.windows.get(which).dialog.as_ref(),
            Some(Dialog::AddSignIn(_))
        ) {
            crate::panes::sign_ins::add_left(self);
        }
        // A Catalog review's sign-in step goes with the review it stood in,
        // even when another review takes its place.
        let window = self.windows.id_of(which);
        crate::panes::sign_ins::card_setup_left(self, window);
        // A version chooser's dialog that goes lets go of its chooser.
        if let Some(Dialog::Versions(opened)) = self.windows.get(which).dialog.as_ref() {
            let book = crate::panes::sign_ins::versions::book(opened);
            crate::panes::sign_ins::versions::closing(self, book);
        }
        // A cost dialog that goes ends its opening; a save it sent goes on.
        let window = self.windows.id_of(which);
        crate::panes::sign_ins::cost_edit::closing(self, window);
        details::archive::leave(self, which);
        restore::leave(self, which);
        // This window's own Doctor ends when another dialog takes its place.
        // Another window's goes on.
        if !matches!(dialog, Dialog::Doctor(_))
            && self.window_holds(&one_holder::Held::Doctor, window)
        {
            doctor::close(self, which);
        }
        if matches!(
            self.windows.get(which).dialog.as_ref(),
            Some(Dialog::Setup(_))
        ) {
            setup::close(self, which);
        }
        self.cancel_stop_everything(which);
        self.cancel_command_hold(which);
        let window = self.windows.get_mut(which);
        window.departures += 1;
        window.work_search.leave();
        window.palette_previews.get_mut().clear();
        *window.menu = None;
        document_notes::keep_replies(self, which, document_notes::Closing::Every);
        let window = self.windows.get_mut(which);
        // The import sheet keeps its picks in its window while another
        // dialog takes its place, or the place of one over it.
        for (under, _) in std::mem::take(&mut *window.covered_dialogs) {
            if let Dialog::Import049(sheet) = under {
                *window.import049 = import049::kept(sheet, &self.data.import049);
            }
        }
        // A recovery key's words are on screen only in their own dialog.
        window.recovery_words = None;
        if let Some(Dialog::Import049(sheet)) = window.dialog.take() {
            *window.import049 = import049::kept(sheet, &self.data.import049);
        }
        *window.dialog = Some(dialog);
        window.arrival_read_failure = None;
        self.settle_run_charts();
        // A Budgets dialog this replaced, or cleared from under the one it
        // replaced, gives back what it held; so does a Settings review.
        crate::panes::analytics::budget_edit::reconcile(self);
        settings_review::reconcile(self);
        crate::panes::settings::sheet::reconcile(self);
        // So does a Runs detail: its window stops reading it.
        let window = self.windows.id_of(which);
        run_detail::release(self, window);
        self.wake_permission_review(window);
    }

    /// Puts `dialog`, the page of a card that replaces an open one, where that
    /// one is in `window`: `at` places from the bottom of the dialogs another
    /// one covers, or with none on top. What the person can press there is
    /// new, so the window waits out its usual time before a press counts, and
    /// nothing pressed on the old page is kept.
    pub(crate) fn replace_ask(&mut self, window: WindowId, at: Option<usize>, dialog: Dialog) {
        if let Some(at) = at {
            if let Some((under, focus)) = self.windows.get_mut(window).covered_dialogs.get_mut(at) {
                *under = dialog;
                *focus = None;
            }
            return;
        }
        let (number, now) = (self.windows.number(window), crate::gate::now(self));
        crate::panes::sign_ins::card_setup_left(self, window);
        self.cancel_stop_everything(window);
        self.cancel_command_hold(window);
        let state = self.windows.get_mut(window);
        state.gate.drop_presence();
        state.gate.moved(number, now);
        state.departures += 1;
        *state.menu = None;
        *state.dialog = Some(dialog);
        self.wake_permission_review(window);
    }

    /// Opens a reader over the window `which` without discarding the fields
    /// or reading behind it.
    pub(crate) fn cover_with_reader(
        &mut self,
        which: impl Which,
        dialog: Dialog,
        focus: Option<String>,
    ) {
        self.cancel_command_hold(which);
        let window = self.windows.get_mut(which);
        window.departures += 1;
        window.work_search.leave();
        *window.menu = None;
        if let Some(mut under) = window.dialog.take() {
            if let Dialog::Hire(opened) = &mut under {
                hire::cancel_check(opened);
            }
            if let Dialog::Call(call) = &mut under {
                call.reads.pause_shell();
                call.ahead.clear();
            }
            // A temporary preview an approval card shows goes once another
            // dialog covers the card.
            if let Dialog::Ask(opened) = &mut under {
                crate::panes::ask_dialog::preview::covered(opened);
            }
            window.covered_dialogs.push((under, focus));
        }
        *window.dialog = Some(dialog);
        self.wake_permission_review(which);
    }

    /// Opens `dialog` where a page may take the whole window. The page hides
    /// the workspace's own dialog and gives it back later, so `dialog` covers
    /// that one. Replacing it would lose what the person typed there.
    pub(crate) fn open_over_page(&mut self, which: impl Which, dialog: Dialog) {
        if crate::module_health::takes_window(self) {
            self.cover_with_reader(which, dialog, None);
        } else {
            self.open_dialog(which, dialog);
        }
    }

    /// Closes the dialog open over the window `which`. Rune's modal gives
    /// the keyboard back to where it was before the dialog opened.
    pub fn close_dialog(&mut self, which: impl Which) {
        document_notes::keep_replies(self, which, document_notes::Closing::OnTop);
        let hands_back = persona_editor::hands_back(self, which);
        // The card whose press waited for a presence request is gone.
        if let Some(Dialog::Presence(opened)) = self.windows.get(which).dialog.as_ref() {
            let now = self.app_clock_ms();
            if self
                .data
                .approval_keys
                .requests
                .get(&opened.key)
                .is_some_and(|held| {
                    held.request.broadcast_name().is_some()
                        && !matches!(
                            held.phase,
                            crate::source::approval_key::presence_ui::Phase::Dropped
                        )
                })
            {
                let clock = self.data.approvals.clock_on(Some(&opened.key.0));
                self.data
                    .approval_keys
                    .dismiss_shared(&opened.key, now, clock);
            }
        } else {
            self.windows.get_mut(which).gate.drop_presence();
        }
        if matches!(
            self.windows.get(which).dialog.as_ref(),
            Some(Dialog::UsageAccount(_))
        ) {
            self.panes.quotas.clear_confirmation();
        }
        // A window that opens the sign-in dialog later must see empty fields.
        if matches!(
            self.windows.get(which).dialog.as_ref(),
            Some(Dialog::AddSignIn(_))
        ) {
            crate::panes::sign_ins::add_left(self);
        }
        let window = self.windows.id_of(which);
        crate::panes::sign_ins::card_setup_left(self, window);
        // A version chooser's dialog that goes lets go of its chooser.
        if let Some(Dialog::Versions(opened)) = self.windows.get(which).dialog.as_ref() {
            let book = crate::panes::sign_ins::versions::book(opened);
            crate::panes::sign_ins::versions::closing(self, book);
        }
        // A cost dialog that goes ends its opening; a save it sent goes on.
        let window = self.windows.id_of(which);
        crate::panes::sign_ins::cost_edit::closing(self, window);
        details::archive::leave(self, which);
        restore::leave(self, which);
        if matches!(*self.windows.get(which).dialog, Some(Dialog::Doctor(_))) {
            doctor::close(self, which);
        }
        if matches!(*self.windows.get(which).dialog, Some(Dialog::Setup(_))) {
            setup::close(self, which);
        }
        if matches!(
            *self.windows.get(which).dialog,
            Some(Dialog::SettingsChange)
        ) {
            crate::panes::settings::file_change::leave(self);
        }
        if matches!(
            *self.windows.get(which).dialog,
            Some(Dialog::SettingsApproval(_))
        ) {
            crate::source::settings_approval::close_review(self);
        }
        self.cancel_stop_everything(which);
        self.cancel_command_hold(which);
        let window = self.windows.get_mut(which);
        window.work_search.leave();
        window.palette_previews.get_mut().clear();
        *window.menu = None;
        // A recovery key's words go with their dialog: closing it wipes them.
        if matches!(*window.dialog, Some(Dialog::RecoveryKey(_))) {
            window.recovery_words = None;
        }
        let leaves_reading = matches!(*window.dialog, Some(Dialog::Work(_) | Dialog::RunChart(_)));
        // The import sheet keeps its picks in its window once it closes.
        if matches!(*window.dialog, Some(Dialog::Import049(_)))
            && let Some(Dialog::Import049(sheet)) = window.dialog.take()
        {
            *window.import049 = import049::kept(sheet, &self.data.import049);
        }
        *window.dialog = window.covered_dialogs.pop().map(|(under, _)| under);
        if leaves_reading {
            window.arrival_read_failure = None;
        }
        self.settle_run_charts();
        // A Budgets dialog this closed gives back what it held; so does a
        // Settings review, and a Runs detail, whose window stops reading it.
        crate::panes::analytics::budget_edit::reconcile(self);
        settings_review::reconcile(self);
        crate::panes::settings::sheet::reconcile(self);
        let window = self.windows.id_of(which);
        run_detail::release(self, window);
        self.wake_permission_review(window);
        if hands_back {
            persona_editor::hand_back(self, window);
        }
    }

    /// Closes the dialog in the window `which` that `is` recognises. One that
    /// another dialog covers goes from under it, and what the person looks
    /// at on top of it stays open.
    pub(crate) fn close_dialog_that(&mut self, which: impl Which, is: impl Fn(&Dialog) -> bool) {
        let here = self.windows.id_of(which);
        let window = self.windows.get(here);
        if window.dialog.as_ref().is_some_and(&is) {
            return self.close_dialog(here);
        }
        let mut covered = window.covered_dialogs.iter();
        let Some(at) = covered.rposition(|(dialog, _)| is(dialog)) else {
            return;
        };
        document_notes::keep_replies(self, here, document_notes::Closing::Under(at));
        self.windows.get_mut(here).covered_dialogs.remove(at);
    }

    /// Closes the dialogs in the window `which` that a quick session's pane
    /// opened, and what covers them, once the window shows another session
    /// or no longer shows that visit in panes from the same place.
    pub(crate) fn close_visit_dialogs(&mut self, which: impl Which) {
        let left = |s: &Self| {
            let window = s.windows.get(which);
            let now = Tracked::peek(&window.quick_visit).as_ref().map(Visit::at);
            let gone = |dialog: &Dialog| {
                dialog
                    .of_visit()
                    .is_some_and(|at| now.is_none_or(|now| !now.same_source(at)))
            };
            Tracked::peek(&window.dialog).iter().any(gone)
                || Tracked::peek(&window.covered_dialogs)
                    .iter()
                    .any(|(dialog, _)| gone(dialog))
        };
        while left(self) {
            self.close_dialog(which);
        }
    }

    fn wake_permission_review(&self, which: impl Which) {
        let window = self.windows.get(which);
        if window.on_screen
            && !window.gate.looks_only()
            && matches!(window.dialog.as_ref(), Some(Dialog::Ask(opened)) if opened.has_permission_visit())
        {
            self.wake_for_poll();
        }
    }
}

/// Draws the window's open dialog, if there is one, into `layer`, over the
/// dialogs it covers (see `stack`).
pub fn draw(s: &InWindow, cx: &mut Cx<App>, layer: &mut Vec<El>) {
    stack::draw(s, cx, layer);
}

/// Draws the window's open dialog into `layer` without the ones under it:
/// those belong to the workspace, which the page this one stands over hides.
/// The holder it is drawn in is the one [`draw`] gives it, so Rune
/// keeps its keyboard and its scroll as the page comes and goes beneath it.
pub(crate) fn draw_alone(s: &InWindow, cx: &mut Cx<App>, layer: &mut Vec<El>) {
    let Some(top) = &*s.window().dialog else {
        return;
    };
    let mut drawn = Vec::new();
    let place = stack::Place {
        inset: 0.,
        covered: false,
    };
    draw_one(s, cx, top, place, &mut drawn);
    let holder = |key: String| el().key(key).absolute(0., 0.).w_full().h_full();
    let level = stack::level_key(s.window().covered_dialogs.len());
    layer.push(holder("dialog-levels".into()).child(holder(level).children(drawn)));
}

/// Draws `dialog` into `layer` as it stands at `place`: the dimming sheet,
/// then the surface.
fn draw_one(
    s: &InWindow,
    cx: &mut Cx<App>,
    dialog: &Dialog,
    place: stack::Place,
    layer: &mut Vec<El>,
) {
    let covered = place.covered;
    s.running_calls.dialog_begins(s.id());
    let inset = place.inset;
    // A reading with one of its own forms open is drawn as a form until
    // that form closes: the history arrows wait, as they do for any form.
    let reading = dialog.drawn_as_reading();
    let full = cx.layout_size(ROOT).unwrap_or([0., 0.]);
    // A dialog inset from the window's top and bottom lays itself out for a
    // window shorter by twice the inset, so one whose height is a share of
    // the window's comes out shorter as a whole and keeps its foot in sight. It
    // keeps the window's width, so it chooses its usual width, which the
    // host then narrows.
    let window = [full[0], (full[1] - 2. * inset).max(0.)];
    let mut inner_layers = Vec::new();
    let drawing: Drawing = match dialog {
        Dialog::UsageAccount(opened) => usage_account::draw(s, opened).into(),
        Dialog::Ask(opened) => ask_dialog::draw(s, opened, window),
        Dialog::Document(opened) => crate::panes::document::frame(s, opened, window).into(),
        Dialog::Commands(opened) => commands::draw(s, opened, window[1], cx).into(),
        Dialog::CommandSheet(opened) => command_sheet::draw(s, opened, &mut inner_layers).into(),
        Dialog::ConnectionRules(opened) => connection_rules::draw(s, opened).into(),
        Dialog::SettingsChange => crate::panes::settings::file_change::draw(s).into(),
        Dialog::SettingsProtection(_) => crate::panes::settings::protection::draw(s).into(),
        Dialog::SettingsApproval(_) => crate::panes::settings::approval_review::draw(s).into(),
        Dialog::SettingsReview(opened) => settings_review::draw(s, opened).into(),
        Dialog::SettingsAdd(opened) => crate::panes::settings::sheet::draw(s, opened).into(),
        Dialog::SettingsModel(opened) => {
            crate::panes::settings::draw_model_choice(s, opened).into()
        }
        Dialog::CatalogReview(opened) => {
            crate::panes::catalog::review::draw(s, opened, window[0]).into()
        }
        Dialog::UpdateAll(opened) => {
            crate::panes::catalog::review::update_all::draw(s, opened, window[0]).into()
        }
        Dialog::BackupRestore(opened) => crate::panes::backup::dialog::draw(s, opened).into(),
        Dialog::BackupSetup(opened) => crate::panes::backup::setup::dialog(s, opened).into(),
        Dialog::ProjectFolder(opened) => crate::panes::projects::draw_browser(s, opened).into(),
        Dialog::QuickFolder(opened) => crate::rail::quick_folder::draw(s, opened).into(),
        Dialog::Doctor(opened) => doctor::draw(s, opened, window).into(),
        Dialog::Setup(opened) => setup::draw(s, opened, window).into(),
        Dialog::Update(opened) => update::draw(s, opened, window).into(),
        Dialog::DeviceApproval(opened) => device::draw(s, opened).into(),
        Dialog::Presence(opened) => presence::draw(s, opened).into(),
        Dialog::AddSignIn(opened) => crate::panes::sign_ins::add_draw(s, opened, window).into(),
        Dialog::AddServer(opened) => add_server::draw(s, opened).into(),
        Dialog::ApproveTools(opened) => approve_tools::draw(s, opened).into(),
        Dialog::Model(opened) => model::draw(s, opened).into(),
        Dialog::ChooseModel(opened) => choose_model::draw(s, opened).into(),
        Dialog::PlanChange(opened) => plan_change::draw(s, opened, window).into(),
        Dialog::PersonaConfig(opened) => persona_config::draw(s, opened, window).into(),
        Dialog::Details(opened) => details::draw(s, opened, window),
        Dialog::Hire(opened) => hire::draw(s, opened).into(),
        Dialog::Import049(opened) => import049::draw(s, opened).into(),
        Dialog::Restore(opened) => restore::draw(s, opened).into(),
        Dialog::StopEverything(opened) => stop_everything::draw(s, opened).into(),
        Dialog::Confirm(question) => question.draw(s).into(),
        Dialog::RemoveRegistration(opened) => {
            crate::panes::projects::removal::draw(s, opened).into()
        }
        Dialog::RemovalReview(opened) => opened.draw(s, window).into(),
        Dialog::NewRoom(opened) => new_room::draw(s, opened).into(),
        Dialog::Note(opened) => note::draw(s, opened).into(),
        Dialog::RecoveryKey(opened) => recovery_key::draw(s, opened).into(),
        Dialog::RecoveryManage(opened) => recovery_manage::draw(s, opened).into(),
        Dialog::RecoveryChoice(opened) => recovery_choice::draw(s, opened).into(),
        Dialog::PasskeyFile(opened) => passkey_file::draw(s, opened).into(),
        Dialog::RecoveryImport(opened) => recovery_import::draw(s, opened).into(),
        Dialog::MagicNote(opened) => {
            crate::magic_context::notes::dialog::draw(s, opened, window).into()
        }
        Dialog::RenamePage(opened) => rename_page::draw(s, opened).into(),
        Dialog::RunChart(opened) => run_chart::draw(s, opened, window).into(),
        Dialog::Work(opened) => work::draw(s, opened, window).into(),
        Dialog::ContextPart(opened) => context_part::draw(s, opened, window).into(),
        Dialog::Step(opened) => step::draw(s, opened, window).into(),
        Dialog::Call(opened) => call::draw(s, opened, window).into(),
        Dialog::Conversation(opened) => conversation::draw(s, opened, window).into(),
        Dialog::CallWords(opened) => call_words::draw(s, opened, window).into(),
        Dialog::Words(opened) => words::draw(s, opened, window).into(),
        Dialog::Room(opened) => room::draw(s, opened, window).into(),
        Dialog::Budget(opened) => budget::draw(s, opened).into(),
        Dialog::RunDetail(opened) => run_detail::draw(s, opened).into(),
        Dialog::RunTranscript(opened) => run_transcript::draw(s, opened, window).into(),
        Dialog::PermissionReview(opened) => permission_review::draw(s, opened).into(),
        Dialog::PermissionConfirm(opened) => permission_confirm::draw(s, opened).into(),
        Dialog::LinkQuestion(opened) => link_question::draw(s, opened).into(),
        Dialog::PermissionNote(opened) => permission_review::draw_note(s, opened).into(),
        Dialog::DeleteHistory(opened) => {
            crate::panes::permissions::history::delete::draw(s, opened).into()
        }
        Dialog::Versions(opened) => crate::panes::sign_ins::versions::draw(s, opened).into(),
        Dialog::AccountPick(opened) => {
            crate::panes::settings::account_pick::draw(s, opened, window).into()
        }
        Dialog::PersonaEditor(opened) => persona_editor::draw(s, opened).into(),
        Dialog::PersonaDiscard(question) => question.draw(s).into(),
        Dialog::PersonaLists(opened) => persona_lists::draw(s, opened).into(),
        Dialog::PersonaOptions(opened) => persona_options::draw(s, opened).into(),
        Dialog::PersonaInsert(opened) => persona_insert::draw(s, opened).into(),
        Dialog::PersonaPreview(opened) => persona_preview::draw(s, opened).into(),
        Dialog::PersonaSave(opened) => persona_save::draw(s, opened).into(),
        Dialog::PersonaPublish(opened) => persona_publish::draw(s, opened).into(),
        Dialog::KeyCost(opened) => crate::panes::sign_ins::cost_dialog::draw(s, opened).into(),
        Dialog::QuickDelete(opened) => crate::rail::quick_delete::draw(s, opened).into(),
        Dialog::QuickPersonas(sheet) => crate::rail::quick_personas::draw(s, sheet).into(),
        Dialog::RestartAlfonso(opened) => restart::draw(s, opened).into(),
        Dialog::HarnessProgram(opened) => harness_program::draw(s, opened).into(),
        Dialog::AddPhone(opened) => add_phone::draw(s, opened).into(),
        Dialog::AccountRemoval(opened) => crate::panes::computers::removal::draw(s, opened).into(),
        Dialog::PaidChoice(opened) => paid_choice::draw(s, opened).into(),
    };
    let p = &s.palette;
    // New Alfonso's steps move their box on the steps' own curve: its
    // height eases to each step while the rest of the window lands at once.
    let steps = crate::panes::commands::new_alfonso::in_steps(Some(dialog));
    let sheet = el()
        .key("dialog-sheet")
        .absolute(0., 0.)
        .w_full()
        .h_full()
        .fill(p.overlay)
        .a11y_hidden()
        .instant_changes();
    let doctor = matches!(dialog, Dialog::Doctor(_));
    layer.push(if doctor {
        doctor::backdrop(s, cx, sheet)
    } else {
        sheet
    });
    let [wide, high] = full;
    let fit = |width: f32| width.min((wide - 2. * MARGIN).max(0.));
    // The width the dialog stands at: its usual one, less the inset on
    // both sides.
    let narrow = |width: f32| (fit(width) - 2. * inset).max(0.);
    // The most height the window leaves the surface.
    let tallest = (high - 2. * (MARGIN + inset)).max(0.);
    let (surface, head, foot, last_close) = match drawing {
        Drawing::Unframed(surface) => (
            Surface {
                width: narrow(surface.width),
                ..*surface
            },
            None,
            None,
            None,
        ),
        Drawing::Framed(frame) => {
            let width = narrow(frame.width);
            let last_close = frame.head.last_close(s, width);
            let selection = |element| {
                if matches!(dialog, Dialog::Ask(_)) {
                    ask_dialog::selection_menu(element)
                } else {
                    element
                }
            };
            (
                Surface {
                    width,
                    label: frame.label,
                    ground: frame.ground,
                    chrome: Chrome {
                        padding: 0.,
                        scroll: frame.scroll,
                        focus_surface: frame.focus_surface,
                    },
                    body: frame.body,
                },
                Some(selection(if steps {
                    // The crumbs and the search land at once; only the
                    // step under them comes in.
                    frame.head.draw(s, width).instant_changes()
                } else {
                    frame.head.draw(s, width)
                })),
                Some(selection(frame.foot.draw(s, width))),
                last_close,
            )
        }
    };
    let width = fit(surface.width);
    let call = matches!(dialog, Dialog::Call(_));
    let conversation = matches!(dialog, Dialog::Conversation(_) | Dialog::CallWords(_));
    let words = matches!(dialog, Dialog::Words(_));
    let room = matches!(dialog, Dialog::Room(_));
    let approval = matches!(dialog, Dialog::Ask(opened) if opened.is_approval());
    let shadow = |y: f32, blur: f32, spread: f32, color: Color| Shadow {
        y,
        blur,
        spread,
        color,
        ..Shadow::default()
    };
    let content = col()
        .key("dialog-content")
        .w_full()
        .shrink()
        .min_h(0.)
        .padding(surface.chrome.padding)
        .child(surface.body);
    // A full review reads where each frame drew its list's viewport.
    let content = match presence_review::viewport(dialog) {
        Some(rect) => content.drawn_rect_into(rect),
        None => content,
    };
    let content = if surface.chrome.scroll {
        content.scroll(ScrollSpec::default())
    } else {
        content
    };
    // A focusable panel takes a press on its bare parts itself; one that is
    // not needs the floor, or a reading's backdrop beneath would take it.
    let floor = (reading && !surface.chrome.focus_surface).then(press_floor);
    let panel = col()
        .key(SURFACE)
        .radius(FRAME_RADIUS)
        .clip_rounded(FRAME_RADIUS)
        .role("dialog")
        .label(surface.label)
        .w(width)
        .max_h(tallest)
        .no_focus_ring()
        .on_key_preview(before_key)
        .on_key(key)
        .children(floor)
        .children(head)
        .child(content)
        .children(foot)
        .children(last_close)
        .children(
            match dialog {
                Dialog::Ask(_) => Some(ask_dialog::edges(s.id(), width)),
                Dialog::Document(_) => crate::panes::document::edges(
                    s.id(),
                    width,
                    alfonso_core::panes::document::Placement::Standalone,
                ),
                Dialog::Work(_) => Some(work::edges(s.id(), width)),
                Dialog::RunChart(_) => Some(run_chart::edges(s.id(), width)),
                _ => None,
            }
            .into_iter()
            .flatten(),
        );
    let panel = if !covered && !approval && matches!(dialog, Dialog::Ask(_) | Dialog::Room(_)) {
        let mut names = Vec::new();
        crate::composer_mentions::draw_dialog(s, s.id(), cx, &mut names);
        panel.children(names)
    } else {
        panel
    };
    let panel = if matches!(dialog, Dialog::Ask(_)) && !approval {
        panel.on_focus_change(ask_dialog::surface_focus_changed)
    } else {
        panel
    };
    let panel = if call {
        // A look-only window must not expose any of the call's selectable text.
        panel.selection_enabled(!s.window().gate.looks_only())
    } else {
        panel
    };
    let panel = if matches!(dialog, Dialog::CommandSheet(_)) {
        panel
            .on_key_preview(command_sheet::before_key)
            .on_key_up(command_sheet::key_up)
            .on_physical_input(|s: &mut App, event, tx| {
                if matches!(event, rune::PhysicalInput::FocusLost) {
                    s.cancel_command_hold(tx.window_key());
                }
                false
            })
    } else {
        panel
    };
    let panel = if doctor {
        panel
            .tab_index(-1)
            .on_key_preview(move |s, ev, tx| doctor::key(s, ev, tx, doctor::narrow(wide)))
            .on_key_up(doctor::key_up)
            .on_physical_input(|s: &mut App, event, tx| {
                if matches!(event, rune::PhysicalInput::FocusLost) {
                    doctor::release_fix_hold(s, tx);
                }
                false
            })
    } else {
        panel
    };
    let panel = if matches!(dialog, Dialog::Setup(_)) {
        panel
            .on_key_preview(setup::key)
            .on_key_up(setup::key_up)
            .on_physical_input(|s: &mut App, event, tx| {
                if matches!(event, rune::PhysicalInput::FocusLost) {
                    setup::focus_lost(s, tx);
                }
                false
            })
    } else {
        panel
    };
    let panel = if surface.chrome.focus_surface {
        let panel = panel.focusable(true);
        if reading && !covered {
            panel.autofocus()
        } else {
            panel
        }
    } else {
        panel
    };
    let panel = if approval {
        panel.tab_index(-1)
    } else if matches!(
        dialog,
        Dialog::HarnessProgram(_) | Dialog::PermissionConfirm(_) | Dialog::LinkQuestion(_)
    ) {
        // First of its controls, so it opens with the keyboard on no button
        // and Tab goes on to the first of them.
        panel.tab_index(BODY_TAB)
    } else if matches!(dialog, Dialog::Details(_)) && surface.chrome.focus_surface {
        // Before the list of pages: where a page inside takes away the control
        // that held the keyboard, the arrows and Return stay that page's.
        panel.tab_index(BODY_TAB)
    } else {
        panel
    };
    let panel = match surface.ground {
        Ground::Flat(colour) => panel.fill(colour),
        Ground::Wash { top, bottom, end } => panel.fill(bottom).linear_gradient(
            std::f32::consts::PI,
            [(0., top), (end.clamp(0., 1.), bottom), (1., bottom)],
        ),
    };
    // Rune clips a node's own shadow as well as its children. Cast the
    // edge around the surface, and clip only the surface and its contents.
    let panel = col()
        .key("dialog-edge")
        .w(width)
        .max_h(tallest)
        .radius(FRAME_RADIUS)
        .box_shadow(shadow(10., 30., -6., p.shadow.alpha(0.22)))
        .box_shadow(shadow(3., 8., 0., p.shadow.alpha(0.08)))
        .box_shadow(shadow(0., 0., 1., p.ink.alpha(0.08)))
        .child(panel);
    // A step's content mounts whole and plays its own entrance; the box
    // around it, and the foot under it, travel with the step's commit.
    let panel = if steps {
        panel.animated_changes().instant_entrances()
    } else {
        panel
    };
    // A modal's own node is not an initial Tab stop. Put the boundary
    // around the surface so it can take focus unless a child asks first.
    // A covered dialog is no modal: the one over it is.
    let panel = if reading || covered {
        panel
    } else {
        panel.modal_tx(true, close)
    };
    let (top, panel) = match dialog {
        Dialog::Ask(opened) if approval && !covered => {
            opened.keep_approval_top(full, MARGIN + inset, panel)
        }
        _ => (None, panel),
    };
    let host = col()
        .key("dialog-layer")
        .absolute(0., 0.)
        .w_full()
        .h_full()
        .py(MARGIN + inset)
        .items_center()
        .instant_changes();
    // The surface's top stands a tenth of the window's height down. This
    // space gives way first when the dialog is too tall for that.
    let centered = call
        || approval
        || conversation
        || words
        || room
        || doctor
        || matches!(
            dialog,
            Dialog::Setup(_)
                | Dialog::AddSignIn(_)
                | Dialog::AddServer(_)
                | Dialog::SettingsReview(_)
                | Dialog::SettingsAdd(_)
                | Dialog::SettingsModel(_)
                | Dialog::PermissionReview(_)
                | Dialog::PermissionConfirm(_)
                | Dialog::PermissionNote(_)
                | Dialog::DeleteHistory(_)
                | Dialog::Versions(_)
                | Dialog::AccountPick(_)
                | Dialog::PersonaEditor(_)
                | Dialog::PersonaDiscard(_)
                | Dialog::PersonaLists(_)
                | Dialog::PersonaOptions(_)
                | Dialog::PersonaInsert(_)
                | Dialog::PersonaPreview(_)
                | Dialog::PersonaSave(_)
                | Dialog::PersonaPublish(_)
                | Dialog::KeyCost(_)
                | Dialog::PaidChoice(_)
                | Dialog::QuickDelete(_)
                | Dialog::QuickPersonas(_)
                | Dialog::HarnessProgram(_)
        );
    // The removal review is centred only while it shows the review or its
    // results; its short frames stand where the app's other short ones do.
    let centered = centered || matches!(dialog, Dialog::RemovalReview(hosted) if hosted.centred());
    let above = el()
        .key("dialog-above")
        .h(top.unwrap_or_else(|| {
            if centered {
                0.
            } else {
                (high / 10. - MARGIN).max(0.)
            }
        }))
        .min_h(0.)
        .shrink();
    let host = if centered && top.is_none() {
        host.justify_center()
    } else {
        host
    };
    let host = if reading && !covered {
        reading_scope(s, cx, host, above, panel)
    } else {
        host.child(above).child(panel)
    };
    layer.push(host);
    layer.extend(inner_layers);
}

/// A press of a button that closes the dialog and can take the place of one
/// that acts, as Close takes Update's once the update runs. A double click on
/// the first would otherwise close the dialog that says how it goes.
pub(crate) fn close_pressed(s: &mut App, tx: &mut Tx) {
    if !crate::gate::strays(s, tx) {
        close(s, tx);
    }
}

pub(crate) fn close(s: &mut App, tx: &mut Tx) {
    if persona_editor::discard::ask(s, tx) || details::window::holds(s, tx) {
        return;
    }
    close_now(s, tx);
}

fn close_now(s: &mut App, tx: &mut Tx) {
    // Cancelling a sign-in needs an accepted press in this window. If the
    // close was not such a press, keep the pending sign-in on screen.
    if matches!(
        &*s.windows.get(tx.window_key()).dialog,
        Some(Dialog::AddSignIn(_))
    ) && !crate::panes::sign_ins::add_closing(s, tx)
    {
        return;
    }
    // A Catalog review's sign-in step ends as its Cancel ends it, and the
    // review stays: Escape and the close button act as Cancel does there.
    if crate::panes::sign_ins::card_setup_shown(s, s.windows.id_of(tx.window_key())) {
        crate::panes::sign_ins::card_setup_end(s, tx);
        return;
    }
    tx.instant();
    let previous = s
        .windows
        .get(tx.window_key())
        .covered_dialogs
        .last()
        .map(|(_, focus)| focus.clone());
    // A Catalog review opened from a computer's row gives the keyboard back
    // to that row's Review…, or to the row once it needs no approval.
    let window = s.windows.id_of(tx.window_key());
    let previous = crate::panes::catalog::review::focus_over_result(s, window)
        .map(Some)
        .or(previous);
    let step_origin = match &*s.windows.get(tx.window_key()).dialog {
        Some(Dialog::Step(opened)) => Some(opened.origin()),
        _ => None,
    };
    // A note's dialog gives the keyboard to the row of the note it showed
    // last, which its arrow keys may have moved from the row it opened from.
    let note_row = match &*s.windows.get(tx.window_key()).dialog {
        Some(Dialog::MagicNote(opened)) => Some((opened.pane, opened.id)),
        _ => None,
    };
    let return_to_composer = match &*s.windows.get(tx.window_key()).dialog {
        Some(Dialog::CommandSheet(opened)) => opened.return_focus.clone(),
        Some(Dialog::ConnectionRules(opened)) => opened.return_focus.clone(),
        Some(Dialog::Call(opened)) => opened.return_focus.clone(),
        Some(Dialog::Words(opened)) => opened.card.clone(),
        Some(Dialog::CallWords(opened)) => opened.return_to(),
        Some(Dialog::Room(opened)) => opened.return_focus.clone(),
        Some(Dialog::SettingsProtection(button)) => Some(button.clone()),
        Some(Dialog::SettingsApproval(button)) => Some(
            crate::panes::settings::approval_review::return_focus(s, tx.window_key(), button),
        ),
        Some(Dialog::SettingsChange) => {
            crate::panes::settings::file_change::opener(s, tx.window_key())
        }
        Some(Dialog::SettingsAdd(opened)) => Some(opened.opener().to_owned()),
        Some(Dialog::SettingsModel(opened)) => Some(opened.opener_key()),
        Some(Dialog::ChooseModel(opened)) => Some(opened.return_focus.clone()),
        Some(Dialog::CatalogReview(opened)) => Some(opened.return_focus.clone()),
        Some(Dialog::UpdateAll(opened)) => Some(opened.return_focus.clone()),
        Some(Dialog::BackupRestore(opened)) => Some(opened.return_focus.clone()),
        Some(Dialog::BackupSetup(opened)) => Some(opened.return_focus.clone()),
        Some(Dialog::ProjectFolder(opened)) => Some(opened.return_focus.clone()),
        Some(Dialog::QuickFolder(_)) => Some(crate::rail::quick_folder::return_focus()),
        Some(Dialog::Versions(opened)) => Some(opened.return_focus.clone()),
        Some(Dialog::RemoveRegistration(opened)) => Some(opened.return_focus()),
        Some(Dialog::AccountPick(opened)) => Some(opened.return_focus.clone()),
        Some(Dialog::PersonaEditor(opened)) => Some(opened.return_focus.clone()),
        Some(Dialog::PersonaSave(opened)) => opened.return_focus.clone(),
        Some(Dialog::PersonaPublish(opened)) => opened.return_focus.clone(),
        Some(Dialog::KeyCost(opened)) => {
            let from = opened.return_focus.clone();
            // The cost it set may have taken the button away.
            Some(crate::panes::analytics::budget_uncounted::instead_of(s, &from).unwrap_or(from))
        }
        Some(Dialog::ApproveTools(opened)) => Some(opened.return_focus(s)),
        Some(Dialog::RemovalReview(opened)) => Some(opened.return_focus()),
        Some(Dialog::QuickPersonas(sheet)) => {
            Some(crate::source::quick_sessions::saves::return_focus(s, sheet))
        }
        Some(Dialog::HarnessProgram(opened)) => opened.return_focus(),
        _ => None,
    };
    let return_to_pane = match &*s.windows.get(tx.window_key()).dialog {
        Some(Dialog::Document(view)) => view.return_to_pane,
        Some(Dialog::PermissionReview(opened)) => Some(opened.pane()),
        Some(Dialog::PermissionConfirm(opened)) => opened.pane(),
        Some(Dialog::PermissionNote(opened)) => Some(opened.pane()),
        Some(Dialog::DeleteHistory(opened)) => Some(opened.pane()),
        _ => None,
    };
    let doctor_origin = match &*s.windows.get(tx.window_key()).dialog {
        Some(Dialog::Doctor(opened)) => opened.return_to.clone(),
        _ => None,
    };
    let account_origin = match &*s.windows.get(tx.window_key()).dialog {
        Some(Dialog::UsageAccount(opened)) => Some(usage_account::origin(opened, s)),
        _ => None,
    };
    // A Settings review gives the keyboard back to Review… under it, which
    // shows again once the review is gone, or to the pane once the draft is.
    let review_origin = match &*s.windows.get(tx.window_key()).dialog {
        Some(Dialog::SettingsReview(opened)) => Some(settings_review::return_focus(s, opened)),
        _ => None,
    };
    // A Runs detail gives the keyboard to the list's selection, which a
    // replacement or a departure may have moved since it opened.
    let runs_origin = run_detail::opened(s, tx.window_key()).map(|opened| opened.pane);
    if account_origin.is_some() {
        s.cancel_reset(tx);
    }
    // Budgets' dialogs give back what they hold before they go, and so does
    // a Settings review.
    budget::closing(s, tx);
    settings_review::closing(s, tx);
    crate::panes::settings::sheet::closing(s, tx);
    s.close_dialog(tx.window_key());
    // What had the keyboard before is hidden with the workspace. The page
    // that hides it asks for the keyboard itself once nothing stands over it,
    // unless the doctor was opened with a button of the page.
    if crate::module_health::takes_window(s) {
        if let Some(origin @ doctor::ReturnTo::Notice) = doctor_origin {
            origin.focus(s, tx);
        }
        return;
    }
    if let Some(pane) = runs_origin {
        run_detail::closed(s, pane, tx);
    } else if let Some(row) = step_origin {
        crate::ui::focus_when_shown(tx, row);
    } else if let Some((pane, id)) = note_row {
        crate::magic_context::notes::focus_row(pane, id, tx);
    } else if let Some(previous) = previous {
        crate::ui::focus(tx, previous.unwrap_or_else(|| SURFACE.to_owned()));
    } else if let Some(pane) = return_to_pane {
        crate::ui::focus(tx, crate::holder::pane_key(pane));
    } else if let Some(field) = return_to_composer {
        crate::ui::focus(tx, field);
    } else if let Some(origin) = doctor_origin {
        origin.focus(s, tx);
    } else if let Some(row) = account_origin {
        crate::ui::focus_when_shown(tx, row);
    } else if let Some(control) = review_origin {
        crate::ui::focus_when_shown(tx, control);
    }
}

/// A dialog that acts on an Alfonso closes when its original destination
/// changes. A Usage account dialog closes if its account is no longer listed.
/// A Settings review closes once what it showed is over, and so does Approve
/// tools once they are approved or their list is gone. While a page takes the
/// whole window, the dialogs it hides stay as they are, and this waits until
/// they show again.
pub(crate) fn close_if_away(s: &mut App, tx: &mut Tx) -> bool {
    if crate::module_health::takes_window(s)
        && !crate::module_health::dialog_stands_over(s, tx.window_key())
    {
        return false;
    }
    // A request limit's provider that is no longer offered is unpicked
    // before the window draws again.
    let unpicked = crate::panes::settings::sheet::follow(s, tx.window_key());
    model::follow_link(s, s.windows.id_of(tx.window_key()), tx);
    let away = match &*s.windows.get(tx.window_key()).dialog {
        Some(Dialog::Model(opened)) => opened.left(s),
        Some(Dialog::Details(opened)) => opened.left(s),
        Some(Dialog::StopEverything(opened)) => opened.left(s),
        Some(Dialog::CommandSheet(opened)) => opened.left(s),
        Some(Dialog::PlanChange(opened)) => opened.left(s),
        Some(Dialog::UsageAccount(_)) => return usage_account::close_if_gone(s, tx),
        Some(Dialog::SettingsReview(opened)) => settings_review::over(s, tx.window_key(), opened),
        Some(Dialog::SettingsAdd(opened)) => {
            crate::panes::settings::sheet::away(s, tx.window_key(), opened)
        }
        Some(Dialog::ApproveTools(opened)) => opened.over(),
        Some(Dialog::RestartAlfonso(opened)) => restart::over(s, opened),
        Some(Dialog::HarnessProgram(opened)) => harness_program::over(s, opened),
        _ => false,
    };
    if away {
        close(s, tx);
    }
    away || unpicked
}

/// Lies under everything in a reading's panel and takes the presses that
/// nothing in the panel takes. Rune hands a press to the topmost element
/// that takes presses, and the backdrop that closes the reading lies
/// beneath the panel, so without this a press on a bare part of the panel
/// (its head, its foot, the space around a list) would close the reading.
/// The press does nothing here and leaves the keyboard where it was. Nor
/// does the pointer change over it: it keeps the arrow, not the hand the
/// window gives whatever takes a press.
fn press_floor() -> El {
    el().key("dialog-floor")
        .absolute(0., 0.)
        .w_full()
        .h_full()
        .a11y_hidden()
        .cursor(Cursor::Default)
        .preserve_focus_on_press(true)
        .on_press(|_: &mut App| {})
}

/// The reading and the history arrows share a modal scope. Nothing else
/// in the window takes a press; the area outside the reading still closes it.
fn reading_scope(s: &InWindow, cx: &Cx<App>, host: El, above: El, panel: El) -> El {
    let backdrop = el()
        .key("reading-backdrop")
        .absolute(0., 0.)
        .w_full()
        .h_full()
        .a11y_hidden()
        // A press here only closes the reading, so the arrow stays.
        .cursor(Cursor::Default)
        .preserve_focus_on_press(true)
        .on_press(close)
        .on_secondary_press(move |s: &mut App, _, tx| close(s, tx))
        .press_on_down();
    let arrows = [
        ("go-back", "Go back", false),
        ("go-forward", "Go forward", true),
    ];
    crate::history_mouse(host.modal_tx(false, close))
        .child(backdrop)
        .child(above)
        .child(panel)
        .children(arrows.into_iter().filter_map(|(key, label, forward)| {
            let [x, y, w, h] = cx.layout(key)?;
            let enabled = s.can_go(s.id(), forward);
            Some(
                el().key(format!("reading-{key}"))
                    .absolute(x, y)
                    .size(w, h)
                    .role("button")
                    .label(label)
                    .disabled(!enabled)
                    .focusable(false)
                    .preserve_focus_on_press(true)
                    .on_secondary_press(move |s: &mut App, _, tx| close(s, tx))
                    .press_on_down()
                    .on_press(move |s: &mut App, tx: &mut Tx| s.go(forward, tx)),
            )
        }))
}

/// Closes the dialog without taking its action.
fn close_button(s: &App) -> El {
    let p = &s.palette;
    row()
        .key(CLOSE_BUTTON)
        .center()
        .radius(RADIUS_CONTROL)
        .role("button")
        .label(alfonso_core::panes::ask_dialog::CLOSE)
        .focusable(true)
        .keyboard_focus_only()
        .cursor(rune::Cursor::Pointer)
        .hover(p.sheet_3)
        .on_press(|s: &mut App, tx: &mut Tx| {
            if !crate::ui::means_to_close(s, tx) {
                return;
            }
            // The person's own Close, which a full review keeps apart from
            // every other way its dialog goes.
            presence_review::closing(s, s.windows.id_of(tx.window_key()));
            close(s, tx);
        })
        .size(CLOSE_SIZE, CLOSE_SIZE)
        .child(icon(&icons::X, 16., p.ink_2))
}

// Keys the dialog takes before whatever holds the keyboard inside it. An
// open names list in an ask's field comes first, so its Return picks a name
// and sends nothing. The width keys belong to the dialog even when its note
// or transcript has focus.
fn before_key(s: &mut App, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if matches!(
        &*s.windows.get(tx.window_key()).dialog,
        Some(Dialog::Details(_))
    ) && details::key(s, ev, tx)
    {
        return true;
    }
    if matches!(
        &*s.windows.get(tx.window_key()).dialog,
        Some(Dialog::Hire(_))
    ) && hire::key(s, ev, tx)
    {
        return true;
    }
    if matches!(
        &*s.windows.get(tx.window_key()).dialog,
        Some(Dialog::Model(_) | Dialog::ChooseModel(_))
    ) && model::before_key(s, ev, tx)
    {
        return true;
    }
    if matches!(
        &*s.windows.get(tx.window_key()).dialog,
        Some(Dialog::Import049(_))
    ) && import049::key(s, ev, tx)
    {
        return true;
    }
    if matches!(
        &*s.windows.get(tx.window_key()).dialog,
        Some(Dialog::ProjectFolder(_))
    ) && crate::panes::projects::browser_key(s, ev, tx)
    {
        return true;
    }
    if matches!(
        &*s.windows.get(tx.window_key()).dialog,
        Some(Dialog::QuickFolder(_))
    ) && crate::rail::quick_folder::key(s, ev, tx)
    {
        return true;
    }
    if plan_change::before_key(s, ev, tx)
        || persona_config::before_key(s, ev, tx)
        || crate::panes::settings::file_change::before_key(s, ev, tx)
        || crate::panes::settings::approval_review::before_key(s, ev, tx)
    {
        return true;
    }
    // A head's proposal has its own keys, which come first, as an
    // approval's do.
    if matches!(&*s.windows.get(tx.window_key()).dialog, Some(Dialog::Ask(opened)) if opened.is_proposal())
    {
        return ask_dialog::proposal_key(s, ev, tx) || crate::history_key(s, ev, tx);
    }
    // An approval has no strip of files, and its own keys come first.
    if matches!(&*s.windows.get(tx.window_key()).dialog, Some(Dialog::Ask(opened)) if opened.is_approval())
    {
        return ask_dialog::approval_before_key(s, ev, tx) || crate::history_key(s, ev, tx);
    }
    if ask_dialog::fold_strip_key(s, ev, tx) || ask_dialog::keep_escape(s, ev, tx) {
        return true;
    }
    if matches!(
        *s.windows.get(tx.window_key()).dialog,
        Some(Dialog::Ask(_) | Dialog::Room(_))
    ) && crate::composer_mentions::key(s, ev, tx)
    {
        return true;
    }
    if crate::history_key(s, ev, tx) {
        return true;
    }
    if crate::panes::document::before_key(s, ev, tx) {
        return true;
    }
    match &*s.windows.get(tx.window_key()).dialog {
        Some(Dialog::Room(_)) => {
            crate::panes::room_posts::before_key(s, ev, tx);
            false
        }
        Some(Dialog::Document(_)) => crate::panes::document::resize_key(s, tx.window_key(), ev),
        Some(Dialog::RunChart(_)) => run_chart::resize_key(s, tx.window_key(), ev),
        Some(Dialog::Work(_)) => work::resize_key(s, tx.window_key(), ev),
        Some(Dialog::AddServer(_)) => add_server::before_key(s, ev, tx),
        _ => false,
    }
}

/// A key pressed while the keyboard is in the dialog. Returns whether the
/// dialog took it; Escape, which none takes, asks the modal to close it.
fn key(s: &mut App, ev: &KeyEvent, tx: &mut Tx) -> bool {
    match &*s.windows.get(tx.window_key()).dialog {
        Some(Dialog::Ask(_)) => ask_dialog::key(s, ev, tx),
        Some(Dialog::Document(_)) => crate::panes::document::key(s, ev, tx),
        Some(Dialog::Commands(_)) => commands::key(s, ev, tx),
        Some(Dialog::CommandSheet(_)) => command_sheet::key(s, ev, tx),
        Some(Dialog::ConnectionRules(_)) => connection_rules::key(s, ev, tx),
        Some(Dialog::ApproveTools(_)) => approve_tools::key(s, ev, tx),
        Some(Dialog::DeviceApproval(_)) => device::key(s, ev, tx),
        Some(Dialog::Presence(_)) => presence::key(s, ev, tx),
        Some(Dialog::AddSignIn(_)) => crate::panes::sign_ins::add_key(s, ev, tx),
        Some(Dialog::PermissionReview(_)) => permission_review::key(s, ev, tx),
        Some(Dialog::PermissionNote(_) | Dialog::DeleteHistory(_)) => false,
        Some(Dialog::Versions(_)) => crate::panes::sign_ins::versions::key(s, ev, tx),
        Some(Dialog::AccountPick(_)) => crate::panes::settings::account_pick::key(s, ev, tx),
        Some(Dialog::KeyCost(_)) => crate::panes::sign_ins::cost_dialog::key(s, ev, tx),
        Some(Dialog::CatalogReview(_)) => crate::panes::catalog::review::key(s, ev, tx),
        Some(Dialog::RemovalReview(_)) => {
            if ev.key != Key::Enter || ev.mods != Mods::default() || tx.focused() != Some(SURFACE) {
                return false;
            }
            s.close_dialog(tx.window_key());
            tx.instant();
            true
        }
        // Return while the question itself holds the keyboard only closes it,
        // so a Return that was on its way to something else confirms nothing.
        // With a button focused it is that button's press instead.
        Some(Dialog::Confirm(_) | Dialog::RemoveRegistration(_) | Dialog::LinkQuestion(_)) => {
            if ev.key != Key::Enter || ev.mods != Mods::default() || tx.focused() != Some(SURFACE) {
                return false;
            }
            s.close_dialog(tx.window_key());
            tx.instant();
            true
        }
        Some(Dialog::PaidChoice(_)) => paid_choice::key(s, ev, tx),
        Some(Dialog::NewRoom(_)) => new_room::key(s, ev, tx),
        Some(Dialog::Update(_)) => update::key(s, ev, tx),
        Some(Dialog::HarnessProgram(_)) => harness_program::key(s, ev, tx),
        Some(Dialog::RunChart(_)) => run_chart::key(s, ev, tx),
        Some(Dialog::Work(_)) => work::key(s, ev, tx),
        Some(Dialog::RunTranscript(_)) => run_transcript::key(s, ev, tx),
        Some(Dialog::ContextPart(_)) => context_part::key(s, ev, tx),
        Some(Dialog::Step(_)) => step::key(s, ev, tx),
        Some(Dialog::Call(_)) => call::key(s, ev, tx),
        Some(Dialog::Conversation(_)) => conversation::key(s, ev, tx),
        Some(Dialog::CallWords(_)) => call_words::key(ev, tx),
        Some(Dialog::Words(_)) => words::key(s, ev, tx),
        Some(Dialog::Room(_)) => room::key(s, ev, tx),
        Some(Dialog::MagicNote(_)) => crate::magic_context::notes::dialog::key(s, ev, tx),
        Some(Dialog::PlanChange(_)) => plan_change::key(s, ev, tx),
        Some(Dialog::PersonaConfig(_)) => persona_config::key(s, ev, tx),
        Some(Dialog::Details(_)) => details::after_key(s, ev, tx),
        Some(Dialog::PersonaEditor(_)) => persona_editor::key(s, ev, tx),
        Some(
            Dialog::PersonaDiscard(_)
            | Dialog::PersonaLists(_)
            | Dialog::PersonaOptions(_)
            | Dialog::PersonaInsert(_)
            | Dialog::PersonaPreview(_)
            | Dialog::PersonaSave(_)
            | Dialog::PersonaPublish(_)
            | Dialog::QuickDelete(_)
            | Dialog::RestartAlfonso(_)
            | Dialog::AddPhone(_)
            | Dialog::AccountRemoval(_)
            // Return updates only from the button itself.
            | Dialog::UpdateAll(_),
        ) => false,
        Some(Dialog::QuickPersonas(_)) => crate::rail::quick_replace::key(s, ev, tx),
        Some(
            Dialog::Note(_)
            | Dialog::RecoveryKey(_)
            | Dialog::RecoveryManage(_)
            | Dialog::RecoveryChoice(_)
            | Dialog::PasskeyFile(_)
            | Dialog::RecoveryImport(_)
            | Dialog::UsageAccount(_)
            | Dialog::RenamePage(_)
            | Dialog::Model(_)
            | Dialog::ChooseModel(_)
            | Dialog::Hire(_)
            | Dialog::Import049(_)
            | Dialog::Restore(_)
            | Dialog::StopEverything(_)
            | Dialog::SettingsChange
            | Dialog::SettingsProtection(_)
            | Dialog::SettingsApproval(_)
            | Dialog::SettingsReview(_)
            | Dialog::SettingsAdd(_)
            | Dialog::SettingsModel(_)
            | Dialog::BackupRestore(_)
            | Dialog::BackupSetup(_)
            | Dialog::ProjectFolder(_)
            | Dialog::QuickFolder(_)
            | Dialog::Setup(_)
            | Dialog::Budget(_)
            | Dialog::RunDetail(_)
            | Dialog::AddServer(_)
            | Dialog::PermissionConfirm(_)
            | Dialog::Doctor(_),
        )
        | None => false,
    }
}

/// Gives the replies to the dialog that made the read or send. Each reply
/// goes back to the window whose dialog sent it, in that window's own poll,
/// wherever the keyboard is now; a reply whose dialog has closed is taken
/// by whichever window polls first, and changes only what every window
/// shares.
pub(crate) fn poll_agent_dialogs(s: &mut App, tx: &mut Tx) -> bool {
    use crate::source::agent_dialogs::Reply;
    let mut changed = false;
    // Looked at before it is taken: taking an empty queue is still a write.
    let replies = if s.data.agent_dialogs.replies.is_empty() {
        Vec::new()
    } else {
        std::mem::take(&mut s.data.agent_dialogs.replies)
    };
    let here = s.windows.id_of(tx.window_key());
    let mut later = Vec::new();
    for reply in replies {
        let sender = s
            .window_with_dialog(|dialog| match &reply {
                Reply::Choices(read, _) => model::sent(dialog, &read.opening),
                Reply::Changed(sent, _) => model::sent(dialog, &sent.opening),
                Reply::Stopped(id, _) => stop_everything::sent(dialog, id),
                Reply::Details(reply) => details::sent(dialog, &reply.opening),
                Reply::Hire(reply) => hire::sent(dialog, &reply.opening),
                Reply::PlanChange(reply) => plan_change::sent(dialog, &reply.opening),
                Reply::PersonaConfig(reply) => persona_config::sent(dialog, &reply.opening),
                Reply::PersonaPreview(reply) => persona_preview::source::sent(dialog, reply),
                Reply::PersonaSave(reply) => persona_save::source::sent(dialog, reply),
                Reply::PersonaLists(reply) => persona_lists::source::sent(dialog, reply),
                Reply::PersonaPublish(reply) => persona_publish::source::sent(dialog, reply),
            })
            .or_else(|| match &reply {
                Reply::Hire(reply) => ask_dialog::proposal::covered_sender(s, &reply.opening)
                    .or_else(|| hire::covered_sender(s, &reply.opening)),
                _ => None,
            });
        if sender.is_some_and(|sender| sender != here) {
            later.push(reply);
            continue;
        }
        changed |= match reply {
            Reply::Choices(read, result) => model::listed(s, here, read, result, tx),
            Reply::Changed(sent, result) => model::finished(s, here, sent, result),
            Reply::Stopped(id, result) => stop_everything::finished(s, here, &id, result),
            Reply::Details(reply) => details::answered(s, here, *reply, tx),
            Reply::Hire(reply) => {
                let tracked = ask_dialog::proposal::answer_received(&mut s.data, &reply);
                if matches!(
                    &reply.answer,
                    crate::source::agent_dialogs::hire::Answer::Answered(..)
                        | crate::source::agent_dialogs::hire::Answer::Outcome(..)
                ) {
                    tracked | ask_dialog::proposal_answered(s, here, *reply, tx)
                } else {
                    tracked | hire::answered(s, here, *reply, tx)
                }
            }
            Reply::PlanChange(reply) => plan_change::answered(s, here, *reply),
            Reply::PersonaConfig(reply) => persona_config::answered(s, here, *reply, tx),
            Reply::PersonaPreview(reply) => persona_preview::source::landed(s, here, *reply),
            Reply::PersonaSave(reply) => persona_save::source::landed(s, *reply),
            Reply::PersonaLists(reply) => persona_lists::source::landed(s, *reply),
            Reply::PersonaPublish(reply) => persona_publish::source::landed(s, *reply),
        };
    }
    if !later.is_empty() {
        s.data.agent_dialogs.replies.extend(later);
    }
    changed |= persona_save::source::finish_visible(s, here);
    // The persona editor's read of what its lists name and offer, sent
    // when the persona it is about calls for one.
    changed |= persona_lists::source::poll(s, here);
    changed |= details::poll(s, tx);
    // The offers of each paired computer whose Alfonso a window shows the
    // details of, observed only while one does.
    changed |= details::remote::observe_offers(s);
    // A paired change not yet sent stops once what it was reviewed on no
    // longer holds.
    crate::source::agent_dialogs::details::change::sweep(s);
    changed |= crate::source::agent_dialogs::persona_config::poll(s);
    changed |= persona_config::poll(s, tx);
    changed |= hire::poll(s, tx);
    changed |= ask_dialog::proposal_poll(s, here);
    // A permission review whose permission changed says so and can only
    // close.
    changed |= permission_review::poll(s);
    changed |= crate::panes::permissions::history::delete::poll(s);
    // What the dialog that confirms permissions or lifts a "no" is to sign
    // follows the list and the connection.
    changed |= permission_confirm::poll(s, tx);
    // A version chooser whose value was kept, or whose name has nothing
    // left to choose, closes.
    changed |= crate::panes::sign_ins::versions::poll(s);
    // The waiting settings change's watch and reads, and its review, which
    // closes in every window once the change is approved or undone.
    changed |= crate::source::settings_waiting::poll(s);
    // Whether settings approval is on, read while Settings is in sight, and
    // the review that turns it on or off, which closes once it is over.
    changed |= crate::source::settings_approval::poll(s, tx);
    // Settings' Safety level page: its reads while in sight, and the calls
    // an Apply or Undo has made due.
    changed |= crate::source::settings_safety::poll(s);
    // AI Model Routing's own settings page: its reads while in sight, the
    // person's changes, a save's calls, and what each window asks about.
    changed |= crate::source::routing_page::poll(s, tx);
    // Settings' Check a task: each window's visit, and the answers to the
    // reads it waits for.
    changed |= crate::panes::settings::check_poll(s, tx);
    // The Fonso browser setting's line: each window's visit to Browser and
    // Computer Use's page, and the answers to the reads it waits for.
    changed |= crate::panes::settings::browser_poll(s);
    // Settings' Licenses page: its file, read the first time a window
    // shows it.
    changed |= crate::panes::settings::licenses_poll(s);
    // An Add sheet whose window closed lets go of what it watched.
    crate::panes::settings::sheet::reconcile(s);
    if changed {
        tx.instant();
    }
    changed
}

impl Confirmation {
    fn draw(&self, s: &App) -> Frame {
        // Return on the question itself only closes it, as Esc does. The
        // foot names Esc alone: two keys with two words for one outcome
        // read as two different outcomes.
        let mut foot = Foot::new([]);
        foot.cancel = true;
        foot.actions = vec![
            form_button(s, "question-cancel", self.cancel, Weight::Plain, |s, tx| {
                s.close_dialog(tx.window_key());
                tx.instant();
            }),
            // Every question asked this way confirms something that can't be
            // taken back.
            form_button(s, CONFIRM, self.confirm, Weight::Danger, |s, tx| {
                if let Some(Dialog::Confirm(question)) =
                    s.windows.get_mut(tx.window_key()).dialog.take()
                {
                    tx.instant();
                    (question.action)(s, tx);
                }
            }),
        ];
        question_frame(s, &self.title, &self.detail, foot, true)
    }
}

fn question_frame(s: &App, title: &str, detail: &str, foot: Foot, focus_surface: bool) -> Frame {
    Frame {
        width: 400.,
        label: title.to_owned(),
        ground: Ground::Flat(s.palette.sheet),
        focus_surface,
        scroll: true,
        head: Head::new(s, title.to_owned()),
        body: col().w_full().padding(S16).gap(S4).children(
            detail
                .lines()
                .map(|line| words(line, 12.5, REGULAR, s.palette.ink_2)),
        ),
        foot,
    }
}

fn words(value: impl Into<String>, size: f32, weight: f32, ink: Color) -> El {
    text(value.into())
        .font(TextStyle::new(size, weight).lh(size * crate::panes::LINE_HEIGHT))
        .color(ink)
        .min_w(0.)
        .wrap()
}

/// A footer action that takes a normal press rather than a hold.
fn form_button(
    s: &App,
    key: &'static str,
    text: &'static str,
    weight: Weight,
    press: impl Fn(&mut App, &mut Tx) + 'static,
) -> FootAction {
    foot_action(s, key, text, weight).bind(|button| {
        button
            .cursor(Cursor::Pointer)
            .focusable(true)
            .tab_index(BODY_TAB)
            .press_on_return()
            .on_press(press)
    })
}

#[cfg(test)]
mod tests {
    use rune::{Key, KeyEvent, Mods, Runtime};

    use super::*;
    use crate::holder::pane_key;
    use crate::screen_tests::{click, labelled, rect_of, settle, window_of};

    /// The question of the ask the pinned Needs scene lists first.
    const ASK: &str = "Deploy the release now?";

    /// A window showing the Needs pane on pinned replies, with no dialog.
    fn needs() -> Runtime<App> {
        let mut rt = window_of((1400., 820.));
        rt.update(|s, _| crate::live_needs_scene(s));
        settle(&mut rt, 3);
        rt
    }

    /// Presses the card of the pinned ask, which opens it in the dialog.
    fn open(rt: &mut Runtime<App>) {
        let card = labelled(rt, ASK).expect("the pinned ask's card");
        click(rt, card);
        settle(rt, 2);
        assert!(
            rt.state.windows.first().dialog.is_some(),
            "a press on the card opens it"
        );
        assert!(rect_of(rt, SURFACE).is_some(), "the dialog is drawn");
    }

    fn press(rt: &mut Runtime<App>, key: Key) {
        rt.key(KeyEvent {
            key,
            mods: Mods::default(),
        });
        settle(rt, 2);
    }

    fn closed(rt: &Runtime<App>) -> bool {
        rt.state.windows.first().dialog.is_none() && rect_of(rt, SURFACE).is_none()
    }

    /// The key of the element that holds the keyboard.
    fn keyboard_at(rt: &Runtime<App>) -> Option<String> {
        rt.elements()
            .into_iter()
            .find(|element| element.focused && !element.exiting)
            .and_then(|element| element.key)
    }

    /// The card the Needs pane's keys have reached.
    fn picked(rt: &Runtime<App>) -> Option<usize> {
        rt.state.windows.first().panes.needs.picked(2)
    }

    #[test]
    fn pressing_an_ask_opens_its_dialog_without_a_transition() {
        let mut rt = needs();
        let card = labelled(&rt, ASK).expect("the pinned ask's card");
        click(&mut rt, card);
        assert!(
            rt.state.windows.first().dialog.is_some(),
            "the ask opens on the press"
        );
        let elements = rt.elements();
        let panel = elements
            .iter()
            .find(|e| e.key.as_deref() == Some(SURFACE))
            .expect("the dialog is drawn in the press's frame");
        let subtree = format!("{}/", panel.path);
        assert!(
            elements
                .iter()
                .filter(|e| {
                    e.path == panel.path
                        || e.path.starts_with(&subtree)
                        || e.key.as_deref() == Some("dialog-sheet")
                })
                .all(|e| !e.moving),
            "the ask dialog began a transition in the press's frame"
        );
    }

    #[test]
    fn a_dialog_dims_the_window_and_stands_a_tenth_down_at_its_width() {
        let mut rt = needs();
        open(&mut rt);
        let sheet = rect_of(&rt, "dialog-sheet").unwrap();
        assert_eq!(sheet, [0., 0., 1400., 820.], "the sheet covers the window");
        let [x, y, width, _] = rect_of(&rt, SURFACE).unwrap();
        assert_eq!(width, 980., "the ask dialog's own width");
        assert_eq!(x, (1400. - 980.) / 2., "centred");
        assert_eq!(y, 82., "a tenth of the window's height down");
        let close = rect_of(&rt, "dialog-close").unwrap();
        let head = rect_of(&rt, HEAD).unwrap();
        assert_eq!(
            [close[0] + close[2], close[1]],
            [x + width - 10., y + (head[3] - 1. - 28.) / 2.],
            "Close is centred at the right of the shared head"
        );

        // In a window too narrow for the dialog, it keeps 16 points at each
        // side.
        let mut rt = window_of((700., 600.));
        rt.update(|s, _| crate::live_needs_scene(s));
        settle(&mut rt, 3);
        rt.update(|s, _| {
            let ask = s.model.asks.iter().find(|ask| ask.q == ASK).unwrap();
            let id = ask.id.clone();
            crate::panes::ask_dialog::open(
                s,
                crate::dialog::one_holder::By::Itself(s.windows.first_id()),
                &id,
            );
        });
        settle(&mut rt, 3);
        let [x, _, width, height] = rect_of(&rt, SURFACE).unwrap();
        assert!(x >= 16. && x + width <= 700. - 16., "{x} {width}");
        assert!(height <= 600. - 32.);
    }

    #[test]
    fn a_dialog_closes_by_escape_by_its_button_and_by_a_press_outside() {
        let mut rt = needs();
        open(&mut rt);
        press(&mut rt, Key::Escape);
        assert!(closed(&rt), "Escape closes it");

        open(&mut rt);
        let close = labelled(&rt, "Close").expect("the close button");
        click(&mut rt, close);
        settle(&mut rt, 2);
        assert!(closed(&rt), "its button closes it");

        open(&mut rt);
        let before = picked(&rt);
        // Over another card of the pane behind: the press reaches only the
        // sheet over it.
        let other = rect_of(&rt, &pane_key(2)).unwrap();
        click(
            &mut rt,
            [other[0] + other[2] - 40., other[1] + other[3] - 40., 4., 4.],
        );
        settle(&mut rt, 2);
        assert!(closed(&rt), "a press outside closes it");
        assert_eq!(picked(&rt), before, "the press reached the pane behind");
    }

    #[test]
    fn the_pane_behind_takes_no_key_and_has_the_keyboard_back_after() {
        let mut rt = needs();
        open(&mut rt);
        let at = picked(&rt);
        assert!(at.is_some());
        assert_ne!(keyboard_at(&rt).as_deref(), Some(pane_key(2).as_str()));
        press(&mut rt, Key::Text("j".into()));
        press(&mut rt, Key::Down);
        assert_eq!(picked(&rt), at, "a key reached the pane behind the dialog");
        assert!(
            rt.state.windows.first().dialog.is_some(),
            "a key meant for the pane closed it"
        );
        press(&mut rt, Key::Escape);
        assert!(closed(&rt));
        assert_eq!(
            keyboard_at(&rt).as_deref(),
            Some(pane_key(2).as_str()),
            "the keyboard is back in the pane"
        );
        press(&mut rt, Key::Text("j".into()));
        assert_ne!(picked(&rt), at, "the pane takes its keys again");
    }
}
