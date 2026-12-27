//! The form that starts a quick session, drawn in the window's quick-session
//! area under its heading: the computer, project, folder, runner and model,
//! each a field that opens its choices; the computer's three personas; one
//! line that says what stops the message, or how the last one ended; and the
//! box for the first message with its Send. The model is chosen in a dialog
//! ([`crate::dialog::choose_model`]), the rest in lists under their fields.
//!
//! What a choice does, and when Send may be pressed, is
//! [`crate::source::quick_sessions::forms`]'s to say. Send, and the keys that
//! send, act for the review they were drawn with and for no other.
//!
//! The form opens with the keyboard in its message box. There Escape goes
//! straight Back, and Tab goes on to the next control, so every choice can be
//! reached without a pointer; the keys that send are the person's own, as in
//! every chat.

use alfonso_core::input::{self, Does, SendKey};
use alfonso_core::model::harness_name;
use alfonso_core::panes::hire::computers::Reach;
use alfonso_core::panes::hire::{HARNESS_MENU, HARNESSES, MODEL_MENU};
use alfonso_core::panes::model_dialog::chosen_model_words;
use alfonso_core::panes::quick_sessions::{ChoiceSlot, OpenDraftId, OwnerKey};
use rune::{
    Align, Color, El, FileDialogOptions, FileDialogResult, Key, KeyEvent, Mods, Shadow, TextStyle,
    Tx, col, el, row, text,
};
use rune_kit::TextArea;

use crate::chat::quick_deleted::{DELETED, KEPT};
use crate::dialog::choose_model::{self, Of};
use crate::icons;
use crate::menu::{self, Item};
use crate::palette::Palette;
use crate::source::quick_sessions::area::{self, Showing};
use crate::source::quick_sessions::deletes::owner_name;
use crate::source::quick_sessions::forms::send::{self, SEND};
use crate::source::quick_sessions::forms::{
    self, AnyFolder, Form, List, Notice, PersonaLine, Refused, Then, whole,
};
use crate::source::quick_sessions::saves;
use crate::state::{App, InWindow};
use crate::ui::action::{self, Size, Weight};
use crate::ui::picker::{self, Lead};
use crate::ui::scale::{
    ACTION_LABEL, ACTION_ROW_INSET, BODY, CODE, CONTROL_FIELD, PICKER_VALUE, RADIUS_CARD,
    RADIUS_CONTROL, S2, S6, S10, S12, TEXT,
};
use crate::ui::{hand_if, icon, pressable};

/// The keys of the form's parts.
pub(crate) const FIELDS: &str = "quick-form-fields";
pub(crate) const COMPUTER: &str = "quick-form-computer";
pub(crate) const PROJECT: &str = "quick-form-project";
pub(crate) const FOLDER: &str = "quick-form-folder";
/// The parts of that line without a project: the button that picks a folder,
/// the folder picked, and the cross that goes back to the session's own.
pub(crate) const ANY_FOLDER: &str = "quick-form-any-folder";
pub(crate) const PICKED_FOLDER: &str = "quick-form-picked-folder";
pub(crate) const OWN_FOLDER: &str = "quick-form-own-folder";
/// What is said under the folder, and its button.
pub(crate) const FOLDER_NOTE: &str = "quick-form-folder-note";
pub(crate) const FOLDER_AGAIN: &str = "quick-form-folder-again";
pub(crate) const RUNNER: &str = "quick-form-runner";
pub(crate) const MODEL: &str = "quick-form-model";
pub(crate) const PERSONAS: &str = "quick-form-personas";
pub(crate) const BAR: &str = "quick-form-persona-bar";
pub(crate) const PERSONA_LINE: &str = "quick-form-persona-line";
pub(crate) const CHANGE: &str = "quick-form-change-personas";
pub(crate) const NOTICE: &str = "quick-form-notice";
pub(crate) const AGAIN: &str = "quick-form-again";
pub(crate) const COMPOSER: &str = "quick-form-composer";

/// The key of the persona at `at` of the three.
pub(crate) fn persona_key(at: usize) -> String {
    format!("quick-form-persona-{at}")
}

/// The key of form `id`'s message box.
pub(crate) fn words_key(id: OpenDraftId) -> String {
    format!("quick-form-words-{id:?}")
}

/// The fields' names.
pub(crate) const COMPUTER_LABEL: &str = "Computer";
pub(crate) const PROJECT_LABEL: &str = "Project";
pub(crate) const FOLDER_LABEL: &str = "Folder";
pub(crate) const RUNS_ON: &str = "Runs on";
pub(crate) const PERSONA_LABEL: &str = "Persona";

/// What a field says before it holds a choice.
pub(crate) const CHOOSE_COMPUTER: &str = "Choose a computer";
pub(crate) const CHOOSE_PROJECT: &str = "Choose a project";
pub(crate) const CHOOSE_FOLDER: &str = "Choose a folder";
pub(crate) const CHOOSE_RUNNER: &str = "Choose a runner";
pub(crate) const CHOOSE_MODEL: &str = "Choose a model";
pub(crate) const CHOOSE_PERSONA: &str = "Choose a persona.";
pub(crate) const NO_FOLDER: &str = "No approved folder";
/// The choice of no project, and what is said of a session without one
/// wherever another's folder would be named.
pub(crate) const NO_PROJECT: &str = "No project";
/// The folder of a session without a project, unless the person picks one.
pub(crate) const OWN_FOLDER_WORDS: &str = "Its own empty folder";
pub(crate) const CHOOSE_ANY_FOLDER: &str = "Choose a folder\u{2026}";
/// What the cross beside a picked folder does.
pub(crate) const USE_OWN_FOLDER: &str = "Use its own empty folder";
pub(crate) const TRY_AGAIN: &str = "Try again";
/// Why a computer in the list can't be picked.
pub(crate) const NOT_CONNECTED: &str = "Not connected";
pub(crate) const NEEDS_UPDATE: &str = "Needs an update";
pub(crate) const CHECKING: &str = "Checking\u{2026}";
pub(crate) const READING_PROJECTS: &str = "Reading projects\u{2026}";
pub(crate) const READING_MODELS: &str = "Reading the models it can run\u{2026}";
pub(crate) const NO_MODELS: &str = "No model is offered here.";
pub(crate) const READING_PERSONAS: &str = "Reading the personas\u{2026}";

