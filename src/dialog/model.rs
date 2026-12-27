//! The hosted Alfonso's model picker: the providers in a column beside the
//! models they offer, drawn from the shared choices and picks. The dialog
//! that chooses a model for a form ([`super::choose_model`]) is the same
//! picker over the form: one [`Panel`] holds what either has searched and
//! picked, and only the head and what the main button does differ.

use std::borrow::Cow;
use std::cell::RefCell;
use std::fmt::Write as _;
use std::rc::{Rc, Weak};

use alfonso_core::gate::Operation;
use alfonso_core::model::Model;
use alfonso_core::panes::model_dialog::{
    self as rules, Empty, Group, Line, ListKey, Notice, Options, Picker, Provider, Row,
};
use alfonso_core::wire::head_model::{self, Selection};
use alfonso_core::wire::outbox;
use rune::{
    Color, Cursor, El, GrowthSpec, Key, KeyEvent, Mods, ScrollSpec, Side, TextEdit, TextStyle, Tx,
    col, el, row, text, text_input,
};

use super::{BODY_TAB, Dialog, Foot, Frame, Ground, Head, Hint, Weight, foot_action};
use crate::icons;
use crate::shown::Shown;
use crate::source::Data;
use crate::source::agent_dialogs::{self, ChoiceRead, ModelChange};
use crate::source::reach::ChatAt;
use crate::source::screen_reader::{self, Target};
use crate::state::{App, InWindow, Which, WindowId};
use crate::ui::action::Painted;
use crate::ui::icon;
use crate::ui::scale::{
    ACTION_LABEL, BODY, BRING_COUNT_STRONG, FLOW_HEADING, LABEL, META, PICKER_VALUE, RADIUS_CARD,
    RADIUS_CONTROL, S4, S6, S8, S10, S12, S16, TEXT, TITLE, TOOL_CHOICE,
};

// Picker dimensions in points. The two lists scroll independently so the
// search and model options stay in place as the number of matches changes.

/// The two columns' height, the rules above and below them included. It
/// stays the same whatever the search and the filters show, so the effort
/// and speed under the columns and the foot never move.
pub(crate) const COLUMNS_HEIGHT: f32 = 348.;
/// The list of providers' width, the rule on its right included.
const PROVIDERS_WIDTH: f32 = 182.;
/// Every line of both lists: a provider, a group's heading and a model.
/// Lines never shrink, however many there are.
pub(crate) const LINE: f32 = 34.;
/// The height of the effort and speed under the columns, whether the pick
/// offers them or not.
const OPTIONS_HEIGHT: f32 = 63.;
/// The room at the dialog's sides before the search, the switch and the
/// effort and speed.
pub(crate) const INSET: f32 = 20.;
/// The room above the search and the switch, under the head's rule, and
/// below them, before the columns.
const TOOLS_ROOM: f32 = 14.;
/// The room between the search and the switch.
const TOOLS_GAP: f32 = 20.;
/// The room between the effort and the speed.
const OPTIONS_GAP: f32 = 22.;
/// The search field's height, and the room between its icon, its words and
/// the button that empties it.
const SEARCH_HEIGHT: f32 = 35.;
const SEARCH_GAP: f32 = 7.;
/// The room between the switch's words and its track, and between a
/// provider's mark and its name.
const SWITCH_GAP: f32 = 9.;
const PROVIDER_GAP: f32 = 9.;
/// The room above the list of providers, and at its sides.
const PROVIDERS_TOP: f32 = 11.;
const PROVIDERS_SIDE: f32 = 9.;
/// The room above and below the rule under All providers, besides the
/// lines' own hairline apart.
const DIVIDER_ROOM: f32 = 7.;
/// A provider's mark, and the search's and the check's icons.
const MARK: f32 = 20.;
const ICON: f32 = 17.;
/// The room between a group heading's provider and the words for its
/// billing.
const GROUP_GAP: f32 = 6.;
/// The room between an empty list's words and what follows them.
pub(crate) const EMPTY_GAP: f32 = 7.;

/// The search field, also typed in by window tests.
pub(crate) const SEARCH: &str = "model-search";
const CLEAR: &str = "model-search-clear";
pub(crate) const FIELD: &str = "model-search-field";
/// The pay-per-token switch.
pub(crate) const PAID: &str = "model-paid";
/// The list of providers, the list of models (its scroll viewport) and the
/// rows inside it.
pub(crate) const PROVIDERS: &str = "model-providers";
pub(crate) const LIST: &str = "model-choices";
const ROWS: &str = "model-rows";
/// The two columns, the effort and speed under them, and the button in
/// an empty list that shows the models charged by the token.
pub(crate) const COLUMNS: &str = "model-columns";
pub(crate) const OPTIONS: &str = "model-options";
pub(crate) const SHOW_PAID: &str = "model-show-paid";
/// A model's name inside its row, which its tooltip stands against, and a
/// group's heading inside its line, which the line's key names.
const NAME: &str = "name";
pub(crate) const HEADING: &str = "heading";
pub(crate) const CHANGE: &str = "change-model";
pub(crate) const CANCEL: &str = "model-cancel";
/// The system confirmation prompt names the action, not the Fonso or model.
const SUMMARY: &str = "Change the selected Fonso’s model";

/// What the shared parts of the two-column picker act through. The Fonso's
/// model dialog, a form's and Settings' model choice draw the same search,
/// switch, columns and lines; Settings gives its own acts, because it keeps
/// its own rules for what a press does.
#[derive(Clone, Copy)]
pub(crate) struct Acts {
    /// The search field's words in the window's open dialog.
    pub edit: fn(&mut App, WindowId) -> Option<&mut TextEdit>,
    /// The search's words changed.
    pub searched: fn(&mut App, &mut Tx),
    /// The button in the search field that empties it.
    pub clear: fn(&mut App, &mut Tx),
    /// Up, Down and Return in the search field and the list of models.
    pub list_key: fn(&mut App, &KeyEvent, &mut Tx) -> bool,
    /// The keyboard or the pointer left the picked row, whose exact ids
    /// the arrow keys showed.
    pub unkey: fn(&mut App, WindowId),
    /// The pay-per-token switch.
    pub toggle_paid: fn(&mut App, &mut Tx),
    /// The empty list's button that shows the models charged by the token.
    pub show_paid: fn(&mut App, &mut Tx),
    /// Up and Down in the list of providers.
    pub providers_key: fn(&mut App, &KeyEvent, &mut Tx) -> bool,
    /// A press on a provider's line, or on All providers for none.
    pub show_provider: fn(&mut App, WindowId, Option<&str>, &mut Tx),
}

/// What the shared parts do in the dialogs that hold a [`Panel`].
const PANEL: Acts = Acts {
    edit: |s, window| panel_mut(s, window).map(|panel| &mut panel.edit),
    searched: query_changed,
    clear: clear_search,
    list_key,
    unkey: |s, window| unkey(s, window),
    toggle_paid,
    show_paid,
    providers_key,
    show_provider,
};

