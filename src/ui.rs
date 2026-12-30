//! Small parts the window's frame and its panes share: type, a key drawn as
//! a chip, a count, a creature.

use alfonso_core::input::key_name;
use alfonso_core::model::Agent;
use rune::{Color, El, Icon, Key, KeyEvent, Mods, Shadow, TextStyle, Tx, col, el, row, text};
use rune_kit::Markdown;
use rune_kit::markdown::{Dialect, MarkdownStyle, TableShrink};
use std::cell::Cell;

use crate::creatures::Drawn;
use crate::palette::{Palette, Srgb};
use crate::rail::initials;
use crate::state::App;
use crate::ui::scale::{CONTROL_SMALL, KEY_CAP, KEY_CAP_PAD, KEY_CAP_TEXT, RADIUS_CHIP, S2, S10};

pub(crate) mod action;
pub(crate) mod app_icon;
pub(crate) mod choice_card;
pub(crate) mod faces;
pub(crate) mod file_dialog;
pub(crate) mod fold;
#[cfg(test)]
mod key_fence;
pub(crate) mod kit;
pub(crate) mod level;
pub(crate) mod links;
#[cfg(test)]
mod markdown_tests;
pub(crate) mod open_failure;
pub(crate) mod picker;
pub(crate) mod qr;
pub(crate) mod scale;
pub(crate) mod secret_words;
pub(crate) mod setup_offer;
pub(crate) mod typed;
pub(crate) mod zoom;

pub const REGULAR: f32 = 400.;
pub const MEDIUM: f32 = 500.;
pub const SEMIBOLD: f32 = 600.;
pub const BOLD: f32 = 700.;

/// A computer's label in a row that may cut it: the name gives way at its end,
/// and the id behind it, which tells it from another of the same name, stays.
/// Its help has the whole name where the label shortens it. `words` makes the
/// text of one part.
pub(crate) fn computer_name(s: &App, label: &str, words: impl Fn(String) -> El) -> El {
    let (name, id, after) = alfonso_core::computer_labels::parts(label);
    let cut = |part: &str| words(part.to_owned()).min_w(0.).shrink().truncate();
    let shown = if id.is_empty() {
        cut(name)
    } else {
        row()
            .min_w(0.)
            .shrink()
            .child(cut(name))
            .child(words(id.to_owned()).nowrap())
            .children((!after.is_empty()).then(|| cut(after)))
    };
    match s.data.computer_names().whole(label) {
        Some(whole) => shown.help(whole),
        None => shown,
    }
}

/// `label` as a screen reader says it: with the computer's whole name.
pub(crate) fn computer_spoken(s: &App, label: &str) -> String {
    let whole = s.data.computer_names().whole(label);
    whole.unwrap_or_else(|| label.to_owned())
}

/// Keeps Rune's trailing ellipsis in a preview, but reports the full paragraph's height.
pub(crate) fn measured_paragraph(
    key: String,
    paragraph: impl Fn() -> El,
    limit: Option<usize>,
    report: impl Fn(&mut App, [f32; 4], &mut Tx) + 'static,
) -> El {
    let visible = paragraph().key(&key);
    let Some(limit) = limit else {
        return visible.on_layout_tx(report);
    };
    // Line clamping changes the text's measured height. Lay out an invisible copy at the
    // same width, out of flow and clipped so it cannot make the scrollable area taller.
    col().min_w(0.).child(visible.max_lines(limit)).child(
        col()
            .pin(Some(0.), Some(0.), Some(0.), None)
            .h(0.)
            .clip_rounded(0.)
            .child(
                paragraph()
                    .key(format!("{key}-natural"))
                    .opacity(0.)
                    .inert()
                    .a11y_hidden()
                    .on_layout_tx(report),
            ),
    )
}

thread_local! {
    /// Whether the key being handled navigates ([`navigates`]). Rune shows
    /// focus rings from such a key on, before any handler runs, while the
    /// handlers' `Tx` still read the visibility from before it. Set by
    /// [`hear_key`] as each key goes down, ahead of every handler.
    static NAVIGATING: Cell<bool> = const { Cell::new(false) };
}