/// The project list's own words.
const PROJECTS: &str = "Projects";
const FIND_PROJECT: &str = "Find a project";
const NO_PROJECTS: &str = "No project matches.";

pub(crate) const CHANGE_WORDS: &str = "Change personas\u{2026}";
pub(crate) const CHECK_AGAIN: &str = "Check again";
/// The message box's name, which is its placeholder too, and the note beside
/// its Send, before and while its message goes.
pub(crate) const MESSAGE: &str = "Message";
pub(crate) const TEXT_ONLY: &str =
    "Text only for the first message. Attach files from the next message.";
pub(crate) const SENDING: &str = "Sending\u{2026}";
pub(crate) const MISMATCH: &str =
    "The session details don\u{2019}t match. Check the Sessions list.";

/// The form's measures: the names' column, the room between the lines, and a
/// smaller room in a short window.
const LABEL_WIDTH: f32 = 106.;
const LINE_GAP: f32 = 12.;
const SHORT_LINE_GAP: f32 = 9.;
const LINE_LABEL: TextStyle = BODY;
/// A field: the room at its sides and between its parts, its icon and the
/// up-and-down mark at its end.
const FIELD_GAP: f32 = 7.;
const FIELD_ICON: f32 = 16.;
const FIELD_MARK: f32 = 12.;
/// The cross beside a picked folder.
const CLEAR_SIDE: f32 = 24.;
const CLEAR_ICON: f32 = 14.;
/// A line that holds words in place of a field.
const QUIET_LINE: TextStyle = BODY.lh(QUIET_HEIGHT);
const QUIET_HEIGHT: f32 = 18.7;
/// The three personas: the groove they lie in, and one of them.
const BAR_HEIGHT: f32 = 34.;
const BAR_PAD: f32 = 3.;
const BAR_RADIUS: f32 = 8.;
const SEGMENT_HEIGHT: f32 = 28.;
const SEGMENT_RADIUS: f32 = 5.;
const CHANGE_WIDTH: f32 = 135.;
const PERSONA_WORDS: TextStyle = TEXT.lh(PERSONA_LINE_HEIGHT);
const PERSONA_LINE_HEIGHT: f32 = 17.;
/// The line over the message box.
const NOTICE_ABOVE: f32 = 14.;
const NOTICE_X: f32 = 13.;
const NOTICE_Y: f32 = 11.;
/// The button at the line's end, wider only if its words need it.
const AGAIN_WIDTH: f32 = 93.5;
/// The message box. Its border takes a point of room at each edge, where a plain
/// ring takes none, so its room inside is a point less. The field for the words
/// keeps room of its own around them, so the box gives it that much less and the
/// row under it that much more.
const BOX_ABOVE: f32 = 24.;
const SHORT_BOX_ABOVE: f32 = 16.;
const BOX_RADIUS: f32 = 14.;
const WORDS_ROOM: f32 = 8.;
const BOX_X: f32 = 13. - WORDS_ROOM;
const BOX_TOP: f32 = 13. - WORDS_TOP;
/// The words' first line stands this much under the field's top edge.
const WORDS_TOP: f32 = 5.;
const BOX_BOTTOM: f32 = 9.;
const BOX_WORDS_LEAST: f32 = 42. + WORDS_TOP;
const SHORT_BOX_WORDS_LEAST: f32 = 35. + WORDS_TOP;
const BOX_ROW: f32 = 30.;
const ARROW: f32 = 29.;
const ARROW_ICON: f32 = 16.;

/// The form of draft `id` under its heading, set closer in a `short` window.
pub(crate) fn draw(s: &InWindow, id: OpenDraftId, short: bool) -> Vec<El> {
    let Some(form) = forms::form(s, id) else {
        return Vec::new();
    };
    let mut parts = vec![fields(s, id, form, short)];
    parts.extend(notice(s, id));
    parts.push(composer(s, id, form, short));
    parts
}

/// One line of the form: its name, then what it holds.
fn line(p: &Palette, name: &'static str, holds: El) -> El {
    row()
        .w_full()
        .min_w(0.)
        .center_y()
        .child(
            text(name)
                .font(LINE_LABEL)
                .color(p.ink_3)
                .w(LABEL_WIDTH)
                // The field beside it says the same name with its value.
                .a11y_hidden(),
        )
        .child(col().grow(1.).shrink().min_w(0.).child(holds))
}

fn fields(s: &InWindow, id: OpenDraftId, form: &Form, short: bool) -> El {
    let p = &s.palette;
    let picks = form.picks();
    let lists = forms::lists(s);
    let owner = picks.owner.as_ref();
    let computer = owner.map_or_else(
        || CHOOSE_COMPUTER.to_owned(),
        |owner| forms::computer_label(s, owner),
    );
    let computer = Field {
        key: COMPUTER,
        label: COMPUTER_LABEL,
        value: computer,
        glyph: Some(&icons::MONITOR),
        mono: false,
        on: true,
        beside: None,
        opens: Opens::List,
    }
    .draw(s, move |s, tx| open_computers(s, id, tx));

    // The list, once it was read, or a failed read, which a press reads
    // again.
    let known = owner.and_then(|owner| lists.projects(owner));
    let failed = owner.is_some_and(|owner| lists.projects_failed(owner));
    let chosen = lists.project(picks);
    let project = Field {
        key: PROJECT,
        label: PROJECT_LABEL,
        value: match chosen {
            Some(project) => project.name.clone(),
            None if picks.no_project => NO_PROJECT.to_owned(),
            None if owner.is_some()
                && !failed
                && (known.is_none() || forms::choosing_project(s, id)) =>
            {
                READING_PROJECTS.to_owned()
            }
            None => CHOOSE_PROJECT.to_owned(),
        },
        glyph: None,
        mono: false,
        on: known.is_some() || failed,
        beside: None,
        opens: Opens::List,
    }
    .draw(s, move |s, tx| open_projects(s, id, tx));

    let folder = if picks.no_project {
        any_folder(s, id, form)
    } else if chosen.is_some_and(|project| project.folders.is_empty()) {
        text(NO_FOLDER)
            .font(QUIET_LINE)
            .color(p.ink_3)
            .label(format!("{FOLDER_LABEL}, {NO_FOLDER}"))
    } else {
        Field {
            key: FOLDER,
            label: FOLDER_LABEL,
            value: picks
                .folder
                .clone()
                .unwrap_or_else(|| CHOOSE_FOLDER.to_owned()),
            glyph: Some(&icons::FOLDER),
            mono: picks.folder.is_some(),
            on: chosen.is_some(),
            beside: None,
            opens: Opens::List,
        }
        .draw(s, move |s, tx| open_folders(s, id, tx))
    };

    let runner = Field {
        key: RUNNER,
        label: HARNESS_MENU,
        value: picks
            .harness
            .map_or_else(|| CHOOSE_RUNNER.to_owned(), harness_name),
        glyph: None,
        mono: false,
        on: owner.is_some(),
        beside: None,
        opens: Opens::List,
    }
    .draw(s, move |s, tx| open_runners(s, id, tx));
    let model = model(s, id, form);
    let runs_on = row()
        .w_full()
        .min_w(0.)
        .gap(S10)
        .child(half(runner))
        .child(half(model));

    col()
        .key(FIELDS)
        .w_full()
        .min_w(0.)
        .gap(if short { SHORT_LINE_GAP } else { LINE_GAP })
        .child(line(p, COMPUTER_LABEL, computer))
        .child(line(p, PROJECT_LABEL, project))
        .child(
            col()
                .w_full()
                .min_w(0.)
                .gap(S6)
                .child(line(p, FOLDER_LABEL, folder))
                .children(folder_note(s, id, form).map(|note| {
                    row()
                        .w_full()
                        .min_w(0.)
                        .child(el().w(LABEL_WIDTH))
                        .child(col().grow(1.).shrink().min_w(0.).child(note))
                })),
        )
        .child(line(p, RUNS_ON, runs_on))
        .child(line(p, PERSONA_LABEL, personas(s, id, form)))
}