/// The model dialog's picks, tied to one opening.
pub struct Opened {
    opening: String,
    agent: String,
    /// Where the Fonso was when the choices shown were read: Change sends
    /// there and nowhere else.
    at: ChatAt,
    /// The new link the choices were asked for over, to follow the Fonso's
    /// computer once they come.
    asked: Option<ChatAt>,
    runner: String,
    retry_at: Option<std::time::Instant>,
    pub(super) panel: Panel,
}

/// The search and the picks of one opening of the picker, and the main
/// button it drew for them.
pub struct Panel {
    edit: TextEdit,
    pub(super) picker: Picker,
    change: RefCell<ChangeButton>,
    /// A check also sees edits reversed before the next draw.
    revision: u64,
    /// Whether the arrow keys last moved the pick, so the picked row shows
    /// its exact provider and model as the pointer resting on it would. The
    /// pointer moving over the columns, typing, a press or the keyboard
    /// leaving the list ends it.
    keyed: bool,
}

#[derive(Default)]
struct ChangeButton {
    last: Weak<Painted<head_model::Selection>>,
    revision: u64,
}

pub(crate) fn open(s: &mut App, agent: &str, tx: &mut Tx) {
    // The model is chosen by the computer the Alfonso runs on.
    if s.data.out_of_hand(agent) {
        return;
    }
    let Some((runner, current)) = rules::hosted(&s.data.details, agent).cloned() else {
        return;
    };
    let harness = s
        .data
        .details
        .by_agent
        .get(agent)
        .and_then(|read| read.runner_harness.clone());
    let mut picker = Picker::new(current);
    let at = s.data.chat_at(agent);
    if at.place.fingerprint().is_none()
        && let Some(known) = s.data.agent_dialogs.known.get(&runner, harness.as_deref())
    {
        picker.show_choices(known.clone(), Shown::peek(&s.data.model_names));
    }
    let opening = outbox::new_id();
    s.open_dialog(
        tx.window_key(),
        Dialog::Model(Box::new(Opened {
            opening: opening.clone(),
            agent: agent.to_owned(),
            at,
            asked: None,
            runner: runner.clone(),
            retry_at: None,
            panel: Panel::new(picker),
        })),
    );
    agent_dialogs::choices(
        s,
        ChoiceRead {
            opening,
            agent: agent.to_owned(),
            runner,
            harness,
        },
    );
    if !s.data.agent_dialogs.replies.is_empty() {
        tx.wake_after(std::time::Duration::ZERO);
    }
    tx.instant();
}

impl Opened {
    /// Whether the Fonso is on another computer or in another chat than when
    /// the dialog opened. A paired computer that has no link, or a new one,
    /// is still the same by its fingerprint.
    pub(super) fn left(&self, s: &App) -> bool {
        let now = s.data.chat_at(&self.agent);
        let computer = self.at.place.computer();
        self.at.key != now.key || computer != now.place.computer()
    }

    /// Whether Change can send: the Fonso is reached as it was when the
    /// choices shown were read.
    fn linked(&self, s: &App) -> bool {
        self.at == s.data.chat_at(&self.agent)
    }

    /// Lets a test send a second model list to the same open dialog.
    #[cfg(test)]
    pub(super) fn opening(&self) -> &str {
        &self.opening
    }
}

/// Reads the choices once over the new link of the Fonso's computer. The
/// dialog keeps its search and picks meanwhile, and Change waits, dimmed.
pub(super) fn follow_link(s: &mut App, which: WindowId, tx: &mut Tx) {
    let Some(Dialog::Model(opened)) = s.windows.get(which).dialog.as_ref() else {
        return;
    };
    let now = s.data.chat_at(&opened.agent);
    let following = opened.at != now
        && opened.asked.as_ref() != Some(&now)
        && now.place.fingerprint().is_some();
    let refreshing = opened.at == now
        && opened.retry_at.is_some_and(|at| at <= crate::gate::now(s))
        && opened.panel.picker.pending_models()
        && !opened.panel.picker.unsettled();
    if opened.left(s) || !(following || refreshing) {
        return;
    }
    let read = ChoiceRead {
        opening: opened.opening.clone(),
        agent: opened.agent.clone(),
        runner: opened.runner.clone(),
        harness: runner_harness(&s.data, &opened.agent).map(str::to_owned),
    };
    if let Some(opened) = opened_mut(s, which) {
        if following {
            opened.asked = Some(now);
        }
        opened.retry_at = None;
    }
    agent_dialogs::choices(s, read);
    if !s.data.agent_dialogs.replies.is_empty() {
        tx.wake_after(std::time::Duration::ZERO);
    }
}

impl Panel {
    pub(super) fn new(picker: Picker) -> Self {
        Self {
            edit: TextEdit::new(""),
            picker,
            change: RefCell::default(),
            revision: 0,
            keyed: false,
        }
    }

    /// Changes the picks through `edit`, which is given the search typed.
    /// When that leaves the main button offering another pick than before,
    /// or none where it offered one, the revision grows. A press waiting
    /// for the computer check writes only at the revision it was pressed
    /// at, so a pick moved away and back before the answer comes still
    /// writes nothing.
    pub(super) fn edit_picks<R>(&mut self, edit: impl FnOnce(&mut Picker, &str) -> R) -> R {
        let before = self.picker.offered_change();
        let result = edit(&mut self.picker, self.edit.text.as_str());
        if self.picker.offered_change() != before {
            self.revision += 1;
        }
        result
    }

    /// Whether `shown` is the main button as last painted and still stands
    /// for the pick. Return in the list and the button's own press must
    /// both refer to that, not to a pick a fresh list just substituted.
    pub(super) fn shows(&self, shown: &Painted<Selection>) -> bool {
        shown.painted()
            && std::ptr::eq(self.change.borrow().last.as_ptr(), shown)
            && self.picker.selection().as_ref() == Some(&shown.action)
    }
}

fn panel_in(dialog: &mut Option<Dialog>) -> Option<&mut Panel> {
    match dialog.as_mut()? {
        Dialog::Model(opened) => Some(&mut opened.panel),
        Dialog::ChooseModel(opened) => Some(&mut opened.panel),
        _ => None,
    }
}

pub(super) fn panel_mut(s: &mut App, which: impl Which) -> Option<&mut Panel> {
    panel_in(&mut s.windows.get_mut(which).dialog)
}

fn panel_of(s: &App, which: impl Which) -> Option<&Panel> {
    match s.windows.get(which).dialog.as_ref()? {
        Dialog::Model(opened) => Some(&opened.panel),
        Dialog::ChooseModel(opened) => Some(&opened.panel),
        _ => None,
    }
}

fn opened_mut(s: &mut App, which: impl Which) -> Option<&mut Opened> {
    match s.windows.get_mut(which).dialog.as_mut()? {
        Dialog::Model(opened) => Some(opened),
        _ => None,
    }
}

/// Whether `dialog` is the model dialog that opened as `opening`, which a
/// reply about its choices or its change goes back to.
pub(super) fn sent(dialog: &Dialog, opening: &str) -> bool {
    matches!(dialog, Dialog::Model(opened) if opened.opening == opening)
}