/// Whether `ev` is a key Rune takes as moving focus by the keyboard, after
/// which it shows focus rings: Tab, an arrow, Home, End, Page Up or Page
/// Down, with no modifier but Shift.
fn navigates(ev: &KeyEvent) -> bool {
    !(ev.mods.cmd || ev.mods.ctrl || ev.mods.alt || ev.mods.logo)
        && matches!(
            ev.key,
            Key::Tab
                | Key::Up
                | Key::Down
                | Key::Left
                | Key::Right
                | Key::Home
                | Key::End
                | Key::PageUp
                | Key::PageDown
        )
}

/// Notes whether the key going down navigates, for [`focus_ring`].
pub(crate) fn note_key(ev: &KeyEvent) {
    NAVIGATING.set(navigates(ev));
}

/// Every window's first look at every key, through its key capture
/// (`windows::capture_key`): [`note_key`], and a key that navigates turns
/// the rings on that window's panes' picked rows back on, as it does Rune's
/// focus rings. It also notes when Return, Space or a typed key goes to
/// anything but a dialog's ×, for [`means_to_close`]; any other key, such as
/// Tab, clears that. It takes no key.
pub(crate) fn hear_key(s: &mut App, ev: &KeyEvent, tx: &mut Tx) {
    note_key(ev);
    if navigates(ev) {
        s.pointer_leads(tx.window_key(), false);
    } else if matches!(ev.key, Key::Escape) {
        // Escape moves no ring, but the pane's letters are commands again.
        s.clicked(tx.window_key(), false);
    }
    if !s.windows.has(tx.window_key()) {
        return;
    }
    let now = crate::gate::now(s);
    let window = s.windows.get_mut(tx.window_key());
    let dialog = window.departures;
    let pressed = &mut window.pressed_at;
    let typed = tx.text_focused() && matches!(&ev.key, rune::Key::Text(_) | rune::Key::Enter);
    if !return_or_space(ev) && !typed {
        *pressed = None;
    } else if tx.focused() != Some(crate::dialog::CLOSE_BUTTON) {
        *pressed = Some((now, dialog));
    }
}

/// How long after the key press that opened a dialog its × ignores Return and
/// Space.
const CLOSE_WAITS: std::time::Duration = alfonso_core::gate::DWELL;

/// Whether the press of a dialog's × being handled can have been meant for
/// it. When the button or field that has the keyboard turns off, as a form's
/// do while it sends, Rune gives the keyboard to the dialog's first Tab stop,
/// which is the ×. The next Return, meant for the form, would then close it,
/// however long the form takes to send. So once a key pressed or typed into
/// anything else in the dialog, a key presses its × only after a key that
/// moves the keyboard, such as Tab ([`hear_key`]), and only while its ring
/// shows, as it doesn't after a click. A press that opened the dialog itself
/// holds the × back for [`CLOSE_WAITS`] only, against a quick second one. A
/// click and a screen reader's press always count.
pub(crate) fn means_to_close(s: &mut App, tx: &Tx) -> bool {
    if !tx.by_keys() || !s.windows.has(tx.window_key()) {
        return true;
    }
    let now = crate::gate::now(s);
    let window = s.windows.get_mut(tx.window_key());
    let dialog = window.departures;
    let held = window
        .pressed_at
        .filter(|(at, then)| *then == dialog || now.duration_since(*at) < CLOSE_WAITS);
    if let Some((_, then)) = held {
        // Pressed again and again, the key still belongs to the other control.
        window.pressed_at = Some((now, then));
    }
    held.is_none() && tx.focus_visible()
}

/// Whether focus moving to the element keyed `key` shows its ring. A ring
/// shows only when the keyboard moved focus, as macOS, Windows and the web's
/// `:focus-visible` do: it stays on while keys have been moving focus, a
/// key that navigates (Tab, an arrow) turns it on, and so does a key that
/// sends focus to another element, as a shortcut does. Rune turns it off at
/// every pointer press, so a click, and focus that follows a click (a dialog
/// it opens, a field a clicked row focuses), shows none. Any other key that
/// leaves focus where it is (Return sending what a field holds, typing)
/// doesn't light a ring the pointer put out.
pub(crate) fn focus_ring(tx: &Tx, key: &str) -> bool {
    tx.focus_visible() || (tx.by_keys() && (NAVIGATING.get() || tx.focused() != Some(key)))
}

/// Whether the key `ev` is Return or Space on a control inside the element
/// whose key handler asks, such as a button in a pane. It presses that control
/// then ([`rune::Cx::press_on_return`]), so a handler that opens its picked
/// row with Return or scrolls with Space passes it on. A text field is no
/// such control: Return there still belongs to the handler, as in a search
/// field above a list.
pub(crate) fn presses_a_control(ev: &rune::KeyEvent, tx: &Tx) -> bool {
    return_or_space(ev) && tx.focused().is_some() && !tx.key_on_focused() && !tx.text_focused()
}