/// What is said under the folder: why the one picked can't be used, with the
/// way on, or that this computer opens sessions only in a project.
fn folder_note(s: &InWindow, id: OpenDraftId, form: &Form) -> Option<El> {
    let p = &s.palette;
    let said = |words: String, ink| {
        text(words)
            .font(PERSONA_WORDS)
            .color(ink)
            .role("status")
            .wrap()
            .grow(1.)
            .shrink()
            .min_w(0.)
    };
    let Some(note) = forms::folder_note(s, id) else {
        let owner = form.picks().owner.as_ref()?;
        return forms::needs_project(s, id).then(|| {
            said(needs_project_words(&subject(s, owner)), p.ink_3)
                .key(FOLDER_NOTE)
                .w_full()
        });
    };
    let button = |words, on| {
        action::button(p, words, Weight::Plain, Size::Form, on)
            .key(FOLDER_AGAIN)
            .px(S10)
    };
    let button = match note.then {
        Then::Again(Some(review)) => Some(pressable(
            button(TRY_AGAIN, true),
            move |s: &mut App, tx: &mut Tx| press(s, id, review, FOLDER_AGAIN, tx),
        )),
        Then::Again(None) => Some(button(TRY_AGAIN, false)),
        Then::Pick => forms::any_folder(s, id).is_some().then(|| {
            pressable(
                button(CHOOSE_ANY_FOLDER, true),
                move |s: &mut App, tx: &mut Tx| choose_any_folder(s, id, tx),
            )
        }),
    };
    Some(
        row()
            .key(FOLDER_NOTE)
            .w_full()
            .min_w(0.)
            .gap(S12)
            .center_y()
            .child(said(note.words, p.ask_ink))
            .children(button),
    )
}

/// The folder of a session without a project: an empty one of its own, or any
/// the person picks. A line as high as a field, so that nothing under it
/// moves when a project is picked.
fn any_folder(s: &InWindow, id: OpenDraftId, form: &Form) -> El {
    let p = &s.palette;
    let line = row()
        .w_full()
        .min_w(0.)
        .h(CONTROL_FIELD)
        .gap(S10)
        .center_y();
    if let Some(folder) = &form.picks().folder {
        let clear = pressable(
            row()
                .key(OWN_FOLDER)
                .role("button")
                .label(USE_OWN_FOLDER)
                .help(USE_OWN_FOLDER)
                .size(CLEAR_SIDE, CLEAR_SIDE)
                .center()
                .radius(RADIUS_CONTROL)
                .hover(p.sheet_2)
                .focusable(true)
                .cursor(hand_if(true))
                .child(icon(&icons::X, CLEAR_ICON, p.ink_2).a11y_hidden()),
            move |s: &mut App, tx: &mut Tx| {
                forms::pick_no_project(s, id);
                crate::ui::focus_when_shown(tx, ANY_FOLDER);
                tx.instant();
            },
        );
        return line
            .child(icon(&icons::FOLDER, FIELD_ICON, p.ink).a11y_hidden())
            .child(
                text(folder.clone())
                    .key(PICKED_FOLDER)
                    .font(CODE)
                    .color(p.ink)
                    .label(format!("{FOLDER_LABEL}, {folder}"))
                    .min_w(0.)
                    .shrink()
                    .truncate(),
            )
            .child(clear);
    }
    let own = text(OWN_FOLDER_WORDS)
        .font(BODY)
        .color(p.ink)
        .label(format!("{FOLDER_LABEL}, {OWN_FOLDER_WORDS}"))
        .min_w(0.)
        .shrink()
        .truncate();
    let choose = forms::any_folder(s, id).is_some().then(|| {
        let button = action::button(p, CHOOSE_ANY_FOLDER, Weight::Plain, Size::Form, true)
            .key(ANY_FOLDER)
            .px(S10);
        pressable(button, move |s: &mut App, tx: &mut Tx| {
            choose_any_folder(s, id, tx)
        })
    });
    line.child(own).children(choose)
}

