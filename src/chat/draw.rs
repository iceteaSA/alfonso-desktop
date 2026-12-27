//! Draws a chat's rows. Two things stand on the page itself: what the person
//! wrote and what the Alfonso wrote back, with the cards the Alfonso sends
//! the person. Everything else stands on one quieter ground, so the page
//! reads as words and, between them, what happened.
//!
//! The sizes, the type and what each thing holds follow the chat's forms
//! (`fixtures/rune-chat/README.md` shows every form). The chat uses the window's
//! palette and blends additional backgrounds in [`Tones`].
//!
//! Not drawn yet: the time and copy sign a message shows under the
//! pointer.

use std::borrow::Cow;
use std::collections::HashSet;
use std::sync::{Arc, LazyLock};

use alfonso_chat::list::thing::entry_of;
use alfonso_core::model::Agent;
use alfonso_core::panes::runs::Lead;
use alfonso_core::spoken;
use rune::{
    Beat, Color, Easing, El, Icon, LiveText, Sequence, Span, TextStyle, col, el, rich, row, text,
};
use rune_kit::{Loader, Markdown};

use super::chat_ref::ChatRef;
use super::fold::{Now, thousands};
use super::items::{
    About, Action, Arrival, AskCard, AskReplyCard, Body, Call, Changes, Delivery, Does, Entry,
    Item, Line, LineTone, Mark, Note, Notice, Opens, Party, Preview, Reasoning, Said, Sending,
    SendingKind, Sent, Tone, Trailing, User,
};
use super::levels::{Kind, View, Width};
use super::rows::{Held, List, Summary, What};
use super::signs::picture;
use super::subject::Subject;
use crate::fonts::SERIF;
use crate::icons;
use crate::palette::Palette;
use crate::shown::Shown;
use crate::state::{App, InWindow};
use crate::ui::scale::{
    self, CLEAR, CONTROL_REGULAR, CONTROL_SMALL, GROUP_BELOW, RADIUS_CARD, RADIUS_CONTROL,
    RADIUS_PANEL, S2, S4, S6, S8, S10, S12, S16,
};
use crate::ui::{MEDIUM, SEMIBOLD, avatar, icon};
use alfonso_core::model::written_at;

pub(crate) mod call_card;
pub(crate) mod prompt;
mod reply;

/// The chat's text styles: size over line height, in points.
const BODY: TextStyle = scale::BODY.tracking(-0.039);
const SMALL: TextStyle = scale::TEXT;
const MICRO: TextStyle = TextStyle::new(11., 400.).lh(14.).tracking(0.055);
const CODE: TextStyle = scale::CODE;
const CODE_SMALL: TextStyle = scale::CODE_SMALL;

fn weight(style: TextStyle, weight: f32) -> TextStyle {
    TextStyle { weight, ..style }
}

/// Figures that line up one under another.
fn figures(style: TextStyle) -> TextStyle {
    style.features("'tnum' 1")
}

/// The chat's colours.
pub struct Tones {
    pub surface: Color,
    /// The ground of everything that isn't one side's own words: a little
    /// under the page.
    pub sunken: Color,
    /// The ground under the pointer.
    pub hover: Color,
    pub bubble: Color,
    pub line: Color,
    pub line_strong: Color,
    /// What a card or bubble casts on the page.
    pub shadow: Color,
    pub ink: Color,
    pub ink_2: Color,
    pub ink_3: Color,
    pub ink_4: Color,
    pub link_ink: Color,
    pub item_ring: Color,
    /// An ask's card: its ink, and its ground and outline while it waits
    /// and once it is over.
    pub ask_ink: Color,
    pub ask_wash: Color,
    pub ask_line: Color,
    pub ask_wash_quiet: Color,
    pub ask_line_quiet: Color,
    pub danger: Color,
    pub warn: Color,
    /// A warning's words, which `warn` is too light for.
    pub warn_ink: Color,
    pub ok: Color,
    /// The mark of what is to be dropped.
    pub seal: Color,
}

impl Tones {
    pub fn of(p: &Palette) -> Tones {
        Tones {
            surface: p.sheet,
            // Steps from the page's sheet to these two quieter grounds.
            sunken: p.chat_sunken,
            hover: p.chat_hover,
            bubble: p.bubble,
            shadow: p.shadow,
            line: p.rule,
            line_strong: p.rule_2,
            ink: p.ink,
            ink_2: p.ink_2,
            ink_3: p.ink_3,
            ink_4: p.ink_4,
            link_ink: p.link_ink,
            item_ring: p.item_ring,
            ask_ink: p.ask_ink,
            ask_wash: p.ask_wash,
            ask_line: p.ask_rule,
            ask_wash_quiet: p.ask_wash_quiet,
            ask_line_quiet: p.ask_rule_quiet,
            danger: p.danger,
            warn: p.warn,
            warn_ink: p.page_warning,
            ok: p.ok,
            // The seal's red is distinct from the window's palette roles.
            seal: p.chat_seal,
        }
    }

    fn of_tone(&self, tone: Tone) -> Color {
        match tone {
            Tone::Muted => self.ink_3,
            Tone::Plain => self.ink_2,
            Tone::Danger => self.danger,
            Tone::Warning => self.warn_ink,
            Tone::Success => self.ok,
        }
    }
}

/// What the rows of an Alfonso's chat or a run's transcript share.
pub struct Around<'a> {
    pub(super) stream: &'a alfonso_core::panes::reply_text::Stream,
    pub s: &'a InWindow<'a>,
    pub c: &'a Tones,
    pub view: &'a View,
    /// The pane is too narrow for a row's fixed columns.
    pub narrow: bool,
    /// How wide the chat's column is inside its sides, in points.
    pub width: f32,
    /// Which chat to update when the reader folds or opens a row.
    pub key: &'a str,
    pub pane: u64,
    /// The name replies in this chat go by.
    pub name: &'a str,
    /// The Alfonso whose own chat this is, when it has writing controls.
    pub agent: Option<&'a Agent>,
    /// A run's Alfonso's creature, or its runner's initial, beside its replies.
    pub run_lead: Option<&'a Lead<'a>>,
    /// The time a reply has been in progress, where known, in words.
    pub elapsed: &'a Shown<String>,
    /// What the line at the chat's end names while the Alfonso works and the
    /// chat hides its work.
    pub doing: &'a Shown<String>,
    /// The pieces of thinking the person opened whole.
    pub unfolded: &'a HashSet<String>,
    pub said_toggles: &'a HashSet<String>,
    /// The query each resumed web search row names in place of its own
    /// title, by the row's id ([`super::pane::Titles`]).
    pub titles: &'a super::pane::Titles,
    pub(super) ring: Option<super::ring::RingRow<'a>>,
}

impl Around<'_> {
    /// Whose chat a press under a message of the person's acts in: a Fonso's, or a
    /// quick session's while this window may write to it.
    fn sender(&self) -> Option<&str> {
        match self.chat()? {
            ChatRef::Agent(agent) => Some(agent),
            ChatRef::Quick(chat) => {
                let writes = crate::source::quick_sessions::chats::writes_in;
                writes(self.s, self.s.id(), chat).then_some(self.key)
            }
        }
    }

    /// The chat the pane's own message box writes to, an Alfonso's or a
    /// quick session's; none for a read-only transcript.
    fn chat(&self) -> Option<ChatRef<'_>> {
        if let Some(agent) = self.agent {
            return Some(ChatRef::Agent(&agent.id));
        }
        // Not tracked: a row is made again whenever the window shows another
        // chat, and nothing else of the visit bears on it.
        let chat = &Shown::peek(&self.s.window().quick_visit)
            .as_ref()?
            .shown
            .chat;
        (self.ring.is_some() && Subject::quick(chat).key() == self.key)
            .then_some(ChatRef::Quick(chat))
    }

    pub(super) fn ring(&self, element: El, id: String) -> El {
        match &self.ring {
            Some(ring) => ring.mark(element, id, self.c.item_ring),
            None => element,
        }
    }
}

/// A card's edge and shadow.
fn card(e: El, c: &Tones) -> El {
    e.fill(c.surface)
        .border(1., c.ink.alpha(0.06))
        .border_layout()
        .shadow(1., 2., c.shadow.alpha(0.04))
}

/// A control's edge and shadow.
fn control(e: El, c: &Tones) -> El {
    e.fill(c.surface)
        .border(1., c.ink.alpha(0.10))
        .border_layout()
        .shadow(1., 1.5, c.shadow.alpha(0.06))
}

/// The ground of everything that isn't one side's own words.
fn ground(c: &Tones) -> El {
    col()
        .w_full()
        .radius(RADIUS_PANEL)
        .fill(c.sunken)
        .border(1., c.line)
        .border_layout()
}

/// A short label: a state, a count, a kind.
fn chip(words: &str, tone: Option<Tone>, c: &Tones) -> El {
    let (fill, ink) = match tone {
        Some(Tone::Warning) => (c.warn.alpha(0.1), c.warn_ink),
        Some(Tone::Danger) => (c.danger.alpha(0.1), c.danger),
        _ => (c.hover, c.ink_2),
    };
    row()
        .h(18.)
        .px(S6)
        .center_y()
        .radius(5.)
        .fill(fill)
        .child(text(words).font(weight(MICRO, MEDIUM)).color(ink).nowrap())
}

/// A button with words, and a sign before them if it has one.
fn button(words: &str, lead: Option<&'static Icon>, c: &Tones) -> El {
    let mut button = control(row(), c)
        .role("button")
        .label(words.to_string())
        .h(CONTROL_REGULAR)
        .gap(S6)
        .center_y()
        .radius(RADIUS_CONTROL)
        .pr(S10)
        .pl(if lead.is_some() { S8 } else { S10 });
    if let Some(lead) = lead {
        button = button.child(icon(lead, 14., c.ink));
    }
    button.child(
        text(words)
            .font(weight(SMALL, MEDIUM))
            .color(c.ink)
            .nowrap(),
    )
}

/// A call still running: the kit's ring with one part of it turning.
fn spinner(a: &Around) -> El {
    working_ring(a.s, 12.)
}

pub(crate) fn working_ring(s: &InWindow, size: f32) -> El {
    Loader::new()
        .size(size)
        .color(s.palette.ink_2)
        .build(&s.kit)
}

/// Dropped is grey stripes across the whole row or the whole piece of
/// thinking, which is also dimmed: struck out. They stop a point short of
/// the row's top and bottom, so the stripes of two dropped rows are
/// separate bars and need not meet.
///
/// Rune has no repeating fill, so the stripes are one square drawing set
/// side by side as often as the widest column needs, and `deep` such runs
/// one under another for something taller than one drawing. Whatever the
/// row doesn't cover is cut off.
fn stripes(c: &Tones, deep: usize) -> El {
    let across = (Width::Wide.points() / STRIPES.view).ceil() as usize;
    el().pin(Some(0.), Some(1.), Some(0.), Some(1.))
        .radius(6.)
        .clip_rounded(6.)
        .a11y_hidden()
        .child(
            row().w(across as f32 * STRIPES.view).flex_wrap().children(
                (0..across * deep).map(|_| icon(&STRIPES, STRIPES.view, c.ink.alpha(0.045))),
            ),
        )
}