/// Whether `ev` is Return or Space alone, the keys that press a control.
fn return_or_space(ev: &rune::KeyEvent) -> bool {
    let presses = match &ev.key {
        rune::Key::Enter => true,
        rune::Key::Text(text) => text == " ",
        _ => false,
    };
    presses && ev.mods == rune::Mods::default()
}

/// Moves keyboard focus to the element keyed `key` ([`Tx::focus`]), with the
/// ring [`focus_ring`] decides. The app moves focus through this and
/// [`focus_when_shown`], so every control follows one rule for its ring.
/// Only a key the window never saw (one a native page took) asks Rune for
/// the ring directly.
pub(crate) fn focus(tx: &mut Tx, key: impl Into<String>) {
    let key = key.into();
    let ring = focus_ring(tx, &key);
    tx.focus(key, ring);
}

/// [`focus`] for an element that may not be shown yet
/// ([`Tx::focus_when_shown`]).
pub(crate) fn focus_when_shown(tx: &mut Tx, key: impl Into<String>) {
    let key = key.into();
    let ring = focus_ring(tx, &key);
    tx.focus_when_shown(key, ring);
}

/// A mark that takes no room, which a pane carries while its draw has
/// asked for a read. Reads start from the poll, never from a draw, so the
/// read waits for the window's next frame; a window at rest draws none
/// until something wakes it. When the mark first appears, in the frame
/// whose draw asked, it asks Rune for that next frame from inside the frame
/// itself, then calls `woke`. A rebuild that draws the same `key` keeps the
/// mark where it is and asks nothing more, so `key` names what is asked for:
/// a new ask needs a new key.
pub(crate) fn poll_mark(key: String, woke: impl Fn(&mut App) + 'static) -> El {
    el().key(key)
        .absolute(0., 0.)
        .size(0., 0.)
        .on_mount(move |s: &mut App, tx| {
            // It changes nothing the view draws.
            tx.live_only();
            tx.wake_after(std::time::Duration::ZERO);
            woke(s);
        })
}

/// How the app parses Markdown when it searches the words a Markdown view
/// draws, such as find in the reader. Raw HTML (`<name>`, `<div>`) counts as
/// the literal text it was written as, because every Markdown view in the
/// app draws it that way with `Markdown::html_as_text(true)`: agents often
/// write placeholders in angle brackets, and Rune would otherwise drop them.
/// A search parses as its view draws, or its matches would miss the words.
pub(crate) const MARKDOWN_DIALECT: Dialect = Dialect::new().html_as_text(true);

/// The shared look of formatted text. A table fills the width of its
/// text, the extra room going to the columns by what they hold. Its header
/// is quiet and in the body's weight, on the theme's fill for a table's
/// header. Its outline and the lines between rows and between columns take
/// the theme's border, and the row under the pointer takes the theme's fill
/// for it. Cells are padded 12 by 7. When the columns' content is wider than
/// the text, the widest columns narrow first, so a short column of labels or
/// numbers stays on one line.
pub fn markdown_style(s: &App) -> MarkdownStyle {
    let p = &s.palette;
    let k = &s.kit;
    let (diff_added, diff_removed) = p.markdown_diff_fills(k);
    MarkdownStyle::from_kit(k)
        .code_block(p.sheet, k.c.border_muted)
        // Chats, ask explanations and the document reader opt in. A file
        // comparison must still show the exact lines that changed inside a
        // Mermaid fence.
        .diagram_fences(false)
        .diagram(p.sheet, k.alpha(p.ink, 0.2), k.alpha(p.ink, 0.42))
        .diff(diff_added, diff_removed)
        .table(p.rule_2, p.table_head)
        .table_header_text(p.ink_3)
        .table_header_weight(REGULAR)
        .table_cell_padding(12., 7.)
        // Use the same proportional figures in tables and paragraphs.
        .table_tabular_figures(false)
        .table_full_width(true)
        .table_column_rules(Some(p.rule_2))
        .table_row_hover(Some(p.table_hover))
        .table_shrink(TableShrink::WidestFirst)
        // Links share the same ink as links drawn outside Markdown.
        .link(p.link_ink)
        .link_underline(p.link_ink)
        // A list's bullets and numbers are quiet, so the items' words lead.
        .muted(p.ink_3)
        .list_markers_outside(true)
}

