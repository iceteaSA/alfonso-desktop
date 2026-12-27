//! The memory pack picker under a project's pack row: the pack in use,
//! then each pack the fleet selected whose verified manifest makes it a
//! project pack for the project's kind (`alfonso_core::panes::projects::
//! eligible`). The catalog's online list offers nothing here, and nothing
//! is installed from here. Picking one and pressing "Use ‹pack›…" opens the
//! same question as any pack change, with how many memories it leaves
//! behind, before anything is sent; the change itself then asks for the
//! computer's check. Each step reads again what the last one showed, so a
//! press drawn for a pack that has since changed or gone sends nothing.

use alfonso_core::panes::catalog as catalog_rules;
use alfonso_core::panes::projects::{Aim, PackChoice};
use alfonso_core::wire::projects::kinds::Answer;
use alfonso_core::wire::projects::{Fallback, PackState};
use rune::{Cursor, El, TextStyle, Tx, col, el, row, text};

use super::draw::{Tone, button, line};
use super::*;
use crate::source::projects::Domains;
use crate::ui::scale::{RADIUS_CARD, S2, S6, S8, S10, S12};
use crate::ui::{MEDIUM, REGULAR, SEMIBOLD};

/// The pack project `project` uses now: its own, or the one it falls back
/// to.
fn in_use(s: &App, project: &str) -> Option<Pack> {
    let facts = &s.data.projects.facts;
    let read = facts.packs.get(project)?;
    if read.state == PackState::Set {
        return read.pack.clone();
    }
    match facts.defaults.get(project)? {
        Some(Fallback::Chosen { name, version, .. }) => Some(Pack {
            name: name.clone(),
            version: version.clone(),
        }),
        _ => None,
    }
}

/// The kind `domain`'s default pack's name, as the signed defaults list
/// names it ([`rules::default_pack`]); never as the catalog's online list
/// marks it.
fn default_pack<'a>(s: &'a App, domain: Option<&str>) -> Option<&'a str> {
    let held = &s.data.projects;
    let defaults = match &held.domains {
        Domains::Ready(list) => Some(list.as_slice()),
        _ => None,
    };
    rules::default_pack(domain?, held.kinds.as_ref(), defaults)
}

/// The packs `picker` lists. A project with no kind has no packs of its
/// kind: the picker lists only the pack it uses.
fn choices(s: &App, picker: &PackPicker) -> Vec<PackChoice> {
    let domain = picker.domain.as_deref();
    rules::pack_choices(
        domain,
        in_use(s, &picker.project).as_ref(),
        default_pack(s, domain),
        s.data.cloud_catalog.installed.as_ref(),
    )
}

/// The pack picked, when the picker still lists it at the version it was
/// picked at and it is not the one in use: only then is there a change to
/// ask about.
fn change(s: &App, picker: &PackPicker) -> Option<PackChoice> {
    let picked = picker.picked.as_ref()?;
    choices(s, picker)
        .into_iter()
        .find(|choice| choice.pack == *picked && !choice.in_use)
}

/// Whether the window `window` shows project `project` with the kind
/// `domain` the app last read for it.
fn shows_project(s: &App, window: WindowId, project: &str, domain: Option<&str>) -> bool {
    s.windows.has(window)
        && s.windows.get(window).panes.projects.cursor.as_ref()
            == Some(&Pick::Project(project.into()))
        && s.data
            .projects
            .facts
            .domains
            .get(project)
            .is_some_and(|read| read.as_deref() == domain)
}

/// The project's own pack now, as its pack read says.
fn own_pack<'a>(s: &'a App, project: &str) -> Option<&'a Pack> {
    s.data
        .projects
        .facts
        .packs
        .get(project)
        .filter(|read| read.state == PackState::Set)
        .and_then(|read| read.pack.as_ref())
}

/// Whether `pack` is, at that very version, the fleet's qualifying pin for
/// a project of kind `domain` ([`rules::eligible`]).
fn stands(s: &App, pack: &Pack, domain: Option<&str>) -> bool {
    rules::eligible(
        &pack.name,
        domain,
        default_pack(s, domain),
        s.data.cloud_catalog.installed.as_ref(),
    )
    .is_some_and(|row| row.version == pack.version)
}

