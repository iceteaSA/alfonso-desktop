//! The top of the rail. Open, it shows the list switch, the Filter and sort
//! button and New on one line, and under them, while a filter is applied,
//! the filter's tag, whose X shows every workspace again at once.
//! Collapsed, it is one button that opens a menu of Filter and sort, and
//! New ([`crate::rail::panel`]).
//!
//! Its height is known before anything is laid out ([`height`]), so the
//! rail shares the rest between its Alfonsos and its places from the first
//! frame, and again on every resize.

use alfonso_core::panes::rail::Tree;
use rune::{Color, El, HasPopup, Tx, col, row, text};

use crate::icons;
use crate::rail::panel::{self, FILTER_BUTTON, LISTS_BUTTON, NEW_BUTTON, PANEL};
use crate::shown::Shown;
use crate::state::{App, InWindow, Which};
use crate::ui::icon;
use crate::ui::scale::{
    CONTROL_FILTER, CONTROL_LARGE, LABEL, META, RADIUS_RAIL_CONTROL, RAIL_HEAD,
    RAIL_HEAD_COLLAPSED, RAIL_HEAD_GAP, RAIL_HEAD_TAGGED, RAIL_INSET, RAIL_LIST_BUTTON, RAIL_SORT,
    RAIL_TAG, RAIL_TAG_CLEAR, RAIL_TAG_INSET, S2, S4, S6,
};

/// The header, open or collapsed.
pub(crate) const HEAD: &str = "rail-head";
/// The tag of an applied filter, and the start of its X's key (see
/// [`crate::rail::clear_key`]).
pub(crate) const TAG: &str = "rail-tag";
pub(crate) const TAG_CLEAR: &str = "rail-tag-clear";
/// The icons of Filter and sort and of the collapsed rail's button, which
/// take the tag's tint while a filter is applied.
pub(crate) const FILTER_GLYPH: &str = "rail-filter-glyph";
pub(crate) const LISTS_GLYPH: &str = "rail-lists-glyph";
/// The first list's name, also spoken for the collapsed button.
pub(crate) const TITLE_WORDS: &str = "Fonsos";
/// The sizes of the header's icons: the buttons', the tag's and the
/// collapsed button's chevron.
const GLYPH: f32 = 16.;
const LIST_GLYPH: f32 = 17.;
const SMALL_GLYPH: f32 = 13.;
const CHEVRON: f32 = 13.;

/// The words of the filter window `which` applies, as its tag shows them;
/// none while it shows every workspace. A workspace or project nobody names
/// any more is counted, never given a made-up name.
pub(crate) fn tag(s: &App, which: impl Which) -> Option<String> {
    let list = &s.windows.get(which).rail_list;
    if list.is_all() {
        return None;
    }
    let tree = Tree::new(&s.model, s.data.projects.registry.as_ref(), &list.choices);
    list.tag(&tree)
}

/// How high the header of window `which` stands: collapsed, open, or open
/// with the filter's tag under it. The tag belongs to the Fonsos, so the
/// Sessions list leaves it out while keeping the filter.
pub(crate) fn height(s: &App, which: impl Which) -> f32 {
    let window = s.windows.get(which);
    if !*window.rail_open {
        RAIL_HEAD_COLLAPSED
    } else if window.rail_list.is_all() || window.quick_sessions.sessions {
        RAIL_HEAD
    } else {
        RAIL_HEAD_TAGGED
    }
}

/// The header for the window drawn.
pub(crate) fn draw(s: &InWindow) -> El {
    if *s.window().rail_open {
        open(s)
    } else {
        collapsed(s)
    }
}