/// Picks any folder for a session without a project: the system's folder
/// picker on this computer, and the app's folder browser on a paired one.
/// The picker's answer, a frame or more later, goes only to the form that
/// asked. It writes nothing, and a window a script drives opens none.
pub(super) fn choose_any_folder(s: &mut App, id: OpenDraftId, tx: &mut Tx) {
    match forms::any_folder(s, id) {
        Some(AnyFolder::Here) => {}
        Some(AnyFolder::On(fingerprint)) => {
            if !tx.key_repeat() {
                super::quick_folder::open(s, id, fingerprint, tx);
            }
            return;
        }
        None => return,
    }
    let window = s.windows.id_of(tx.window_key());
    if tx.key_repeat() || s.windows.get(window).gate.looks_only() {
        return;
    }
    tx.open_folder(
        FileDialogOptions {
            title: CHOOSE_FOLDER.into(),
            ..Default::default()
        },
        move |s: &mut App, answer: FileDialogResult, tx: &mut Tx| {
            use crate::ui::file_dialog::{Kind, answer as picked};
            let answer = picked(
                answer,
                Kind::Folder,
                "quick session: the folder picker failed",
            );
            if forms::folder_picked(s, id, answer) && s.windows.id(tx.window_key()) == Some(window)
            {
                crate::ui::focus_when_shown(tx, OWN_FOLDER);
            }
            tx.instant();
        },
    );
}

/// One of two fields that share a line evenly.
fn half(field: El) -> El {
    el().w(0.).grow(1.).shrink().min_w(0.).child(field)
}

/// The Model field: the model picked, as Hire names it, with the effort and
/// the level the person chose, and its provider where another model reads the
/// same; or why there is none to pick.
fn model(s: &InWindow, id: OpenDraftId, form: &Form) -> El {
    let picks = form.picks();
    let at = picks.owner.as_ref().zip(picks.harness);
    let lists = forms::lists(s);
    let models = at.and_then(|(owner, harness)| lists.models(owner, harness));
    let failed = at.is_some_and(|(owner, harness)| lists.models_failed(owner, harness));
    let names = &s.data.model_names;
    if let Some((owner, harness)) = at {
        let computer = forms::model_computer(s, owner);
        if let Some(models) = models
            && let Some(mut notice) = models.empty_notice(harness, computer.as_deref())
        {
            if computer.is_none()
                && models.no_empty_reason()
                && let Some(program) = alfonso_core::panes::harness_install::hire_line(
                    &s.data.harness_programs.programs,
                    harness,
                )
            {
                notice.words = program.line.words;
                notice.open = None;
            }
            let open = notice.open;
            return col()
                .w_full()
                .min_w(0.)
                .gap(S6)
                .child(crate::dialog::empty_models::words(s, notice))
                .children(open.map(|page| {
                    action::compact(s, page.label(), None, true, move |s, tx| {
                        if !tx.key_repeat() {
                            crate::dialog::empty_models::open(s, page, tx);
                        }
                    })
                    .key("quick-empty-models-open")
                    .press_on_return()
                }));
        }
    }
    let picked = picks
        .model
        .as_ref()
        .and_then(|model| Some((model, models?.label(model, names)?)));
    let provider = picks
        .model
        .as_ref()
        .and_then(|model| models?.shared_name_provider(model, names));
    let value = match (picked, models) {
        (Some((model, label)), _) => chosen_model_words(label.name, model),
        (None, Some(models)) if models.is_empty() => NO_MODELS.to_owned(),
        (None, None) if at.is_some() && !failed => READING_MODELS.to_owned(),
        (None, _) => CHOOSE_MODEL.to_owned(),
    };
    Field {
        key: MODEL,
        label: MODEL_MENU,
        value,
        glyph: None,
        mono: false,
        on: failed || models.is_some_and(|models| !models.is_empty()),
        beside: provider,
        opens: Opens::Dialog,
    }
    .draw(s, move |s, tx| open_models(s, id, tx))
}

/// A field that holds one choice and opens the others.
struct Field {
    key: &'static str,
    /// What it holds a choice of, spoken before its value.
    label: &'static str,
    value: String,
    glyph: Option<&'static rune::Icon>,
    /// Whether its value is a path, set as one.
    mono: bool,
    /// Whether there is anything to choose now.
    on: bool,
    /// Quieter words after the value that tell it from another that reads
    /// the same.
    beside: Option<String>,
    opens: Opens,
}

/// What a press on a field opens.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Opens {
    /// Its choices, under it.
    List,
    /// A dialog that holds them.
    Dialog,
}

impl Field {
    fn draw(self, s: &InWindow, open: impl Fn(&mut App, &mut Tx) + Clone + 'static) -> El {
        let p = &s.palette;
        let ink = if self.on { p.ink } else { p.ink_3 };
        let expanded = s
            .window()
            .menu
            .as_ref()
            .is_some_and(|menu| menu.anchored_to(self.key))
            || picker::open_from(s, s.id(), self.key);
        let by_key = open.clone();
        let value = if self.key == COMPUTER {
            crate::ui::computer_spoken(s, &self.value)
        } else {
            self.value.clone()
        };
        let field = row()
            .key(self.key)
            .role("button")
            .label(match &self.beside {
                Some(beside) => format!("{}, {value}, {beside}", self.label),
                None => format!("{}, {value}", self.label),
            })
            .w_full()
            .min_w(0.)
            .h(CONTROL_FIELD)
            .px(S10)
            .gap(FIELD_GAP)
            .center_y()
            .radius(RADIUS_CONTROL)
            .fill(p.sheet)
            .border(1., p.control_rule)
            .border_layout()
            .focusable(self.on)
            .disabled(!self.on)
            .cursor(hand_if(self.on))
            .children(
                self.glyph
                    .map(|glyph| icon(glyph, FIELD_ICON, ink).a11y_hidden()),
            )
            .child(
                row()
                    .grow(1.)
                    .min_w(0.)
                    .shrink()
                    .gap(FIELD_GAP)
                    .center_y()
                    .child(
                        if self.key == COMPUTER {
                            crate::ui::computer_name(s, &self.value, |part| {
                                text(part).font(BODY).color(ink)
                            })
                        } else {
                            text(self.value)
                                .font(if self.mono { CODE } else { BODY })
                                .color(ink)
                                .min_w(0.)
                                .shrink()
                                .truncate()
                        }
                        .a11y_hidden(),
                    )
                    .children(self.beside.map(|beside| {
                        text(beside)
                            .font(BODY)
                            .color(p.ink_3)
                            .min_w(0.)
                            .shrink()
                            .truncate()
                            .a11y_hidden()
                    })),
            )
            .child(icon(&icons::CHEVRONS_UP_DOWN, FIELD_MARK, ink).a11y_hidden());
        let field = if self.on {
            field
                .on_press(open)
                .on_key(move |s: &mut App, ev: &KeyEvent, tx: &mut Tx| {
                    if !opens(ev) {
                        return false;
                    }
                    if !tx.key_repeat() {
                        by_key(s, tx);
                    }
                    true
                })
        } else {
            field
        };
        match self.opens {
            Opens::List => menu::trigger(field, expanded),
            Opens::Dialog => choose_model::opener(field),
        }
    }
}