/// Stripes that lean to the right, 4.4 points wide every 10 points along a line and
/// every 24 down it, so that the pattern meets itself on every side; its angle is
/// chosen so the spacing repeats seamlessly.
static STRIPES: LazyLock<Icon> = LazyLock::new(|| {
    let (side, every, wide, lean) = (120., 10., 4.4, 50.);
    let mut bands = String::new();
    let mut from = 0.;
    // Far enough past the right edge that the bands leaning in from there
    // fill the bottom right corner.
    while from < side + lean {
        bands += &format!(
            "M{from} 0H{}L{} {side}H{}Z",
            from + wide,
            from + wide - lean,
            from - lean
        );
        from += every;
    }
    Icon {
        name: "chat-stripes",
        view: side,
        // Made once and kept for as long as the app runs.
        body: Box::leak(format!(r#"<path fill="currentColor" d="{bands}"/>"#).into_boxed_str()),
    }
});

/// The seal on a call whose result is to be dropped, like the round seal
/// pressed on an official paper: a ring, TO BE DROPPED in very small letters
/// all the way round inside it, a thin inner ring, and a dot in the middle.
/// The letters are there to make it a seal, not to be read: its name says
/// what it means. It is one drawing of plain strokes, with no font in it,
/// so it is the same picture wherever it is drawn.
static SEAL: LazyLock<Icon> = LazyLock::new(|| {
    // Each letter is drawn in a box 20 wide and 24 tall from its top left.
    let letter = |name: char| -> &'static str {
        match name {
            'D' => "M0 0H9A11 12 0 0 1 9 24H0Z",
            'R' => "M0 24V0H12A7 7 0 0 1 12 14H0M10 14L20 24",
            'O' => "M10 0A10 12 0 0 1 10 24A10 12 0 0 1 10 0Z",
            'P' => "M0 24V0H12A7 7 0 0 1 12 14H0",
            'T' => "M0 0H20M10 0V24",
            'B' => "M0 0H11A6 6 0 0 1 11 12H0M11 12H12A6 6 0 0 1 12 24H0Z",
            'E' => "M16 0H0V24H16M0 12H12",
            _ => "",
        }
    };
    // The words set on an arc about the seal's middle, their feet toward
    // it: from 150 degrees before the top, over 300 degrees.
    let words = "TO BE DROPPED";
    let (radius, size, from, sweep, stroke) = (38.5, 0.38, -150., 300., 3.6);
    let mut letters = String::new();
    for (at, name) in words.chars().enumerate() {
        if name == ' ' {
            continue;
        }
        let turn = from + sweep * at as f32 / (words.len() - 1) as f32;
        letters += &format!(
            r#"<path transform="translate(50 50) rotate({turn}) translate(0 {}) scale({size}) translate(-10 0)" d="{}" stroke-width="{}"/>"#,
            -radius,
            letter(name),
            stroke / size,
        );
    }
    let body = format!(
        r#"<g fill="none" stroke="currentColor" stroke-linejoin="round"><circle cx="50" cy="50" r="44.5" stroke-width="6.5"/><circle cx="50" cy="50" r="25" stroke-width="2.6"/>{letters}<circle cx="50" cy="50" r="8" fill="currentColor" stroke="none"/></g>"#
    );
    Icon {
        name: "chat-seal",
        view: 100.,
        // Made once and kept for as long as the app runs.
        body: Box::leak(body.into_boxed_str()),
    }
});

/// How strongly the words are drawn that the person stopped the Fonso at.
const STOPPED: f32 = 0.55;

/// The row at `at` of the chat's list, with `above` points of room above it:
/// its own room, or none where something else already gave that.
pub fn chat_row(rows: &List, at: usize, above: f32, a: &Around, pane: u64) -> El {
    let Some(one) = rows.get(at) else {
        return el();
    };
    let inside = match &one.row.what {
        What::Item(item) => item_el(item, a, pane, one.row.show_standing),
        What::Entry(entry) => block_entry(entry, one, rows.came(at), a),
        What::Line { summary, open } => stretch_line(&one.row.key, summary, *open, a),
        What::Now(now) => now_line(now, a),
        What::End => {
            if let Some(waiting) = super::media_request::waiting(a) {
                return col().w_full().child(waiting).pb(above);
            }
            el()
        }
    };
    let stopped = one.row.stopped;
    let inside = if stopped {
        inside.opacity(STOPPED)
    } else {
        inside
    };
    let row = col().w_full().pt(above).child(inside);
    let What::Item(item) = &one.row.what else {
        return row;
    };
    let Some(words) = message_words(item, a) else {
        return row;
    };
    let key = a.key.to_owned();
    // No model has the words that the person stopped the Fonso at, and they go
    // when the chat goes on. So they can be copied, but not answered.
    let own_chat = a.chat().filter(|_| !stopped).map(ChatRef::owned);
    let row = if let Some(chat) = own_chat.clone() {
        row.on_middle_press(move |s: &mut App, tx: &mut rune::Tx| {
            if let Some(selected) = crate::menu::selection(tx) {
                super::composer::quote(s, pane, chat.as_ref(), Some(&selected), tx);
            }
        })
    } else {
        row
    };
    row.on_secondary_press(move |s: &mut App, point, tx| {
        use crate::menu::{Item, Opened};
        use alfonso_core::menus::{self, TextAction, TextTarget};
        let selected = crate::menu::selection(tx);
        let writes = own_chat
            .as_ref()
            .is_some_and(|chat| super::composer::takes_words(s, chat.as_ref()))
            && !s.chat_is_recorded(&key);
        let whole = words.for_menu();
        let rows = menus::text(TextTarget::Message, selected.is_some(), writes);
        Opened::show_at(s, tx, point, "Message commands", rows, |action| {
            let label = action.label();
            match action {
                TextAction::Copy => Item::copy(label, selected.clone().expect("selected text")),
                TextAction::CopyMessage => Item::copy(label, whole.to_string()),
                TextAction::Quote | TextAction::QuoteMessage => {
                    let text = if action == TextAction::Quote {
                        selected.clone().expect("selected text")
                    } else {
                        whole.to_string()
                    };
                    let chat = own_chat.clone().expect("offered only in a chat");
                    Item::action(label, move |s, tx| {
                        super::composer::quote(s, pane, chat.as_ref(), Some(&text), tx);
                    })
                }
                _ => unreachable!("message menu command"),
            }
        });
        if selected.is_some() {
            tx.clear_text_selection();
        }
    })
}

/// A prompt can span pages. Keep its shared text with the excerpt instead
/// of copying the whole prompt each time the row is built.
#[derive(Clone)]
enum MenuText {
    Plain(String),
    Prompt(Arc<str>),
    Rich(String, alfonso_core::wire::transcript::RichUi, bool),
}

impl MenuText {
    fn for_menu(&self) -> Cow<'_, str> {
        match self {
            Self::Plain(text) => Cow::Borrowed(text),
            Self::Prompt(text) => Cow::Borrowed(text),
            Self::Rich(text, stamp, live) => Cow::Owned(alfonso_core::panes::reply_text::quote(
                text,
                Some(stamp),
                *live,
            )),
        }
    }
}

/// The words of a row, excluding tool calls and file or media tiles of their own.
fn message_words(item: &Item, a: &Around) -> Option<MenuText> {
    let words = match item {
        Item::User(user) => user.text.clone(),
        Item::Reply(said) | Item::Said(said) => {
            alfonso_core::menus::selection(&said.markdown)?;
            return Some(match &said.rich {
                Some((stamp, live)) => MenuText::Rich(said.markdown.clone(), stamp.clone(), *live),
                None => MenuText::Plain(said.markdown.clone()),
            });
        }
        Item::Commentary { text, .. } => text.clone(),
        Item::Prompt(prompt) => return Some(MenuText::Prompt(prompt.whole.clone())),
        Item::Message(arrival) => arrival.text.clone(),
        Item::Arrivals(arrivals) => arrivals
            .rows
            .iter()
            .map(|row| row.text.as_str())
            .collect::<Vec<_>>()
            .join("\n\n"),
        Item::Ask(ask) => ask.question.clone(),
        Item::HandOff { line, .. } => return message_words(line, a),
        Item::Line(line) => {
            let words = run_line_words(line, a);
            line.more
                .as_ref()
                .map_or_else(|| words.to_string(), |more| format!("{words}\n\n> {more}"))
        }
        Item::AskReply(_)
        | Item::CallCard(_)
        | Item::Caption { .. }
        | Item::Changes(_)
        | Item::Media { .. }
        | Item::Work { .. } => {
            return None;
        }
    };
    alfonso_core::menus::selection(&words)?;
    Some(MenuText::Plain(words))
}

fn item_el(item: &Item, a: &Around, pane: u64, show_standing: bool) -> El {
    match item {
        Item::User(user) => user_message(user, a, show_standing),
        Item::Said(said) => said_message(said, a.view.bubbles, a),
        Item::Reply(said) => said_message(said, false, a),
        Item::Commentary { text: words, .. } => commentary(words, a),
        // The entries of a block of work are rows of their own.
        Item::Work { .. } => el(),
        Item::Arrivals(group) => arrivals_block(&group.id, &group.rows, group.delivery.as_ref(), a),
        Item::Message(message) => {
            arrivals_block(&message.id, std::slice::from_ref(message), None, a)
        }
        Item::Ask(ask) => ask_card(ask, a),
        Item::AskReply(reply) => ask_reply_card(reply, a),
        Item::CallCard(call) => call_card::draw(call, a),
        Item::Changes(changes) => el().w_full().px(S4).child(changes_card(changes, a, pane)),
        Item::Media { id, items } => el().w_full().px(S4).child(media(id, items, a)),
        Item::Line(line) => run_line(line, a),
        Item::Prompt(one) => prompt::entry(one, a),
        Item::HandOff { line, .. } => item_el(line, a, pane, show_standing),
        Item::Caption { text: words, .. } => col().w_full().px(S4).pt(S12).child(
            text(words.to_uppercase())
                .font(TextStyle::new(10.5, SEMIBOLD).lh(14.).tracking(0.63))
                .color(a.c.ink_3),
        ),
    }
}

/* ------------------------------------------------------------- work */

/// How far below a row its ground goes on, under the row after it in the same
/// block: further than the keyboard's ring reaches past what it stands on.
const GROUND_PAST: f32 = S6;

/// One entry of the Alfonso's work between its words: a call, thinking
/// between two of them, or what came with a call's result, which is `came`
/// for a call. Each is a row of its own, and draws its part of the ground
/// they stand on together ([`part_of_ground`]).
fn block_entry<'a>(
    entry: &Entry,
    held: &Held,
    came: impl Iterator<Item = &'a Notice>,
    a: &Around,
) -> El {
    let c = a.c;
    let beside = held.beside;
    // Kept short, what came with a result is a sign on its call's row;
    // otherwise it is a line under the call.
    let short = a.view.kind(Kind::Rides).collapse;
    let begins = super::rows::begins_block(&held.row);
    let (first, last) = if short {
        (beside.first, beside.last)
    } else {
        (begins, !beside.goes_on)
    };
    let body = match entry {
        Entry::Call(call) => call_row(call, &came.collect::<Vec<_>>(), a),
        Entry::Reasoning(piece) => reasoning(piece, a),
        Entry::Notice(notice) if !short => notice_line(notice, a),
        // A block of nothing else is its ground alone.
        Entry::Notice(_) if begins && first && last => el(),
        Entry::Notice(_) => return el(),
    };
    let line = a.view.lines && beside.under_a_call;
    let line = line.then(|| el().ml(37.).h(1.).fill(c.line).a11y_hidden());
    if first && last {
        return ground(c).padding(S4).children(line).child(body);
    }
    let edge = |is: bool, size: f32| if is { size } else { 0. };
    let entry = col()
        .w_full()
        // The ground's lines take their room here and are drawn below. Rune
        // centres what stands in a box on whole pixels only where the box is
        // drawn, so it has a fill, too faint to be seen.
        .fill(c.sunken.alpha(0.0001))
        .border_sides([edge(first, 1.), 1., edge(last, 1.), 1.], c.line.alpha(0.))
        .border_layout()
        .px(S4)
        .pt(edge(first, S4))
        .pb(edge(last, S4))
        .children(line)
        .child(body);
    col()
        .w_full()
        .child(part_of_ground(first, last, c))
        .child(entry)
}

/// What a row draws of the ground that several rows stand on together: a
/// whole ground that goes on past the row where another one of the block
/// follows, cut off there. So the corners and lines are those of a ground in
/// one piece.
///
/// It is cut off [`GROUND_PAST`] below the row's own end. The next row's part
/// begins a little above that, and no higher: a later row is drawn over an
/// earlier one, and would otherwise cover the ring round the earlier one's
/// entry. The two overlap by a point, because while the list moves Rune puts
/// edges between two pixels, and where two of them only met, the page would
/// show through as a thin line.
fn part_of_ground(first: bool, last: bool, c: &Tones) -> El {
    let past = |is_end: bool| Some(if is_end { 0. } else { -2. * RADIUS_PANEL });
    let above = if first { 0. } else { GROUND_PAST - 1. };
    let below = if last { 0. } else { -GROUND_PAST };
    el().pin(Some(0.), Some(above), Some(0.), Some(below))
        .clip_rounded(0.)
        .a11y_hidden()
        .child(ground(c).pin(Some(0.), past(first), Some(0.), past(last)))
}

/// The least width of a call's row that has room for the details' columns.
/// In less, the time it took and a fixed width for how it ended would
/// leave its name less than either of them.
const COLUMNS_FROM: f32 = 400.;

/// What a row without the details' columns takes besides its name and how
/// it ended: its sides, the icon, the space for the mark of a sealed call
/// and the gaps between.
const ROW_TAKES: f32 = 117.;

/// The room for how a call ended, at the end of its row.
#[derive(Clone, Copy)]
enum End {
    /// A fixed width, so the columns before it line up down a run of calls.
    Column,
    /// What it takes, with the time so far of a call still running.
    Natural,
    /// In a row too narrow for the columns: what it takes, up to this. Only a
    /// call that still runs says its time there.
    AtMost(f32),
}

impl End {
    /// For a row `width` wide that shows the details' columns or not. In a
    /// narrow row the end takes at most half of what the name and it share.
    fn of(width: f32, details: bool) -> Self {
        if width < COLUMNS_FROM {
            Self::AtMost((width - ROW_TAKES).max(0.) / 2.)
        } else if details {
            Self::Column
        } else {
            Self::Natural
        }
    }
}