/// Routing's choices for the dialog in the window `which`, whose own poll
/// takes them.
pub(super) fn listed(
    s: &mut App,
    which: WindowId,
    read: ChoiceRead,
    result: Result<head_model::Choices, String>,
    tx: &mut Tx,
) -> bool {
    if !s
        .windows
        .get(which)
        .dialog
        .as_ref()
        .is_some_and(|dialog| matches!(dialog, Dialog::Model(opened) if opened.opening == read.opening && !opened.left(s)))
    {
        return false;
    }
    if !s.data.elsewhere(&read.agent)
        && let Ok(choices) = &result
    {
        s.data
            .agent_dialogs
            .known
            .remember(&read.runner, read.harness.as_deref(), choices.clone());
    }
    let names = Shown::peek(&s.data.model_names).clone();
    let clock = crate::gate::now(s);
    let now = s.data.chat_at(&read.agent);
    let same_runner = rules::hosted(&s.data.details, &read.agent)
        .is_some_and(|(runner, _)| *runner == read.runner);
    let opened = opened_mut(s, which).expect("the opening taking the reply");
    // A change on its way when the link went keeps its Change where it was:
    // nobody knows whether it arrived.
    let follows = opened.at != now
        && opened.asked.as_ref() == Some(&now)
        && same_runner
        && result.is_ok()
        && !opened.panel.picker.unsettled();
    match result {
        Ok(choices) => {
            let had_search = opened.panel.picker.notice().is_none();
            if opened
                .panel
                .edit_picks(|picker, _| picker.refresh_choices(choices, &names))
            {
                tx.scroll_to_instant(PROVIDERS, 0., 0.);
                // No search field could take focus until routing answered.
                if !had_search {
                    crate::ui::focus_when_shown(tx, SEARCH);
                }
            }
        }
        Err(reason) => {
            if opened
                .panel
                .edit_picks(|picker, _| picker.read_failed(&reason))
            {
                alfonso_core::log_line!("model dialog: kept the last list; routing: {reason}");
            }
        }
    }
    if opened.panel.picker.pending_models() {
        let wait = alfonso_core::panes::empty_models::RETRY;
        opened.retry_at = Some(clock + wait);
        tx.wake_after(wait);
    } else {
        opened.retry_at = None;
    }
    if follows {
        opened.at = now;
        opened.panel.revision += 1;
        crate::gate::rest_again(s, which);
    }
    true
}

/// The catalog ids whose names the picker open in the window `which`
/// shows and searches.
pub(crate) fn named_ids(s: &App, which: impl Which) -> Vec<String> {
    panel_of(s, which).map_or_else(Vec::new, |panel| panel.picker.catalog_ids())
}

/// The catalog answered names since: every open picker names its models
/// again, and searches them by their new names.
pub(crate) fn names_changed(s: &mut App) {
    let names = Shown::peek(&s.data.model_names).clone();
    for which in s.windows.ids() {
        Shown::apply(&mut s.windows.get_mut(which).dialog, |dialog| {
            panel_in(dialog)
                .is_some_and(|panel| panel.edit_picks(|picker, _| picker.rename(&names)))
        });
    }
}

/// The answer to a change the dialog in the window `which` sent.
pub(super) fn finished(
    s: &mut App,
    which: WindowId,
    sent: ModelChange,
    result: Result<head_model::Changed, head_model::Refused>,
) -> bool {
    if !matches!(s.windows.get(which).dialog.as_ref(), Some(Dialog::Model(opened)) if !opened.left(s))
    {
        return false;
    }
    let Some(opened) = opened_mut(s, which).filter(|opened| opened.opening == sent.opening) else {
        return false;
    };
    if let Some(model) = opened.panel.edit_picks(|picker, _| picker.finish(result)) {
        rules::apply(&mut s.data.details, &sent.agent, sent.runner, model);
        s.close_dialog(which);
    }
    true
}

/// What a press on Change reviewed, kept while the computer check asks: the
/// opening and the Fonso it was for, the computer and chat it was reached
/// through, the model its runner held, the pick and the revision it was
/// pressed at, and what the dialog named the Fonso by. Each name and
/// number is the one this Fonso had then, absent if it had none.
struct Reviewed {
    opening: String,
    agent: String,
    at: ChatAt,
    hosted: (String, Selection),
    revision: u64,
    change: (Operation, Selection),
    /// The name the dialog's title showed, from the app's model.
    shown_name: Option<String>,
    /// The fleet's own name for the Fonso, as the connection gave it.
    fleet_name: Option<String>,
    binding: Option<u64>,
    harness: Option<String>,
}

/// The harness the Fonso's runner reported, read in place.
fn runner_harness<'a>(data: &'a Data, agent: &str) -> Option<&'a str> {
    data.details
        .by_agent
        .get(agent)
        .and_then(|read| read.runner_harness.as_deref())
}

impl Reviewed {
    /// Whether this Fonso's facts in `data` are still those of the press:
    /// the runner and the model it holds, the fleet's name for it, the
    /// binding it is read through and its runner's harness. Each is read in
    /// place for this Fonso alone, so another Fonso's change passes.
    fn facts_hold(&self, data: &Data) -> bool {
        rules::hosted(&data.details, &self.agent) == Some(&self.hosted)
            && data.fleet.name(&self.agent) == self.fleet_name.as_deref()
            && data.binding_number(&self.agent) == self.binding
            && runner_harness(data, &self.agent) == self.harness.as_deref()
    }

    /// After one change from the connection reached `data`: whether the
    /// Fonso is still reached through the same computer and chat, and its
    /// facts still hold.
    fn arrived(&self, data: &Data) -> bool {
        data.chat_at(&self.agent) == self.at && self.facts_hold(data)
    }

    /// The operation the Change button in the window `window` would still
    /// pass the gate with: only while the same opening is the window's
    /// dialog, its Fonso is where it was, its facts and title hold, and
    /// the same change is picked at the same revision.
    fn current(&self, s: &App, window: WindowId) -> Option<Operation> {
        let Some(Dialog::Model(opened)) = s.windows.get(window).dialog.as_ref() else {
            return None;
        };
        if opened.opening != self.opening
            || !opened.linked(s)
            || opened.at != self.at
            || opened.panel.revision != self.revision
            || !self.facts_hold(&s.data)
            || s.agent(&self.agent).map(|agent| agent.name.as_str()) != self.shown_name.as_deref()
        {
            return None;
        }
        let (operation, to) = opened.panel.picker.change(&opened.agent)?;
        (operation == self.change.0 && to == self.change.1).then(|| opened.at.operation(operation))
    }
}