/// Whether `ev` opens the choices of the field that holds the keyboard:
/// Return, Space or Down.
fn opens(ev: &KeyEvent) -> bool {
    ev.mods == Mods::default()
        && (matches!(&ev.key, Key::Enter | Key::Down)
            || matches!(&ev.key, Key::Text(space) if space == " "))
}

/// Shows `items` under the field keyed `key`, with the one at `checked`
/// marked.
fn choices(
    key: &'static str,
    label: &'static str,
    items: Vec<Item>,
    checked: Option<usize>,
) -> menu::Opened {
    menu::Opened::new(key.to_owned(), label, items)
        .checked(checked)
        .highlight_checked()
        .align_start()
}

pub(super) fn open_computers(s: &mut App, id: OpenDraftId, tx: &mut Tx) {
    if let Some(menu) = computer_menu(s, id) {
        menu.show(s, tx);
    }
}

/// The list of form `id`'s Computer field as the computers stand now. One
/// that can't be picked says why at its end, and the arrows reach it like
/// any other.
fn computer_menu(s: &App, id: OpenDraftId) -> Option<menu::Opened> {
    let on = forms::form(s, id)?.picks().owner.as_ref();
    let computers = forms::computers(s);
    let checked = computers
        .iter()
        .position(|choice| choice.owner.is_some() && choice.owner.as_ref() == on);
    let ends: Vec<(usize, String)> = computers
        .iter()
        .enumerate()
        .filter_map(|(at, choice)| {
            let why = match choice.reach {
                Reach::Ready => return None,
                Reach::Away => NOT_CONNECTED,
                Reach::TooOld => NEEDS_UPDATE,
                Reach::Checking => CHECKING,
            };
            Some((at, why.to_owned()))
        })
        .collect();
    let refused = ends.iter().map(|(at, _)| *at).collect();
    let items = computers
        .into_iter()
        .map(|choice| {
            let whole = crate::ui::computer_spoken(s, &choice.label);
            Item::action(choice.label, move |s, tx| {
                if let Some(owner) = &choice.owner {
                    forms::pick_computer(s, id, owner);
                }
                tx.instant();
            })
            .named(whole)
        })
        .collect();
    Some(
        choices(COMPUTER, COMPUTER_LABEL, items, checked)
            .ends(ends)
            .refused(refused),
    )
}

/// Brings each window's open list of computers to how they stand now, in
/// place: every row keeps its key, and with it the keyboard. Whether any
/// changed.
pub(crate) fn follow_computers(s: &mut App) -> bool {
    let mut changed = false;
    for window in s.windows.ids() {
        let open = |s: &App| {
            s.windows
                .get(window)
                .menu
                .as_ref()
                .is_some_and(|menu| menu.anchored_to(COMPUTER))
        };
        if !open(s) {
            continue;
        }
        let Some(Showing::Form(id)) = area::showing(s, window) else {
            continue;
        };
        let Some(next) = computer_menu(s, id) else {
            continue;
        };
        let same = s
            .windows
            .get(window)
            .menu
            .as_ref()
            .is_some_and(|menu| menu.draws_as(&next));
        if !same {
            *s.windows.get_mut(window).menu = Some(next);
            changed = true;
        }
    }
    changed
}

/// The projects, which can be many, in the app's list with a search field,
/// under No project where the computer offers that.
fn open_projects(s: &mut App, id: OpenDraftId, tx: &mut Tx) {
    let Some(form) = forms::form(s, id) else {
        return;
    };
    let picks = form.picks();
    let Some(projects) = picks
        .owner
        .as_ref()
        .and_then(|owner| forms::lists(s).projects(owner))
    else {
        // The last read of them failed.
        return forms::read_again(s, id);
    };
    let row = |label: &str, lead| picker::Row {
        label: label.to_owned(),
        lead: Lead::Mark(lead),
        mark: None,
        line: None,
    };
    // Each row's project, or none for No project, which comes first.
    let none = forms::may_have_no_project(s, id);
    let ids: Vec<Option<String>> = none
        .then_some(None)
        .into_iter()
        .chain(projects.iter().map(|project| Some(project.id.clone())))
        .collect();
    let picked = ids.iter().position(|id| match id {
        None => picks.no_project,
        Some(id) => Some(id) == picks.project.as_ref(),
    });
    let rows = none
        .then(|| row(NO_PROJECT, &icons::MESSAGE_SQUARE))
        .into_iter()
        .chain(
            projects
                .iter()
                .map(|project| row(&project.name, &icons::FOLDER)),
        )
        .collect();
    let opened = picker::Opened::new(
        PROJECT,
        picker::Words {
            list: PROJECTS,
            find: FIND_PROJECT,
            none: NO_PROJECTS,
        },
        rows,
        picked,
        move |s, at, tx| {
            match ids.get(at) {
                Some(Some(project)) => forms::pick_project(s, id, project),
                Some(None) => forms::pick_no_project(s, id),
                None => return,
            }
            tx.instant();
        },
    )
    .panel(PROJECT_LIST, Align::Start);
    picker::open(s, opened, tx);
}

/// The project list's width: long names, and the list inside a narrow
/// window's form.
const PROJECT_LIST: f32 = 420.;

fn open_folders(s: &mut App, id: OpenDraftId, tx: &mut Tx) {
    let Some(form) = forms::form(s, id) else {
        return;
    };
    let picks = form.picks();
    let Some(project) = forms::lists(s).project(picks) else {
        return;
    };
    let checked = project
        .folders
        .iter()
        .position(|folder| Some(folder) == picks.folder.as_ref());
    let items = project
        .folders
        .iter()
        .cloned()
        .map(|folder| {
            Item::action(folder.clone(), move |s, tx| {
                forms::pick_folder(s, id, &folder);
                tx.instant();
            })
        })
        .collect();
    choices(FOLDER, FOLDER_LABEL, items, checked).show(s, tx);
}