/// What `question`'s change must still reach, read again whenever it is
/// drawn or pressed: nothing once the window shows another project, the
/// project's kind or own pack has changed since it opened, or the pack
/// picked no longer qualifies at the version picked.
pub(super) fn aim<'a>(s: &App, question: &'a PackQuestion) -> Aim<'a> {
    let Some(domain) = question.domain.as_ref() else {
        // A kind not read when the question opened: only the row's change to
        // the default, which names no pack, goes without one.
        return match &question.picked {
            None if shows_unread(s, question) => Aim::Preview,
            _ => Aim::Gone,
        };
    };
    if !shows_project(s, question.window, &question.project, domain.as_deref())
        || own_pack(s, &question.project) != question.had.as_ref()
    {
        return Aim::Gone;
    }
    match &question.picked {
        None => Aim::Preview,
        Some(pack) if stands(s, pack, domain.as_deref()) => Aim::Pack(pack),
        Some(_) => Aim::Gone,
    }
}

/// Whether the window `question` was asked in still shows its project, the
/// project's kind still unread and its own pack as it was.
fn shows_unread(s: &App, question: &PackQuestion) -> bool {
    s.windows.has(question.window)
        && s.windows
            .get(question.window)
            .panes
            .projects
            .cursor
            .as_ref()
            == Some(&Pick::Project(question.project.clone()))
        && !s
            .data
            .projects
            .facts
            .domains
            .contains_key(&question.project)
        && own_pack(s, &question.project) == question.had.as_ref()
}

/// The pack project `project` had before the app moved it to its kind's
/// default, when its row may offer it back: only while that pack, at that
/// version, is still the fleet's qualifying pin for the project's kind.
/// A project with no kind, or whose kind isn't read, is offered none.
pub(super) fn back_to<'a>(s: &'a App, project: &str) -> Option<&'a Pack> {
    let had = s.panes.projects.had_packs.get(project)?;
    let domain = s.data.projects.facts.domains.get(project)?.as_deref();
    stands(s, had, domain).then_some(had)
}

/// Opens the picker under the pack row of `project`, in `pane` of the
/// window `tx` runs in.
pub(super) fn open(s: &mut App, pane: u64, project: String, domain: String, tx: &mut Tx) {
    let window = s.windows.id_of(tx.window_key());
    let state = &s.panes.projects;
    if state.sending.is_some()
        || state.pack_question.is_some()
        || state.pack_picker.is_some()
        || s.windows.get(window).panes.projects.cursor.as_ref()
            != Some(&Pick::Project(project.clone()))
    {
        return;
    }
    s.panes.projects.pack_picker = Some(PackPicker {
        window,
        pane,
        project,
        domain: Some(domain),
        picked: None,
        other_kind: None,
        default_picked: false,
    });
    // The kind's default pack comes from the kinds of project.
    actions::want_kinds(s);
    crate::ui::focus_when_shown(tx, Action::PackPickerCancel.id());
    s.wake_for_poll();
}

/// A press on a pack in the picker, as drawn for `pack` at its version: it
/// picks the pack only while the picker still lists it so.
pub(super) fn choose(s: &mut App, pane: u64, pack: Pack, tx: &mut Tx) {
    let window = s.windows.id_of(tx.window_key());
    if s.panes
        .projects
        .pack_picker_in(window, pane)
        .is_some_and(|picker| {
            picker.picked.as_ref() != Some(&pack)
                && choices(s, picker).iter().any(|choice| choice.pack == pack)
        })
    {
        let picker = s
            .panes
            .projects
            .pack_picker
            .as_mut()
            .expect("checked the picker");
        picker.picked = Some(pack);
        picker.default_picked = false;
    }
}

/// Closes the picker opened from `pane` in the window `tx` runs in.
pub(super) fn close(s: &mut App, pane: u64, tx: &Tx) -> bool {
    let window = s.windows.id_of(tx.window_key());
    if s.panes.projects.pack_picker_in(window, pane).is_none() {
        return false;
    }
    s.panes.projects.pack_picker = None;
    true
}

/// Hands a memory pack picked for `project` in the Catalog place over to
/// this place: the window `tx` runs in shows the place with the project
/// open, and once the project's kind is read its pack picker opens with
/// the pack picked ([`handed_over`]). Nothing changes until the person
/// presses "Use ‹pack›…" there and answers the usual question.
pub(crate) fn hand_over(s: &mut App, project: String, pack: String, tx: &mut Tx) {
    let window = s.windows.id_of(tx.window_key());
    s.press_leaving_view(rules::TITLE, tx);
    s.open_view_keyed(rules::TITLE, tx);
    let Some(pane) = visible(s, window) else {
        return;
    };
    show_pick(s, Pick::Project(project.clone()), true, pane, tx);
    s.panes.projects.handover = Some(Handover {
        window,
        project,
        pack,
    });
}

