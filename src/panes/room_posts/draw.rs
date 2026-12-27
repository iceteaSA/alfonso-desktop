//! The picked room's header, post cards and resting controls.

use alfonso_core::panes::room::{
    self as rules, Chrome, Footer, Post, Quote, ReactionMark, Row, VerifiedQuote, Who,
    posting::{self, Kept},
};
use alfonso_core::panes::rooms;
use alfonso_core::spoken;
use alfonso_core::wire::outbox::Tone;
use alfonso_core::wire::rooms::{PendingSend, Room};
use rune::{
    Align, Color, Cursor, El, Icon, Key, LinkPaint, Mods, Side, Span, TextStyle, Tx, col, el, row,
    text,
};
use rune_kit::TextArea;
use rune_kit::markdown::Markdown;

use super::{RowsLook, actions, send, shared};
use crate::composer_mentions::{self as mentions, BoxAt};
use crate::icons;
use crate::palette::Palette;
use crate::panes::{GUTTER, HEAD, LINE_HEIGHT, STRIP_GAP};
use crate::state::{App, InWindow};
use crate::ui::scale::{self, S2, S4, S6, S8, S10, S12, S16};
use crate::ui::{BOLD, MEDIUM, REGULAR, SEMIBOLD, accent, avatar, icon};

const FACE: f32 = 28.;
const COMPOSER: f32 = 42.;
const CONTROL: f32 = 30.;
/// The space between the message box's border and the buttons inside it.
const INSET: f32 = 5.;
/// Outer vertical padding for a single-line composer. The field already
/// includes its line height and internal padding.
const TEXT_Y: f32 = (COMPOSER - 2. - 17.5 - 16.) / 2.;
/// A kept post's or agreement's padding over and under it, and the gap
/// between its words and its status.
const CARD_Y: f32 = 10.;
const CARD_GAP: f32 = 10.;
/// The name the input gate's log gives a press of Return in the message
/// box, which it writes when it lets the press do nothing.
const MESSAGE_BOX: &str = "room message box";

// Lucide glyphs (ISC, Lucide Contributors), used only by the room.
static THUMBS_UP: Icon = Icon {
    name: "thumbs-up",
    view: 24.,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M7 10v12"/><path d="M15 5.88 14 10h5.83a2 2 0 0 1 1.92 2.56l-2.33 8A2 2 0 0 1 17.5 22H4a2 2 0 0 1-2-2v-8a2 2 0 0 1 2-2h2.76a2 2 0 0 0 1.79-1.11L12 2a3.13 3.13 0 0 1 3 3.88Z"/></g>"#,
};
static THUMBS_DOWN: Icon = Icon {
    name: "thumbs-down",
    view: 24.,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M17 14V2"/><path d="M9 18.12 10 14H4.17a2 2 0 0 1-1.92-2.56l2.33-8A2 2 0 0 1 6.5 2H20a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2h-2.76a2 2 0 0 0-1.79 1.11L12 22a3.13 3.13 0 0 1-3-3.88Z"/></g>"#,
};
static MINUS: Icon = Icon {
    name: "minus",
    view: 24.,
    body: r#"<path fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" d="M5 12h14"/>"#,
};
static UNDO: Icon = Icon {
    name: "undo-2",
    view: 24.,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M9 14 4 9l5-5"/><path d="M4 9h10.5a5.5 5.5 0 0 1 0 11H11"/></g>"#,
};

fn words(value: impl Into<String>, size: f32, weight: f32, colour: Color) -> El {
    text(value.into())
        .font(TextStyle::new(size, weight).lh(size * LINE_HEIGHT))
        .color(colour)
}

/// The newest post number the room has served to this app, or zero before
/// its first read.
fn served(s: &App, room: &str) -> u64 {
    s.data
        .room_feed(room)
        .read
        .as_ref()
        .and_then(|read| read.as_ref().ok())
        .map_or(0, |read| read.served)
}

fn control(key: impl Into<String>, name: &str) -> El {
    row()
        .key(key.into())
        .role("button")
        .label(name)
        .focusable(false)
        .cursor(Cursor::Pointer)
}

pub(super) fn header(s: &InWindow, pane: u64, room: &Room, chrome: &Chrome<'_>) -> El {
    let window = s.id();
    let p = &s.palette;
    let (wash, tint) = p.room_tint(rooms::hue(&room.id));
    let tint = tint.color();
    let badge = row()
        .size(16., 16.)
        .radius(8.)
        .center()
        .fill(wash.color())
        .border(1., p.room_badge_rule(tint))
        .border_layout()
        .child(if chrome.meeting {
            icon(&icons::USER, 16. * 0.42, tint)
        } else {
            words("#", 16. * 0.48, BOLD, tint).nowrap()
        });
    row()
        .key("room-header")
        .w_full()
        .h(HEAD)
        .center_y()
        .gap(S8)
        .px(GUTTER)
        .child(badge)
        .child(
            words(chrome.title, 12.5, SEMIBOLD, p.ink)
                .grow(1.)
                .shrink()
                .min_w(0.)
                .truncate(),
        )
        .child(words(chrome.detail.clone(), 11., REGULAR, p.ink_3).nowrap())
        .children(chrome.menu.then(|| {
            let room = room.clone();
            let anchor = actions::anchor(pane);
            let open = s
                .windows
                .get(window)
                .menu
                .as_ref()
                .is_some_and(|menu| menu.anchored_to(&anchor));
            crate::menu::trigger(control(anchor, rules::ROOM_ACTIONS.0), open)
                .size(22., 22.)
                .center()
                .radius(5.)
                .focusable(true)
                .press_on_return()
                .fill(if open { p.sheet_3 } else { Color::TRANSPARENT })
                .hover(p.sheet_3)
                .help(rules::ROOM_ACTIONS.1)
                .child(icon(&icons::ELLIPSIS, 12., p.ink))
                .on_press(move |s: &mut App| actions::open(s, window, pane, &room, false))
        }))
}