fn open_runners(s: &mut App, id: OpenDraftId, tx: &mut Tx) {
    let Some(form) = forms::form(s, id) else {
        return;
    };
    let checked = form
        .picks()
        .harness
        .and_then(|picked| HARNESSES.iter().position(|harness| *harness == picked));
    let items = HARNESSES
        .iter()
        .enumerate()
        .map(|(at, harness)| {
            Item::action(harness_name(harness), move |s, tx| {
                forms::pick_runner(s, id, at);
                tx.instant();
            })
        })
        .collect();
    choices(RUNNER, HARNESS_MENU, items, checked).show(s, tx);
}

/// The dialog the model is chosen in, once the list of models was read; after
/// a failed read, reads it again.
fn open_models(s: &mut App, id: OpenDraftId, tx: &mut Tx) {
    let Some(form) = forms::form(s, id) else {
        return;
    };
    let picks = form.picks();
    let read = picks
        .owner
        .as_ref()
        .zip(picks.harness)
        .is_some_and(|(owner, harness)| forms::lists(s).models(owner, harness).is_some());
    if read {
        choose_model::open(s, Of::Quick(id), MODEL.to_owned(), tx);
    } else {
        forms::read_again(s, id);
    }
}

/// The three personas side by side, Change personas…, and under them what
/// the one picked is for, or why it can't be used.
fn personas(s: &InWindow, id: OpenDraftId, form: &Form) -> El {
    let p = &s.palette;
    let (slots, current) =
        forms::slots(s, id).map_or((None, false), |(slots, current)| (Some(slots), current));
    let bar = row()
        .key(BAR)
        .role("radiogroup")
        .label(PERSONA_LABEL)
        .h(BAR_HEIGHT)
        .w(0.)
        .grow(1.)
        .shrink()
        .min_w(0.)
        .padding(BAR_PAD)
        .gap(S2)
        .radius(BAR_RADIUS)
        .fill(p.sheet_3)
        .children(slots.into_iter().flatten().enumerate().map(|(at, slot)| {
            let picked = form.picks().persona.as_ref() == Some(&slot.slot.persona);
            segment(p, id, at, slot, picked, current && whole(slot))
        }));
    let offered = saves::offered(s, id);
    let change = action::button(p, CHANGE_WORDS, Weight::Plain, Size::Form, offered)
        .key(CHANGE)
        .w(CHANGE_WIDTH)
        .px(S10);
    let change = if offered {
        pressable(change, move |s: &mut App, tx: &mut Tx| {
            saves::open(s, id, tx)
        })
    } else {
        change
    };
    let owner = form.picks().owner.as_ref();
    let place = || owner.map_or_else(String::new, |owner| on(s, owner));
    let (words, ink) = match forms::persona_line(s, id) {
        PersonaLine::None => (String::new(), p.ink_2),
        PersonaLine::Reading => (READING_PERSONAS.to_owned(), p.ink_2),
        PersonaLine::Choose => (CHOOSE_PERSONA.to_owned(), p.ink_2),
        PersonaLine::About(words) => (words, p.ink_2),
        PersonaLine::Missing(name) => (missing_words(&name, &place()), p.ask_ink),
        PersonaLine::Unfit(name) => (unfit_words(&name, &place()), p.ask_ink),
    };
    col()
        .w_full()
        .min_w(0.)
        .child(
            row()
                .key(PERSONAS)
                .w_full()
                .min_w(0.)
                .gap(S12)
                .center_y()
                .child(bar)
                .child(change),
        )
        .child(
            text(words)
                .key(PERSONA_LINE)
                .font(PERSONA_WORDS)
                .color(ink)
                .role("status")
                .wrap()
                .w_full()
                .min_w(0.)
                .min_h(PERSONA_LINE_HEIGHT)
                .mt(S6),
        )
}

/// One of the three personas. The arrows go to the one beside it, as in any
/// set of which one is picked.
fn segment(
    p: &Palette,
    id: OpenDraftId,
    at: usize,
    slot: &ChoiceSlot,
    picked: bool,
    on: bool,
) -> El {
    let name = forms::title(slot);
    let segment = row()
        .key(persona_key(at))
        .role("radio")
        .label(name.clone())
        .checked(picked)
        .w(0.)
        .grow(1.)
        .shrink()
        .min_w(0.)
        .h(SEGMENT_HEIGHT)
        .px(S6)
        .center()
        .radius(SEGMENT_RADIUS)
        .focusable(on)
        .disabled(!on)
        .cursor(hand_if(on))
        .child(
            text(name)
                .font(PICKER_VALUE)
                .color(if on || picked { p.ink } else { p.ink_3 })
                .min_w(0.)
                .shrink()
                .truncate()
                .a11y_hidden(),
        );
    let segment = if picked {
        segment.fill(p.sheet).box_shadow(Shadow {
            y: 1.,
            blur: 3.,
            color: p.shadow.alpha(0.13),
            ..Shadow::default()
        })
    } else {
        segment
    };
    if !on {
        return segment;
    }
    let persona = slot.slot.persona.clone();
    let pick = move |s: &mut App, tx: &mut Tx| {
        forms::pick_persona(s, id, &persona);
        tx.instant();
    };
    let press = pick.clone();
    segment
        .on_press(press)
        .on_key(move |s: &mut App, ev: &KeyEvent, tx: &mut Tx| {
            if ev.mods != Mods::default() {
                return false;
            }
            let to = match ev.key {
                Key::Enter => {
                    if !tx.key_repeat() {
                        pick(s, tx);
                    }
                    return true;
                }
                Key::Left => at.checked_sub(1),
                Key::Right => Some(at + 1),
                _ => return false,
            };
            // Only one the person can pick takes the keyboard.
            let next = to.and_then(|to| {
                let (slots, _) = forms::slots(s, id)?;
                let slot = slots.get(to).filter(|slot| whole(slot))?;
                Some((to, slot.slot.persona.clone()))
            });
            if let Some((to, persona)) = next {
                forms::pick_persona(s, id, &persona);
                crate::ui::focus(tx, persona_key(to));
                tx.instant();
            }
            true
        })
}

/// The computer `owner` inside a sentence, as the sentence that deletes a
/// session names it: "this computer", or its name.
pub(crate) fn on(s: &App, owner: &OwnerKey) -> String {
    let name = subject(s, owner);
    if name == "This computer" {
        "this computer".to_owned()
    } else {
        name
    }
}