/// `style` with `body` as its text and headings sized from it:
/// levels 1 to 6 at 1.8, 4/3, 17/15, 1, 14/15 and 13/15
/// of the body's size, all semibold, the first on a line 1.25 times its size
/// and the others 1.35. Rank shows mostly in weight, so the sizes step down
/// gently. A list's markers stand in a column 1.4 times the body's size
/// wide, ending where the item's words start.
///
/// The room around a heading follows its own size: above
/// it, 1.1 times its size for the first level, 1.6 for the second and 1.4
/// for the others, counted from the end of the block before it; below it,
/// 0.35 times its size. The Rune kit keeps that room for four levels only,
/// so levels 5 and 6 use the fourth level's spacing.
pub fn markdown_fonts(style: MarkdownStyle, body: TextStyle) -> MarkdownStyle {
    // Per level: size and line height as multiples of the body's size and
    // the heading's, then the room above as a multiple of the heading's.
    const LEVELS: [(f32, f32, f32); 6] = [
        (1.8, 1.25, 1.1),
        (4. / 3., 1.35, 1.6),
        (17. / 15., 1.35, 1.4),
        (1., 1.35, 1.4),
        (14. / 15., 1.35, 1.4),
        (13. / 15., 1.35, 1.4),
    ];
    const ROOM_BELOW: f32 = 0.35;
    let mut style = style.body_font(body).list(body.size * 1.4, 4.);
    for (level, (scale, line, above)) in (1u8..).zip(LEVELS) {
        let size = body.size * scale;
        style = style.heading_font(level, TextStyle::new(size, SEMIBOLD).lh(size * line));
        // Setting the kit's third level sets its fourth too, so the levels
        // go in order and the fourth then sets its own.
        if level <= 4 {
            style = style.heading_margin(level, size * above, size * ROOM_BELOW);
        }
    }
    style
}

/// The formatted words of a reply, without its surrounding bubble or controls.
/// A word wider than the reply's column, such as a path or an address with
/// no space in it, breaks inside the word instead of running past the
/// column's edge. Ordinary words still break at spaces.
pub(crate) fn markdown_reply(
    s: &App,
    source: String,
    body: TextStyle,
    open_link: impl Fn(&mut App, &str, &mut Tx) + 'static,
) -> El {
    links::linked_alone(s, prose(&source), &source, None, open_link)
        .style(markdown_fonts(markdown_style(s), body))
        .build(&s.kit)
}

/// The display tag reader can add colour ranges before the Markdown is built.
pub(crate) fn reply_prose(
    s: &App,
    source: String,
    open_link: impl Fn(&mut App, &str, &mut Tx) + 'static,
) -> Markdown {
    links::linked(s, prose(&source), &source, None, open_link)
}

fn prose(source: &str) -> Markdown {
    Markdown::new(source.to_owned())
        .html_as_text(true)
        .input_transform(links::shown_code())
        .selectable(true)
        .wrap_anywhere(true)
}

/// Rune lays out a diagram before measuring its card, so each caller supplies
/// the width of the text inside its own padding and a key for that passage.
pub(crate) fn with_diagrams(
    markdown: Markdown,
    style: MarkdownStyle,
    width: f32,
    id: String,
) -> Markdown {
    use crate::menu::{Item, Opened};
    use alfonso_core::menus::{COPY_DIAGRAM_CODE, Row};

    markdown
        .style(
            style
                .diagram_fences(true)
                .diagram_max_width(width)
                .diagram_min_scale(0.),
        )
        .diagram_frame_key(&id)
        .diagram_frame(move |card, frame| {
            // Clear only the card. The drawing also uses its surface colours.
            let card = card.fill(Color::TRANSPARENT).border(0., Color::TRANSPARENT);
            if frame.open {
                return card;
            }
            let key = format!("{id}-{}", frame.index);
            let code = frame.source.to_owned();
            card.key(key.clone())
                .focusable(true)
                .keyboard_focus_only()
                .on_secondary_press(move |s: &mut App, point, tx| {
                    if let Some(menu) = Opened::from_rows_at(
                        [point.x, point.y],
                        "Diagram commands",
                        [Row::Command(COPY_DIAGRAM_CODE)],
                        |label| Item::copy(label, code.clone()),
                    ) {
                        menu.return_to(key.clone()).highlight_first().show(s, tx);
                    }
                })
        })
}