/// Shows `project` in this place, in the window `tx` runs in, as a link to
/// it from elsewhere does (the Catalog's list of what uses a package).
pub(crate) fn show_project(s: &mut App, project: String, tx: &mut Tx) {
    let window = s.windows.id_of(tx.window_key());
    s.press_leaving_view(rules::TITLE, tx);
    s.open_view_keyed(rules::TITLE, tx);
    if let Some(pane) = visible(s, window) {
        show_pick(s, Pick::Project(project), true, pane, tx);
    }
}

/// Opens the pack picker a handed-over pack waits for, in the window it
/// was picked in, once that window shows the project and the project's
/// kind, the kinds' defaults and the record of what is installed are read.
/// The pack is picked only when the picker offers it, as the fleet's pin
/// for that kind; otherwise nothing is picked, and where the catalog says
/// the pack is for other kinds, a line at the top says whom it is for.
pub(super) fn handed_over(s: &mut App, tx: &mut Tx) {
    let Some(handover) = s.panes.projects.handover.as_ref() else {
        return;
    };
    let window = handover.window;
    let open = Pick::Project(handover.project.clone());
    // The hand-over goes once its window has closed or the person picked
    // another row there.
    if !s.windows.has(window) || s.windows.get(window).panes.projects.cursor.as_ref() != Some(&open)
    {
        s.panes.projects.handover = None;
        return;
    }
    if s.windows.id_of(tx.window_key()) != window {
        return;
    }
    let Some(pane) = visible(s, window) else {
        return;
    };
    let state = &s.panes.projects;
    if state.sending.is_some() || state.pack_question.is_some() || state.pack_picker.is_some() {
        return;
    }
    let Some(kind) = s
        .data
        .projects
        .facts
        .domains
        .get(&handover.project)
        .cloned()
    else {
        return;
    };
    // Until these answer, a pack that qualifies would open unpicked.
    if s.data.cloud_catalog.installed.is_none() || !defaults_read(s) {
        actions::want_kinds(s);
        return;
    }
    let picker = handed_picker(s, window, pane, &handover.project, &handover.pack, kind);
    // The keyboard goes to "Use ‹pack›…" when the pack is offered, else to
    // Cancel, as when the picker opens from its own row.
    let focus = match change(s, &picker) {
        Some(choice) => Action::PackUse(choice.pack),
        None => Action::PackPickerCancel,
    };
    let state = &mut *s.panes.projects;
    state.handover = None;
    state.pack_picker = Some(picker);
    actions::want_kinds(s);
    crate::ui::focus_when_shown(tx, focus.id());
}

/// Whether the kinds' default packs are read as far as the picker uses
/// them: the kinds read answered, and where Entorhinal doesn't offer it,
/// the catalog defaults read too.
fn defaults_read(s: &App) -> bool {
    match &s.data.projects.kinds {
        None => false,
        Some(Answer::NotYet) => {
            matches!(s.data.projects.domains, Domains::Ready(_) | Domains::Failed)
        }
        Some(Answer::Read(_) | Answer::Failed) => true,
    }
}

/// The pack picker under `project`'s pack row in pane `pane` of the window
/// `window`, for the pack named `pack` handed over from the Catalog place,
/// the project being of the kind `kind` (none for no kind).
fn handed_picker(
    s: &App,
    window: WindowId,
    pane: u64,
    project: &str,
    pack: &str,
    kind: Option<String>,
) -> PackPicker {
    let mut picker = PackPicker {
        window,
        pane,
        project: project.into(),
        domain: kind,
        picked: None,
        other_kind: None,
        default_picked: false,
    };
    // The same rule as a pick in the picker itself: only a pack it offers
    // for the kind, at the version the fleet selected, is picked.
    picker.picked = choices(s, &picker)
        .into_iter()
        .find(|choice| choice.pack.name == pack && !choice.in_use)
        .map(|choice| choice.pack);
    if picker.picked.is_some() {
        return picker;
    }
    // The catalog's words for whom the pack is for explain an unpicked pack
    // the catalog says is for other kinds; they never pick one.
    let kind = picker.domain.as_deref();
    picker.other_kind = s
        .data
        .cloud_catalog
        .packages
        .iter()
        .flatten()
        .find(|package| package.name == pack)
        .filter(|package| !kind.is_some_and(|domain| package.serves(domain)))
        .and_then(|package| {
            let serves = catalog_rules::serves(package, kinds(s))?;
            let title = kind.map(|domain| rules::kind_title(domain, kinds(s)));
            Some(rules::other_kind(
                package.short_name(),
                &serves,
                title.as_deref(),
            ))
        });
    picker
}