/// A press on Change. The person's own pointer or keyboard sends the change
/// at once; any other press first asks the computer check, and the change
/// goes once that is confirmed, if the dialog still offers the same change
/// for the same Fonso ([`screen_reader::perform`]).
fn change(s: &mut App, tx: &mut Tx, shown: &Painted<head_model::Selection>) {
    let Some(Dialog::Model(opened)) = s.windows.get(tx.window_key()).dialog.as_ref() else {
        return;
    };
    if !opened.panel.shows(shown) {
        return;
    }
    if !opened.linked(s)
        || !rules::hosted(&s.data.details, &opened.agent)
            .is_some_and(|(runner, _)| runner == &opened.runner)
    {
        return;
    }
    let press = s.press_kind(CHANGE, tx);
    let window = s.windows.id_of(tx.window_key());
    let Some(Dialog::Model(opened)) = s.windows.get(window).dialog.as_ref() else {
        return;
    };
    let Some(change) = opened.panel.picker.change(&opened.agent) else {
        return;
    };
    let Some(hosted) = rules::hosted(&s.data.details, &opened.agent).cloned() else {
        return;
    };
    let agent = opened.agent.as_str();
    let sent = ModelChange {
        opening: opened.opening.clone(),
        agent: agent.to_owned(),
        runner: opened.runner.clone(),
        to: change.1.clone(),
    };
    let reviewed = Rc::new(Reviewed {
        opening: opened.opening.clone(),
        agent: agent.to_owned(),
        at: opened.at.clone(),
        hosted,
        revision: opened.panel.revision,
        change,
        shown_name: s.agent(agent).map(|shown| shown.name.clone()),
        fleet_name: s.data.fleet.name(agent).map(str::to_owned),
        binding: s.data.binding_number(agent),
        harness: runner_harness(&s.data, agent).map(str::to_owned),
    });
    let current = {
        let reviewed = reviewed.clone();
        move |s: &App, window: WindowId| reviewed.current(s, window)
    };
    let arrival = move |data: &Data, _: &Model| reviewed.arrived(data);
    screen_reader::perform(
        s,
        tx,
        CHANGE,
        SUMMARY.to_owned(),
        press,
        Target::new(current, arrival),
        move |s, tx| send(s, window, sent, tx),
    );
}

/// Sends the change a press on Change reviewed, once the gate has let it
/// through, and shows it under way in the dialog that asked it, if that
/// dialog is still open in the window `window`.
fn send(s: &mut App, window: WindowId, sent: ModelChange, tx: &mut Tx) {
    let opening = sent.opening.clone();
    let sending = agent_dialogs::change(s, sent);
    if let Some(opened) = opened_mut(s, window).filter(|opened| opened.opening == opening) {
        opened.panel.edit_picks(|picker, _| {
            if sending {
                picker.start();
            } else {
                picker.disconnected();
            }
        });
    }
    if !s.data.agent_dialogs.replies.is_empty() {
        tx.wake_after(std::time::Duration::ZERO);
    }
    tx.instant();
}

/// Ends the picked row's tooltip that the arrow keys opened, writing
/// nothing when none is open.
fn unkey(s: &mut App, which: impl Which) {
    Shown::apply(&mut s.windows.get_mut(which).dialog, |dialog| {
        panel_in(dialog).is_some_and(|panel| std::mem::take(&mut panel.keyed))
    });
}

/// A press on the main button, or Return in the list: the Fonso's runner is
/// sent the pick, or the form takes it.
fn submit(s: &mut App, tx: &mut Tx, shown: &Painted<Selection>) {
    if matches!(
        s.windows.get(tx.window_key()).dialog.as_ref(),
        Some(Dialog::ChooseModel(_))
    ) {
        super::choose_model::take(s, tx, shown);
    } else {
        change(s, tx, shown);
    }
}

fn query_changed(s: &mut App, tx: &mut Tx) {
    unkey(s, tx.window_key());
    if let Some(panel) = panel_mut(s, tx.window_key())
        && panel.edit_picks(|picker, search| picker.find(search))
    {
        tx.scroll_to_instant(LIST, 0., 0.);
        tx.scroll_to_instant(PROVIDERS, 0., 0.);
        tx.instant();
    }
}

/// Empties the search, which shows every provider's models again, and
/// gives the field the keyboard.
fn clear_search(s: &mut App, tx: &mut Tx) {
    if let Some(panel) = panel_mut(s, tx.window_key()) {
        panel.edit = TextEdit::new("");
    }
    query_changed(s, tx);
    crate::ui::focus(tx, SEARCH);
}

/// Esc in an open picker while the search field holds words empties it
/// first; once it is empty, Esc closes the dialog as in every other.
pub(super) fn before_key(s: &mut App, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if ev.key != Key::Escape || ev.mods != Mods::default() {
        return false;
    }
    if !panel_of(s, tx.window_key()).is_some_and(|panel| !panel.edit.text.is_empty()) {
        return false;
    }
    clear_search(s, tx);
    true
}

fn toggle_paid(s: &mut App, tx: &mut Tx) {
    unkey(s, tx.window_key());
    if let Some(panel) = panel_mut(s, tx.window_key()) {
        let shown = !panel.picker.paid_shown();
        panel.edit_picks(|picker, _| picker.show_paid(shown));
    }
    tx.instant();
}

/// The empty list's button: shows the models charged by the token, and
/// gives the list the keyboard the button had.
fn show_paid(s: &mut App, tx: &mut Tx) {
    unkey(s, tx.window_key());
    if let Some(panel) = panel_mut(s, tx.window_key()) {
        panel.edit_picks(|picker, _| picker.show_paid(true));
    }
    crate::ui::focus_when_shown(tx, LIST);
    tx.instant();
}

fn show_provider(s: &mut App, which: WindowId, id: Option<&str>, tx: &mut Tx) {
    unkey(s, which);
    if let Some(panel) = panel_mut(s, which)
        && panel.edit_picks(|picker, _| picker.show_provider(id))
    {
        tx.scroll_to_instant(LIST, 0., 0.);
        tx.instant();
    }
}

fn press_model(s: &mut App, which: WindowId, provider: &str, model: &str) {
    unkey(s, which);
    if let Some(panel) = panel_mut(s, which) {
        panel.edit_picks(|picker, _| picker.pick_shown(provider, model));
    }
}

/// Part of an element's key that stands for `id` exactly: letters, digits,
/// `.`, `_` and `-` as they are, every other byte as `%` and two hex
/// digits. Two different ids never give the same part, and no part holds
/// `+` or `/`, so parts joined by `+` stay apart and a key never reads as
/// a path.
fn exact(id: &str) -> String {
    let mut part = String::with_capacity(id.len());
    for byte in id.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-') {
            part.push(char::from(byte));
        } else {
            let _ = write!(part, "%{byte:02X}");
        }
    }
    part
}

/// The key of the row for the model routing lists as `provider` and
/// `model`, which stays with that exact model whatever the list around it.
pub(crate) fn choice_key(provider: &str, model: &str) -> String {
    format!("model-choice-{}+{}", exact(provider), exact(model))
}

pub(crate) fn group_key(group: &Group<'_>) -> String {
    format!(
        "model-group-{}+{}",
        exact(group.provider_id),
        exact(group.billing_words())
    )
}

/// The key of a line of the list of providers; `None` for all providers.
pub(crate) fn provider_key(id: Option<&str>) -> String {
    id.map_or_else(
        || "model-provider-all".into(),
        |id| format!("model-provider-{}", exact(id)),
    )
}

fn line_key(picker: &Picker, line: usize) -> String {
    match picker.line(line) {
        Some(Line::Group(group)) => group_key(&group),
        Some(Line::Model(row)) => choice_key(row.provider_id, row.model_id),
        None => format!("model-line-{line}"),
    }
}