/// What sits under the room's history: what the person sent that the posts
/// don't show, how their last join went, and the message box, or why they
/// can't post with Join where the room offers it.
pub(super) fn footer(s: &InWindow, pane: u64, room: &Room, footer: Footer, urgent: bool) -> El {
    let p = &s.palette;
    let feed = s.data.room_feed(&room.id);
    // A post on its way draws in the room as the person's own post. An
    // agreement on its way, and a post to a room whose posts couldn't be
    // read, sit here instead.
    let local = s.data.room_writes.pending(&room.id);
    let kept = posting::kept_above(feed, local, &room.id).map(|pending| kept_row(s, pane, pending));
    // How the person's last join, leave or adjournment went.
    let acted = feed.acted.clone().map(|line| {
        words(line, 11.5, REGULAR, p.ink_3)
            .wrap()
            .w_full()
            .px(GUTTER)
            .pt(S6)
    });
    let deliveries = rules::shared::membership_deliveries(
        feed,
        local,
        &room.id,
        room.mode == "meeting",
        &s.data.room_dismissals,
    );
    let notices = deliveries.into_iter().map(|status| {
        shared::delivery(s, pane, "room-write", status, None, rules::shared::DISMISS).px(GUTTER)
    });
    let below = if shared::blocked(s, room) {
        el()
    } else {
        match footer {
            Footer::Composer { placeholder } => composer(s, pane, room, placeholder, urgent),
            Footer::Closed { message, join } => {
                // Join holds the room as drawn. A click is released on the
                // handler drawn by then at the same place in the tree, so
                // the row is keyed by the room Join is drawn for: a press
                // held while the pane comes to show another room, or the
                // same room changed, reaches no Join at all.
                let drawn = join.then(|| s.window().panes.room_posts.drawn_join(pane, room));
                let closed = row().w_full();
                let closed = match &drawn {
                    Some(drawn) => closed.key(format!("room-join-row-{}", drawn.revision)),
                    None => closed,
                };
                closed
                    .px(GUTTER)
                    .py(S12)
                    .gap(S10)
                    .center_y()
                    .child(
                        words(message, 11.5, REGULAR, p.ink_3)
                            .grow(1.)
                            .min_w(0.)
                            .wrap(),
                    )
                    .children(drawn.map(|drawn| {
                        control("room-join", rules::JOIN)
                            .center()
                            .radius(8.)
                            .px(S10)
                            .py(3.)
                            .fill(p.main_fill)
                            .child(words(rules::JOIN, 11.5, SEMIBOLD, p.main_ink).nowrap())
                            .drawn_rect_into(&drawn.rect)
                            .on_press(move |s: &mut App, tx: &mut Tx| {
                                if drawn.painted() {
                                    send::join(s, pane, &drawn.action, "room-join", tx);
                                }
                            })
                    }))
            }
        }
    };
    col()
        .w_full()
        .children(kept)
        .children(acted)
        .children(notices)
        .child(below)
}