/// Fonsos always has a live list. Sessions is exposed to screen readers but,
/// in a window that doesn't offer it, is neither a keyboard stop nor
/// pressable. Every window of a `sessions-preview` build offers it, and in
/// an ordinary build only a window a test opens does
/// ([`crate::source::quick_sessions::WindowChoice::offered`]); there both
/// choices are controls, and pressing one switches the rail's list without
/// touching the page, its history or the Fonso filter.
fn list_switch(s: &InWindow) -> El {
    let p = &s.palette;
    let choice = &*s.window().quick_sessions;
    let sessions = choice.sessions;
    // A window showing Sessions can always go back to its Fonsos.
    let offered = choice.offered || sessions;
    let segment = |key: &'static str, words: &'static str, selected: bool, live: bool| {
        let choice = row()
            .key(key)
            .role("radio")
            .label(words)
            .checked(selected)
            .child(
                text(words)
                    .font(if selected { RAIL_SORT } else { LABEL })
                    .color(if selected { p.ink } else { p.ink_3 })
                    .nowrap()
                    .a11y_hidden(),
            );
        let choice = crate::ui::switch_segment(choice, selected, p)
            .px(S2)
            .w(0.)
            .grow(1.)
            .h(CONTROL_FILTER - S4);
        if !live {
            choice.disabled(true).help("Sessions aren’t available yet.")
        } else if offered {
            choice
                .focusable(true)
                .keyboard_focus_only()
                .preserve_focus_on_press(true)
                .on_press(move |s: &mut App, tx: &mut Tx| show_list(s, key == SESSIONS, tx))
        } else {
            choice
        }
    };
    crate::ui::switch(p)
        .key("rail-list-switch")
        .role("radiogroup")
        .label("Show in the sidebar")
        .h(CONTROL_FILTER)
        .grow(1.)
        .min_w(0.)
        .fill(p.neutral_wash)
        .child(segment(FONSOS, TITLE_WORDS, !sessions, true))
        .child(segment(SESSIONS, "Sessions", sessions, offered))
}

/// The list switch's two choices.
pub(super) const FONSOS: &str = "rail-show-alfonsos";
pub(super) const SESSIONS: &str = "rail-show-sessions";

/// Shows the Sessions list, or the Fonsos, in the window the press came
/// from. Sessions is chosen only in a window that offers it.
fn show_list(s: &mut App, sessions: bool, tx: &mut Tx) {
    let which = tx.window_key().map(str::to_owned);
    let window = s.windows.get_mut(which.as_deref());
    let choice = Shown::peek(&window.quick_sessions);
    if choice.sessions == sessions || (sessions && !choice.offered) {
        return;
    }
    tx.instant();
    window.quick_sessions.sessions = sessions;
    // The keyboard stays on the switch, on the choice now shown.
    crate::ui::focus(tx, if sessions { SESSIONS } else { FONSOS });
}

/// The open rail's header: the list switch, Filter and sort (Sort sessions
/// by, on the Sessions list), and New, then the filter's tag while one is
/// applied and the Fonsos show.
fn open(s: &InWindow) -> El {
    let p = &s.palette;
    let sessions = s.window().quick_sessions.sessions;
    let tag = if sessions { None } else { tag(s, s.id()) };
    let window = s.id();
    let filter_open = s.window().rail_panel.opened_by(FILTER_BUTTON);
    let (filter_words, popup) = if sessions {
        (panel::SORT_WORDS, HasPopup::Menu)
    } else {
        (crate::rail::panel::filter::TITLE_WORDS, HasPopup::Dialog)
    };
    let filter = row()
        .key(FILTER_BUTTON)
        .role("button")
        .label(filter_words)
        .help(filter_words)
        .has_popup(popup)
        .expanded(filter_open)
        .controls(PANEL)
        .focusable(true)
        .keyboard_focus_only()
        .preserve_focus_on_press(true)
        .size(CONTROL_FILTER, CONTROL_FILTER)
        .center()
        .radius(RADIUS_RAIL_CONTROL)
        .fill(panel::pressed_fill(s, window, FILTER_BUTTON))
        .hover_fill(p.sheet_2)
        .child(
            icon(
                &icons::SLIDERS_HORIZONTAL,
                GLYPH,
                // The same tint as the tag's while a filter is applied.
                if tag.is_some() { p.link_ink } else { p.ink_2 },
            )
            .key(FILTER_GLYPH)
            .a11y_hidden(),
        )
        .on_press(move |s: &mut App, tx: &mut Tx| {
            if sessions {
                panel::toggle_sort(s, FILTER_BUTTON, tx);
            } else {
                panel::toggle_filter(s, FILTER_BUTTON, tx);
            }
        });
    let new_open = s.window().rail_panel.opened_by(NEW_BUTTON);
    let new = row()
        .key(NEW_BUTTON)
        .role("button")
        .label("New")
        .help("New")
        .has_popup(HasPopup::Menu)
        .expanded(new_open)
        .controls(PANEL)
        .focusable(true)
        .keyboard_focus_only()
        .preserve_focus_on_press(true)
        .size(CONTROL_FILTER, CONTROL_FILTER)
        .center()
        .radius(RADIUS_RAIL_CONTROL)
        .fill(p.raised)
        .hover_fill(p.sheet_2)
        .box_shadow(rune::Shadow {
            spread: 1.,
            color: p.ink.alpha(0.07),
            ..Default::default()
        })
        .box_shadow(rune::Shadow {
            y: 1.,
            blur: 2.,
            color: p.shadow.alpha(0.07),
            ..Default::default()
        })
        .child(icon(&icons::PLUS, GLYPH, p.ink).a11y_hidden())
        .on_press(|s: &mut App, tx: &mut Tx| panel::toggle_new(s, NEW_BUTTON, tx));
    let tools = row()
        .key("rail-tools")
        .w_full()
        .h(CONTROL_LARGE)
        .gap(S4)
        .center_y()
        .child(list_switch(s))
        .child(filter)
        .child(new);
    col()
        .key(HEAD)
        .w_full()
        .h(if tag.is_some() {
            RAIL_HEAD_TAGGED
        } else {
            RAIL_HEAD
        })
        .pt(S4)
        .px(RAIL_INSET)
        .child(tools)
        .children(tag.map(|words| tag_row(s, words)))
}