/// One line of text at `size` points and `weight`, in `color`.
/// A refusal can quote shell commands. Style only matching backticks as code;
/// the service's other punctuation is plain text, not markup or a link.
pub(crate) fn refusal_text(words: &str, selectable: bool, draw: impl FnOnce(&str) -> El) -> El {
    let mut plain = String::new();
    let mut spans = Vec::new();
    let mut rest = words;
    while let Some((before, after)) = rest.split_once('`') {
        let Some((command, remainder)) = after.split_once('`') else {
            break;
        };
        plain.push_str(before);
        let start = plain.len();
        plain.push_str(command);
        if !command.is_empty() {
            spans.push(rune::Span::new(start, plain.len()).mono());
        }
        rest = remainder;
    }
    if spans.is_empty() {
        return draw(words);
    }
    plain.push_str(rest);
    draw(&plain).spans(spans).selectable(selectable)
}

pub fn label(words: impl Into<String>, size: f32, weight: f32, color: Color) -> El {
    text(words.into())
        .font(TextStyle::new(size, weight))
        .color(color)
        .nowrap()
}

/// An icon `size` points square, in `color`.
pub fn icon(icon: &'static Icon, size: f32, color: Color) -> El {
    rune::icon(icon, size).color(color)
}

/// `node`, which shows `figure`, said in words when the figure is built on
/// an estimate: a screen reader says "about 12" for a figure shown "≈12".
pub(crate) fn said_as_shown(node: El, figure: &str) -> El {
    match alfonso_core::wire::steps::approx_spoken(figure) {
        Some(words) => node.label(words),
        None => node,
    }
}

/// The corner of Stop's square: just enough to soften it, at every size.
const STOP_SQUARE_RADIUS: f32 = 2.;

/// Stop, as a control that acts only once held: a square on a grey disc
/// `size` points across, keyed `key`, the square a third as wide. While a
/// hold on it runs, a darker disc grows behind the square to `progress` of
/// the whole. `square` is the square's colour, which the caller dims while
/// a stop is on its way and the control takes no press. The chat's message
/// box, a Shells row and the call dialog's head draw their Stop with it, so
/// every Stop looks and fills alike.
pub(crate) fn hold_disc(
    p: &Palette,
    key: &str,
    size: f32,
    progress: Option<f32>,
    square: Color,
) -> El {
    let side = size / 3.;
    row()
        .key(key)
        .size(size, size)
        .center()
        .radius(size / 2.)
        .fill(p.sheet_3)
        .children(progress.map(|held| {
            let disc = size * held;
            row().absolute(0., 0.).w_full().h_full().center().child(
                el().size(disc, disc)
                    .radius(disc / 2.)
                    .fill(p.ink.alpha(0.45)),
            )
        }))
        .child(
            el().key(format!("{key}-square"))
                .size(side, side)
                .radius(STOP_SQUARE_RADIUS)
                .fill(square),
        )
}

/// Give a scroll viewport a Tab stop. Arrows move by a line, Home and End
/// jump to its ends. Rune already handles Page Up and Page Down.
pub(crate) fn scrolled_by_keys(viewport: El, key: String, line: f32) -> El {
    viewport
        .focusable(true)
        .on_key(move |_: &mut App, ev: &KeyEvent, tx: &mut Tx| {
            if ev.mods != Mods::default() {
                return false;
            }
            match ev.key {
                Key::Up => tx.scroll_by(key.clone(), 0., -line),
                Key::Down => tx.scroll_by(key.clone(), 0., line),
                // More pages than any list holds: the move stops at the end.
                Key::Home => tx.scroll_page(key.clone(), -100_000),
                Key::End => tx.scroll_page(key.clone(), 100_000),
                _ => return false,
            }
            true
        })
}

/// Rune activates a button with Space. A control made with this also takes
/// Return; a Return that is held acts once.
pub(crate) fn pressable(control: El, action: impl Fn(&mut App, &mut Tx) + Clone + 'static) -> El {
    control.on_press(action.clone()).on_key(move |s, ev, tx| {
        // A button inside the control keeps its own Return.
        if ev.key != Key::Enter || ev.mods != Mods::default() || !tx.key_on_focused() {
            return false;
        }
        if !tx.key_repeat() {
            action(s, tx);
        }
        true
    })
}