/// The message box under the room, with the lines over it when the
/// person's last post or agreement did not go through. Agreeing is done on
/// a post itself ([`post_bar`]), so the box offers no Agree of its own.
fn composer(s: &InWindow, pane: u64, room: &Room, placeholder: String, urgent: bool) -> El {
    let window = s.id();
    let p = &s.palette;
    let feed = s.data.room_feed(&room.id);
    let id = room.id.clone();
    let blank = rune::TextEdit::default();
    let paste_room = room.id.clone();
    let typed_room = room.id.clone();
    // What every window shows, and this window's own editors over it; until
    // the window's poll has made those, the shared words as editors made
    // from them would show them.
    let shared = s.panes.room_posts.drafts.draft(&room.id);
    let made;
    let own = match s.window().boxes.room(&room.id) {
        Some(editor) => {
            editor.drew();
            Some(&editor.draft)
        }
        None => {
            made = shared.map(send::Draft::from_saved);
            made.as_ref()
        }
    };
    let after = own.map_or(&blank, |draft| &draft.after);
    let message = shared
        .map(alfonso_core::drafts::Draft::message)
        .unwrap_or_default();
    let tray = own.filter(|draft| !draft.quotes.is_empty());
    let ready = !message.is_empty();
    let offered = posting::urgency(room, &message, &send::handles(s, &room.id));
    let at = BoxAt::Room {
        pane,
        room: room.id.clone(),
    };
    let names_open = mentions::is_open(s, s.id(), &at);
    // A voice message records in place of the box's words, and its
    // microphone stands beside Send.
    let spot = crate::voice::Spot {
        at: crate::voice::VoiceBox::Room {
            room: room.id.clone(),
        },
        alfonso: crate::voice::room_alfonso(&room.id),
        prefix: format!("room-{pane}"),
        field: send::words_key(pane, &room.id),
    };
    let voice_spot = spot.clone();
    // The box grows upward to half its pane before its words scroll. A room
    // shown in a dialog has no pane, and keeps the least.
    let grows_to =
        alfonso_core::panes::message_box::grows_to(crate::panes::room(pane).map(|size| size[1]));
    let area = TextArea::new(after)
        .plain()
        .auto_grow(1, grows_to)
        .width(None)
        .label(placeholder.clone())
        .placeholder(placeholder)
        .on_edit(move |s: &mut App| &mut send::editor(s, window, &id).after)
        .on_input_paste(move |s: &mut App, content, tx| {
            send::paste(s, pane, &paste_room, None, content, tx)
        })
        .on_focus_change(move |s: &mut App, focused, tx| {
            send::box_focus(s, pane, &typed_room, focused, tx);
        })
        // Return posts and Shift+Return starts a new line. Rune calls this
        // once for a Return that is held down, so a held key posts once.
        .on_submit(move |s: &mut App, tx| send::post_composed(s, pane, MESSAGE_BOX, tx))
        .on_key(move |s: &mut App, ev, tx| {
            // ⌘⇧M records a voice message where the box offers one.
            if crate::voice::start_chord(ev) && crate::voice::offered(s, &voice_spot) {
                if !tx.key_repeat() {
                    crate::voice::press(s, &voice_spot, tx);
                }
                return true;
            }
            // Tab belongs to the message box, not the panes, as in a chat. It
            // leaves the draft and the caret alone.
            if ev.key == Key::Tab && !ev.mods.cmd && !ev.mods.alt && !ev.mods.ctrl && !ev.mods.logo
            {
                return true;
            }
            // Esc hands the keyboard to the pane, so the room's keys work
            // again without the mouse. What is written stays in the box.
            if matches!(ev.key, Key::Escape) && ev.mods == Mods::default() {
                crate::ui::focus(tx, super::focus_key(pane));
                return true;
            }
            // The Urgent switch's key, which does nothing while the draft
            // doesn't offer the switch.
            if matches!(ev.key, Key::Command('u' | 'U')) && !ev.mods.shift {
                send::flip_urgent(s, tx.window_key(), pane);
                return true;
            }
            false
        });
    let field = mentions::chips(s, after, mentions::watch(area, at.clone())).build(&s.kit);
    let switch = offered.map(|addressing| {
        let id = room.id.clone();
        let switch = posting::urgent_switch(urgent, addressing);
        let ink = if urgent { p.ink } else { p.ink_3 };
        let mut control = control("room-urgent", switch.label)
            .role("switch")
            .preserve_focus_on_press(names_open)
            .h(CONTROL)
            .px(S10)
            .gap(5.)
            .center_y()
            .radius(CONTROL / 2.)
            .fill(if urgent { p.picked_wash } else { p.sheet })
            .help(switch.tip)
            .child(icon(
                &icons::BELL,
                13.,
                if urgent { p.picked_mark } else { ink },
            ))
            .child(words(switch.text, 12.5, MEDIUM, ink).nowrap())
            // The switch sits inside the message box, and the keyboard
            // stays there for the post the switch changes.
            .on_press(move |s: &mut App, tx: &mut Tx| {
                send::flip_urgent(s, window, pane);
                crate::ui::focus(tx, send::words_key(pane, &id));
            });
        if !urgent {
            control = control.hover(p.sheet_3);
        }
        control
    });
    let send_button = control("room-send", rules::SEND.0)
        .preserve_focus_on_press(names_open)
        .size(CONTROL, CONTROL)
        .center()
        .radius(CONTROL / 2.)
        .fill(if ready { p.main_fill } else { p.rule_2 })
        .help(rules::SEND.1)
        .child(icon(
            &icons::ARROW_UP,
            16.,
            if ready { p.sheet } else { p.ink_4.alpha(0.55) },
        ))
        .on_press(move |s: &mut App, tx: &mut Tx| send::post_composed(s, pane, "room-send", tx));
    let id = room.id.clone();
    let card = row()
        .key(super::box_key(pane))
        .grow(1.)
        .shrink()
        .min_w(0.)
        .min_h(COMPOSER)
        .items_end()
        .gap(S6)
        .radius(if tray.is_some() { 14. } else { COMPOSER / 2. })
        .fill(p.sheet)
        .border(1., p.rule)
        .border_layout()
        // A ring shows round the box only when the keyboard brought focus
        // into it, as round every other field; a click shows only the caret.
        .focus_visible_within_ring(2., 0., p.control_ring)
        .shadow(1., 3., p.shadow.alpha(0.05))
        .px(INSET)
        .py(TEXT_Y)
        .on_key_preview(move |s: &mut App, ev, tx| send::quote_key(s, pane, &id, ev, tx))
        .child(
            col()
                .grow(1.)
                .shrink()
                .min_w(0.)
                .children(tray.map(|draft| quote_tray(s, pane, &room.id, draft)))
                .child(match crate::voice::strip(s, &spot) {
                    Some(strip) => strip,
                    None => mentions::field(el().w_full(), at).child(field),
                }),
        )
        .children(switch.map(|switch| el().pb(INSET - TEXT_Y).child(switch)))
        .children(
            crate::voice::microphone(s, &spot, CONTROL)
                .map(|microphone| el().pb(INSET - TEXT_Y).child(microphone)),
        )
        .child(el().pb(INSET - TEXT_Y).child(send_button));
    let failures = posting::not_agreed(feed).into_iter().map(|line| {
        let ink = p.write_failure(&line);
        words(line, 11.5, REGULAR, ink).wrap().w_full()
    });
    col()
        .key("room-composer")
        .w_full()
        .px(GUTTER)
        .pt(S6)
        .pb(S12)
        .gap(S6)
        .children(failures)
        .children(feed.hub_state().map(|state| shared::hub_notice(s, state)))
        .child(row().w_full().items_end().child(card))
}

fn quote_tray(s: &InWindow, pane: u64, room: &str, draft: &send::Draft) -> El {
    let window = s.id();
    let focus_room = room.to_owned();
    let remove_room = room.to_owned();
    send::quote_keys(pane, room).tray(
        s,
        draft,
        s.palette.rule_2,
        |index, area| {
            let edit_room = room.to_owned();
            let keep_room = room.to_owned();
            let paste_room = room.to_owned();
            let typed_room = room.to_owned();
            area.on_edit(move |s: &mut App| send::before(s, window, &edit_room, index))
                .on_input_paste(move |s: &mut App, content, tx| {
                    send::paste(s, pane, &paste_room, Some(index), content, tx)
                })
                .on_change(move |s: &mut App, tx| send::keep_draft(s, tx.window_key(), &keep_room))
                .on_focus_change(move |s: &mut App, focused, tx| {
                    send::box_focus(s, pane, &typed_room, focused, tx);
                })
                .on_submit(move |s: &mut App, tx| send::post_composed(s, pane, MESSAGE_BOX, tx))
                .on_key(move |_: &mut App, ev, tx| {
                    if ev.key == Key::Escape && ev.mods == Mods::default() {
                        crate::ui::focus(tx, super::focus_key(pane));
                        return true;
                    }
                    false
                })
        },
        move |s, focused| send::first_focus(s, window, &focus_room, pane, focused),
        move |s, index, tx| send::unquote(s, pane, &remove_room, index, tx),
    )
}