fn list_key(s: &mut App, ev: &KeyEvent, tx: &mut Tx) -> bool {
    // An empty list holds a switch, which Return presses.
    if ev.mods != Mods::default() || crate::ui::presses_a_control(ev, tx) {
        return false;
    }
    let key = match ev.key {
        Key::Down => "down",
        Key::Up => "up",
        Key::Enter => "enter",
        _ => return false,
    };
    match rules::list_key(key) {
        Some(ListKey::Step(by)) => {
            let Some(panel) = panel_mut(s, tx.window_key()) else {
                return false;
            };
            if let Some(line) = panel.edit_picks(|picker, _| picker.step(by)) {
                tx.scroll_into_view_in(LIST, line_key(&panel.picker, line));
            }
            panel.keyed = panel.picker.picked_row().is_some();
            tx.instant();
        }
        Some(ListKey::Change) if !tx.key_repeat() => {
            let shown =
                panel_of(s, tx.window_key()).and_then(|panel| panel.change.borrow().last.upgrade());
            if let Some(shown) = shown {
                submit(s, tx, &shown);
            }
        }
        Some(ListKey::Change) => {}
        None => return false,
    }
    true
}

fn providers_key(s: &mut App, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if ev.mods != Mods::default() {
        return false;
    }
    let by = match ev.key {
        Key::Down => 1,
        Key::Up => -1,
        _ => return false,
    };
    unkey(s, tx.window_key());
    if let Some(panel) = panel_mut(s, tx.window_key())
        && panel.edit_picks(|picker, _| picker.step_provider(by))
    {
        let active = panel
            .picker
            .providers()
            .into_iter()
            .find(|line| line.active)
            .map(|line| provider_key(line.id));
        if let Some(active) = active {
            tx.scroll_into_view_in(PROVIDERS, active);
        }
        tx.scroll_to_instant(LIST, 0., 0.);
        tx.instant();
    }
    true
}

fn option_key(s: &mut App, group: Options, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if ev.mods != Mods::default() {
        return false;
    }
    let key = match ev.key {
        Key::Left => "left",
        Key::Right => "right",
        _ => return false,
    };
    if panel_mut(s, tx.window_key())
        .is_some_and(|panel| panel.edit_picks(|picker, _| picker.option_key(group, key)))
    {
        tx.instant();
        true
    } else {
        false
    }
}

/// Words on one line in `style`.
pub(crate) fn say(value: impl Into<String>, style: TextStyle, ink: Color) -> El {
    text(value.into()).font(style).color(ink).nowrap()
}

fn cancel(s: &mut App, tx: &mut Tx) {
    s.close_dialog(tx.window_key());
    tx.instant();
}

/// Words that wrap, in `style`.
fn paragraph(value: impl Into<String>, style: TextStyle, ink: Color) -> El {
    text(value.into()).font(style).color(ink).min_w(0.).wrap()
}

pub(super) fn draw(s: &InWindow, opened: &Opened) -> Frame {
    let agent = s.agent(&opened.agent);
    let name = agent.map_or(opened.agent.as_str(), |a| &a.name);
    let harness = runner_harness(&s.data, &opened.agent)
        .or_else(|| {
            agent
                .map(|agent| agent.harness.as_str())
                .filter(|name| !name.is_empty())
        })
        .unwrap_or("broca");
    let computer = opened.at.place.fingerprint().map(|fingerprint| {
        s.data
            .known_computer_name(fingerprint)
            .unwrap_or_else(|| "the paired computer".into())
    });
    let computer = computer.as_deref();
    let picker = &opened.panel.picker;
    let empty_models = picker.empty_models(harness, computer).map(|mut notice| {
        if computer.is_none()
            && picker.no_empty_reason()
            && let Some(program) = alfonso_core::panes::harness_install::hire_line(
                &s.data.harness_programs.programs,
                harness,
            )
        {
            notice.words = program.line.words;
            notice.open = None;
        }
        notice
    });
    frame(
        s,
        &opened.panel,
        Around {
            tile: agent.map(|agent| crate::ui::avatar(s, agent, 32.).a11y_hidden()),
            title: rules::title(name),
            subtitle: rules::SUBTITLE.into(),
            main: CHANGE,
            cancel,
            ready: opened.linked(s),
            above_foot: None,
            empty_models,
        },
    )
}

/// What one of the dialogs with a [`Panel`] puts around it.
pub(super) struct Around {
    /// What stands before the title, such as the Fonso's avatar.
    pub tile: Option<El>,
    pub title: String,
    pub subtitle: String,
    /// The main button's key.
    pub main: &'static str,
    /// What Cancel does.
    pub cancel: fn(&mut App, &mut Tx),
    /// Whether what the dialog is for can take a pick now.
    pub ready: bool,
    /// A line over the buttons, under everything there is to pick.
    pub above_foot: Option<&'static str>,
    pub empty_models: Option<alfonso_core::panes::empty_models::Notice>,
}

/// The whole dialog around `panel`: its head, the search, the columns and
/// the options, and the foot.
pub(super) fn frame(s: &InWindow, panel: &Panel, around: Around) -> Frame {
    let Around {
        tile,
        title,
        subtitle,
        main,
        cancel,
        ready,
        above_foot,
        empty_models,
    } = around;
    let p = &s.palette;
    let picker = &panel.picker;
    let notice = picker.notice();
    let status_only = notice.is_some();
    let body = if let Some(empty) = empty_models {
        col()
            .w_full()
            .min_w(0.)
            .padding(S16)
            .child(super::empty_models::words(s, empty))
    } else {
        match notice {
            Some(Notice::Quiet(words)) => col()
                .w_full()
                .min_w(0.)
                .padding(S16)
                .child(paragraph(words, TEXT, p.ink_3)),
            Some(Notice::Failed(words)) => col()
                .w_full()
                .min_w(0.)
                .padding(S16)
                .child(paragraph(words, TEXT, p.danger)),
            None => picker_body(s, panel, above_foot),
        }
    };
    let mut head = Head::new(s, title.clone());
    head.tile = tile;
    head.subtitle = Some(subtitle);
    let mut hints: Vec<Hint> = Vec::new();
    if !status_only {
        hints.push((&["↑", "↓"], rules::MOVE_MODEL_HINT));
        if picker.has_options() {
            hints.push((&["←", "→"], rules::MOVE_OPTION_HINT));
        }
    }
    let mut foot = Foot::new(hints);
    if !status_only && !panel.edit.text.is_empty() {
        foot.escape_action(rules::ESC_CLEARS_HINT);
    }
    if let Some(label) = picker.button() {
        foot.actions.push(
            foot_action(s, CANCEL, rules::CANCEL, Weight::Plain).bind(|button| {
                button
                    .focusable(true)
                    .tab_index(BODY_TAB)
                    .press_on_return()
                    .cursor(Cursor::Pointer)
                    .on_press(cancel)
            }),
        );
        let selection = picker.offered_change().filter(|_| ready);
        let enabled = selection.is_some();
        let mut button_state = panel.change.borrow_mut();
        let ChangeButton { last, revision } = &mut *button_state;
        let drawn = selection.map(|to| Painted::bind(last, revision, to, main));
        if !enabled {
            *last = Weak::new();
        }
        let opening = Shown::version(&s.window().dialog);
        foot.actions.push(
            // A change that can't be sent now is drawn greyed, as the
            // shared buttons draw a command that isn't ready.
            foot_action(
                s,
                main,
                label,
                if enabled {
                    Weight::Primary
                } else {
                    Weight::Preparing
                },
            )
            .bind(|button| {
                let Some(drawn) = drawn else {
                    return button
                        .disabled(true)
                        .focusable(false)
                        .cursor(Cursor::Default);
                };
                button
                    .drawn_rect_into(&drawn.rect)
                    .focusable(true)
                    .tab_index(BODY_TAB)
                    .press_on_return()
                    .cursor(Cursor::Pointer)
                    .on_press(move |s: &mut App, tx: &mut Tx| submit(s, tx, &drawn))
            })
            .for_review(opening, *revision, None, None, enabled),
        );
    }
    Frame {
        width: rules::WIDTH,
        label: title,
        ground: Ground::Flat(p.sheet),
        focus_surface: status_only,
        scroll: true,
        head,
        body,
        foot,
    }
}