/// How a call ended, at the end of its row.
fn trailing(call: &Call, room: End, a: &Around) -> El {
    let c = a.c;
    let end = row().gap(S6).center_y().justify_end();
    let end = match room {
        // Wide enough for the widest thing a call ends with, the chip of a
        // command left in the background.
        End::Column => end.min_w(92.),
        End::Natural => end,
        End::AtMost(most) => end.max_w(most).min_w(0.),
    };
    let elapsed = |words: &Option<String>| {
        words.as_ref().map(|words| {
            text(words.clone())
                .font(figures(SMALL))
                .color(c.ink_3)
                .nowrap()
        })
    };
    match &call.trailing {
        None => end,
        Some(Trailing::Changes { added, removed }) => end
            .child(
                text(format!("+{added}"))
                    .font(figures(CODE_SMALL))
                    .color(c.ok)
                    .nowrap(),
            )
            .child(
                text(format!("\u{2212}{removed}"))
                    .font(figures(CODE_SMALL))
                    .color(c.danger)
                    .nowrap(),
            ),
        // With the times' column shown, the time so far is in it.
        Some(Trailing::Running { elapsed: so_far }) => {
            let in_column = matches!(room, End::Column) && a.view.time;
            let time = running_time(call, a).filter(|_| !in_column);
            let time = time.map(|time| {
                let time = counting(&time, SMALL, c);
                match room {
                    End::AtMost(_) => time.min_w(0.).shrink().truncate(),
                    _ => time,
                }
            });
            let so_far = elapsed(so_far).filter(|_| matches!(room, End::Natural));
            end.child(spinner(a)).children(time.or(so_far))
        }
        Some(Trailing::Background { elapsed: so_far }) => end
            .children(elapsed(so_far).filter(|_| !matches!(room, End::AtMost(_))))
            .child(chip("In background", None, c)),
        Some(Trailing::Text(note)) => {
            let words = note_el(note, SMALL, c);
            end.child(match room {
                End::AtMost(_) => words.min_w(0.).shrink().truncate(),
                _ => words,
            })
        }
    }
}

/// How long a call that runs has done so, as a text that counts by itself. None
/// for one that has ended.
fn running_time(call: &Call, a: &Around) -> Option<LiveText> {
    a.s.running_time(call.running_since()?, "")
}

/// Such a time where it stands in a row. It isn't read out: every second would
/// be.
fn counting(time: &LiveText, style: TextStyle, c: &Tones) -> El {
    text("")
        .font(figures(style))
        .color(c.ink_3)
        .nowrap()
        .live_text_reflow(time)
        .a11y_hidden()
}

fn note_el(note: &Note, style: TextStyle, c: &Tones) -> El {
    text(note.text.clone())
        .font(style)
        .color(c.of_tone(note.tone))
        .nowrap()
}

fn token_words(count: alfonso_core::wire::context::TokenCount) -> String {
    let prefix = if count.estimated { "~" } else { "" };
    format!("{prefix}{} tok", thousands(count.tokens))
}

/// One call.
fn call_row(call: &Call, came: &[&Notice], a: &Around) -> El {
    let c = a.c;
    let view = a.view;
    // The details' columns: how long the call took and what its result
    // costs, the same width on every row so the numbers line up. A narrow
    // row has none.
    let end = End::of(a.width, view.time || view.tokens);
    let details = matches!(end, End::Column);
    let mut head = row().w_full().h(32.).gap(S10).center_y();
    if call.dropped {
        head = head.opacity(0.5);
    }
    head = head.child(icon(
        picture(call.icon),
        15.,
        // A failed call is marked by its icon and by how it ended, at the
        // row's two ends. Its title stays as it was, so a run with a
        // failure in it doesn't turn into a block of red.
        if call.failed { c.danger } else { c.ink_3 },
    ));
    // A resumed web search names the query its own stored record names, once
    // the app holds that record; until then its own title says "Web search".
    let named = a.titles.get(&call.id).unwrap_or(&call.title);
    let title = text(named.clone())
        .font(if call.mono {
            CODE
        } else {
            weight(BODY, MEDIUM)
        })
        .color(c.ink);
    let title = if call.cut_middle {
        title.truncate_middle()
    } else {
        title.truncate()
    };
    // The title and its folder share the room the row's fixed parts leave.
    // The title keeps its whole width, up to all of that room, and the
    // folder takes what is left: it starts from no width and grows, so it
    // gives way first. Shrinking both cut a letter off the title whenever
    // the folder was long.
    let mut names = row().gap(S10).center_y().grow(1.).shrink().child(title);
    if view.kind(Kind::Rides).collapse && !came.is_empty() {
        // The row below an expanded result uses just a first line. Hovering
        // the sign should give the same contents as opening those notices.
        let mut said = String::new();
        for notice in came {
            if !said.is_empty() {
                said.push_str("\n\n");
            }
            said.push_str(&notice.from);
            said.push_str(": ");
            said.push_str(&notice.whole);
        }
        names = names.child(
            icon(&icons::INFO, 13., c.ink_4)
                .role("img")
                .label(format!("Came with the result: {said}"))
                .help(said),
        );
    }
    // A narrow pane that shows the details has no room for the folder.
    names = names.child(
        if !call.subtitle.is_empty() && !((view.time || view.tokens) && a.narrow) {
            text(call.subtitle.clone())
                .font(SMALL)
                .color(c.ink_3)
                .truncate_middle()
        } else {
            el()
        }
        .w(0.)
        .grow(1.),
    );
    head = head.child(names).child(el().w(8.));
    if details {
        let place = |width: f32| row().w(width).justify_end();
        let column = |words: String, width: f32| {
            place(width).child(text(words).font(figures(MICRO)).color(c.ink_3).nowrap())
        };
        if view.time {
            head = head.child(match running_time(call, a) {
                Some(time) => place(50.).child(counting(&time, MICRO, c)),
                None => column(call.took.clone(), 50.),
            });
        }
        // On a narrow pane only the time stays, so the title keeps its room.
        if view.tokens && !a.narrow {
            // A result already dropped costs nothing now, and says so. So
            // does a call the model was never sent: "0 tok" would read as a
            // call that was free, when it was not part of the request at all.
            head = head.child(if call.dropped {
                column("dropped".to_string(), 74.)
            } else if call.not_sent {
                column(
                    alfonso_core::panes::call_dialog::NOT_SENT_SHORT.to_string(),
                    74.,
                )
                .role("img")
                .label(alfonso_core::panes::call_dialog::NOT_SENT)
            } else {
                column(call.tokens.map(token_words).unwrap_or_default(), 74.)
            });
        }
    }
    head = head.child(trailing(call, end, a));
    if view.seal {
        // The seal's room at the row's end, kept on every row so the
        // columns stay in line. With no details' columns before it, how the
        // call ended reaches the row's end, so the room is wider.
        head = head.child(el().w(if details { 12. } else { 20. }));
    }
    let mut whole = col()
        .key(format!("row-{}", call.id))
        .role("button")
        .label(if call.subtitle.is_empty() {
            named.clone()
        } else {
            format!("{named}, {}", spoken::beside(&call.subtitle))
        })
        .w_full()
        .radius(RADIUS_CARD)
        .px(S12)
        .hover(c.hover)
        .child(head);
    // A dropped call says so whatever is shown; a stamped one only where
    // the seal is shown.
    if call.dropped {
        whole = whole.child(stripes(c, 1).key(format!("stripes-{}", call.id)));
    } else if call.stamped && view.seal {
        whole = whole.child(
            icon(&SEAL, 22., c.seal)
                .role("img")
                .label("Stamped: to be dropped")
                .pin(None, Some(5.), Some(9.), None)
                .rotate(-12f32.to_radians())
                .opacity(0.5),
        );
    }
    if let Some(body) = &call.body {
        whole = whole.child(call_body(body, c));
    }
    // A command's last lines, where the settings show a command's output.
    if !view.kind(Kind::Shell).collapse
        && let Some(preview) = &call.preview
    {
        whole = whole.child(call_preview(preview, c));
    }
    let (chat, author, call) = (a.key.to_owned(), a.name.to_owned(), call.clone());
    let id = format!("row-{}", call.id);
    a.ring(whole, id)
        .on_press(move |s: &mut App, tx: &mut rune::Tx| {
            let entry = super::ring::call_ref(&call);
            crate::dialog::call::open_row(s, &chat, &author, entry, &call, tx);
        })
}

/// What a row says under its line: the question an ask put to the person,
/// the words of a room post. At most three lines, then the answers offered
/// or a note.
fn call_body(body: &Body, c: &Tones) -> El {
    let mut under = col().w_full().gap(S6).pb(S8).pl(25.).pr(S12);
    if !body.text.is_empty() {
        let (style, ink) = if body.serif {
            (TextStyle::new(14., 400.).lh(20.).family(SERIF), c.ink)
        } else {
            (SMALL.lh(18.), c.ink_2)
        };
        under = under.child(
            text(body.text.clone())
                .font(style)
                .color(ink)
                .wrap()
                .max_lines(3),
        );
    }
    if !body.chips.is_empty() {
        under = under.child(
            row()
                .gap(S6)
                .flex_wrap()
                .children(body.chips.iter().map(|label| chip(label, None, c))),
        );
    }
    if let Some(note) = &body.note {
        under = under.child(text(note.clone()).font(SMALL).color(c.ink_3));
    }
    under
}

/// The last lines of a command's output, in a box that is three lines tall
/// from the call's first frame whatever it holds, so the row keeps its
/// height.
fn call_preview(preview: &Preview, c: &Tones) -> El {
    let lines: Vec<El> = match preview {
        Preview::Waiting(words) => vec![text(words.clone()).font(SMALL).color(c.ink_3)],
        Preview::Lines(lines) => lines
            .iter()
            .map(|(words, error)| {
                text(words.clone())
                    .font(CODE_SMALL)
                    .color(if *error { c.danger } else { c.ink_2 })
                    .truncate()
            })
            .collect(),
    };
    el().w_full().pb(S8).pl(25.).pr(S4).child(
        col()
            .w_full()
            .h(58.)
            .radius(6.)
            .fill(c.surface)
            .border(1., c.line)
            .border_layout()
            .px(S10)
            .py(5.)
            .clip_rounded(6.)
            .children(lines),
    )
}

/// What the Alfonso thought between two calls. It sits in the same column
/// as the calls, quieter. Kept short, each piece is its first three lines;
/// a press on it shows it whole, and a second press folds it again.
///
/// A model writes its thinking as Markdown, and some models give only a
/// summary of it: a bold title for each step, with an empty line between
/// them. Kept short, a piece is its lines' words without the marks and
/// without the empty lines, so three titles are three lines. Shown whole it
/// is drawn as Markdown, in the same quiet ink.
fn reasoning(piece: &Reasoning, a: &Around) -> El {
    let c = a.c;
    let short = a.view.kind(Kind::Thinking).collapse;
    let whole = a.unfolded.contains(&piece.id);
    let ink = c.ink_3;
    let words = if short && !whole {
        text(plain_lines(&piece.text))
            .font(SMALL.lh(18.))
            .color(ink)
            .wrap()
            .max_lines(3)
            .grow(1.)
            .shrink()
    } else {
        let chat = a.key.to_owned();
        let style =
            crate::ui::markdown_fonts(crate::ui::markdown_style(a.s), SMALL.lh(18.)).text(ink);
        let words = Markdown::new(piece.text.clone())
            .html_as_text(true)
            .input_transform(crate::ui::links::shown_code())
            .style(style)
            // Where a press folds the piece again, its words are the face
            // of that control: selectable text would take the press.
            .selectable(!short);
        let open = move |s: &mut App, href: &str, tx: &mut rune::Tx| {
            let origin = super::origin::of_chat(s, &chat, tx);
            crate::panes::document::open_link(s, href, origin, None, tx)
        };
        let words = crate::ui::links::linked(a.s, words, &piece.text, None, open)
            .build(&a.s.kit)
            .w_full();
        el().grow(1.).shrink().min_w(0.).child(words)
    };
    let mut thought = row()
        .key(format!("reasoning-{}", piece.id))
        .w_full()
        .gap(S10)
        .items_start()
        .radius(8.)
        .px(S12)
        .py(S6)
        .child(el().pt(S2).child(icon(&icons::BRAIN, 15., c.ink_4)))
        .child(words);
    if let Some(cost) = piece.dropped {
        use alfonso_core::wire::context::DroppedReasoning;
        let said = match cost {
            DroppedReasoning::Tokens(tokens) => format!("dropped \u{b7} {} tok", thousands(tokens)),
            DroppedReasoning::Bytes(bytes) => {
                format!("dropped \u{b7} {}", alfonso_core::sizes::size(bytes))
            }
            DroppedReasoning::Unknown => "dropped".to_string(),
        };
        thought = thought
            .child(
                el().pt(S2)
                    .child(text(said).font(MICRO).color(c.ink_3).nowrap()),
            )
            // Shown whole, a piece of thinking can be many lines tall.
            .child(stripes(c, if short && !whole { 1 } else { 4 }));
    }
    if short {
        let (chat, id) = (a.key.to_string(), piece.id.clone());
        let pane = a.pane;
        thought = thought
            .role("button")
            .label("Thinking")
            .hover(c.hover)
            .on_press(move |s: &mut App, tx: &mut rune::Tx| {
                s.chat_toggle_thinking(tx.window_key(), pane, &chat, &id)
            });
    }
    if short {
        a.ring(thought, format!("reasoning-{}", piece.id))
    } else {
        thought
    }
}