/// How far a kept send got: the mark of a post that didn't go straight
/// through, or else how far it got, with Try again and Discard when an
/// agreement may not have arrived. Trying again speaks for the person;
/// discarding only stops showing the request.
fn kept_status(s: &App, pane: u64, pending: &PendingSend) -> El {
    match posting::post_mark(pending) {
        Some(mark) => mark_control(s, pane, pending, mark),
        None => sending_status(&s.palette, pane, pending),
    }
}

/// The mark where the time of the person's post goes once it didn't go
/// straight through. A press tries a waiting post now, or opens the post's
/// menu, which a secondary press, or the menu key, opens too.
fn mark_control(s: &App, pane: u64, pending: &PendingSend, mark: posting::Mark) -> El {
    let p = &s.palette;
    let colour = match mark.tone {
        Tone::Danger => p.danger,
        Tone::Quiet => p.ink_3,
        Tone::Warn | Tone::Temporary => p.page_warning,
    };
    let key = super::waiting::mark_key(&pending.id);
    let (room, id, control) = (pending.room.clone(), pending.id.clone(), key.clone());
    let (menu_room, menu_id) = (pending.room.clone(), pending.id.clone());
    // The size of the time it stands in for, so the post doesn't move when
    // Prefrontal's copy, with its time, takes its place.
    let element = words(mark.line, 11., MEDIUM, colour)
        .nowrap()
        .key(key)
        .role("button")
        .label(mark.label)
        .help(mark.tip)
        .focusable(true)
        .press_on_return()
        .cursor(Cursor::Pointer)
        .on_press(move |s: &mut App, tx: &mut Tx| {
            super::waiting::press(s, pane, &room, &id, &control, tx);
        })
        .on_secondary_press(move |s: &mut App, point, tx| {
            super::waiting::menu_at(s, pane, &menu_room, &menu_id, point, tx);
        });
    if mark.press == posting::MarkPress::Menu {
        element.has_popup(rune::HasPopup::Menu)
    } else {
        element
    }
}

/// How far a post or agreement on its way got, with Try again and Discard
/// when it may not have arrived. Trying again speaks for the person, for
/// the request as pane `pane` offers it again when pressed
/// ([`send::retry`]); discarding only stops showing the request.
fn sending_status(p: &Palette, pane: u64, pending: &PendingSend) -> El {
    let status = posting::sending_status(&pending.state);
    let colour = match status.tone {
        Tone::Quiet => p.ink_3,
        Tone::Warn | Tone::Temporary => p.page_warning,
        Tone::Danger => p.danger,
    };
    let action = |key: String, name: &'static str| {
        control(key, name).child(words(name, 10.5, SEMIBOLD, p.ink_2).nowrap())
    };
    let (retry, discard) = (pending.id.clone(), pending.id.clone());
    let (retry_room, discard_room) = (pending.room.clone(), pending.room.clone());
    let retried = shared::stops::retry_key(&pending.id);
    row()
        .key(format!("room-pending-{}", pending.id))
        .gap(STRIP_GAP)
        .center_y()
        .child(words(status.line, 10.5, REGULAR, colour).nowrap())
        .children(status.retry.then(|| {
            action(retried.clone(), "Try again").on_press(move |s: &mut App, tx: &mut Tx| {
                let window = s.windows.id_of(tx.window_key());
                let again = send::Again::Button;
                if let Some(offer) = send::Retry::of(s, window, pane, &retry_room, &retry, again) {
                    send::retry(s, tx, &retried, offer);
                }
            })
        }))
        .children(status.retry.then(|| {
            action(shared::stops::discard_key(&pending.id), "Discard")
                .on_press(move |s: &mut App| send::discard(s, &discard_room, &discard))
        }))
}

/// A request on its way that the room's posts don't show, above the
/// message box: an agreement, or a post to a room whose posts couldn't be
/// read.
fn kept_row(s: &App, pane: u64, pending: &PendingSend) -> El {
    let p = &s.palette;
    let shown = match posting::pending_row(pending) {
        Kept::Post(text) => Markdown::new(alfonso_core::own_lines::kept(text).into_owned())
            .html_as_text(true)
            .link_menu(false)
            .style(
                crate::ui::markdown_fonts(crate::ui::markdown_style(s), scale::META).text(p.ink_2),
            )
            .wrap_anywhere(true)
            .build(&s.kit)
            .key(format!("room-pending-text-{}", pending.id))
            .min_w(0.),
        Kept::Agree(said) => words(said, 11.5, REGULAR, p.ink_2),
    };
    col()
        .key(format!("room-kept-{}", pending.id))
        .w_full()
        .px(GUTTER)
        .py(CARD_Y)
        .gap(CARD_GAP)
        .child(shown)
        .child(kept_status(s, pane, pending))
}

pub(super) fn quiet(s: &App, note: &str) -> El {
    col()
        .grow(1.)
        .shrink()
        .min_h(0.)
        .px(GUTTER)
        .pt(S4)
        .child(words(note, 12.5, REGULAR, s.palette.ink_3).wrap())
}

pub(super) fn seek_notice(s: &App, note: String) -> El {
    let p = &s.palette;
    row()
        .pin(Some(0.), Some(8.), Some(0.), None)
        .justify_center()
        .px(GUTTER)
        .child(
            words(note, 12.5, REGULAR, p.ink_2)
                .wrap()
                .px(S10)
                .py(S4)
                .fill(p.sheet)
                .radius(8.)
                .border(1., p.rule)
                .border_layout(),
        )
}

