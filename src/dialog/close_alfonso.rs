use std::time::{Duration, Instant};

use alfonso_core::app_update::{CLOSE_ANYWAY, CLOSE_TITLE, KEEP_OPEN};
use rune::{El, ScrollSpec, Tx, col, el, text};

use super::{BODY_TAB, Foot, Head, Weight, foot_action, head_icon_button};
use crate::state::{App, InWindow, WindowId};
use crate::ui::scale::{QUESTION, S4, S16};

const KEEP: &str = "close-keep-open";
const CONFIRM: &str = "close-anyway";
// A held shortcut or a double click can repeat before the person can read the question.
const REPEAT_WAIT: Duration = Duration::from_secs(1);

#[derive(Clone, Copy)]
pub(crate) enum Request {
    Close,
    Quit,
}

#[derive(Clone, Copy)]
pub(crate) struct Question {
    request: Request,
    opened_at: Instant,
}

pub(crate) fn ask(s: &mut App, window: WindowId, request: Request, tx: &mut Tx) -> bool {
    let now = crate::gate::now(s);
    if let Some(question) = s.windows.iter().find_map(|window| *window.close_question) {
        return now.duration_since(question.opened_at) < REPEAT_WAIT;
    }
    if crate::unfinished::list(s).is_empty() {
        return false;
    }
    // Replacing a dialog or putting it on the reader stack can stop work
    // in that dialog. The close question must leave it running.
    *s.windows.get_mut(window).close_question = Some(Question {
        request,
        opened_at: now,
    });
    tx.focus_window(s.windows.key(window));
    tx.instant();
    true
}

fn keep_open(s: &mut App, tx: &mut Tx) {
    *s.windows.get_mut(tx.window_key()).close_question = None;
    tx.instant();
}

fn confirm(s: &mut App, tx: &mut Tx) {
    let Some(question) = *s.windows.get(tx.window_key()).close_question else {
        return;
    };
    if crate::gate::strays(s, tx) {
        return;
    }
    keep_open(s, tx);
    if crate::unfinished::list(s).is_empty() {
        return;
    }
    match question.request {
        Request::Close => crate::placement::close_anyway(s, tx),
        Request::Quit => tx.quit(),
    }
}

pub(crate) fn poll(s: &mut App, tx: &mut Tx) -> bool {
    if s.windows.get(tx.window_key()).close_question.is_some()
        && crate::unfinished::list(s).is_empty()
    {
        keep_open(s, tx);
        return true;
    }
    false
}

pub(crate) fn draw(s: &InWindow) -> Option<El> {
    (*s.window().close_question)?;
    let lines = crate::unfinished::list(s);
    if lines.is_empty() {
        return None;
    }
    let p = &s.palette;
    let width = 400.;
    let dismiss = head_icon_button(
        s,
        "close-question-dismiss",
        KEEP_OPEN,
        &crate::icons::X,
        false,
        keep_open,
    );
    let head = Head::new(s, CLOSE_TITLE).draw_with_close(s, width, Some(dismiss));
    let mut foot = Foot::new([]);
    foot.escape_action(KEEP_OPEN);
    let focusable = |control: El| {
        control
            .tab_index(BODY_TAB)
            .focusable(true)
            .keyboard_focus_only()
    };
    foot.actions.push(
        foot_action(s, KEEP, KEEP_OPEN, Weight::Primary)
            .bind(|control| crate::ui::pressable(focusable(control).autofocus(), keep_open)),
    );
    foot.actions.push(
        foot_action(s, CONFIRM, CLOSE_ANYWAY, Weight::PlainDanger)
            .bind(|control| crate::ui::pressable(focusable(control), confirm)),
    );
    let body = col()
        .w_full()
        .padding(S16)
        .gap(S4)
        .min_h(0.)
        .shrink()
        .scroll(ScrollSpec::default())
        .children(lines.into_iter().map(|one| {
            text(one.words())
                .font(QUESTION)
                .color(p.ink_2)
                .min_w(0.)
                .wrap()
        }));
    let surface = col()
        .key("close-question-surface")
        .role("dialog")
        .label(CLOSE_TITLE)
        .w_full()
        .max_w(width)
        .min_h(0.)
        .shrink()
        .fill(p.sheet)
        .radius(super::FRAME_RADIUS)
        .clip_rounded(super::FRAME_RADIUS)
        .child(head)
        .child(body)
        .child(foot.draw(s, width).shrink_by(0.))
        .modal_tx(false, keep_open);
    Some(
        el().key("close-question")
            .absolute(0., 0.)
            .w_full()
            .h_full()
            .child(
                el().absolute(0., 0.)
                    .w_full()
                    .h_full()
                    .fill(p.overlay)
                    .a11y_hidden(),
            )
            .child(col().w_full().h_full().padding(S16).center().child(surface)),
    )
}

pub(crate) const SCENES: &[crate::Scene] = &[("app-close-question", |s| {
    crate::panes::settings::scene(s, crate::panes::settings::Scene::Changed);
    super::restart::scenes::record(s);
    *s.windows.scene_mut().close_question = Some(Question {
        request: Request::Close,
        opened_at: crate::gate::now(s),
    });
})];