/// A module's own line to the Alfonso that came with a call's result and
/// asks nothing of it: one quiet line under the call it came with.
fn notice_line(notice: &Notice, a: &Around) -> El {
    let c = a.c;
    let key = format!("notice-{}", notice.id);
    let line = row()
        .key(key.clone())
        .w_full()
        .h(24.)
        .gap(S10)
        .center_y()
        .radius(RADIUS_CARD)
        .px(S12)
        .hover(c.hover)
        .child(
            el().size(15., 15.)
                .center()
                .child(icon(&icons::INFO, 12., c.ink_4)),
        )
        .child(
            text(notice.from.clone())
                .font(weight(MICRO, MEDIUM))
                .color(c.ink_3)
                .nowrap(),
        )
        .child(
            text(notice.text.clone())
                .font(MICRO)
                .color(c.ink_3)
                .truncate()
                .grow(1.)
                .shrink(),
        );
    let open = notice_press(notice, a.key);
    let said = format!("{}. {}", notice.from, notice.text);
    let spoken = spoken::about_text("Read the notice", &said);
    super::arrival::pressable(a.ring(line, key), spoken, open)
}

/// What a press on the notice does in the chat `chat`, the key of its
/// subject.
pub(super) fn notice_press(
    notice: &Notice,
    chat: &str,
) -> impl Fn(&mut App, &mut rune::Tx) + use<> {
    let chat = chat.to_owned();
    let page = std::sync::Arc::new(alfonso_core::panes::words::Page {
        mark: Mark::Notice,
        title: notice.from.clone(),
        time: notice.time.clone(),
        woke: notice.woke.clone(),
        reason: None,
        body: alfonso_core::panes::words::Body::Text(alfonso_core::panes::words::Words::whole(
            notice.whole.clone(),
        )),
        origin: Default::default(),
    });
    move |s, tx| {
        let mut page = page.clone();
        std::sync::Arc::make_mut(&mut page).origin = super::origin::of_chat(s, &chat, tx);
        crate::dialog::words::open(s, page, tx.focused().map(str::to_owned), tx);
    }
}

/* --------------------------------------------------------- arrivals */

/// The type size of a runner's initial in its disc.
const INITIAL_SIZE: f32 = 10.;

/// A runner's initial in a plain disc, beside the replies of a run whose
/// Alfonso is unknown.
fn runner_initial(s: &App, initial: char, size: f32) -> El {
    row()
        .size(size, size)
        .center()
        .radius(size / 2.)
        .fill(s.palette.sheet_3)
        .child(
            text(initial.to_string())
                .font(TextStyle::new(INITIAL_SIZE, SEMIBOLD).lh(INITIAL_SIZE * scale::LINE_HEIGHT))
                .color(s.palette.ink_3),
        )
}

/// A participant's picture: an Alfonso's creature, the picture beside the
/// selected run, or the Delegated work sign. Unknown parties get a plain disc.
/// An Alfonso named by id is found by that id alone, since two Alfonsos can
/// share a name: an id the model's list doesn't hold gets the plain disc,
/// never a namesake's creature.
fn creature(party: &Party, size: f32, a: &Around) -> El {
    let found = match party {
        Party::Alfonso { name, id } => {
            let id = id.as_deref().filter(|id| !id.is_empty());
            if id.is_none()
                && name == a.name
                && let Some(lead) = a.run_lead
            {
                return match lead {
                    Lead::Avatar(agent) => avatar(a.s, agent, size),
                    Lead::Initial(initial) => runner_initial(a.s, *initial, size),
                };
            }
            let agents = &a.s.model.agents;
            match id {
                Some(id) => agents.iter().find(|agent| agent.id == id),
                None => agents.iter().find(|agent| agent.name == *name),
            }
        }
        Party::Worker { .. } => {
            return el()
                .size(size, size)
                .radius(size / 2.)
                .fill(a.c.hover)
                .center()
                .child(icon(mark_icon(Mark::Worker), size * 0.6, a.c.ink_3));
        }
        Party::Mark(..) => None,
    };
    match found {
        Some(agent) => avatar(a.s, agent, size),
        None => el().size(size, size).radius(size / 2.).fill(a.c.hover),
    }
}

fn party_name(party: &Party) -> String {
    match party {
        Party::Alfonso { name, .. } => name.clone(),
        Party::Worker { kind } => kind.clone(),
        Party::Mark(mark, label) => label.clone().unwrap_or_else(|| mark.name().to_string()),
    }
}

fn party_sign(party: &Party) -> &'static Icon {
    match party {
        Party::Alfonso { .. } => &icons::BELL,
        Party::Worker { .. } => mark_icon(Mark::Worker),
        Party::Mark(mark, _) => mark_icon(*mark),
    }
}

pub(crate) fn mark_icon(mark: Mark) -> &'static Icon {
    match mark {
        Mark::Message => &icons::MESSAGE_SQUARE,
        Mark::Rooms => &icons::HASH,
        Mark::Worker => &icons::PACKAGE_CHECK,
        Mark::WorkerAsks => &icons::MESSAGE_CIRCLE_QUESTION_MARK,
        Mark::Sidekick => &icons::SEARCH_CHECK,
        Mark::Approval => &icons::SHIELD_CHECK,
        Mark::Flow => &icons::WORKFLOW,
        Mark::Ask => &icons::CLOCK,
        Mark::Command => &icons::SQUARE_TERMINAL,
        Mark::Notice => &icons::BELL,
    }
}

/// A name under its creature keeps to capitals' size and weight.
const NAME: TextStyle = TextStyle::new(10., SEMIBOLD).lh(12.).tracking(0.2);

/// The title of the work an arrival is about, where it has one
/// ([`Mark::titled`]).
fn arrival_title(arrival: &Arrival) -> Option<&str> {
    match &arrival.from {
        Party::Mark(mark, _) if mark.titled() => arrival.subject.as_deref(),
        _ => None,
    }
}

/// Who an arrival is from, in a place of one width whatever it holds, so
/// the words start at the same point on every row. An Alfonso's message
/// has both sides there, each a picture over its name. Anything
/// else has its sign and name, and under them the name of what it is about;
/// a title goes over the row's words instead ([`arrival_title`]).
fn from_place(arrival: &Arrival, a: &Around) -> El {
    let c = a.c;
    let who = |party: &Party| {
        col()
            .w(66.)
            .items_center()
            .gap(1.)
            .child(creature(party, 28., a))
            .child(text(party_name(party)).font(NAME).color(c.ink_2).truncate())
    };
    match (&arrival.from, &arrival.to) {
        (from @ Party::Alfonso { .. }, Some(to)) => row()
            .w(150.)
            .center_y()
            .justify_between()
            .child(who(from))
            .child(icon(&icons::ARROW_RIGHT, 14., c.ink_4))
            .child(who(to)),
        (from, _) => {
            let mut names = col().grow(1.).shrink().child(
                text(party_name(from))
                    .font(weight(SMALL, MEDIUM))
                    .color(c.ink)
                    .truncate(),
            );
            if let Some(subject) = &arrival.subject
                && arrival_title(arrival).is_none()
            {
                names = names.child(
                    text(subject.clone())
                        .font(MICRO)
                        .color(c.ink_3)
                        .wrap()
                        .max_lines(2),
                );
            }
            row()
                .w(150.)
                .gap(S10)
                .items_start()
                .pl(S6)
                .child(el().pt(1.).child(icon(party_sign(from), 15., c.ink_3)))
                .child(names)
        }
    }
}

/// Who an arrival is from, small and on one line.
fn sender(arrival: &Arrival, a: &Around) -> Vec<El> {
    let c = a.c;
    let small = |party: &Party| {
        [
            creature(party, 16., a),
            text(party_name(party)).font(NAME).color(c.ink_2).nowrap(),
        ]
    };
    match (&arrival.from, &arrival.to) {
        (from @ Party::Alfonso { .. }, Some(to)) => {
            let mut both = Vec::from(small(from));
            both.push(icon(&icons::ARROW_RIGHT, 12., c.ink_4));
            both.extend(small(to));
            both
        }
        (from, _) => vec![
            icon(party_sign(from), 15., c.ink_3),
            text(party_name(from))
                .font(weight(MICRO, MEDIUM))
                .color(c.ink_2)
                .nowrap()
                .pl(S2),
        ],
    }
}

/// An arrival's words, at most two lines. What they start with is set
/// heavier: who wrote a room's post, how many posts there are.
fn arrival_words(arrival: &Arrival, c: &Tones) -> El {
    let words = match &arrival.lead {
        Some(lead) => rich(
            format!("{lead} {}", arrival.text),
            vec![Span::new(0, lead.len()).weight(MEDIUM)],
        ),
        None => text(arrival.text.clone()),
    };
    words.font(BODY).color(c.ink).wrap().max_lines(2)
}

/// How an arrival stands, at its right: urgent, or how a command ended.
fn arrival_above(arrival: &Arrival, c: &Tones) -> Option<El> {
    if arrival.urgent {
        Some(urgent_chip(c))
    } else {
        arrival
            .ended
            .as_ref()
            .map(|ended| note_el(ended, weight(MICRO, MEDIUM), c))
    }
}

pub(crate) fn urgent_chip(c: &Tones) -> El {
    chip("Urgent", Some(Tone::Warning), c)
}

fn arrival_status(arrival: &Arrival, c: &Tones) -> Option<El> {
    arrival
        .status
        .as_ref()
        .map(|note| note_el(note, weight(MICRO, MEDIUM), c))
}

/// An arrival as one line, for a chat whose settings keep arrivals short:
/// who it is from, then what it is about and its first words.
/// `how` is the sign of how it came, when the row stands alone and carries
/// that itself.
fn arrival_brief(mut brief: El, arrival: &Arrival, how: Option<&'static Icon>, a: &Around) -> El {
    let c = a.c;
    let said: Vec<&str> = [arrival.lead.as_deref(), Some(arrival.text.as_str())]
        .into_iter()
        .flatten()
        .filter(|words| !words.is_empty())
        .collect();
    let line: Vec<String> = [arrival.subject.clone(), Some(said.join(" "))]
        .into_iter()
        .flatten()
        .filter(|words| !words.is_empty())
        .collect();
    brief = brief.h(32.).gap(S8).center_y().px(S16);
    if let Some(how) = how {
        brief = brief.child(icon(how, 15., c.ink_4));
    }
    brief = brief.children(sender(arrival, a)).child(
        text(line.join(" \u{b7} "))
            .font(SMALL)
            .color(c.ink_2)
            .truncate()
            .grow(1.)
            .shrink(),
    );
    brief
        .children(arrival_above(arrival, c))
        .children(arrival_status(arrival, c))
}

/// One thing that reached the Fonso or left it, in full.
fn arrival_full(full: El, arrival: &Arrival, a: &Around) -> El {
    let c = a.c;
    if a.narrow {
        // No room for the fixed place beside two lines of words: who it is
        // from and what it is about are a small line over the words, which
        // take the row's whole width.
        let mut over = row().h(16.).gap(S6).center_y().children(sender(arrival, a));
        if let Some(subject) = &arrival.subject {
            over = over.child(
                text(subject.clone())
                    .font(MICRO)
                    .color(c.ink_3)
                    .truncate()
                    .shrink(),
            );
        }
        over = over
            .child(el().grow(1.))
            .children(arrival_above(arrival, c))
            .children(arrival_status(arrival, c));
        return full.px(S16).py(S8).child(
            col()
                .grow(1.)
                .shrink()
                .gap(S4)
                .child(over)
                .child(arrival_words(arrival, c)),
        );
    }
    let between = matches!(
        (&arrival.from, &arrival.to),
        (Party::Alfonso { .. }, Some(_))
    );
    // A title is a sentence. In the place beside the mark it was cut to
    // two short lines while this column, the row's widest, held a word or
    // two. It leads here, on one line, and the words follow under it.
    let words = col()
        .grow(1.)
        .shrink()
        .children(arrival_title(arrival).map(|title| {
            text(title.to_string())
                .font(weight(BODY, MEDIUM))
                .color(c.ink)
                .truncate()
        }))
        .child(arrival_words(arrival, c));
    let above = arrival_above(arrival, c);
    let status = arrival_status(arrival, c);
    let trailing = (above.is_some() || status.is_some()).then(|| {
        col()
            .items_end()
            .justify_between()
            .children(above)
            .children(status)
    });
    full.min_h(52.)
        .items_stretch()
        .gap(S12)
        .px(S10)
        .py(S8)
        .child(from_place(arrival, a))
        // Beside two parties the words sit at their middle; beside a
        // sign and a name they start on the name's line.
        .child(if between {
            words.justify_center()
        } else {
            words.justify_start()
        })
        .children(trailing)
}