pub(super) fn entry(s: &App, pane: u64, view: &RowsLook, one: &Row) -> El {
    let p = &s.palette;
    match one {
        Row::Earlier => {
            let feed = s.data.room_feed(&view.room);
            let name = rules::earlier_label(feed.reading_older);
            let failed = feed.older_failed.clone().filter(|_| !feed.reading_older);
            let id = view.room.clone();
            let window = view.window;
            let button = row().w_full().justify_center().child(
                control("room-earlier", name)
                    .center_y()
                    .gap(S6)
                    .px(S12)
                    .py(5.)
                    .radius(18.)
                    .fill(p.sheet)
                    .border(1., p.rule)
                    .border_layout()
                    .child(icon(&icons::ARROW_UP, 12., p.ink_3))
                    .child(words(name, 11.5, REGULAR, p.ink_3).nowrap())
                    .on_press(move |s: &mut App| {
                        super::moved(s, window, pane);
                        s.windows.get_mut(window).panes.room_posts.older(pane, &id);
                        s.wake_for_poll();
                    }),
            );
            let why = failed.map(|why| {
                row()
                    .w_full()
                    .justify_center()
                    .px(GUTTER)
                    .child(text(why).font(scale::META).color(p.ink_3).min_w(0.).wrap())
            });
            col().w_full().pt(S10).gap(S6).child(button).children(why)
        }
        Row::Day(day) => item(day).w_full().justify_center().pt(S16).child(
            words(day, 11., REGULAR, p.ink_3)
                .nowrap()
                .px(S10)
                .py(3.)
                .fill(p.rule)
                .radius(14.),
        ),
        Row::Events {
            kind,
            authors,
            targets,
            reasons,
        } => quiet_line(p, rules::system_line(kind, authors, targets, reasons), None),
        Row::Reaction { kind, text } => quiet_line(p, text.clone(), Some(mark(kind))),
        Row::Post(post) => {
            let menu = menu_post(s, view, post);
            post_menu(
                post_row(s, pane, view, post, menu.as_ref()),
                pane,
                post,
                menu,
            )
            .role("listitem")
            .label(post.spoken(s.zone()))
        }
    }
}

/// A row of the list that says `words`.
fn item(words: &str) -> El {
    row().role("listitem").label(words)
}

/// What a post's menu acts on, kept by the two controls that open it: a
/// right click on the post, and its More button. None for a post with no
/// words to copy or quote.
#[derive(Clone)]
struct MenuPost {
    room: String,
    seq: u64,
    text: String,
    verified: Vec<VerifiedQuote>,
    /// Whether the post offers Agree, and if so whether the person already
    /// agreed with it: only a post the room stored, in a room the person
    /// may post in now.
    agree: Option<bool>,
}

fn menu_post(s: &App, view: &RowsLook, post: &Post) -> Option<MenuPost> {
    let text = alfonso_core::menus::selection(&post.text)?;
    Some(MenuPost {
        room: view.room.clone(),
        seq: post.seq,
        text: text.to_owned(),
        verified: post.verified.clone(),
        agree: (view.agree && post.sending.is_none())
            .then(|| posting::agreed(post, s.data.room_writes.pending(&view.room))),
    })
}

fn post_menu(element: El, pane: u64, post: &Post, menu: Option<MenuPost>) -> El {
    let Some(menu) = menu else {
        return element;
    };
    let middle = menu.room.clone();
    let sending = post.sending.clone();
    element
        .on_middle_press(move |s: &mut App, tx: &mut Tx| {
            if let Some(selected) = crate::menu::selection(tx) {
                send::quote(s, pane, Some((&middle, &selected)), tx);
            }
        })
        .on_secondary_press(move |s: &mut App, point, tx| {
            // A post that didn't go straight through offers what its mark
            // does instead.
            if let Some(id) = &sending
                && super::waiting::menu_at(s, pane, &menu.room, id, point, tx)
            {
                return;
            }
            open_post_menu(s, pane, &menu, Some([point.x, point.y]), tx);
        })
}

/// The key of the More button on post `seq` in pane `pane`, under which the
/// post's menu opens.
pub(super) fn more_key(pane: u64, seq: u64) -> String {
    format!("room-post-more-{pane}-{seq}")
}

/// Opens the menu of the post `menu` describes: at the pointer for a right
/// click (`point`), or under the post's More button.
fn open_post_menu(s: &mut App, pane: u64, menu: &MenuPost, point: Option<[f32; 2]>, tx: &mut Tx) {
    use crate::menu::{Item, Opened};
    use alfonso_core::menus::{self, TextAction};
    const LABEL: &str = "Post commands";
    let selected = crate::menu::selection(tx);
    let writes =
        send::writable(s, tx.window_key(), pane).is_some_and(|current| current.id == menu.room);
    let rows = menus::post(selected.is_some(), writes, writes && menu.agree.is_some());
    let chosen = selected.clone();
    let post = menu.clone();
    // Agree acts on the post as the window shows it now, in the room the
    // menu was opened in, whatever the window shows when it is picked.
    let agreement = send::Agreement::of(s, s.windows.id_of(tx.window_key()), pane, menu.seq)
        .filter(|agreement| agreement.room() == menu.room);
    let bind = move |action: TextAction| {
        let label = action.label();
        match action {
            TextAction::Copy => Item::copy(label, chosen.clone().expect("selected text")),
            TextAction::CopyPost => {
                Item::copy(label, rules::copied_post(&post.text, &post.verified))
            }
            TextAction::NextLink => Item::action(label, move |s, tx| {
                crate::ui::focus(tx, crate::holder::pane_key(pane));
                super::step_link(s, pane, false, tx);
            }),
            TextAction::Quote | TextAction::QuotePost => {
                let text = if action == TextAction::Quote {
                    chosen.clone().expect("selected text")
                } else {
                    post.text.clone()
                };
                let room = post.room.clone();
                Item::action(label, move |s, tx| {
                    send::quote(s, pane, Some((&room, &text)), tx);
                })
            }
            // Once agreed, a second agreement would take nothing back.
            TextAction::Agree => {
                let agreement = agreement.clone();
                Item {
                    disabled: post.agree == Some(true),
                    ..Item::action(label, move |s, tx| {
                        if let Some(agreement) = agreement {
                            send::agree(s, tx, "post menu agree", agreement);
                        }
                    })
                }
            }
            _ => unreachable!("post menu command"),
        }
    };
    let opened = match point {
        Some(point) => Opened::from_rows_at(point, LABEL, rows, bind),
        None => Opened::from_rows(more_key(pane, menu.seq), LABEL, rows, bind)
            .map(|opened| opened.return_to(super::focus_key(pane))),
    };
    if let Some(opened) = opened {
        opened.show(s, tx);
    }
    if selected.is_some() {
        tx.clear_text_selection();
    }
}