/// The computer `owner` at the start of a sentence.
pub(super) fn subject(s: &App, owner: &OwnerKey) -> String {
    owner_name(s, owner, &forms::computer_label(s, owner))
}

/// `place` is left out for this computer, so that the sentence stays on one
/// line under the personas.
pub(crate) fn missing_words(persona: &str, place: &str) -> String {
    if place == "this computer" {
        return format!(
            "{persona} isn\u{2019}t installed here. Choose another persona or change your three choices."
        );
    }
    format!(
        "{persona} isn\u{2019}t installed on {place}. Choose another persona or change your three choices."
    )
}

pub(crate) fn unfit_words(persona: &str, place: &str) -> String {
    format!(
        "{persona} can\u{2019}t be used in a quick session on {place}. Choose another persona or change your three choices."
    )
}

/// What the form says of a message `subject`, the computer it went to, gave
/// no clear answer to.
pub(crate) fn unanswered_words(subject: &str) -> String {
    format!("{subject} didn\u{2019}t answer. Check whether the session opened.")
}

/// What the form says once the computer it is on, `subject`, lacks something
/// a quick session needs.
pub(crate) fn too_old_words(subject: &str) -> String {
    format!("{subject} needs an update before it can start quick sessions.")
}

/// What the form says of a computer, `subject`, that opens sessions only in a
/// project's folder.
pub(crate) fn needs_project_words(subject: &str) -> String {
    format!("{subject} needs an update to work without a project or in any folder.")
}

pub(crate) fn no_folder_words(place: &str) -> String {
    format!("This project has no approved folder on {place}. Choose another project or computer.")
}

pub(crate) fn model_words(place: &str) -> String {
    format!("This model isn\u{2019}t available on {place}. Choose another model.")
}

/// What the form says of a refused choice on the computer named `place`
/// inside a sentence and `subject` at the start of one.
fn refused_words(refused: &Refused, form: &Form, place: &str, subject: &str) -> String {
    match refused {
        Refused::Model => model_words(place),
        Refused::Project => {
            format!("This project isn\u{2019}t registered on {place}. Choose another project.")
        }
        Refused::NoFolder => no_folder_words(place),
        Refused::Folder => format!(
            "This folder isn\u{2019}t approved for the project on {place}. Choose another folder."
        ),
        Refused::Runner => format!(
            "{} can\u{2019}t start a quick session on {place} right now. Choose another runner, or pick it again to retry.",
            form.picks()
                .harness
                .map_or_else(|| "The runner".to_owned(), harness_name)
        ),
        Refused::Deleted => format!("{DELETED} {KEPT}"),
        Refused::Said { words, .. } => words.clone(),
        Refused::Other(Some(said)) => format!("{subject} refused this session: {said}"),
        Refused::Other(None) => format!("{subject} refused this session."),
        // Said under the personas instead.
        Refused::PersonaMissing | Refused::PersonaUnfit => String::new(),
    }
}

/// The one line over the message box, if the form has anything to say there.
fn notice(s: &InWindow, id: OpenDraftId) -> Option<El> {
    let p = &s.palette;
    let form = forms::form(s, id)?;
    let owner = form.picks().owner.as_ref()?;
    let (place, subject) = (on(s, owner), subject(s, owner));
    let quiet = (p.neutral_wash, p.ink_2);
    let warns = (p.ask_wash, p.ask_ink);
    let (words, (fill, ink), again): (String, (Color, Color), Option<Again>) =
        match forms::notice(s, id)? {
            // The computer the message went to, not the one the form is on
            // now.
            Notice::Unanswered { owner, checks } => (
                unanswered_words(&self::subject(s, &owner)),
                quiet,
                Some(Again {
                    on: checks,
                    act: check_again,
                }),
            ),
            Notice::Mismatch => (MISMATCH.to_owned(), warns, None),
            Notice::Away => (format!("{subject} can\u{2019}t be reached."), quiet, None),
            Notice::TooOld => (too_old_words(&subject), quiet, None),
            Notice::Unread(list) => {
                let list = match list {
                    List::Projects => "projects",
                    List::Models => "models",
                    List::Personas => "personas",
                };
                (
                    format!("Couldn\u{2019}t read the {list} on {place}."),
                    warns,
                    Some(Again {
                        on: true,
                        act: |s, id, _| forms::read_again(s, id),
                    }),
                )
            }
            Notice::NoFolder => (no_folder_words(&place), warns, None),
            Notice::Refused(refused) => {
                (refused_words(&refused, form, &place, &subject), warns, None)
            }
            Notice::NotSent => (
                format!("Your message didn\u{2019}t reach {place}. Send it again."),
                warns,
                None,
            ),
        };
    let again = again.map(|again| {
        let act = again.act;
        let button = again_button(p, again.on).key(AGAIN);
        if again.on {
            pressable(button, move |s: &mut App, tx: &mut Tx| {
                act(s, id, tx);
                tx.instant();
            })
        } else {
            button
        }
    });
    Some(
        row()
            .key(NOTICE)
            .w_full()
            .min_w(0.)
            .mt(NOTICE_ABOVE)
            .px(NOTICE_X)
            .py(NOTICE_Y)
            .gap(S10)
            .center_y()
            .radius(RADIUS_CARD)
            .fill(fill)
            .role("status")
            .child(
                text(words)
                    .font(BODY)
                    .color(ink)
                    .wrap()
                    .grow(1.)
                    .shrink()
                    .min_w(0.),
            )
            .children(again),
    )
}

/// The button of a line that offers to look again.
pub(super) fn again_button(p: &Palette, on: bool) -> El {
    let words = rune::text::measure(CHECK_AGAIN, &[], ACTION_LABEL, None)
        .0
        .ceil();
    action::button(p, CHECK_AGAIN, Weight::Plain, Size::Form, on)
        .w(AGAIN_WIDTH.max(words + 2. * ACTION_ROW_INSET))
        .px(ACTION_ROW_INSET)
}

/// What a line's button that offers to look again does. It only reads.
struct Again {
    on: bool,
    act: fn(&mut App, OpenDraftId, &mut Tx),
}

/// Check again after a message with no clear answer, by the button. It takes
/// no press until the check ends, so the box, where Return checks again too,
/// holds the keyboard meanwhile.
fn check_again(s: &mut App, id: OpenDraftId, tx: &mut Tx) {
    send::check_again(s, id);
    crate::ui::focus(tx, words_key(id));
}