/// The cursor for a control that names its own: the hand while a press acts
/// on it, the arrow while it is disabled. Most controls name none, and the
/// window's default gives them the same; but a named cursor wins over the
/// arrow Rune keeps on a disabled control, so one that names the hand must
/// drop it with this while disabled.
pub(crate) fn hand_if(enabled: bool) -> rune::Cursor {
    if enabled {
        rune::Cursor::Pointer
    } else {
        rune::Cursor::Default
    }
}

/// The key the window's shortcuts use, as its hints write it.
pub const MOD: &str = if cfg!(target_os = "macos") {
    "\u{2318}"
} else {
    "Ctrl+"
};

/// The surface of a small panel that floats over the window: a menu, a
/// names list, a title-bar panel. The raised ground and a soft shadow, with
/// no border. The innermost ring is kept very faint: it is only there so the
/// panel's edge can be found where it lies on a ground of its own colour.
/// Dialogs use the same recipe, heavier, in `dialog.rs`.
pub fn floating(panel: El, p: &Palette, radius: f32) -> El {
    let shadow = |y: f32, blur: f32, spread: f32, strength: f32| Shadow {
        y,
        blur,
        spread,
        color: p.shadow.alpha(strength),
        ..Shadow::default()
    };
    panel
        .fill(p.raised)
        .radius(radius)
        .box_shadow(shadow(10., 24., -6., 0.16))
        .box_shadow(shadow(2., 6., 0., 0.07))
        .box_shadow(Shadow {
            spread: 1.,
            color: p.floating_ring,
            ..Shadow::default()
        })
}

/// The track of a choice between a few views of one list, where the app
/// builds the choice itself instead of taking the kit's segmented control.
/// The measures are the kit control's, so the two can't be told apart: 24
/// points high, a 2-point groove, and the picked segment raised in it.
pub fn switch(p: &Palette) -> El {
    switch_track(p).h(CONTROL_SMALL)
}

/// A switch with more choices than one line can hold. The track itself
/// wraps, so its height follows the number of lines of whole segments.
pub fn wrapping_switch(p: &Palette) -> El {
    switch_track(p).min_w(0.).shrink().flex_wrap()
}

fn switch_track(p: &Palette) -> El {
    row()
        .center_y()
        .padding(S2)
        .radius(7.)
        .fill(p.sheet_2)
        .box_shadow(Shadow {
            spread: 0.5,
            color: p.rule_2,
            ..Shadow::default()
        })
}

/// One segment of a [`switch`].
pub fn switch_segment(segment: El, picked: bool, p: &Palette) -> El {
    let segment = segment.h(20.).px(S10).center().radius(5.);
    if picked {
        segment.fill(p.sheet).box_shadow(Shadow {
            spread: 0.5,
            color: p.ground_rule,
            ..Shadow::default()
        })
    } else {
        segment
    }
}

/// One of several chips that narrow a list and may wrap or scroll: a pill
/// with a hairline, filled when it is the one picked.
pub fn filter_chip(chip: El, picked: bool, p: &Palette) -> El {
    let chip = chip
        .h(CONTROL_SMALL)
        .px(S10)
        .center_y()
        .radius(12.)
        .border(1., if picked { p.picked_rule_soft } else { p.rule })
        .border_layout()
        .fill(if picked { p.neutral_wash } else { p.sheet });
    if picked {
        chip
    } else {
        chip.hover_fill(p.sheet_2)
    }
}

/// A value the person picks or types: a date span, a grouping, a search.
/// White with a hairline on any ground, so it reads as something to press
/// and fill, and never takes the colour of the page it sits on.
pub fn field(control: El, p: &Palette) -> El {
    control
        .radius(7.)
        .fill(p.raised)
        .border(1., p.rule_2)
        .border_layout()
}

/// The test id every key box carries, so a window test can find each one
/// and check it hugs its key's name.
pub(crate) const KEY_CAP_ID: &str = "key-cap";

/// The hairline round a key's box, which takes layout room.
const KEY_CAP_BORDER: f32 = 1.;

/// A shortcut key in its box: the only drawing of a key in the window, so
/// every place that names a key shows the same box, and calls the Return key
/// what this system's keyboards call it. The box hugs the key's
/// name as laid out, so it never depends on an estimate of the text's width.
pub fn key_cap(key: impl Into<String>, p: &Palette) -> El {
    key_cap_in(key, p.ink_2, p)
}