/// The height of the bar a post shows while the pointer is over it: a
/// button, the bar's padding and its border.
const BAR_H: f32 = 26. + 2. * 2. + 2.;

/// The small bar at the top right of post `seq` while the pointer is on it,
/// with Agree and More, which opens the post's menu. It floats over the
/// posts, built only for that post, so the other posts carry no bar and
/// pointing at another post builds no post again. Over the first post of a
/// run it sits in the author's name row, above the post; over any other,
/// inside the post's own corner over its number, so it never covers the
/// post above. Agree on a post the person already agreed with draws as
/// pressed and sends nothing. None where the post doesn't offer Agree.
pub(super) fn post_bar(s: &App, pane: u64, view: &RowsLook, rows: &[Row], seq: u64) -> Option<El> {
    let post = rows.iter().find_map(|row| match row {
        Row::Post(post) if post.sending.is_none() && post.seq == seq => Some(post),
        _ => None,
    })?;
    let menu = menu_post(s, view, post)?;
    let agreed = menu.agree?;
    let name_row =
        !post.who.mine && (post.first || view.woke.as_ref().is_some_and(|(at, _)| *at == seq));
    let p = &s.palette;
    let window = view.window;
    let button = |key: String, label: &str| {
        control(key, label)
            .size(BAR_H - 6., BAR_H - 6.)
            .center()
            .radius(6.)
    };
    let agree_key = format!("room-agree-{pane}-{seq}");
    let pressed = agree_key.clone();
    // Agree acts on the post and its room as drawn here: a press that
    // reaches this handler after the pane came to show another room, or
    // another post under the same number, sends nothing.
    let agreement =
        send::Agreement::of(s, window, pane, seq).filter(|agreement| agreement.room() == view.room);
    let agree = button(agree_key, rules::AGREE_LABEL)
        .checked(agreed)
        .fill(if agreed {
            p.picked_wash
        } else {
            Color::TRANSPARENT
        })
        .help(rules::AGREE_LABEL)
        .help_keys(["A"])
        .help_above()
        .child(icon(
            &THUMBS_UP,
            15.,
            if agreed { p.picked_mark } else { p.ink_2 },
        ))
        .on_press(move |s: &mut App, tx: &mut Tx| {
            if let Some(agreement) = &agreement {
                send::agree(s, tx, &pressed, agreement.clone());
            }
        });
    let agree = if agreed {
        agree
    } else {
        agree.hover(p.sheet_3)
    };
    let more = button(more_key(pane, seq), rules::MORE)
        .has_popup(rune::HasPopup::Menu)
        .hover(p.sheet_3)
        .help(rules::MORE)
        .help_above()
        .child(icon(&icons::ELLIPSIS, 15., p.ink_2))
        .on_press(move |s: &mut App, tx: &mut Tx| {
            if let Some(view) = s
                .windows
                .live_mut(window)
                .and_then(|own| own.panes.room_posts.views.get_mut().get_mut(&pane))
            {
                view.more = Some(seq);
            }
            open_post_menu(s, pane, &menu, None, tx);
        });
    let bar = row()
        .key(format!("room-post-bar-{pane}-{seq}"))
        .gap(S2)
        .px(S2)
        .py(S2)
        .child(agree)
        .child(more)
        .on_hover_change(move |s: &mut App, inside, _| {
            super::point_at(s, window, pane, seq, inside, true);
        });
    // Above the card's top edge in the name row, or 3 points inside it.
    let gap = if name_row { 5. } else { -(BAR_H + 3.) };
    Some(
        crate::ui::floating(bar, p, 8.)
            .border(1., p.rule)
            .border_layout()
            .anchored(card_key(pane, &post.key()), Side::Top, Align::End, gap)
            .anchored_in(super::viewport(pane, &view.room)),
    )
}

/// The key of a post's card in pane `pane`, by the post's row key. A room
/// shown in two panes at once, such as a room dialog over the Rooms page,
/// draws each post twice, and a post's bar must find its own pane's card.
pub(super) fn card_key(pane: u64, post: &str) -> String {
    format!("room-card-{pane}-{post}")
}

fn mark(kind: &str) -> &'static Icon {
    match rules::reaction_mark(kind) {
        ReactionMark::Agree => &THUMBS_UP,
        ReactionMark::Disagree => &THUMBS_DOWN,
        ReactionMark::Abstain => &MINUS,
        ReactionMark::Acknowledge => &icons::CIRCLE_CHECK,
    }
}

fn quiet_line(p: &Palette, line: String, mark: Option<&'static Icon>) -> El {
    item(&line)
        .w_full()
        .justify_center()
        .center_y()
        .gap(5.)
        .px(GUTTER)
        .pt(S10)
        .children(mark.map(|mark| icon(mark, 12., p.ink_3)))
        .child(
            words(line, 11.5, REGULAR, p.ink_3)
                .shrink()
                .min_w(0.)
                .truncate(),
        )
}

fn author_colour(s: &App, who: &Who) -> Color {
    let p = &s.palette;
    match who.agent.as_deref().and_then(|id| s.agent(id)) {
        Some(agent) => accent(Some(agent), p).color(),
        None if who.mine => p.ink_2,
        None => p.room_tint(rooms::hue(&who.key)).1.color(),
    }
}

fn face(s: &App, who: &Who) -> El {
    if let Some(agent) = who.agent.as_deref().and_then(|id| s.agent(id)) {
        return avatar(s, agent, FACE);
    }
    let (wash, ink) = s.palette.room_tint(rooms::hue(&who.key));
    row()
        .size(FACE, FACE)
        .center()
        .radius(FACE / 2.)
        .fill(wash.color())
        .child(words(who.initial(), 12., BOLD, ink.color()).nowrap())
}