/// A pack handed over from the Catalog place, for a picture: the picker as
/// [`handed_over`] opens it in the scene's window.
pub(super) fn handed_scene(s: &mut App, project: &str, pack: &str) {
    let window = s.windows.first_id();
    let Some(pane) = visible(s, window) else {
        return;
    };
    let kind = s
        .data
        .projects
        .facts
        .domains
        .get(project)
        .cloned()
        .flatten();
    let picker = handed_picker(s, window, pane, project, pack, kind);
    s.panes.projects.pack_picker = Some(picker);
}

/// "Use ‹pack›…", pressed as drawn for `pack` at its version: the picker
/// gives way to the question about changing to it, while the picker still
/// offers that pack at that version for the project it shows. Nothing
/// changes yet: the poll reads what the change would leave behind, and only
/// the question's own press sends it.
pub(super) fn use_picked(s: &mut App, pane: u64, pack: Pack, tx: &mut Tx) {
    let window = s.windows.id_of(tx.window_key());
    let Some(picker) = s.panes.projects.pack_picker_in(window, pane) else {
        return;
    };
    let Some(choice) = change(s, picker).filter(|choice| choice.pack == pack) else {
        return;
    };
    if s.panes.projects.sending.is_some()
        || s.panes.projects.pack_question.is_some()
        || !shows_project(s, window, &picker.project, picker.domain.as_deref())
    {
        return;
    }
    let project = picker.project.clone();
    let domain = picker.domain.clone();
    let had = own_pack(s, &project).cloned();
    // A pack picked by name is pinned by name, even the one the kind's
    // default names: following the default is its own choice below.
    let offer = Offer::Pick(choice.pack);
    ask(
        s,
        (window, pane),
        project,
        offer,
        had,
        domain,
        Some(pack),
        tx,
    );
}

/// Whether `picker` offers "Use the default": for a project with a kind
/// that pins a pack of its own, which it would then stop pinning.
fn offers_default(s: &App, picker: &PackPicker) -> bool {
    picker.domain.is_some() && own_pack(s, &picker.project).is_some()
}

/// "Use the default" in the picker opened from `pane` in the window `tx`
/// runs in: picked apart from every pack by name.
pub(super) fn choose_default(s: &mut App, pane: u64, tx: &mut Tx) {
    let window = s.windows.id_of(tx.window_key());
    if s.panes
        .projects
        .pack_picker_in(window, pane)
        .is_some_and(|picker| !picker.default_picked && offers_default(s, picker))
    {
        let picker = s
            .panes
            .projects
            .pack_picker
            .as_mut()
            .expect("checked the picker");
        picker.picked = None;
        picker.default_picked = true;
    }
}

/// "Use the default…": the picker gives way to the question about
/// following the kind's default. Which pack and version that is, only
/// Entorhinal's preview of the change says, read with the project alone;
/// without it the question offers no change.
pub(super) fn use_default(s: &mut App, pane: u64, tx: &mut Tx) {
    let window = s.windows.id_of(tx.window_key());
    let Some(picker) = s
        .panes
        .projects
        .pack_picker_in(window, pane)
        .filter(|picker| picker.default_picked && offers_default(s, picker))
    else {
        return;
    };
    if s.panes.projects.sending.is_some()
        || s.panes.projects.pack_question.is_some()
        || !shows_project(s, window, &picker.project, picker.domain.as_deref())
    {
        return;
    }
    let project = picker.project.clone();
    let domain = picker.domain.clone();
    let had = own_pack(s, &project).cloned();
    ask(
        s,
        (window, pane),
        project,
        Offer::Default,
        had,
        domain,
        None,
        tx,
    );
}

/// Closes the picker and opens the question about `offer` for `project`
/// where the picker was, `had` being the project's own pack, `domain` its
/// kind and `picked` the pack picked by name, if one was.
#[allow(clippy::too_many_arguments)]
fn ask(
    s: &mut App,
    (window, pane): (WindowId, u64),
    project: String,
    offer: Offer,
    had: Option<Pack>,
    domain: Option<String>,
    picked: Option<Pack>,
    tx: &mut Tx,
) {
    let state = &mut *s.panes.projects;
    state.pack_picker = None;
    state.serial += 1;
    state.pack_question = Some(PackQuestion {
        window,
        pane,
        number: state.serial,
        project,
        offer,
        had,
        domain: Some(domain),
        picked,
        asked: false,
        answer: None,
    });
    crate::ui::focus_when_shown(tx, Action::PackCancel.id());
    s.wake_for_poll();
}