/// A group keeps its heading. A lone card gives the same information on
/// hover or keyboard focus, without changing the height of the chat.
fn arrivals_block(id: &str, rows: &[Arrival], delivery: Option<&Delivery>, a: &Around) -> El {
    let c = a.c;
    let alone = rows.len() == 1;
    let sent = delivery.is_none()
        && alone
        && matches!(
            rows[0].to,
            Some(Party::Alfonso { .. } | Party::Worker { .. })
        );
    let short = a
        .view
        .kind(if sent { Kind::Sent } else { Kind::Arrivals })
        .collapse;
    let mut whole = ground(c).key(format!("arrivals-{id}"));
    let sign = |how: &Delivery| match how {
        Delivery::Woken(_) => &icons::ACTIVITY,
        _ => &icons::CORNER_DOWN_RIGHT,
    };
    if let Some(how) = delivery
        && !alone
    {
        let words = format!("{} · {} items", how.label(), rows.len());
        whole = whole.child(
            // The caption keeps clear of the block's edge above it and of
            // the first row under it, whose fill under the pointer would
            // otherwise run up to its words.
            row()
                .pt(CLEAR)
                .pb(GROUP_BELOW)
                .px(S16)
                .gap(S10)
                .center_y()
                .child(icon(sign(how), 15., c.ink_4))
                .child(text(words).font(MICRO).color(c.ink_3).nowrap()),
        );
    }
    for (at, arrival) in rows.iter().enumerate() {
        if !short && at > 0 {
            // A line between rows, from where the words start.
            let rule = el().h(1.).fill(c.line);
            whole = whole.child(if a.narrow {
                rule.mx(16.)
            } else {
                rule.ml(172.).mr(10.)
            });
        }
        let key = format!("message-{}", arrival.id);
        let mut line = row().key(key.clone()).w_full().radius(12.).hover(c.hover);
        let mark = match &arrival.from {
            Party::Mark(mark, _) => *mark,
            _ => Mark::Message,
        };
        if let Some(hint) =
            alfonso_core::panes::words::time_hint(mark, &arrival.time, delivery, alone)
        {
            let focused = a.ring.as_ref().is_some_and(|ring| ring.shows(&key))
                && *a.s.window().chat_time_by_key == Some(a.pane);
            line = line.help(hint).help_above().help_open(focused);
        }
        let line = super::arrival::card(
            a.ring(line, key),
            arrival,
            (a.key, a.agent.map(|agent| agent.id.as_str())),
            a.s,
        );
        whole = whole.child(if short {
            arrival_brief(line, arrival, delivery.filter(|_| alone).map(sign), a)
        } else {
            arrival_full(line, arrival, a)
        });
    }
    whole
}

/* ------------------------------------------- the Alfonso's own cards */

/// An ask the Alfonso filed: its question in the ask's own type, and how it
/// stands. Answered, the card holds the answer under the question, set as a
/// choice that was made. Where the ask was asked earlier and answered
/// further down, it is one quiet line.
fn ask_card(ask: &AskCard, a: &Around) -> El {
    let c = a.c;
    if ask.stub {
        return row()
            .key(format!("ask-{}", ask.id))
            .w_full()
            .h(24.)
            .gap(S6)
            .center_y()
            .radius(6.)
            .px(S4)
            .child(icon(&icons::ARROW_RIGHT, 12., c.ink_3))
            .child(
                text(format!("Asked you: {}", ask.question))
                    .font(SMALL)
                    .color(c.ink_3)
                    .truncate()
                    .shrink(),
            )
            .child(
                text("answered further down")
                    .font(MICRO)
                    .color(c.ink_3)
                    .nowrap(),
            );
    }
    let answered = !ask.answers.is_empty();
    // A press opens the ask: to answer while it waits on the person, else
    // read only. A card that names no ask to open is words. Only an
    // Alfonso's chat draws ask cards; a run's transcript has no Alfonso and
    // shows an ask as the call it was.
    let open = a.agent.and_then(|agent| ask_press(ask, &agent.id));
    let waiting = ask.open == Some(true);
    let mut body = col()
        .gap(S4)
        .child(ask_heading(
            if answered || ask.open == Some(false) {
                "Asked you"
            } else {
                "Asks you"
            },
            waiting,
            c,
        ))
        .child(
            text(ask.question.clone())
                .font(TextStyle::new(15., 400.).lh(21.).family(SERIF))
                .color(c.ink)
                .wrap(),
        );
    if answered {
        // The check mark and the answer say that the ask was answered; the
        // card carries no words for it.
        let answers = ask.answers.iter().map(|(question, answer)| {
            let mut one = col().gap(S2);
            if let Some(question) = question {
                one = one.child(text(question.clone()).font(SMALL).color(c.ink_2).wrap());
            }
            one.child(
                row()
                    .gap(S6)
                    .items_start()
                    .child(el().pt(3.).child(icon(&icons::CHECK, 14., c.ok)))
                    .child(
                        text(answer.clone())
                            .font(weight(BODY, MEDIUM))
                            .color(c.ink)
                            .wrap()
                            .grow(1.)
                            .shrink(),
                    ),
            )
        });
        body = body.child(col().gap(S8).pt(S4).children(answers));
    } else {
        if let Some(count) = &ask.count {
            body = body.child(text(count.clone()).font(SMALL).color(c.ink_3));
        }
        let ink = if waiting { c.ask_ink } else { c.ink_3 };
        let mut stands = row().gap(S2).center_y().pt(S2).child(
            text(ask.stands.clone())
                .font(weight(SMALL, MEDIUM))
                .color(ink),
        );
        if waiting {
            stands = stands.child(icon(&icons::CHEVRON_RIGHT, 14., ink));
        }
        body = body.child(stands);
    }
    let whole =
        ask_frame(&icons::CIRCLE_QUESTION_MARK, waiting, body, c).key(format!("ask-{}", ask.id));
    let whole = if open.is_some() {
        a.ring(whole, format!("ask-{}", ask.id))
    } else {
        whole
    };
    match open {
        Some(open) if ask.wake_words.is_some() => {
            let label = spoken::about_text("Open the ask", &ask.question);
            super::arrival::pressable(whole, label, open)
        }
        Some(open) => whole
            .role("button")
            .label(ask.question.clone())
            .cursor(rune::Cursor::Pointer)
            .on_press(open),
        None => whole,
    }
}

pub(super) fn ask_press(
    ask: &AskCard,
    agent: &str,
) -> Option<impl Fn(&mut App, &mut rune::Tx) + 'static> {
    let opens = ask.opens.clone()?;
    let agent = agent.to_owned();
    let question = ask.question.clone();
    let wake_words = ask.wake_words.clone();
    Some(move |s: &mut App, tx: &mut rune::Tx| {
        let focus = tx.focused().map(str::to_owned);
        let landed = crate::panes::ask_dialog::open_from_chat(
            s,
            crate::dialog::one_holder::By::Press(tx),
            &agent,
            &opens,
            &question,
        );
        if let Some(page) = &wake_words
            && let Some(landed) = landed
        {
            let mut page = page.clone();
            std::sync::Arc::make_mut(&mut page).origin = s.data.fonso_words(&agent);
            crate::panes::ask_dialog::fallback_to_words(
                s,
                landed.window(),
                &opens.ask,
                page,
                focus,
            );
        }
    })
}

/// The frame the chat's ask cards share. An ask is the one thing in a chat
/// that waits on the person, so its card is the one thing with a colour of
/// its own: a yellow ground and a large question mark at its left, which
/// the eye finds while the chat scrolls past. The yellow is at full
/// strength while the ask waits; a card whose ask has an answer, or ended
/// without one, keeps the mark and goes pale, so a chat still shows where
/// its questions were.
fn ask_frame(glyph: &'static Icon, waiting: bool, body: El, c: &Tones) -> El {
    let (ground, line, mark) = if waiting {
        (c.ask_wash, c.ask_line, c.ask_ink)
    } else {
        (c.ask_wash_quiet, c.ask_line_quiet, c.ask_ink.alpha(0.5))
    };
    row()
        .w_full()
        .min_w(0.)
        .items_start()
        .gap(S12)
        .radius(RADIUS_PANEL)
        .px(14.)
        .py(S12)
        .fill(ground)
        .border(1., line)
        .border_layout()
        .child(el().pt(S2).child(icon(glyph, 28., mark)))
        .child(body.grow(1.).min_w(0.).shrink())
}

/// An ask card's first line: what the card is.
fn ask_heading(title: &'static str, waiting: bool, c: &Tones) -> El {
    text(title)
        .font(weight(MICRO, MEDIUM))
        .color(if waiting { c.ask_ink } else { c.ink_3 })
        .nowrap()
}

/// The card for what an Alfonso wrote on an ask's thread. It names the ask
/// by its question and never shows the words written: those are read in
/// the ask, which a press opens at that entry. The question comes from
/// what the app already holds (the waiting ask, an earlier card of the
/// same ask in this chat, or the Alfonso's closed asks); without one the
/// card is its heading alone. A card whose call names no ask, or whose ask
/// is known to be no longer kept, opens nothing.
fn ask_reply_card(reply: &AskReplyCard, a: &Around) -> El {
    const TITLE: &str = "Wrote on an ask";
    let frame = |body: El| {
        ask_frame(&icons::MESSAGE_CIRCLE_QUESTION_MARK, false, body, a.c)
            .key(format!("ask-reply-{}", reply.id))
    };
    let mut body = col().gap(S4).child(ask_heading(TITLE, false, a.c));
    let Some(id) = reply.ask.as_deref() else {
        return frame(body);
    };
    let agent = a.agent.map(|agent| agent.id.as_str());
    let question = reply_question(a.s, reply, id, agent);
    let question_line =
        question.map(|question| question.split_whitespace().collect::<Vec<_>>().join(" "));
    if let Some(question) = &question_line {
        body = body.child(
            text(question.clone())
                .font(TextStyle::new(15., 400.).lh(21.).family(SERIF))
                .color(a.c.ink)
                .wrap()
                .max_lines(2),
        );
    }
    let Some(open) = agent.and_then(|agent| reply_press(a.s, reply, agent)) else {
        return frame(body);
    };
    let label = question_line
        .as_ref()
        .map_or_else(|| TITLE.to_string(), |q| format!("{TITLE}: {q}"));
    a.ring(frame(body), format!("ask-reply-{}", reply.id))
        .role("button")
        .label(label)
        .focusable(true)
        .cursor(rune::Cursor::Pointer)
        .on_press(open)
}

fn reply_question<'a>(
    s: &'a App,
    reply: &'a AskReplyCard,
    id: &str,
    agent: Option<&str>,
) -> Option<&'a str> {
    let waiting = s.model.asks.iter().find(|ask| ask.id == id);
    let listed = agent
        .and_then(|agent| s.model.closed_asks.get(agent))
        .and_then(|rows| rows.iter().find(|ask| ask.id == id));
    [
        waiting.map(|ask| ask.q.as_str()),
        reply.earlier.as_ref().map(|(q, _)| q.as_str()),
        listed.map(|ask| ask.question.as_str()),
    ]
    .into_iter()
    .flatten()
    .find(|question| !question.trim().is_empty())
}

pub(super) fn reply_press(
    s: &App,
    reply: &AskReplyCard,
    agent: &str,
) -> Option<impl Fn(&mut App, &mut rune::Tx) + 'static> {
    use alfonso_core::wire::ask_calls::Standing;
    let (id, ending) =
        super::reply_target::reply_target(reply, s.agent(agent).is_some(), &s.data.ask_calls)?;
    let question = reply_question(s, reply, id, Some(agent))
        .unwrap_or_default()
        .to_owned();
    let opens = reply
        .earlier
        .as_ref()
        .map(|(_, opens)| opens.clone())
        .unwrap_or_else(|| {
            let standing = ending.cloned().map_or(Standing::Checking, Standing::Ended);
            let row = standing.closed_row(id, &question);
            Opens {
                ask: row.id,
                outcome: row.outcome,
                answer: row.answer,
                closed_at: row.closed_at,
            }
        });
    let agent = agent.to_owned();
    let place = reply.place.clone();
    Some(move |s: &mut App, tx: &mut rune::Tx| {
        crate::panes::ask_dialog::open_at_from_chat(
            s,
            crate::dialog::one_holder::By::Press(tx),
            &agent,
            &opens,
            &question,
            place.clone(),
        );
    })
}

/// A change set the Alfonso sends: where and which, its totals, its first
/// files, and how many more there are.
fn changes_card(changes: &Changes, a: &Around, pane: u64) -> El {
    if let Some(media) = &changes.media {
        let return_to = a.agent.map(|_| pane);
        return sent_changes_card(&changes.id, media, a, return_to);
    }
    let c = a.c;
    let count = |sign: char, n: u64, ink: Color| {
        text(format!("{sign}{n}"))
            .font(figures(CODE_SMALL))
            .color(ink)
            .nowrap()
    };
    let head = row()
        .gap(S8)
        .center_y()
        .px(S12)
        .py(S8)
        .child(icon(&icons::ARROW_RIGHT_LEFT, 14., c.ink_3))
        .child(
            row()
                .grow(1.)
                .shrink()
                .gap(S6)
                .center_y()
                .child(
                    text(changes.repo.clone())
                        .font(weight(BODY, MEDIUM))
                        .color(c.ink)
                        .truncate()
                        .shrink(),
                )
                .child(text("\u{b7}").font(BODY).color(c.ink_3))
                .child(
                    text(changes.change.clone())
                        .font(weight(BODY, MEDIUM))
                        .color(c.ink)
                        .nowrap(),
                ),
        )
        .child(count('+', changes.added, c.ok))
        .child(count('\u{2212}', changes.removed, c.danger));
    let files = changes.files.iter().map(|file| {
        row()
            .gap(S8)
            .center_y()
            .child(
                el().w(10.).child(
                    text(file.letter.clone())
                        .font(TextStyle::new(10., 400.).mono())
                        .color(c.ink_3),
                ),
            )
            .child(
                text(file.path.clone())
                    .font(CODE_SMALL)
                    .color(c.ink)
                    .truncate_middle()
                    .grow(1.)
                    .shrink(),
            )
            .child(count('+', file.added, c.ok))
            .child(count('\u{2212}', file.removed, c.danger))
    });
    let mut list = col().gap(S2).px(S12).py(S8).children(files);
    if let Some(more) = &changes.more {
        list = list.child(text(more.clone()).font(SMALL).color(c.ink_3));
    }
    card(col(), c)
        .key(format!("changes-{}", changes.id))
        .w_full()
        .max_w(560.)
        .radius(12.)
        .child(head)
        .child(el().w_full().h(1.).fill(c.line))
        .child(list)
}