fn post_row(s: &App, pane: u64, view: &RowsLook, post: &Post, menu: Option<&MenuPost>) -> El {
    let p = &s.palette;
    let colour = author_colour(s, &post.who);
    let strip = if post.who.mine {
        p.room_tint(rooms::hue(&view.room)).1.color()
    } else {
        colour
    };
    let (shown, fold) = post.shown(&view.unfolded, view.all);
    let mut content = col()
        .grow(1.)
        .shrink()
        .min_w(0.)
        .gap(S8)
        .children(post.quote.as_ref().map(|quote| quote_of(s, quote)))
        .child(markdown(s, pane, view, post, &shown, strip));
    let key = post.key();
    if let Some(label) = fold {
        let key = key.clone();
        let window = view.window;
        content = content.child(
            control(format!("room-fold-{}", post.seq), label)
                .label(spoken::about(label, &post.spoken(s.zone())))
                .child(
                    words(
                        label,
                        11.5,
                        SEMIBOLD,
                        if post.who.mine { p.ink_3 } else { colour },
                    )
                    .nowrap(),
                )
                .on_press(move |s: &mut App| {
                    let own = &mut s.windows.get_mut(window).panes.room_posts;
                    if let Some(view) = own.views.get_mut().get_mut(&pane) {
                        rules::toggle_fold(&mut view.unfolded, &key);
                        view.shown += 1;
                    }
                }),
        );
    }
    for (index, block) in post.verified.iter().enumerate() {
        content = content.child(verified_block(
            format!("room-verified-{}-{index}", post.seq),
            p,
            block,
        ));
    }
    if !post.reactions.is_empty() {
        content = content.child(reactions(p, post));
    }
    let marked = view.marked == Some(post.seq);
    let opened = view.ring == Some(post.seq);
    let card = row()
        .key(card_key(pane, &key))
        .w_full()
        .min_w(0.)
        .items_start()
        .gap(S8)
        .px(S12)
        .py(9.)
        .radius(12.)
        .fill(if post.who.mine { p.bubble } else { p.sheet })
        .border(
            1.,
            if opened {
                p.ink_2
            } else if marked {
                strip
            } else {
                p.rule
            },
        )
        .border_layout()
        .child(content)
        .children(post.number().map(|(number, label)| {
            words(number, 11., REGULAR, p.ink_3)
                .key(format!("room-number-{}", post.seq))
                .label(label)
                .nowrap()
        }))
        // An unseen stand-in for the number a post on its way will get.
        .children(post.awaited_number(served(s, &view.room)).map(|number| {
            words(number, 11., REGULAR, Color::TRANSPARENT)
                .key(format!("room-number-{key}"))
                .a11y_hidden()
                .nowrap()
        }));
    let card = if opened {
        card.role("group")
            .label(format!("Opened post {}", post.seq))
    } else {
        card
    };
    let woke = view
        .woke
        .as_ref()
        .filter(|(at, _)| *at == post.seq)
        .map(|(_, note)| {
            row()
                .min_w(0.)
                .shrink()
                .gap(S4)
                .center_y()
                .child(icon(&icons::BELL, 11., p.ink_2).a11y_hidden())
                .child(
                    words(note.clone(), 11., REGULAR, p.ink_2)
                        .min_w(0.)
                        .shrink()
                        .truncate(),
                )
        });
    let time = post
        .time(s.zone())
        .map(|time| words(time, 11., REGULAR, p.ink_3).nowrap());
    let urgent = post.urgent.then(|| {
        words(rules::URGENT, 10.5, REGULAR, p.ink)
            .px(S6)
            .radius(5.)
            .fill(p.neutral_wash)
            .nowrap()
    });
    let first = post.first || woke.is_some();
    let top = if first { 14. } else { 4. };
    if post.who.mine {
        // A post on its way says how far it got where its time will show.
        let status = post.sending.as_ref().and_then(|id| {
            let local = s.data.room_writes.pending(&view.room);
            if let Some((status, text)) = rules::shared::shared_post(
                s.data.room_feed(&view.room),
                local,
                id,
                &s.data.room_dismissals,
            ) {
                let edit = status.reason.is_some().then_some(text);
                return Some(shared::delivery(
                    s,
                    pane,
                    "room-post",
                    status,
                    edit,
                    rules::shared::DELETE,
                ));
            }
            local
                .iter()
                .find(|pending| pending.id == *id)
                .map(|pending| kept_status(s, pane, pending))
        });
        let time = time.filter(|_| status.is_none());
        let under =
            (post.last || urgent.is_some() || status.is_some() || woke.is_some()).then(|| {
                row()
                    .min_w(0.)
                    .shrink()
                    .gap(S6)
                    .children(urgent)
                    .children(time)
                    .children(status)
                    .children(woke)
            });
        let own = col()
            .w_full()
            .min_w(0.)
            .items_end()
            .gap(S4)
            .pl(64.)
            .pr(GUTTER)
            .pt(top)
            .child(card)
            .children(under);
        return pointable(own, pane, view, menu);
    }
    let name = first.then(|| {
        row()
            .min_w(0.)
            .gap(S6)
            .center_y()
            .child(
                words(post.who.name.clone(), 12.5, SEMIBOLD, colour)
                    .shrink()
                    .min_w(0.)
                    .truncate(),
            )
            .children(time)
            .children(urgent)
            .children(woke)
    });
    let theirs = row()
        .w_full()
        .min_w(0.)
        .items_start()
        .gap(S10)
        .px(GUTTER)
        .pt(top)
        .child(if first {
            face(s, &post.who)
        } else {
            el().w(FACE)
        })
        .child(
            col()
                .grow(1.)
                .shrink()
                .min_w(0.)
                .gap(5.)
                .children(name)
                .child(card),
        );
    pointable(theirs, pane, view, menu)
}

/// Lets a post that offers Agree show its bar ([`post_bar`]) while the
/// pointer is on any part of it, by telling the pane which post that is,
/// which the Agree key then agrees with too.
fn pointable(element: El, pane: u64, view: &RowsLook, menu: Option<&MenuPost>) -> El {
    let Some(seq) = menu
        .filter(|menu| menu.agree.is_some())
        .map(|menu| menu.seq)
    else {
        return element;
    };
    let window = view.window;
    element.on_hover_change(move |s: &mut App, inside, _| {
        super::point_at(s, window, pane, seq, inside, false);
    })
}

