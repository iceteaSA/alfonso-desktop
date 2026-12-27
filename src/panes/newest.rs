//! A button over a conversation viewport, with no room of its own in the list.

use std::cell::Cell;
use std::rc::Rc;

use alfonso_core::panes::newest::{Conversation, offered};
use rune::{Cursor, El, Tracked, Tx, row};

use crate::icons;
use crate::palette::Palette;
use crate::state::App;
use crate::ui::{icon, pressable};

const BOTTOM: f32 = 10.;
const BORDER: f32 = 1.;
/// The button's circle, across.
const ROUND: f32 = 32.;

/// How much of the viewport's bottom edge the button needs clear.
pub(crate) const RESERVED: f32 = BOTTOM + ROUND;

/// Takes the viewport `scope` to its newest message, for the button and for
/// the keyboard's way there. Rune glides it there on its own spring for a
/// short trip; a long one first jumps to two viewports above the end, so a
/// list that builds only the rows near sight never builds those in between.
/// It measures the last rows before it starts, so it lands exactly on the
/// end. Under reduced motion, or in a window drawn with motion off, Rune
/// lands it at once.
pub(crate) fn go(tx: &mut Tx, scope: impl Into<String>) {
    tx.scroll_to_bottom(scope);
}

/// Tracks only visibility changes, separately from the data a list draws.
#[derive(Clone, Default)]
pub(crate) struct AtEnd(Rc<Tracked<Cell<Option<bool>>>>);

impl AtEnd {
    pub(crate) fn offered(&self) -> bool {
        offered(self.0.get())
    }

    pub(crate) fn watch(&self, viewport: El) -> El {
        let at_end = self.clone();
        viewport.on_at_bottom_if(move |_: &mut App, at| at_end.note(at))
    }

    pub(crate) fn note(&self, at: bool) -> bool {
        let before = self.0.replace(Some(at));
        let changed = offered(before) != offered(Some(at));
        if changed {
            Tracked::touch(&self.0);
        }
        changed
    }
}

/// The button: a frosted circle with an arrow to the newest end, so the conversation
/// shows through it, blurred. It stands centred over the bottom of the
/// viewport `scope`, `below_viewport` points above its parent's bottom
/// edge.
pub(crate) fn draw(
    p: &Palette,
    key: impl Into<String>,
    scope: impl Into<String>,
    position: (Conversation, f32),
    action: impl Fn(&mut App, &mut Tx) + Clone + 'static,
) -> El {
    let (conversation, below_viewport) = position;
    let tab_stop = matches!(conversation, Conversation::Ask);
    let arrow = icon(&icons::ARROW_UP, 15., p.ink);
    let button = row()
        .key(key.into())
        .role("button")
        .label(conversation.jump_label())
        .focusable(tab_stop)
        .keyboard_focus_only()
        .cursor(Cursor::Pointer)
        .size(ROUND, ROUND)
        .center()
        .radius(ROUND / 2.)
        .backdrop_blur(10.)
        .fill(p.newest_round_glass)
        .border(BORDER, p.ink.alpha(0.08))
        .border_layout()
        .shadow(4., 14., p.shadow.alpha(0.10))
        .child(if conversation.newest_first() {
            arrow
        } else {
            arrow.rotate(std::f32::consts::PI)
        });
    // Over its own siblings only (the list, and in an ask the message box):
    // raised above the whole window, it would also show through a dialog
    // opened over the conversation, and take that dialog's presses.
    row()
        .pin(Some(0.), None, Some(0.), Some(BOTTOM + below_viewport))
        .paint_order(1)
        .justify_center()
        .child(pressable(button.wheel_scrolls(scope), action))
}