/// The search and the switch, the two columns, and the effort and speed
/// under them, where the pick can take any. The columns and the effort and speed keep their heights
/// whatever shows, so nothing under the search moves while it narrows.
fn picker_body(s: &InWindow, panel: &Panel, above_foot: Option<&'static str>) -> El {
    let p = &s.palette;
    let window = s.id();
    let has_options = panel.picker.has_options();
    let columns = columns(s, window, PANEL, COLUMNS_HEIGHT);
    let columns = if has_options {
        columns
    } else {
        // The foot's own rule is the line under the columns then.
        columns.border_sides([1., 0., 0., 0.], p.rule)
    };
    col()
        .w_full()
        .min_w(0.)
        .child(tools(s, &panel.edit, panel.picker.paid_shown(), PANEL))
        .child(
            columns
                .min_h(COLUMNS_HEIGHT)
                .child(providers(s, &panel.picker.providers(), true, PANEL))
                .child(models(s, panel)),
        )
        .children(has_options.then(|| options(s, panel)))
        .children(panel.picker.note().map(|note| {
            col()
                .w_full()
                .min_w(0.)
                .px(INSET)
                .pb(S12)
                .child(paragraph(note, TEXT, p.write_failure(note)).wrap_anywhere())
        }))
        .children(above_foot.map(|words| {
            col()
                .w_full()
                .min_w(0.)
                .px(INSET)
                .pb(S12)
                .child(paragraph(words, TEXT, p.ink_3))
        }))
}

/// The row that holds the list of providers and the list of models,
/// `height` tall, between rules above and below.
pub(crate) fn columns(s: &InWindow, window: WindowId, acts: Acts, height: f32) -> El {
    row()
        .key(COLUMNS)
        .w_full()
        .min_w(0.)
        .h(height)
        .border_sides([1., 0., 1., 0.], s.palette.rule)
        .border_layout()
        .on_pointer_move(move |s: &mut App, _| (acts.unkey)(s, window))
}

/// The search field, with the button that empties it once it holds words,
/// and the pay-per-token switch beside it.
pub(crate) fn tools(s: &InWindow, edit: &TextEdit, paid: bool, acts: Acts) -> El {
    let window = s.id();
    let p = &s.palette;
    let typed = !edit.text.is_empty();
    let field = row()
        .key(FIELD)
        .h(SEARCH_HEIGHT)
        .min_h(SEARCH_HEIGHT)
        .grow(1.)
        .min_w(0.)
        .shrink()
        .px(S10)
        .gap(SEARCH_GAP)
        .center_y()
        .radius(RADIUS_CARD)
        .fill(p.sheet_2)
        .child(icon(&icons::SEARCH, ICON, p.ink_3).a11y_hidden())
        .child(
            text_input(edit, BODY)
                .key(SEARCH)
                .label(rules::SEARCH)
                .single_line()
                .placeholder(rules::SEARCH, p.ink_3)
                .color(p.ink)
                .caret(p.ink, p.text_selection)
                .min_w(0.)
                .grow(1.)
                .tab_index(BODY_TAB)
                .autofocus()
                .no_focus_ring()
                .on_input_key(acts.list_key)
                .on_edit(move |s: &mut App| s.editor_or_spare(|s| (acts.edit)(s, window)))
                .on_input_change(acts.searched)
                .on_focus_change(move |s: &mut App, focused, _| {
                    if !focused {
                        (acts.unkey)(s, window);
                    }
                }),
        )
        .children(typed.then(|| {
            row()
                .key(CLEAR)
                .role("button")
                .label(rules::CLEAR_SEARCH)
                .focusable(true)
                .keyboard_focus_only()
                .tab_index(BODY_TAB)
                .radius(RADIUS_CONTROL)
                .cursor(Cursor::Pointer)
                .press_on_return()
                .on_press(acts.clear)
                .child(icon(&icons::CIRCLE_X, ICON, p.ink_3).a11y_hidden())
        }));
    let shown = paid;
    // The label and track are one switch. Both clicks and the screen
    // reader use its full bounds, including the space between them.
    let switch = row()
        .key(PAID)
        .role("switch")
        .label(rules::SHOW_PAID)
        .checked(shown)
        .focusable(true)
        .tab_index(BODY_TAB)
        .cursor(Cursor::Pointer)
        .on_press(acts.toggle_paid)
        .gap(SWITCH_GAP)
        .center_y()
        .child(say(rules::SHOW_PAID, PICKER_VALUE, p.ink).a11y_hidden())
        .child(
            rune_kit::Switch::new(shown)
                .control_size(rune_kit::ControlSize::Small)
                .flat()
                .build(&s.kit)
                .focusable(false)
                .a11y_hidden(),
        );
    row()
        .w_full()
        .min_w(0.)
        .px(INSET)
        .py(TOOLS_ROOM)
        .gap(TOOLS_GAP)
        .center_y()
        .child(field)
        .child(switch)
}

/// A provider's mark from the models.dev logos, or the first letter of its
/// id in a ring when there is none, as the chat's model line draws it.
pub(crate) fn mark(id: &str, ink: Color) -> El {
    let mark = rules::provider_mark(id);
    match crate::provider_marks::mark(&mark.id) {
        Some(glyph) => icon(glyph, MARK, ink),
        None => row()
            .size(MARK, MARK)
            .center()
            .radius(crate::ui::scale::pill(MARK))
            .border(MARK * (1.2 / 16.), ink)
            .border_layout()
            .child(say(mark.letter, LABEL, ink)),
    }
    .a11y_hidden()
}