/// The picker's controls in the order they are drawn: each pack, "Use the
/// default" where offered, then Cancel and the change.
pub(super) fn controls(s: &App, picker: &PackPicker) -> Vec<Action> {
    let mut actions: Vec<Action> = choices(s, picker)
        .into_iter()
        .map(|choice| Action::PackChoose(choice.pack))
        .collect();
    let default = offers_default(s, picker);
    if default {
        actions.push(Action::PackChooseDefault);
    }
    actions.push(Action::PackPickerCancel);
    if let Some(change) = change(s, picker) {
        actions.push(Action::PackUse(change.pack));
    } else if default && picker.default_picked {
        actions.push(Action::PackUseDefault);
    }
    actions
}

fn radio(picked: bool, p: &crate::palette::Palette) -> El {
    let ring = el()
        .size(14., 14.)
        .radius(7.)
        .border(1.5, if picked { p.ink } else { p.ink_4 })
        .border_layout()
        .center();
    if picked {
        ring.child(el().size(6., 6.).radius(3.).fill(p.ink))
    } else {
        ring
    }
}

/// A choice's title in the picker.
fn title_line(words: &str, p: &crate::palette::Palette) -> El {
    line(words, 12.5, SEMIBOLD, p.ink)
        .min_w(0.)
        .shrink()
        .truncate()
}

/// A line of words under a choice's title in the picker.
fn words_line(words: &str, p: &crate::palette::Palette) -> El {
    line(words, 12., REGULAR, p.ink_2).min_w(0.)
}

/// One choice in the picker, a radio button that `action` picks, spoken as
/// `label`, with `head` and then `lines` beside its button.
fn radio_row(
    s: &InWindow,
    pane: u64,
    action: Action,
    label: String,
    picked: bool,
    head: El,
    lines: Vec<El>,
) -> El {
    let p = &s.palette;
    row()
        .key(action.id())
        .role("radio")
        .label(label)
        .focusable(true)
        .focus_selected(picked)
        .cursor(Cursor::Pointer)
        .w_full()
        .min_w(0.)
        .items_start()
        .gap(S10)
        .px(S10)
        .py(S8)
        .radius(RADIUS_CARD)
        .fill(if picked { p.neutral_wash } else { p.sheet })
        .child(row().pt(S2).child(radio(picked, p)))
        .child(
            col()
                .grow(1.)
                .min_w(0.)
                .shrink()
                .gap(3.)
                .child(head)
                .children(lines),
        )
        .on_press(move |s: &mut App, tx: &mut Tx| actions::activate(s, action.clone(), pane, tx))
}