fn sent_changes_card(
    id: &str,
    media: &std::sync::Arc<alfonso_core::wire::transcript::SayMedia>,
    a: &Around,
    return_to: Option<u64>,
) -> El {
    use crate::panes::{
        LINE_HEIGHT,
        document::{
            self,
            changes_view::{file_totals, path},
        },
    };
    use alfonso_core::changes;

    let p = &a.s.palette;
    let link = |key: String, words: String, url: Option<String>| {
        let line = text(&words)
            .font(TextStyle::new(12.5, MEDIUM).lh(12.5 * LINE_HEIGHT))
            .min_w(0.)
            .shrink()
            .truncate()
            .color(p.ink);
        if let Some(url) = url {
            a.ring(line.key(key.clone()), key)
                .role("link")
                .label(words)
                .focusable(false)
                .color(p.link_ink)
                .cursor(rune::Cursor::Pointer)
                .on_press(move |s: &mut App, tx: &mut rune::Tx| document::web(s, url.clone(), tx))
        } else {
            line
        }
    };
    let header =
        row()
            .center_y()
            .gap(S6)
            .px(S10)
            .py(7.)
            .min_w(0.)
            .child(icon(&icons::ARROW_RIGHT_LEFT, 13., p.ink_3))
            .child(
                row()
                    .center_y()
                    .gap(S4)
                    .grow(1.)
                    .min_w(0.)
                    .shrink()
                    .children(changes::repo_label(media).map(|name| {
                        link(format!("changes-repo-{id}"), name, changes::repo_url(media))
                    }))
                    .children(changes::change_label(media).map(|name| {
                        row()
                            .center_y()
                            .gap(S4)
                            .min_w(0.)
                            .shrink()
                            .child(text("\u{b7}").font(BODY).color(p.ink_3))
                            .child(link(
                                format!("changes-revision-{id}"),
                                name,
                                changes::change_url(media),
                            ))
                    })),
            )
            .child(file_totals(false, media.added, media.removed, p));
    let files = col()
        .px(S10)
        .py(S6)
        .gap(S2)
        .children(media.files.iter().take(changes::CARD_FILES).map(|file| {
            row()
                .center_y()
                .gap(S8)
                .min_w(0.)
                .child(
                    el().w(10.).child(
                        text(changes::letter(file).to_string())
                            .font(TextStyle::new(10., 400.).mono().lh(10. * LINE_HEIGHT))
                            .color(p.ink_3),
                    ),
                )
                .child(path(&file.path, file.from.as_deref(), 11.5, 400., p).grow(1.))
                .child(file_totals(file.binary, file.added, file.removed, p))
        }))
        .children(
            changes::more_files(media).map(|more| text(more).font(scale::META).color(p.ink_3)),
        );
    let opened = media.clone();
    let key = format!("changes-{id}");
    a.ring(
        col()
            .key(format!("changes-{id}"))
            .role("button")
            .label(changes::card_words(media))
            .focusable(false)
            .preserve_focus_on_press(true)
            .w_full()
            .max_w(560.)
            .radius(RADIUS_CARD)
            .border(1., p.rule)
            .border_layout()
            .fill(p.sheet)
            .hover_fill(p.sheet_2)
            .cursor(rune::Cursor::Pointer)
            .on_press(move |s: &mut App, tx: &mut rune::Tx| {
                document::open_changes(s, &opened, return_to, tx)
            })
            .child(header)
            .children(
                (!media.files.is_empty())
                    .then(|| col().child(el().h(1.).w_full().fill(p.rule)).child(files)),
            ),
        key,
    )
}

/// Files, pictures and links the Alfonso sends with its words.
fn media(id: &str, items: &[Sent], a: &Around) -> El {
    use crate::stored_pictures::Held;
    use alfonso_core::panes::say_media::{self as rules, Kind};
    let c = a.c;
    let available = (a.width - 8.).max(0.);
    row()
        .w_full()
        .min_w(0.)
        .gap(S8)
        .flex_wrap()
        .children(items.iter().enumerate().map(|(index, item)| {
            let media = &item.media;
            let kind = Kind::of(media);
            let name = kind.name(media);
            let key = super::ring::media_id(id, index);
            let opens = |tile: El, label: String| {
                if rules::opens(media).is_none() {
                    return tile;
                }
                let media = media.clone();
                a.ring(tile, key.clone())
                    .role("button")
                    .label(label)
                    .focusable(true)
                    .keyboard_focus_only()
                    .cursor(rune::Cursor::Pointer)
                    .on_press(move |s: &mut App, tx: &mut rune::Tx| {
                        super::say_media::open(s, &media, tx)
                    })
            };
            // A file Occipital read as a video draws as the same tile as a
            // video the person sends, and opens as the file does.
            if let Some((tile, label)) =
                super::files::say_video_tile(a.s, media, key.clone(), available)
            {
                return opens(tile, label);
            }
            let tile = match kind {
                Kind::Picture | Kind::Video => {
                    let files = Shown::peek(&a.s.chat_files);
                    let stored = rules::preview(media);
                    let preview = stored.and_then(|id| files.by_artifact.look(id));
                    // The message's own size comes first, so what is known
                    // of the picture only counts without one.
                    let size = stored
                        .filter(|_| media.width.zip(media.height).is_none())
                        .and_then(|id| files.say_size(a.pane, a.key, id));
                    let [w, h] = rules::frame(media, size, available);
                    let frame = row()
                        .key(key.clone())
                        .size(w, h)
                        .center()
                        .radius(10.)
                        .clip_rounded(10.)
                        .fill(c.hover)
                        .border(1., c.line)
                        .border_layout();
                    match preview {
                        Some(Held::Picture { image, .. })
                            if let Some(cannot) = crate::pictures::cannot_show(
                                &a.s.picture_decodes,
                                image,
                                None,
                                "a chat message",
                                false,
                                &a.s.palette,
                            ) =>
                        {
                            frame.child(cannot)
                        }
                        Some(Held::Picture { image, .. }) => {
                            let pixels = el().key(format!("{key}-pixels")).w_full().h_full();
                            frame.child(if a.s.picture_decodes.ready(image) {
                                pixels.pixels_fit(image.pixels(), rune::SurfaceFit::Fit)
                            } else {
                                pixels
                            })
                        }
                        Some(Held::Unreadable | Held::Other { .. }) => frame.child(
                            crate::pictures::cannot(rules::UNREADABLE, w >= 160., &a.s.palette),
                        ),
                        None if kind == Kind::Video => {
                            frame.child(text("▶").font(BODY).color(c.ink_3))
                        }
                        None => {
                            frame
                                .role("img")
                                .label(name)
                                .child(icon(&icons::IMAGE, 20., c.ink_4))
                        }
                    }
                }
                Kind::File | Kind::Link => {
                    let sign = if kind == Kind::Link {
                        &icons::LINK
                    } else {
                        &icons::FILE_TEXT
                    };
                    let mut chip = card(row(), c)
                        .key(key.clone())
                        .h(32.)
                        .max_w(available.min(280.))
                        .min_w(0.)
                        .shrink()
                        .gap(S8)
                        .center_y()
                        .radius(8.)
                        .px(S10)
                        .child(icon(sign, 14., c.ink_3))
                        .child(
                            text(name.to_owned())
                                .font(weight(SMALL, MEDIUM))
                                .color(c.ink)
                                .min_w(0.)
                                .truncate()
                                .shrink(),
                        );
                    if kind == Kind::File
                        && let Some(note) = &item.note
                    {
                        chip = chip.child(text(note.clone()).font(MICRO).color(c.ink_3).nowrap());
                    }
                    chip
                }
            };
            opens(tile, kind.open_label(name))
        }))
}

/* ---------------------------------------------------- how a run stands */

fn run_line_words<'a>(line: &'a Line, a: &Around<'a>) -> Cow<'a, str> {
    if line.countdown {
        Cow::Borrowed(
            // The words are a cell of their own. The chat around them is
            // read so that Rune doesn't record it, or every change of the
            // chat would build this row again.
            a.s.chat_countdown(a.key),
        )
    } else if let Some(models) = &line.models {
        // Read here, not when the chat is made: a name that arrives later
        // builds this row again and nothing else.
        Cow::Owned(alfonso_core::wire::model_names::fallback_note(
            models,
            &a.s.data.model_names,
        ))
    } else {
        Cow::Borrowed(&line.text)
    }
}

/// How the run stands or ended, in the app's own words, under the reply it
/// is about. What the runner or the provider said is not the app speaking:
/// folded to a link until asked for, then quoted apart.
fn run_line(line: &Line, a: &Around) -> El {
    let c = a.c;
    let (sign, sign_ink, ink): (&'static Icon, Color, Color) = match line.tone {
        LineTone::Failed => (&icons::CIRCLE_X, c.danger, c.ink),
        LineTone::Waiting => (&icons::CLOCK, c.warn, c.ink_2),
        LineTone::Stopped => (&icons::SQUARE, c.ink_3, c.ink_2),
        LineTone::Quiet => (&icons::INFO, c.ink_4, c.ink_3),
        LineTone::Model => (&icons::REFRESH_CCW, c.ink_4, c.ink_3),
    };
    let sign = line.icon.map_or(sign, picture);
    let sentence = |words: &str| {
        text(words.to_string())
            .font(SMALL.lh(18.))
            .color(ink)
            .wrap_anywhere()
    };
    let line_words = run_line_words(line, a);
    let mut words = col().grow(1.).min_w(0.).shrink().child(if line.countdown {
        sentence(line_words.as_ref()).label(line_words.as_ref())
    } else {
        sentence(line_words.as_ref())
    });
    if let Some(more) = &line.more {
        words = words.child(sentence(more));
    }
    // A name that changed with a countdown would be read out again and again.
    let about = if line.countdown { "" } else { &*line_words };
    let first = row()
        .gap(S8)
        .items_start()
        .child(el().pt(S2).child(icon(sign, 15., sign_ink)))
        .child(words)
        .children(
            line.actions
                .iter()
                .map(|label| button(label, None, c).label(spoken::about_text(label, about))),
        );
    let mut whole = col()
        .key(format!("line-{}", line.id))
        .w_full()
        .gap(S6)
        .px(S4)
        .child(first);
    if let Some(said) = &line.said {
        let open = said.open ^ a.said_toggles.contains(&line.id);
        let title = format!(
            "{} what {} said",
            if open { "Hide" } else { "Show" },
            said.from
        );
        let spoken = spoken::about_text(&title, about);
        let mut toggle = row()
            .key(format!("what-said-{}", line.id))
            .ml(23.)
            .gap(S2)
            .min_w(0.)
            .shrink()
            .center_y()
            .child(icon(
                if open {
                    &icons::CHEVRON_DOWN
                } else {
                    &icons::CHEVRON_RIGHT
                },
                14.,
                c.ink_4,
            ))
            .child(
                text(title.clone())
                    .font(SMALL)
                    .color(c.ink_3)
                    .wrap_anywhere(),
            );
        let own_chat = a.chat().is_some();
        if own_chat {
            let (chat, id) = (a.key.to_owned(), line.id.clone());
            let pane = a.pane;
            toggle = toggle
                .role("button")
                .label(spoken)
                .focusable(true)
                .on_press(move |s: &mut App, tx: &mut rune::Tx| {
                    s.edit_chat_reader(tx.window_key(), pane, &chat, |chat, parts| {
                        chat.toggle_said(&id, parts)
                    });
                });
        }
        whole = whole.child(if own_chat {
            a.ring(toggle, format!("what-said-{}", line.id))
        } else {
            toggle
        });
        if open {
            let mut from = said.from.clone();
            if let Some(first) = from.get_mut(0..1) {
                first.make_ascii_uppercase();
            }
            whole = whole.child(
                col()
                    .key(format!("said-quote-{}", line.id))
                    .ml(23.)
                    .gap(S4)
                    .pl(S10)
                    .border_sides([0., 0., 0., 2.], c.line_strong)
                    .border_layout()
                    .child(
                        text(format!("{from} said"))
                            .font(weight(MICRO, MEDIUM))
                            .color(c.ink_3)
                            .wrap_anywhere(),
                    )
                    .child(
                        text(said.text.clone())
                            .font(CODE_SMALL)
                            .color(c.ink_2)
                            .wrap_anywhere()
                            .selectable(!a.s.window().gate.looks_only()),
                    ),
            );
        }
    }
    whole
}