/// [`key_cap`] with the key's name in `ink`, for a key that stands quieter
/// than its neighbours.
pub fn key_cap_in(key: impl Into<String>, ink: Color, p: &Palette) -> El {
    let key: String = key.into();
    row()
        .test_id(KEY_CAP_ID)
        .min_w(KEY_CAP)
        .h(KEY_CAP)
        .px(KEY_CAP_PAD)
        .center()
        .radius(RADIUS_CHIP)
        .fill(p.raised)
        .border(KEY_CAP_BORDER, p.control_rule)
        .box_shadow(Shadow {
            y: 1.,
            blur: 1.,
            color: p.shadow.alpha(0.13),
            ..Shadow::default()
        })
        .border_layout()
        .child(text(key_name(&key)).font(KEY_CAP_TEXT).color(ink).nowrap())
}

/// A key's name in the bar at the bottom of the window: as wide and high as
/// [`key_cap`], but only tinted. Several stand there in a row under every
/// page, and raised boxes with borders would draw the eye to the line that
/// matters least.
pub fn bar_key(key: impl Into<String>, p: &Palette) -> El {
    let key: String = key.into();
    row()
        .test_id(KEY_CAP_ID)
        .min_w(KEY_CAP)
        .h(KEY_CAP)
        .px(KEY_CAP_PAD + KEY_CAP_BORDER)
        .center()
        .radius(RADIUS_CHIP)
        .fill(p.ink.alpha(0.05))
        .child(
            text(key_name(&key))
                .font(KEY_CAP_TEXT)
                .color(p.ink_3)
                .nowrap(),
        )
}

/// How wide [`key_cap`] draws `key`, for a caller that fits keys into a
/// width before layout: the measured name, its padding and its border.
pub(crate) fn key_cap_width(key: &str) -> f32 {
    let (words, _) = rune::text::measure(&key_name(key), &[], KEY_CAP_TEXT, None);
    (words.ceil() + 2. * (KEY_CAP_PAD + KEY_CAP_BORDER)).max(KEY_CAP)
}

/// A quiet count of what waits on the person. The rail's order already says
/// who needs the person most, so the counts stay calm.
pub fn badge(count: usize, p: &Palette) -> El {
    badge_in(count, p.sheet_3, p.rule, p.ink_2)
}

/// [`badge`] in the colours of a count whose ask holds a reply the person
/// hasn't opened.
pub fn badge_in(count: usize, fill: Color, rule: Color, ink: Color) -> El {
    row()
        .min_w(18.)
        .h(18.)
        .px(5.)
        .center()
        .radius(9.)
        .border(1., rule)
        .border_layout()
        .fill(fill)
        .child(label(count.to_string(), 10., BOLD, ink))
}

/// The creature of `agent` in its current mood, `size` points square. Until
/// it is drawn a plain disc holds its place; an Alfonso with no creature
/// has its initials on that disc; one this build can't draw shows nothing.
#[track_caller]
pub fn avatar(s: &App, agent: &Agent, size: f32) -> El {
    avatar_for(s, agent, s.avatar_mood(agent), s.fleet_model().source, size)
}

#[track_caller]
pub fn avatar_for(
    s: &App,
    agent: &Agent,
    mood: alfonso_core::model::Mood,
    source: alfonso_core::model::Source,
    size: f32,
) -> El {
    let p = &s.palette;
    let frame = el().size(size, size);
    let disc = |letters: Option<String>| {
        let disc = row()
            .size(size, size)
            .center()
            .radius(size / 2.)
            .fill(p.sheet_3)
            .border(1., p.rule)
            .border_layout();
        match letters {
            Some(letters) => disc.child(label(letters, (size * 0.34).max(9.), SEMIBOLD, p.ink_2)),
            None => disc,
        }
    };
    match s.creatures.of(agent, mood, source, size) {
        Drawn::Picture(image) => avatar_picture(image, size),
        Drawn::NotYet => disc(None),
        Drawn::None => disc(Some(initials(&agent.name))),
        Drawn::Cannot => frame,
    }
}

pub(crate) fn avatar_picture(image: &rune::Image, size: f32) -> El {
    el().size(size, size).pixels(image.pixels())
}

/// The colour of an Alfonso's active work and focus: its creature's, or a
/// plain grey until that is known.
pub fn accent(agent: Option<&Agent>, p: &Palette) -> Srgb {
    p.agent_accent(agent.map(|agent| agent.accent.as_str()))
}