/// The list of providers, each line with its count of models unless
/// `counted` is off, as while there is no list to count.
pub(crate) fn providers(s: &InWindow, lines: &[Provider<'_>], counted: bool, acts: Acts) -> El {
    let p = &s.palette;
    let mut list = col()
        .key(PROVIDERS)
        .w(PROVIDERS_WIDTH)
        .min_w(PROVIDERS_WIDTH)
        .h_full()
        .min_h(0.)
        .pt(PROVIDERS_TOP)
        .px(PROVIDERS_SIDE)
        .pb(S10)
        .gap(1.)
        .fill(p.recessed)
        .border_sides([0., 1., 0., 0.], p.rule)
        .border_layout()
        .role("radiogroup")
        .label(rules::PROVIDERS)
        .focusable(true)
        .tab_index(BODY_TAB)
        .on_key(acts.providers_key)
        .scroll(ScrollSpec::default());
    for (at, line) in lines.iter().enumerate() {
        list = list.child(provider_line(s, line, counted, acts));
        if at == 0 && (lines.len() > 1 || !counted) {
            list = list.child(
                col()
                    .w_full()
                    .py(DIVIDER_ROOM)
                    .px(S8)
                    .a11y_hidden()
                    .child(el().w_full().h(1.).fill(p.rule)),
            );
        }
    }
    list
}

fn provider_line(s: &InWindow, line: &Provider<'_>, counted: bool, acts: Acts) -> El {
    let window = s.id();
    let p = &s.palette;
    let id = line.id.map(str::to_owned);
    let glyph = match line.id {
        Some(id) => mark(id, p.ink_2),
        None => icon(&icons::LAYOUT_GRID, MARK, p.ink_2).a11y_hidden(),
    };
    row()
        .key(provider_key(line.id))
        .role("radio")
        .label(if counted {
            line.spoken()
        } else {
            line.name.to_owned()
        })
        .checked(line.active)
        .w_full()
        .min_w(0.)
        .h(LINE)
        .min_h(LINE)
        .px(S10)
        .gap(PROVIDER_GAP)
        .center_y()
        .radius(RADIUS_CONTROL)
        .fill(if line.active {
            p.sheet_3
        } else {
            Color::TRANSPARENT
        })
        .hover_fill(p.sheet_3)
        .cursor(Cursor::Pointer)
        .child(glyph)
        .child(
            say(line.name, if line.active { TITLE } else { BODY }, p.ink)
                .min_w(0.)
                .shrink()
                .grow(1.)
                .truncate(),
        )
        .children(counted.then(|| say(line.count.to_string(), TEXT, p.ink_3).a11y_hidden()))
        .on_press(move |s: &mut App, tx: &mut Tx| {
            (acts.show_provider)(s, window, id.as_deref(), tx)
        })
}

/// The list of models' own column: it takes the keyboard for the arrows
/// and Return, and a screen reader hears it as one group of choices.
pub(crate) fn list_column(window: WindowId, acts: Acts) -> El {
    col()
        .key(LIST)
        .grow(1.)
        .min_w(0.)
        .shrink()
        .h_full()
        .min_h(0.)
        .role("radiogroup")
        .label(rules::MODELS)
        .focusable(true)
        .tab_index(BODY_TAB)
        .on_key(acts.list_key)
        .on_focus_change(move |s: &mut App, focused, _| {
            if !focused {
                (acts.unkey)(s, window);
            }
        })
}

/// The lines of the list of models, built only near sight: `count` lines
/// keyed by `key_of` and drawn by `draw`, the headings at `headings`
/// staying at the top while their models scroll under them, and the line
/// keyed `selected` kept in view.
pub(crate) fn lines(
    count: usize,
    headings: Vec<usize>,
    selected: Option<&str>,
    key_of: impl Fn(&App, usize) -> String + 'static,
    draw: impl Fn(&App, usize) -> El + 'static,
) -> El {
    col()
        .key(ROWS)
        .w_full()
        .min_w(0.)
        .px(S10)
        .py(S6)
        .growth(GrowthSpec::default())
        .virtual_rows(
            count,
            LINE,
            move |s: &App, at| Cow::Owned(key_of(s, at)),
            draw,
        )
        .virtual_sticky_headers(headings)
        .reveal_selected(true)
        .virtual_selected_row(selected)
}

fn models(s: &InWindow, panel: &Panel) -> El {
    let window = s.id();
    let picker = &panel.picker;
    let column = list_column(window, PANEL);
    if let Some(empty) = picker.empty() {
        return column.center().child(empty_list(s, empty, PANEL));
    }
    let selected = picker
        .picked_row()
        .map(|row| choice_key(row.provider_id, row.model_id));
    column.scroll(ScrollSpec::default()).child(lines(
        picker.line_count(),
        picker.heading_lines(),
        selected.as_deref(),
        move |s, at| {
            panel_of(s, window).map_or_else(
                || format!("model-line-{at}"),
                |panel| line_key(&panel.picker, at),
            )
        },
        move |s: &App, at| {
            // Rune builds the lines in sight later, handing each the app.
            let s = &InWindow::new(s, window);
            let Some(panel) = panel_of(s, window) else {
                return el();
            };
            match panel.picker.line(at) {
                Some(Line::Group(group)) => group_line(s, &group),
                Some(Line::Model(row)) => model_line(s, &row, panel.keyed),
                None => el().h(LINE),
            }
        },
    ))
}

/// The heading over one provider's models of one kind of billing. It stays
/// at the top of the list while its models scroll under it, so the
/// provider and the billing of any model picked stay in sight.
pub(crate) fn group_line(s: &InWindow, group: &Group<'_>) -> El {
    let p = &s.palette;
    let billing_ink = if group.billing == alfonso_core::wire::head_model::Billing::PayPerToken {
        p.page_warning
    } else {
        p.ink_3
    };
    // The line itself holds to the list's top; its heading stands in from the
    // list's sides as far as the models' own words.
    row()
        .key(group_key(group))
        .w_full()
        .min_w(0.)
        .h(LINE)
        .min_h(LINE)
        .px(S10)
        .sticky_top(0.)
        .child(
            row()
                .key(HEADING)
                .role("heading")
                .label(group.spoken())
                .w_full()
                .h_full()
                .min_w(0.)
                .gap(GROUP_GAP)
                .center_y()
                .fill(p.sheet)
                .border_sides([if group.first { 0. } else { 1. }, 0., 0., 0.], p.rule)
                .border_layout()
                .child(
                    say(group.provider, ACTION_LABEL, p.ink_3)
                        .a11y_hidden()
                        .min_w(0.)
                        .shrink()
                        .truncate(),
                )
                .child(el().grow(1.))
                .child(say(group.billing_words(), TEXT, billing_ink).a11y_hidden()),
        )
}

/// One model: its name, the In use mark on the model the Alfonso uses now,
/// and a check on the pick. Resting the pointer on it, or reaching it with
/// the arrow keys, shows its exact provider and model beside its name,
/// inside its own line so the next model stays in sight.
fn model_line(s: &InWindow, row_of: &Row<'_>, keyed: bool) -> El {
    let window = s.id();
    let p = &s.palette;
    let provider = row_of.provider_id.to_owned();
    let model = row_of.model_id.to_owned();
    choice_line(
        s,
        ChoiceLine {
            provider_id: row_of.provider_id,
            model_id: row_of.model_id,
            name: row_of.model,
            spoken: row_of.spoken(),
            exact: row_of.exact(),
            picked: row_of.picked,
            keyed,
            beside: row_of.in_use.then(|| say(rules::IN_USE, META, p.ok)),
            refused: None,
        },
    )
    .on_press(move |s: &mut App| press_model(s, window, &provider, &model))
}

/// One model's line as the list draws it, whichever dialog shows it.
pub(crate) struct ChoiceLine<'a> {
    /// The provider's id and the model's, exactly as listed: the line's key.
    pub provider_id: &'a str,
    pub model_id: &'a str,
    /// The model as a person reads it.
    pub name: &'a str,
    /// What a screen reader calls the line, before its exact ids.
    pub spoken: String,
    /// The exact provider and model, which the pointer resting on the line,
    /// the arrow keys reaching it and a screen reader all give.
    pub exact: String,
    pub picked: bool,
    /// Whether the arrow keys last moved the pick, so the picked line shows
    /// its exact ids as the pointer resting on it would.
    pub keyed: bool,
    /// Words just after the name, such as the Fonso's In use.
    pub beside: Option<El>,
    /// Why the model can't be picked here, at the line's end. The line is
    /// dimmed and takes no press.
    pub refused: Option<String>,
}