/// The box the first message is written in: its words, a note that only
/// words can go in it, and Send.
fn composer(s: &InWindow, id: OpenDraftId, form: &Form, short: bool) -> El {
    let p = &s.palette;
    let review = form.review();
    let area = TextArea::new(form.words())
        .plain()
        .auto_grow(1, alfonso_core::panes::message_box::grows_to(None))
        .width(None)
        .label(MESSAGE)
        .placeholder(MESSAGE)
        .on_edit(move |s: &mut App| s.editor_or_spare(|s| forms::words_mut(s, id)))
        .on_change(move |s: &mut App, _: &mut Tx| forms::edited(s, id))
        .on_submit(move |s: &mut App, tx: &mut Tx| {
            sending_key(s, id, review, SendKey::Return, tx);
        })
        .on_key(move |s: &mut App, ev: &KeyEvent, tx: &mut Tx| box_key(s, id, review, ev, tx))
        .build(&s.kit)
        .key(words_key(id));
    let sends = review.is_some();
    let send = row()
        .key(SEND)
        .role("button")
        .label("Send")
        .focusable(sends)
        .disabled(!sends)
        .size(ARROW, ARROW)
        .center()
        .radius(ARROW / 2.)
        .fill(if sends { p.main_fill } else { p.sheet_3 })
        .cursor(hand_if(sends))
        .child(icon(
            &icons::ARROW_UP,
            ARROW_ICON,
            if sends { p.main_ink } else { p.ink_4 },
        ));
    let send = match review {
        Some(review) => pressable(send, move |s: &mut App, tx: &mut Tx| {
            press(s, id, review, SEND, tx);
        }),
        None => send,
    };
    let note = if forms::sending(s, id) {
        SENDING
    } else {
        form.lacks().unwrap_or(TEXT_ONLY)
    };
    col()
        .key(COMPOSER)
        .w_full()
        .min_w(0.)
        .mt(if short { SHORT_BOX_ABOVE } else { BOX_ABOVE })
        .pt(BOX_TOP)
        .px(BOX_X)
        .pb(BOX_BOTTOM)
        .radius(BOX_RADIUS)
        .fill(p.sheet)
        .border(1., p.rule_2)
        .border_layout()
        .focus_visible_within_ring(2., 0., p.control_ring)
        .child(
            el().w_full()
                .min_h(if short {
                    SHORT_BOX_WORDS_LEAST
                } else {
                    BOX_WORDS_LEAST
                })
                .child(area),
        )
        .child(
            row()
                .w_full()
                .min_w(0.)
                .min_h(BOX_ROW)
                .px(WORDS_ROOM)
                .gap(S12)
                .center_y()
                .child(
                    text(note)
                        .font(TEXT)
                        .color(p.ink_3)
                        .role("status")
                        .wrap()
                        .grow(1.)
                        .shrink()
                        .min_w(0.),
                )
                // A Send drawn for another review is another element, so a
                // press begun on one never ends on the other.
                .child(
                    row()
                        .key(format!("quick-form-review-{review:?}"))
                        .child(send),
                ),
        )
}

/// A key in form `id`'s message box, drawn for review `review`, before the
/// box takes it.
fn box_key(s: &mut App, id: OpenDraftId, review: Option<u64>, ev: &KeyEvent, tx: &mut Tx) -> bool {
    match ev.key {
        // Straight Back, with the words kept in the form.
        Key::Escape => crate::rail::quick_area::key(s, ev, tx),
        Key::Enter => match chord(ev.mods) {
            Some(Chord::Key(key)) => {
                sending_key(s, id, review, key, tx);
                true
            }
            Some(Chord::ShiftReturn)
                if input::shift_return_does(s.input.plain) != Does::NewLine =>
            {
                go(s, id, review, tx);
                true
            }
            _ => false,
        },
        _ => false,
    }
}

/// A Return the box's own handler takes; a plain one reaches it as a submit.
enum Chord {
    Key(SendKey),
    ShiftReturn,
}

/// Which sending chord `mods` make with Return, as in a chat's box.
fn chord(mods: Mods) -> Option<Chord> {
    let other = if cfg!(target_os = "macos") {
        mods.ctrl
    } else {
        mods.logo
    };
    if other {
        return None;
    }
    match (mods.cmd, mods.alt, mods.shift) {
        (true, false, false) => Some(Chord::Key(SendKey::Command)),
        (false, true, false) => Some(Chord::Key(SendKey::Option)),
        (false, false, true) => Some(Chord::ShiftReturn),
        _ => None,
    }
}

/// `key` was pressed in the box: it does what the person set it to do in a
/// chat with no reply running. While nobody can tell whether the last
/// message arrived it checks again, also where Return is set to start a new
/// line: the status bar names no other key then.
fn sending_key(s: &mut App, id: OpenDraftId, review: Option<u64>, key: SendKey, tx: &mut Tx) {
    if !unanswered(s, id) && input::does(s.input.keys().of(key), false) == Does::NewLine {
        if let Some(words) = forms::words_mut(s, id) {
            words.insert("\n");
            forms::edited(s, id);
        }
        return;
    }
    go(s, id, review, tx);
}

/// Whether form `id`'s last message got no clear answer.
fn unanswered(s: &App, id: OpenDraftId) -> bool {
    matches!(forms::notice(s, id), Some(Notice::Unanswered { .. }))
}

/// A key that sends: Send, or, while nobody can tell whether the last
/// message arrived, Check again. A held key acts once.
fn go(s: &mut App, id: OpenDraftId, review: Option<u64>, tx: &mut Tx) {
    if tx.key_repeat() {
        return;
    }
    if unanswered(s, id) {
        send::check_again(s, id);
        tx.instant();
    } else if let Some(review) = review {
        press(s, id, review, MESSAGE_BOX, tx);
    }
}

/// The input gate's name for the message box, whose Return sends.
const MESSAGE_BOX: &str = "quick-form-message-box";

/// Sends form `id`'s message as reviewed. Send takes no press until the
/// answer comes, so the box holds the keyboard meanwhile.
fn press(s: &mut App, id: OpenDraftId, review: u64, control: &str, tx: &mut Tx) {
    if send::press(s, id, review, control, tx) {
        crate::ui::focus(tx, words_key(id));
    }
}