/// What is happening now, at the chat's end. When the chat hides individual
/// steps, it names the current work beside the speaker's picture.
fn now_line(now: &Now, a: &Around) -> El {
    let c = a.c;
    let line = match now {
        Now::Working => row()
            .key("now")
            .w_full()
            .h(super::rows::WORKING_LINE)
            .gap(S8)
            .center_y()
            .radius(6.)
            .px(S4)
            .child(spinner(a))
            .child(glowing(text("Working").font(NOW).color(c.ink).nowrap(), c))
            .child(
                text(String::clone(a.elapsed))
                    .font(figures(SMALL))
                    .color(c.ink_3)
                    .nowrap(),
            ),
        Now::Doing => {
            let whose = Party::Alfonso {
                name: a.name.to_string(),
                id: a.agent.map(|agent| agent.id.clone()),
            };
            row()
                .key("now")
                .w_full()
                .h(super::rows::DOING_LINE)
                .gap(S10)
                .center_y()
                .radius(6.)
                .px(S4)
                .child(creature(&whose, 24., a))
                .child(glowing(
                    text(format!("{}\u{2026}", a.doing.as_str()))
                        .font(NOW)
                        .color(c.ink)
                        .truncate()
                        .shrink(),
                    c,
                ))
        }
    };
    a.ring(line, "now".into())
}

/// The words of what the Alfonso is doing now.
const NOW: TextStyle = TextStyle::new(13., MEDIUM).lh(18.).tracking(-0.039);

/// How wide the light that sweeps the working words is, and how far it
/// travels: from just before the words to past the longest line the chat
/// draws.
const GLOW_BAND: f32 = 160.;
const GLOW_TRAVEL: f32 = 960.;

/// The sweep crosses in 2.25 s, then rests out of sight for 0.75 s. Under
/// Reduce Motion a repeating sequence holds its first pose, which is out of
/// sight before the words, so nothing lightens them.
static GLOW_SWEEP: [Beat; 3] = [
    Beat::new(0.).easing(Easing::LINEAR),
    Beat::new(2.25)
        .translate(GLOW_TRAVEL, 0.)
        .easing(Easing::LINEAR),
    Beat::new(3.)
        .translate(GLOW_TRAVEL, 0.)
        .easing(Easing::LINEAR),
];

/// Working words with a soft light sweeping across them every 3 seconds.
/// The light is a band of the chat's own ground colour sliding over the
/// words and clipped to them, so only the letters it crosses lighten. The
/// renderer moves it on its own clock: the chat isn't built again for it.
fn glowing(words: El, c: &Tones) -> El {
    let ground = c.surface;
    row()
        .min_w(0.)
        .shrink()
        .clip_rounded(0.)
        .child(words)
        .child(
            el().pin(Some(-GLOW_BAND), Some(0.), None, Some(0.))
                .w(GLOW_BAND)
                .linear_gradient(
                    std::f32::consts::FRAC_PI_2,
                    [
                        (0., ground.alpha(0.)),
                        (0.5, ground.alpha(0.75)),
                        (1., ground.alpha(0.)),
                    ],
                )
                .sequence(Sequence::new(&GLOW_SWEEP).repeating())
                .a11y_hidden(),
        )
}

/* ------------------------------------------------------------ words */

/// The small line over a message that says what it is about.
fn about_line(about: &About, a: &Around) -> El {
    let c = a.c;
    let mut line = row().max_w(a.width * 0.78).gap(S4).center_y().px(S8);
    if about.asked {
        line = line.child(icon(&icons::ARROW_RIGHT, 12., c.ink_3));
    }
    line.child(
        text(about.label.clone())
            .font(MICRO)
            .color(c.ink_3)
            .truncate()
            .shrink(),
    )
}

/// The words one side quoted from the other, over its own.
fn quote(words: &str, rule: Color, ink: Color) -> El {
    // A column gives its child its own width, so the words wrap inside
    // the message they are quoted in. A quoted path or address has no space
    // to break at, so it breaks inside the word when it is wider than that.
    col()
        .pl(S10)
        .min_w(0.)
        .border_sides([0., 0., 0., 2.], rule)
        .border_layout()
        .child(
            text(words.to_string())
                .font(SMALL)
                .color(ink)
                .wrap_anywhere()
                .min_w(0.)
                .max_lines(2),
        )
}

/// One stretch of a person's message: their own words, or a passage they
/// quoted from the agent whose chat this is.
#[derive(Debug, PartialEq)]
enum Passage {
    Words(String),
    Quote(String),
}

/// A person's message in the order they wrote it. A message can answer
/// several passages in turn, each quoted over its answer (every quoted
/// line starts with ">"); drawn as one text, all but a leading quote
/// showed their ">" marks. A quote is one line of words, as the message's
/// first quote is; a quoted list item loses its marker. The person's own
/// words keep their line breaks, with no more than one empty line between
/// paragraphs.
fn passages(written: &str) -> Vec<Passage> {
    let mut passages: Vec<Passage> = Vec::new();
    let mut quoted: Vec<&str> = Vec::new();
    let mut own: Vec<&str> = Vec::new();
    fn close(passages: &mut Vec<Passage>, quoted: &mut Vec<&str>, own: &mut Vec<&str>) {
        if !quoted.is_empty() {
            let words = quoted.join(" ");
            let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
            let words = words
                .strip_prefix("- ")
                .or_else(|| words.strip_prefix("* "))
                .unwrap_or(&words)
                .to_string();
            if !words.is_empty() {
                passages.push(Passage::Quote(words));
            }
            quoted.clear();
        }
        if !own.is_empty() {
            let mut lines: Vec<&str> = Vec::new();
            for line in own.drain(..) {
                let empty = line.trim().is_empty();
                if empty && lines.last().is_none_or(|last| last.trim().is_empty()) {
                    continue;
                }
                lines.push(line);
            }
            while lines.last().is_some_and(|last| last.trim().is_empty()) {
                lines.pop();
            }
            if !lines.is_empty() {
                passages.push(Passage::Words(lines.join("\n")));
            }
        }
    }
    for line in written.lines() {
        if let Some(rest) = line.strip_prefix('>') {
            if !own.is_empty() {
                close(&mut passages, &mut quoted, &mut own);
            }
            quoted.push(rest);
        } else {
            if !quoted.is_empty() {
                close(&mut passages, &mut quoted, &mut own);
            }
            own.push(line);
        }
    }
    close(&mut passages, &mut quoted, &mut own);
    passages
}

/// The person's message, and under it how its sending stands while that is
/// anything but delivered. A message not yet in the chat floats a little
/// over the page; it settles when the chat takes it.
fn user_message(user: &User, a: &Around, show_standing: bool) -> El {
    let c = a.c;
    let mut whole = col()
        .key(format!("user-{}", user.id))
        .w_full()
        .items_end()
        .gap(S4);
    if let Some(about) = &user.about {
        whole = whole.child(about_line(about, a));
    }
    whole = whole.children(super::files::message_files(
        a,
        &user.id,
        &user.files,
        a.width * 0.84,
    ));
    if user.photos > 0 {
        whole = whole.child(row().gap(S6).children((0..user.photos.min(4)).map(|_| {
            row()
                .size(84., 56.)
                .center()
                .radius(12.)
                .fill(c.hover)
                .child(icon(&icons::IMAGE, 16., c.ink_4))
        })));
    }
    let floats = user.sending.as_ref().is_some_and(|sending| {
        matches!(
            sending.kind,
            SendingKind::Floating | SendingKind::Unconfirmed
        )
    });
    let mut bubble = own_bubble(a.width).fill(if floats { c.surface } else { c.bubble });
    if !floats {
        bubble = lifted(bubble, c);
    }
    if floats {
        // The raised edge is out of flow: the same words must use the
        // same width before and after the stored message replaces them.
        bubble = bubble.shadow(4., 10., c.shadow.alpha(0.08)).child(
            el().pin(Some(0.), Some(0.), Some(0.), Some(0.))
                .radius(18.)
                .border(1., c.ink.alpha(0.07))
                .border_layout(),
        );
    }
    // A quote's rule is in the colour of the agent quoted (`a.agent`, whose
    // chat this is), as that agent's name and creature are: the person sees
    // whose words they answered.
    let rule = match a.agent {
        Some(agent) => crate::ui::accent(Some(agent), &a.s.palette).color(),
        None => c.ink_4,
    };
    if let Some(words) = &user.quote {
        bubble = bubble.child(quote(words, rule, c.ink_2));
    }
    if !user.text.is_empty() || user.quote.is_some() || user.files.is_empty() {
        let mut passages = passages(&user.text);
        if !matches!(passages.last(), Some(Passage::Words(_))) {
            // The line that says how the send stands is spoken with the
            // person's last words; a message that ends in a quote, or is
            // empty, still needs a place for it.
            passages.push(Passage::Words(String::new()));
        }
        let last = passages.len() - 1;
        for (at, passage) in passages.into_iter().enumerate() {
            bubble = bubble.child(match passage {
                Passage::Quote(words) => quote(&words, rule, c.ink_2),
                Passage::Words(written) => {
                    // A pasted path or address can be one word wider than
                    // the bubble. It breaks inside the word then; ordinary
                    // words still break only at spaces.
                    let mut words = text(written.clone())
                        .key(format!("message-words-{at}"))
                        .font(BODY)
                        .color(c.ink)
                        .wrap_anywhere()
                        .min_w(0.)
                        .selectable(true);
                    if let Some(sending) = user.sending.as_ref().filter(|_| at == last) {
                        words = words.label(if written.is_empty() {
                            sending.text.clone()
                        } else {
                            format!("{written} {}", sending.text)
                        });
                    }
                    words
                }
            });
        }
        whole = whole.child(a.ring(bubble, format!("user-{}", user.id)));
    } else if let Some(sending) = &user.sending {
        // A message carrying only files has no text bubble to label.
        whole = whole.role("group").label(sending.text.clone());
    }
    if let Some(Sending {
        kind,
        text: says,
        reason,
        actions,
        press,
        tip,
    }) = &user.sending
    {
        // A window that may not write says how the message stands, and offers
        // nothing.
        let shut = matches!(a.chat(), Some(ChatRef::Quick(_))) && a.sender().is_none();
        let actions: &[Action] = if shut { &[] } else { actions };
        let ink = match kind {
            SendingKind::Floating | SendingKind::Unsent => c.ink_3,
            SendingKind::Unconfirmed | SendingKind::TemporaryRefusal => c.warn_ink,
            SendingKind::Failed => c.danger,
        };
        if show_standing {
            let width = (a.width - 16.).max(0.);
            let measure = |words, font| rune::text::measure(words, &[], font, None).0;
            let words = text(says.clone())
                .key(format!("sent-state-{}", entry_of(&user.id)))
                .font(MICRO)
                .color(ink)
                .a11y_hidden();
            // Where the message offers Try now or Send again, the line
            // itself does it too, as the phone's mark does. The button
            // beside it is what the keyboard and a screen reader reach.
            let words = match (press, a.sender()) {
                (Some(does), Some(agent)) => {
                    let control = super::ring::status_id(&user.id, *does);
                    let wake_shown = a.s.person_sleeping(agent);
                    let shown = a.s.data.chat_at(agent);
                    let (agent, id, does) = (agent.to_owned(), user.id.clone(), *does);
                    let pane = a.pane;
                    words
                        .help(tip.clone().unwrap_or_default())
                        .cursor(rune::Cursor::Pointer)
                        .on_press(move |s: &mut App, tx: &mut rune::Tx| {
                            s.sent_act(pane, &agent, &id, (does, wake_shown, &shown), &control, tx)
                        })
                }
                _ => words,
            };
            let choices = actions.iter().map(|action| choice(action, user, a));
            let needed = measure(says.as_str(), MICRO)
                + actions
                    .iter()
                    .map(|action| 8. + measure(action.label.as_str(), weight(MICRO, MEDIUM)))
                    .sum::<f32>();
            // On a narrow chat, keep the three refusal choices together on
            // their own line, even when they could just fit beside the status.
            let separate = a.narrow
                && actions
                    .iter()
                    .any(|choice| choice.does == Some(Does::CallDoctor));
            whole = whole.child(if !separate && needed <= width {
                let status = row()
                    .gap(S8)
                    .center_y()
                    .px(S8)
                    .child(words)
                    .children(choices);
                if actions.is_empty() && reason.is_none() {
                    // The one-line status fits in the gap below the message.
                    status.h(14.).pin(None, None, Some(0.), Some(-18.))
                } else {
                    status
                }
            } else {
                // Keep the words together for the screen reader. Buttons
                // take a row of their own when the full line will not fit.
                col()
                    .max_w(a.width)
                    .px(S8)
                    .gap(S4)
                    .items_end()
                    .child(
                        words
                            .max_w(width)
                            .min_w(0.)
                            .wrap_anywhere()
                            .align(rune::Align::End),
                    )
                    .child(
                        row()
                            .max_w(width)
                            .min_w(0.)
                            .gap(S8)
                            .center_y()
                            .flex_wrap()
                            .justify_end()
                            .children(choices),
                    )
            });
        }
        if let Some(why) = reason {
            whole = whole.child(
                text(why.clone())
                    .key(format!("sent-reason-{}", entry_of(&user.id)))
                    .font(MICRO)
                    .color(c.ink_2)
                    .max_w(a.width)
                    .min_w(0.)
                    .wrap_anywhere()
                    .align(rune::Align::End)
                    .px(S8),
            );
        }
    }
    if SAYS_CHANGED_BY {
        whole = whole.children(changed_by(user, a));
    }
    if user.text.is_empty() && user.quote.is_none() && !user.files.is_empty() {
        a.ring(whole, format!("user-{}", user.id))
    } else {
        whole
    }
}

