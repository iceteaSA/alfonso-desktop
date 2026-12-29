use rune::{Key, KeyEvent, TextEdit, Tx};

use super::chat_ref::ChatRef;
use super::{composer, shortcuts};
use crate::composer_mentions::BoxAt;
use crate::holder::pane_key;
use crate::panes::room_posts;
use crate::source::quick_sessions::area;
use crate::state::App;
use crate::views::{Component, NodeView};
use crate::voice::VoiceBox;

/// Routes text before pane and window shortcuts when a click put focus on the pane itself.
pub(crate) fn key(s: &mut App, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let Key::Text(text) = &ev.key else {
        return false;
    };
    let mods = ev.mods;
    if mods.cmd
        || mods.ctrl
        || mods.alt
        || mods.logo
        || text == " "
        || text.is_empty()
        || text.chars().any(char::is_control)
    {
        return false;
    }
    let which = s.windows.id_of(tx.window_key());
    let window = s.windows.get(which);
    if !*window.pointer_led || tx.focus_visible() || window.dialog.is_some() {
        return false;
    }
    let on_pane = |pane| tx.focused() == Some(pane_key(pane).as_str());
    if s.covered(which) {
        let Some(visit) = area::visit(s, which) else {
            return false;
        };
        let Some(pane) = visit.chat_shown().filter(|&pane| on_pane(pane)) else {
            return false;
        };
        let chat = ChatRef::Quick(&visit.shown.chat);
        let spot = shortcuts::voice_spot(which, pane, chat);
        if window.quick_look.as_ref().is_some_and(|look| !look.gone)
            && composer::takes_words(s, chat)
            && s.voice.held(&spot.at).is_none()
        {
            let chat = chat.owned();
            let chat = chat.as_ref();
            append(composer::draft_field(s, which, chat, None), ev);
            composer::keep_draft(s, which, chat);
            tx.clear_text_selection();
            crate::ui::focus(tx, spot.field);
        }
        return true;
    }

    if window.layout.on || *window.pane_letters {
        return false;
    }
    let Some(pane) = window.focused_pane.filter(|&pane| on_pane(pane)) else {
        return false;
    };
    let root = &s.view_of(which).root;
    let at = match root.pane_tabs(pane).map(|(component, _)| component) {
        Some(Component::Chat) => root.pane_subject(pane).and_then(|(_, agent)| {
            let spot = shortcuts::voice_spot(which, pane, ChatRef::Agent(agent));
            (s.voice.held(&spot.at).is_none() && composer::takes_words(s, ChatRef::Agent(agent)))
                .then(|| BoxAt::Chat {
                    pane,
                    agent: agent.to_owned(),
                })
        }),
        Some(Component::Room) => room_posts::typing_room(s, which, pane).and_then(|room| {
            let room = room.id;
            s.voice
                .held(&VoiceBox::Room { room: room.clone() })
                .is_none()
                .then_some(BoxAt::Room { pane, room })
        }),
        _ => return false,
    };
    if let Some(at) = at
        && let Some(edit) = at.edit(s, which)
    {
        append(edit, ev);
        at.edited(s, which);
        tx.clear_text_selection();
        crate::ui::focus(tx, at.key());
    }
    true
}

fn append(edit: &mut TextEdit, ev: &KeyEvent) {
    // The first key arrives before the field has focus. Use the normal edit history for it too.
    edit.set_caret(edit.text.len());
    edit.key(ev, None);
}