pub(super) fn linked_post(s: &App, post: &Post, shown: &str) -> String {
    let project = post.project(
        post.who
            .agent
            .as_deref()
            .and_then(|id| s.agent(id))
            .and_then(|agent| agent.reference_project.as_ref()),
    );
    if post.who.mine {
        // The person's post keeps the line breaks they typed.
        let shown = alfonso_core::own_lines::kept(shown);
        return rules::linked_text(&shown, project, post.seq);
    }
    rules::linked_text(shown, project, post.seq)
}

fn markdown(s: &App, pane: u64, view: &RowsLook, post: &Post, shown: &str, strip: Color) -> El {
    use alfonso_core::references::{self, MENTION, MENTION_PREFIX};
    let p = &s.palette;
    let shown = linked_post(s, post, shown);
    let person = s
        .data
        .room_feed(&view.room)
        .read
        .as_ref()
        .and_then(|r| r.as_ref().ok())
        .and_then(rules::person_name);
    let mentions: Vec<String> = references::find(&post.text, None)
        .into_iter()
        .filter(|reference| reference.kind == MENTION)
        .filter_map(|reference| {
            let name = reference.target;
            rules::mention(&name, &s.model.agents, person).map(|_| name)
        })
        .collect();
    let (id, ink, wash, rule) = (view.room.clone(), p.ink, p.sheet_3, p.rule);
    // Use the chat's Markdown treatment of words and line heights, with the
    // room's colour on the strip of each Markdown quote.
    let style = crate::ui::markdown_fonts(
        crate::ui::markdown_style(s),
        TextStyle::new(14., REGULAR).lh(14. * LINE_HEIGHT),
    )
    .text(p.ink)
    .quote(strip, 2., 8., p.ink_2);
    let reached = view
        .reached
        .as_ref()
        .filter(|stop| stop.post == post.key())
        .map(|stop| stop.destination.clone());
    let accent = p.link_ink;
    let underline = s.kit.alpha(accent, 0.4);
    let paint = move |href: &str| {
        if reached.as_deref() == Some(href) {
            let span = Span {
                color: Some(accent),
                underline: Some(underline),
                ..Span::new(0, 0).bg(wash, 0.)
            };
            return Some((span, LinkPaint::new().underline(accent)));
        }
        let name = href.strip_prefix(MENTION_PREFIX)?;
        let span = if mentions.iter().any(|mention| mention == name) {
            Span {
                weight: Some(SEMIBOLD),
                color: Some(ink),
                ..Span::new(0, 0).bg(wash, 3.)
            }
        } else {
            Span {
                color: Some(ink),
                ..Span::new(0, 0)
            }
        };
        Some((span, LinkPaint::new().color(ink)))
    };
    let author = post.who.agent.clone();
    let source = shown.to_string();
    let markdown = Markdown::new(shown)
        .html_as_text(true)
        .input_transform(crate::ui::links::shown_code())
        .style(style)
        .selectable(true)
        .tasks_read_only()
        .wrap_anywhere(true)
        .link_style(paint)
        .link_ring(move |href| href.starts_with(MENTION_PREFIX).then_some((rule, 1.)));
    let open = move |s: &mut App, href: &str, tx: &mut Tx| {
        super::open_link(s, pane, (&id, author.as_deref()), href, tx);
    };
    crate::ui::links::linked(s, markdown, &source, None, open)
        .build(&s.kit)
        .key("room-markdown")
        .min_w(0.)
}

fn strip(colour: Color) -> El {
    el().pin(Some(0.), Some(0.), None, Some(0.))
        .w(2.)
        .fill(colour)
}

fn verified_block(key: String, p: &Palette, block: &VerifiedQuote) -> El {
    // Kept separate from Markdown: these are the person's exact words, not
    // formatted or turned into links by the author of the containing post.
    col()
        .key(key)
        .role("blockquote")
        .label(block.label.clone())
        .w_full()
        .min_w(0.)
        .gap(S8)
        .pl(S10)
        .child(strip(p.ink_3))
        .child(
            words(block.caption.clone(), 11.5, SEMIBOLD, p.ink_2)
                .truncate()
                .help(block.tooltip.clone()),
        )
        .children(block.question.as_ref().map(|question| {
            words(question.clone(), 14., REGULAR, p.ink_2)
                .wrap()
                .selectable(true)
        }))
        .child(
            words(block.text.clone(), 14., REGULAR, p.ink_2)
                .wrap()
                .selectable(true),
        )
}

fn quote_of(s: &App, quote: &Quote) -> El {
    let p = &s.palette;
    match quote {
        Quote::Post { who, excerpt } => {
            let ink = author_colour(s, who);
            col()
                .min_w(0.)
                .gap(1.)
                .pl(S8)
                .child(strip(ink.alpha(0.7)))
                .child(words(who.name.clone(), 11.5, SEMIBOLD, ink).truncate())
                .child(
                    words(excerpt.clone(), 12.5, REGULAR, p.ink_3)
                        .wrap()
                        .max_lines(2),
                )
        }
        Quote::Earlier => row()
            .min_w(0.)
            .center_y()
            .gap(5.)
            .child(icon(&UNDO, 12., p.ink_4))
            .child(words(rules::EARLIER_REPLY, 11.5, REGULAR, p.ink_3).truncate()),
    }
}

fn reactions(p: &Palette, post: &Post) -> El {
    col()
        .gap(S6)
        .child(
            row()
                .flex_wrap()
                .gap(S6)
                .children(post.reactions.iter().map(|reaction| {
                    row()
                        .center_y()
                        .gap(S4)
                        .px(7.)
                        .py(3.)
                        .radius(16.)
                        .fill(p.sheet_2)
                        .border(1., p.rule)
                        .border_layout()
                        .child(icon(mark(&reaction.kind), 11., p.ink_3))
                        .child(words(reaction.caption(), 11., SEMIBOLD, p.ink_3).nowrap())
                })),
        )
        .children(
            post.reaction_notes()
                .map(|note| words(note, 12., REGULAR, p.ink_3).wrap().max_lines(3)),
        )
}