/// Whether a message says that modules changed it. Off until its look is
/// approved, but for tests.
const SAYS_CHANGED_BY: bool = cfg!(test);

/// Which modules changed the message, under it at the right.
fn changed_by(user: &User, a: &Around) -> Option<El> {
    let name = |id: &String| {
        let own = alfonso_core::module_names::plain(id);
        own.or_else(|| a.s.data.module_names.display_name(id))
            .map_or_else(|| alfonso_core::module_names::made_of_id(id), str::to_owned)
    };
    let names: Vec<_> = user.changed_by.iter().map(name).collect();
    let says = alfonso_core::panes::words::changed_by(&names)?;
    Some(
        text(says)
            .key(format!("changed-by-{}", entry_of(&user.id)))
            .font(MICRO)
            .color(a.c.ink_3)
            .max_w(a.width)
            .min_w(0.)
            .wrap_anywhere()
            .align(rune::Align::End)
            .px(S8),
    )
}

/// One of the choices under a message that is not delivered. A press calls
/// `App::sent_act`, which does what the choice says. The choices that send
/// something pass the input gate there first.
fn choice(action: &Action, user: &User, a: &Around) -> El {
    // A message that carries only files goes by the first one's name.
    let words = match user.files.first() {
        Some(file) if user.text.is_empty() => &file.name,
        _ => &user.text,
    };
    let label = text(action.label.clone())
        .font(weight(MICRO, MEDIUM))
        .color(if action.does.is_some() {
            a.c.link_ink
        } else {
            a.c.ink
        })
        .wrap_anywhere()
        .min_w(0.)
        .shrink();
    let (Some(does), Some(agent)) = (action.does, a.sender()) else {
        return label;
    };
    let control = super::ring::status_id(&user.id, does);
    let wake_shown = a.s.person_sleeping(agent);
    let shown = a.s.data.chat_at(agent);
    let (agent, id, pressed) = (agent.to_owned(), user.id.clone(), control.clone());
    let pane = a.pane;
    a.ring(
        row()
            .key(control.clone())
            .role("button")
            .label(spoken::about_text(&action.label, words))
            .focusable(true)
            .min_w(0.)
            .shrink()
            .radius(4.)
            .child(label)
            .on_press(move |s: &mut App, tx: &mut rune::Tx| {
                s.sent_act(pane, &agent, &id, (does, wake_shown, &shown), &pressed, tx)
            }),
        control,
    )
}

/// What the speaker says to the person, as words on the page or in a
/// bubble. A bubble takes the whole column whatever it holds: bubbles that
/// were as wide as their longest line made a chat's left edge of replies
/// ragged, one width for a table and another for each short answer.
/// The shadow under a message bubble, yours and a reply's alike: down 1 pt,
/// spread 1 pt, ink at 7 %. The pale grounds read as flat without it; a sharp
/// small shadow lifts them without a halo. A message on its way keeps its own
/// raised look instead.
const BUBBLE_SHADOW: (f32, f32, f32) = (1., 1., 0.07);

fn lifted(bubble: El, c: &Tones) -> El {
    bubble.shadow(
        BUBBLE_SHADOW.0,
        BUBBLE_SHADOW.1,
        c.shadow.alpha(BUBBLE_SHADOW.2),
    )
}

/// The bubble of the person's words in a column `width` wide, without its
/// ground.
fn own_bubble(width: f32) -> El {
    col()
        .key("message-bubble")
        .max_w(width * 0.78)
        .gap(S6)
        .radius(18.)
        .px(14.)
        .py(S8)
}

/// The room beside a reply's words in its bubble.
const REPLY_INSET: f32 = 15.;

/// The bubble of a reply. Its ground is the speaker's own colour, very pale,
/// and it has no outline, as the person's bubble has none: the two sides of a
/// chat are two grounds, and each chat is in the colour of its agent.
fn reply_bubble(agent: Option<&Agent>, inset: f32, s: &App) -> El {
    let p = &s.palette;
    col()
        .key("message-bubble")
        .w_full()
        .gap(S6)
        .radius(18.)
        .fill(p.reply_bubble(crate::ui::accent(agent, p)))
        .px(inset)
        .py(9.)
}

fn said_message(said: &Said, bubbles: bool, a: &Around) -> El {
    let c = a.c;
    let inset = if bubbles { REPLY_INSET } else { S4 };
    let words = reply::draw(said, a, BODY.lh(20.), a.width - 2. * inset).key("words");
    let quoted = said
        .quote
        .as_ref()
        .map(|words| quote(words, c.line_strong, c.ink_3));
    let mut whole = col().key(format!("said-{}", said.id)).w_full();
    if a.run_lead.is_some() {
        whole = whole.role("group").label(a.name);
    }
    let about = said.about.as_ref().map(|about| about_line(about, a));
    if !bubbles {
        return a.ring(
            whole
                .gap(S6)
                .px(inset)
                .children(about)
                .children(quoted)
                .child(words),
            format!("said-{}", said.id),
        );
    }
    let bubble = lifted(reply_bubble(a.agent, inset, a.s), c)
        .children(quoted)
        .child(words);
    whole
        .items_start()
        .gap(S4)
        .children(about)
        .child(a.ring(bubble, format!("said-{}", said.id)))
}

/// What the Alfonso wrote between two calls: a line to the person about
/// what it is doing. These are its own words, so they take the type and
/// the ink of its answers, and they must not read as its thinking, which is
/// small and grey. They stand on the page with no bubble, which the turn's
/// answer keeps. One line when the settings keep them short.
///
/// A model writes these words as Markdown too. Shown whole they are drawn
/// as Markdown, so a list or bold words do not show their marks; kept to
/// one line they are the first line's words without them.
fn commentary(words: &str, a: &Around) -> El {
    let body = if a.view.kind(Kind::Commentary).collapse {
        text(plain_line(words))
            .font(BODY.lh(20.))
            .color(a.c.ink)
            .truncate()
    } else {
        let chat = a.key.to_owned();
        let style = crate::ui::markdown_fonts(crate::ui::markdown_style(a.s), BODY.lh(20.));
        let markdown = Markdown::new(words.to_string())
            .html_as_text(true)
            .input_transform(crate::ui::links::shown_code())
            .style(style)
            .selectable(true);
        let open = move |s: &mut App, href: &str, tx: &mut rune::Tx| {
            let origin = super::origin::of_chat(s, &chat, tx);
            crate::panes::document::open_link(s, href, origin, None, tx)
        };
        crate::ui::links::linked(a.s, markdown, words, None, open)
            .build(&a.s.kit)
            .w_full()
    };
    col().w_full().px(S4).child(body)
}

/// The first line of Markdown `words` that has any, as plain words: without
/// the marks of a heading, a list item or a quote at its start, and without
/// the marks of bold, italic and code inside it.
fn plain_line(words: &str) -> String {
    let line = words
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or_default();
    // A mark at the start counts only with a space after it: "-5 degrees"
    // and "#42" are words.
    let headed = line.trim_start_matches('#');
    let line = match headed.strip_prefix(' ') {
        Some(title) if headed.len() < line.len() => title,
        _ => ["- ", "* ", "> "]
            .iter()
            .find_map(|mark| line.strip_prefix(mark))
            .unwrap_or(line),
    };
    line.trim_start()
        .replace("**", "")
        .replace("__", "")
        .replace('`', "")
}

/// Every line of Markdown `words` that has any, as plain words
/// ([`plain_line`]), one to a line.
fn plain_lines(words: &str) -> String {
    words
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(plain_line)
        .collect::<Vec<_>>()
        .join("\n")
}

/* -------------------------------------------------------- stretches */

/// A stretch's line: what it did, by kind. A press opens the stretch under
/// it, and a second press shuts it.
fn stretch_line(key: &str, summary: &Summary, open: bool, a: &Around) -> El {
    let c = a.c;
    let words = summary.phrases.join(", ");
    let (chat, pressed) = (a.key.to_string(), key.to_string());
    let pane = a.pane;
    let mut line = row()
        .key(key.to_string())
        .role("button")
        .label(words.clone())
        .w_full()
        .h(CONTROL_SMALL)
        .gap(S6)
        .center_y()
        .radius(6.)
        .px(S4)
        .hover(c.hover)
        .on_press(move |s: &mut App, tx: &mut rune::Tx| {
            s.chat_toggle_stretch(tx.window_key(), pane, &chat, &pressed)
        })
        .child(text(words).font(SMALL).color(c.ink_3).truncate().shrink());
    if summary.failed > 0 {
        line = line.child(
            text(format!("\u{b7} {} failed", summary.failed))
                .font(SMALL)
                .color(c.danger)
                .nowrap(),
        );
    }
    line = line
        .child(icon(
            if open {
                &icons::CHEVRON_DOWN
            } else {
                &icons::CHEVRON_RIGHT
            },
            14.,
            c.ink_4,
        ))
        .child(el().min_w(8.).grow(1.));
    // A stretch long enough to hold several turns says from when to when,
    // each with its day when that isn't today: the chat has no day lines.
    let when = match summary.long {
        Some((first, last)) => {
            let (now, zone) = (a.s.fleet_model().now, a.s.zone());
            Some(format!(
                "{} \u{2013} {}",
                written_at(first, now, zone),
                written_at(last, now, zone)
            ))
        }
        None if a.view.time && !summary.took.is_empty() => Some(summary.took.clone()),
        None => None,
    };
    if let Some(when) = when {
        line = line.child(text(when).font(figures(MICRO)).color(c.ink_3).nowrap());
    }
    if a.view.tokens
        && let Some(count) = summary.tokens
    {
        line = line.child(
            row().w(74.).justify_end().child(
                text(token_words(count))
                    .font(figures(MICRO))
                    .color(c.ink_3)
                    .nowrap(),
            ),
        );
    }
    a.ring(line, key.into())
}

#[cfg(test)]
mod plain_line_tests {
    use super::plain_line;

    #[test]
    fn one_line_of_markdown_reads_as_its_words() {
        assert_eq!(
            plain_line("**Back and forward**\n- more"),
            "Back and forward"
        );
        assert_eq!(
            plain_line("\n\n- **What I baked:** the `rye` loaf"),
            "What I baked: the rye loaf"
        );
        assert_eq!(
            plain_line("## Cakes and the counter"),
            "Cakes and the counter"
        );
        assert_eq!(plain_line("> quoted words"), "quoted words");
        // Marks only at the start and only with a space after them.
        assert_eq!(plain_line("-5 degrees - or less"), "-5 degrees - or less");
        assert_eq!(plain_line("#42 is fixed"), "#42 is fixed");
        assert_eq!(plain_line(""), "");
    }

    // A model's reasoning summary is a bold title for each step with an
    // empty line between them; kept short it showed "**" around each and
    // spent a line on every gap.
    #[test]
    fn a_summary_of_titles_is_its_titles_one_to_a_line() {
        assert_eq!(
            super::plain_lines(
                "**Checking pickup day handling**\n\n**Reviewing cake photo loading**\n\n\n**Checking basket page sums**\n"
            ),
            "Checking pickup day handling\nReviewing cake photo loading\nChecking basket page sums"
        );
        assert_eq!(super::plain_lines("one\n- two"), "one\ntwo");
        assert_eq!(super::plain_lines(" \n"), "");
    }
}

#[cfg(test)]
mod passage_tests {
    use super::{Passage, passages};

    fn words(text: &str) -> Passage {
        Passage::Words(text.into())
    }

    fn quote(text: &str) -> Passage {
        Passage::Quote(text.into())
    }

    #[test]
    fn every_quote_in_a_message_is_a_quote_and_not_its_marked_lines() {
        let written = "Nothing, if a cake is sold out.\n\n\n\n> - Where the walk ends. You were\n> still drawing it.\n\nRye or oat is fine.\n\n\n> - Photos hidden after the walk.\n\nYes, leave it like that.";
        assert_eq!(
            passages(written),
            [
                words("Nothing, if a cake is sold out."),
                quote("Where the walk ends. You were still drawing it."),
                words("Rye or oat is fine."),
                quote("Photos hidden after the walk."),
                words("Yes, leave it like that."),
            ]
        );
    }

    #[test]
    fn the_persons_own_lines_keep_their_breaks_and_one_empty_line_at_most() {
        assert_eq!(
            passages("one\ntwo\n\n\n\nthree\n"),
            [words("one\ntwo\n\nthree")]
        );
        assert_eq!(passages(""), []);
        assert_eq!(passages(">\n> \n"), []);
        assert_eq!(passages("> quoted alone"), [quote("quoted alone")]);
    }
}