/// The tag of the applied filter: what it shows, and an X that shows every
/// workspace again at once, keeping the order.
fn tag_row(s: &InWindow, words: String) -> El {
    let p = &s.palette;
    let drawn = s.window().rail_list.choices.clone();
    let clear = row()
        .key(crate::rail::clear_key(TAG_CLEAR, &drawn))
        .role("button")
        .label(crate::rail::CLEAR_FILTERS)
        .help(crate::rail::CLEAR_FILTERS)
        .focusable(true)
        .keyboard_focus_only()
        .preserve_focus_on_press(true)
        .size(RAIL_TAG_CLEAR, RAIL_TAG_CLEAR)
        .center()
        .child(icon(&icons::X, 12., p.link_ink).a11y_hidden())
        .on_press(move |s: &mut App, tx: &mut Tx| {
            let held = tx.focused().is_some_and(|key| key.starts_with(TAG_CLEAR));
            crate::rail::clear_filters(s, tx, &drawn);
            // The X goes with the filter: the keyboard it held moves to
            // Filter and sort beside where it was.
            if held {
                crate::ui::focus(tx, FILTER_BUTTON);
            }
        });
    row()
        .key(TAG)
        .role("group")
        .label(words.clone())
        .h(RAIL_TAG)
        .mt(RAIL_HEAD_GAP)
        .mx(RAIL_TAG_INSET - RAIL_INSET)
        .pl(S2)
        .gap(S6)
        .center_y()
        .min_w(0.)
        .child(icon(&icons::LIST_FILTER, SMALL_GLYPH, p.link_ink).a11y_hidden())
        .child(
            text(words)
                .font(META)
                .color(p.link_ink)
                .truncate()
                .min_w(0.)
                .shrink()
                .a11y_hidden(),
        )
        .child(clear)
}

/// The collapsed rail's header: one button, named for the list and any
/// filter applied, which opens the menu of Filter and sort, and New.
fn collapsed(s: &InWindow) -> El {
    let p = &s.palette;
    let tag = tag(s, s.id());
    let spoken = match &tag {
        Some(words) => format!("{TITLE_WORDS}, {words}"),
        None => TITLE_WORDS.to_owned(),
    };
    let pressed = s.window().rail_panel.opened_by(LISTS_BUTTON);
    let button = row()
        .key(LISTS_BUTTON)
        .role("button")
        .label(spoken.clone())
        .help(spoken)
        .has_popup(HasPopup::Menu)
        .expanded(pressed)
        .controls(PANEL)
        .focusable(true)
        .keyboard_focus_only()
        .preserve_focus_on_press(true)
        .w(RAIL_LIST_BUTTON)
        .h(CONTROL_LARGE)
        .gap(S4)
        .center()
        .radius(RADIUS_RAIL_CONTROL)
        .fill(panel::pressed_fill(s, s.id(), LISTS_BUTTON))
        .hover_fill(p.sheet_2)
        .border(
            1.,
            if pressed {
                p.ink.alpha(0.02)
            } else {
                Color::TRANSPARENT
            },
        )
        .border_layout()
        .child(
            icon(
                &icons::USERS,
                LIST_GLYPH,
                if tag.is_some() { p.link_ink } else { p.ink_2 },
            )
            .key(LISTS_GLYPH)
            .a11y_hidden(),
        )
        .child(icon(&icons::CHEVRON_DOWN, CHEVRON, p.ink_3).a11y_hidden())
        .on_press(panel::toggle_lists);
    col()
        .key(HEAD)
        .w_full()
        .h(RAIL_HEAD_COLLAPSED)
        .pt(S4)
        .items_center()
        .child(button)
}