/// A model's line: its name, what stands beside it, and at its end a check
/// on the pick or why it can't be picked. The caller adds the press to a
/// line that can be picked.
pub(crate) fn choice_line(s: &InWindow, line: ChoiceLine<'_>) -> El {
    let p = &s.palette;
    let refused = line.refused.is_some();
    let picked = line.picked && !refused;
    let spoken = match &line.refused {
        Some(why) => format!("{}, {why}", line.spoken),
        None => line.spoken,
    };
    let drawn = row()
        .key(choice_key(line.provider_id, line.model_id))
        .role("radio")
        .label(spoken)
        .description(line.exact.clone())
        .checked(picked)
        .disabled(refused)
        .w_full()
        .min_w(0.)
        .h(LINE)
        .min_h(LINE)
        .pl(S12)
        .pr(S10)
        .gap(S10)
        .center_y()
        .radius(RADIUS_CONTROL)
        .cursor(if refused {
            Cursor::Default
        } else {
            Cursor::Pointer
        })
        .help(line.exact)
        .help_anchor(NAME)
        .help_side(Side::Right)
        .help_open(line.keyed && picked)
        .child(
            say(
                line.name,
                if picked { TITLE } else { BODY },
                if refused { p.ink_3 } else { p.ink },
            )
            .key(NAME)
            .min_w(0.)
            .shrink()
            .truncate(),
        )
        .children(line.beside)
        .child(el().grow(1.))
        .children(picked.then(|| icon(&icons::CHECK, ICON, p.picked_mark).a11y_hidden()))
        .children(
            line.refused
                .map(|why| say(why, TEXT, p.ink_3).a11y_hidden()),
        );
    if picked {
        drawn.fill(p.picked_wash)
    } else if refused {
        drawn
    } else {
        drawn.hover_fill(p.sheet_2)
    }
}

/// An empty list: either the search finds only models the switch hides,
/// with a button that shows them, or it finds none.
pub(crate) fn empty_list(s: &InWindow, empty: Empty, acts: Acts) -> El {
    let p = &s.palette;
    let below = match empty {
        Empty::OnlyPaid => row()
            .key(SHOW_PAID)
            .role("button")
            .label(rules::SHOW_PAID)
            .self_stretch()
            .h(LINE)
            .min_h(LINE)
            .center()
            .radius(RADIUS_CONTROL)
            .hover_fill(p.sheet_2)
            .focusable(true)
            .tab_index(BODY_TAB)
            .press_on_return()
            .cursor(Cursor::Pointer)
            .on_press(acts.show_paid)
            .child(say(rules::SHOW_PAID, BODY, p.link_ink).a11y_hidden()),
        Empty::NoMatch => say(rules::NO_MATCH_HINT, BODY, p.ink_3),
    };
    col()
        .min_w(0.)
        .gap(EMPTY_GAP)
        .items_center()
        .child(say(empty.words(), FLOW_HEADING, p.ink).role("status"))
        .child(below)
}

/// The effort and the speed of the pick, side by side, in an area that
/// keeps its height when the pick offers neither.
fn options(s: &InWindow, panel: &Panel) -> El {
    row()
        .key(OPTIONS)
        .w_full()
        .min_w(0.)
        .h(OPTIONS_HEIGHT)
        .min_h(OPTIONS_HEIGHT)
        .px(INSET)
        .pt(S10)
        .gap(OPTIONS_GAP)
        .items_start()
        .children(
            [
                (Options::Effort, "model-effort"),
                (Options::Speed, "model-speed"),
            ]
            .into_iter()
            .filter_map(|(group, id)| {
                let (options, picked) = panel.picker.options(group)?;
                let control = option_row(s, group, id, options, picked);
                let Some(words) = group.explanation(picked) else {
                    return Some(control);
                };
                // The words stand under their own control, so they never
                // read as being about the effort beside it.
                Some(
                    col().min_w(0.).items_start().gap(S4).child(control).child(
                        paragraph(words, TEXT, s.palette.page_note)
                            .key("model-level-note")
                            .wrap_anywhere(),
                    ),
                )
            }),
        )
}

fn option_row(
    s: &InWindow,
    group: Options,
    id: &'static str,
    options: &[String],
    picked: &str,
) -> El {
    let window = s.id();
    let p = &s.palette;
    let segments = options.iter().enumerate().map(|(at, option)| {
        let selected = picked == option;
        let label = group.words(option);
        let explanation = group.explanation(option);
        let option = option.clone();
        let segment = crate::ui::switch_segment(
            say(
                label.clone(),
                if selected {
                    BRING_COUNT_STRONG
                } else {
                    TOOL_CHOICE
                },
                if selected { p.ink } else { p.ink_2 },
            ),
            selected,
            p,
        )
        .key(format!("{id}-{at}"))
        .role("radio")
        .label(&label)
        .checked(selected)
        .cursor(Cursor::Pointer)
        .on_press(move |s: &mut App| {
            if let Some(panel) = panel_mut(s, window) {
                panel.edit_picks(|picker, _| picker.pick_option(group, &option));
            }
        });
        // The line under the control already says what the picked one means,
        // and a hint with the same words would cover it.
        match explanation.filter(|_| !selected) {
            Some(words) => segment.help(words),
            None => segment,
        }
    });
    row()
        .gap(S10)
        .center_y()
        .child(say(group.label(), PICKER_VALUE, p.ink).a11y_hidden())
        .child(
            crate::ui::switch(p)
                .key(id)
                .role("radiogroup")
                .label(group.label())
                .focusable(true)
                .tab_index(BODY_TAB)
                .on_key(move |s, ev, tx| option_key(s, group, ev, tx))
                .children(segments),
        )
}

pub(super) fn scene_search(s: &mut App, search: &str) {
    if let Some(panel) = panel_mut(s, s.windows.first_id()) {
        panel.edit = TextEdit::new(search);
        panel.edit_picks(|picker, search| picker.find(search));
    }
}

/// For pictures: shows the models charged by the token, or only one
/// provider's, as a press would.
pub(super) fn scene_filters(s: &mut App, paid: bool, provider: Option<&str>) {
    if let Some(panel) = panel_mut(s, s.windows.first_id()) {
        if paid {
            panel.picker.show_paid(true);
        }
        if provider.is_some() {
            panel.picker.show_provider(provider);
        }
    }
}