fn choice_row(s: &InWindow, pane: u64, choice: &PackChoice, picked: bool) -> El {
    let p = &s.palette;
    let mark = if choice.first_party {
        "CortexKit".to_string()
    } else {
        format!("@{}", choice.scope())
    };
    let label = [
        Some(choice.short_name()),
        Some(mark.as_str()),
        choice.summary.as_deref(),
        Some(choice.status.as_str()),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(". ");
    let head = row()
        .min_w(0.)
        .gap(S6)
        .center_y()
        .flex_wrap()
        .child(title_line(choice.short_name(), p))
        .child(crate::panes::catalog::publisher_mark(
            choice.first_party,
            mark,
            p,
        ));
    let mut lines: Vec<El> = Vec::new();
    // The publisher's own words, drawn as plain text.
    lines.extend(
        choice
            .summary
            .as_deref()
            .map(|summary| words_line(summary, p).wrap_anywhere()),
    );
    lines.push(line(&choice.status, 11., REGULAR, p.ink_3).min_w(0.).wrap());
    let action = Action::PackChoose(choice.pack.clone());
    radio_row(s, pane, action, label, picked, head, lines)
}

/// The picker's last choice, apart from every pack by name: the project
/// stops pinning a pack and follows its kind's default.
fn default_row(s: &InWindow, pane: u64, picked: bool) -> El {
    const TITLE: &str = "Use the default";
    const SUB: &str = "Follow the default for this project kind.";
    let p = &s.palette;
    let label = format!("{TITLE}. {SUB}");
    let head = title_line(TITLE, p);
    let lines = vec![words_line(SUB, p).wrap()];
    radio_row(
        s,
        pane,
        Action::PackChooseDefault,
        label,
        picked,
        head,
        lines,
    )
}

/// A pack's name and version, as the keys of controls drawn for it carry
/// them.
pub(super) fn pick_key(pack: &Pack) -> String {
    format!("{}@{}", pack.name, pack.version)
}

/// The picker as it stands under the pack row, past the row's label.
pub(super) fn picker(s: &InWindow, pane: u64, picker: &PackPicker) -> El {
    let p = &s.palette;
    let choices = choices(s, picker);
    let change = change(s, picker);
    let free = s.panes.projects.sending.is_none();
    // The picker lists only what the record of what is installed says, so
    // its line follows that read, not the catalog's online list.
    let state_line = match s.data.cloud_catalog.installed.as_ref() {
        None => Some(catalog_rules::READING),
        Some(Answer::NotYet) => Some(catalog_rules::NOT_YET),
        Some(Answer::Failed) => Some(catalog_rules::OFFLINE),
        Some(Answer::Read(_)) if choices.is_empty() => Some(rules::NO_PACKS),
        Some(Answer::Read(_)) => None,
    };
    let default = offers_default(s, picker)
        .then(|| own_pack(s, &picker.project).map(pick_key))
        .flatten();
    let default_picked = default.is_some() && picker.default_picked && change.is_none();
    let note = change
        .as_ref()
        .map(PackChoice::note)
        .or_else(|| default_picked.then(|| rules::CHANGE_NOTE.into()));
    // The buttons stand under a parent keyed by the pack "Use ‹pack›…"
    // would ask about, or by the pack "Use the default…" would leave, so a
    // press held while that changes lands on nothing; each button keeps
    // its own key for the keyboard.
    let offered = match (&change, &default) {
        (Some(change), _) => pick_key(&change.pack),
        (None, Some(own)) if default_picked => format!("default-{own}"),
        _ => String::new(),
    };
    let mut foot = row()
        .key(format!("projects-pack-use-{offered}"))
        .w_full()
        .min_w(0.)
        .center_y()
        .justify_end()
        .gap(S8)
        .child(button(
            s,
            pane,
            "Cancel",
            Action::PackPickerCancel,
            Tone::Plain,
            free,
        ));
    if let Some(change) = &change {
        foot = foot.child(button(
            s,
            pane,
            &Offer::Pick(change.pack.clone()).button(),
            Action::PackUse(change.pack.clone()),
            Tone::Strong,
            free,
        ));
    } else if default_picked {
        foot = foot.child(button(
            s,
            pane,
            &Offer::Default.button(),
            Action::PackUseDefault,
            Tone::Strong,
            free,
        ));
    }
    let card = col()
        .key("projects-pack-picker")
        .grow(1.)
        .min_w(0.)
        .shrink()
        .gap(S8)
        .px(S12)
        .py(S10)
        .radius(8.)
        .fill(p.sheet)
        .border(1., p.rule)
        .border_layout()
        .shadow(1., 3., p.shadow.alpha(0.07))
        .children(picker.other_kind.as_ref().map(|words| {
            line(words, 12., REGULAR, p.ink_2)
                .key("projects-pack-other-kind")
                .min_w(0.)
                .wrap_anywhere()
        }))
        .children(picker.domain.as_deref().map(|domain| {
            line(
                rules::picker_title(domain, super::kinds(s)),
                12.,
                MEDIUM,
                p.ink,
            )
            .min_w(0.)
            .wrap_anywhere()
        }))
        .children(choices.iter().map(|choice| {
            let picked = picker.picked.as_ref() == Some(&choice.pack);
            // Keyed by the pack at its version, as the buttons are, so a
            // press held while the row comes to list another version
            // picks nothing.
            col()
                .key(format!("projects-pack-row-{}", pick_key(&choice.pack)))
                .w_full()
                .min_w(0.)
                .child(choice_row(s, pane, choice, picked))
        }))
        .children(default.map(|own| {
            // Keyed by the pack it would leave, as the pack rows are.
            col()
                .key(format!("projects-pack-row-default-{own}"))
                .w_full()
                .min_w(0.)
                .child(default_row(s, pane, picker.default_picked))
        }))
        .children(state_line.map(|words| line(words, 12., REGULAR, p.ink_3).min_w(0.).wrap()))
        .children(note.map(|note| {
            text(note)
                .font(TextStyle::new(11.5, REGULAR).lh(16.))
                .color(p.ink_3)
                .min_w(0.)
                .wrap()
        }))
        .child(foot);
    row().w_full().min_w(0.).pl(108.).child(card)
}
