//! The quick-session area, drawn in the window's main area in place of its
//! page while it stands ([`crate::source::quick_sessions::area`]), and its
//! keys. While it shows neither a form nor a chat and the window's Sessions
//! list is a finished read with no sessions, it says so and offers a new
//! quick session. A form shows its heading here; its fields are drawn by
//! [`crate::rail::quick_form`]. A session is drawn in panes, as a page is
//! ([`crate::holder`]), with a pane's own keys.
//!
//! The window's frame asks this module what to draw ([`view`]), whether the
//! page's title tab shows as chosen ([`stands`]), which keys the status bar
//! names ([`hints`]), and what Return, Escape ([`key`]) and the window's Back
//! ([`back`]) do while the area stands.

use alfonso_core::input::{self, Does};
use alfonso_core::panes::quick_sessions::OpenDraftId;
use rune::{Align, Cx, El, Key, KeyEvent, Mods, ScrollSpec, TextStyle, Tx, col, el, row, text};
use rune_kit::ScrollBar as _;

use crate::palette::Palette;
use crate::rail::{panel, quick_form, quick_personas, quick_replace};
use crate::shell::{PANE_INSET, VIEW_INSET};
use crate::source::quick_sessions::area::{self, Showing};
use crate::source::quick_sessions::forms::Keys;
use crate::source::quick_sessions::saves;
use crate::state::{App, InWindow, Which};
use crate::ui::SEMIBOLD;
use crate::ui::action::{self, Size, Weight};
use crate::ui::scale::{ACTION_LABEL, ACTION_ROW_INSET, BODY, PAGE, RADIUS_PANEL, S6};

pub(crate) use crate::source::quick_sessions::area::stands;

/// The area, in the main area's place.
pub(crate) const AREA: &str = "quick-area";
/// The sheet the area draws on, as a page's pane lies on the window.
pub(crate) const SHEET: &str = "quick-area-sheet";
/// The column of words saying there are no quick sessions, and its button.
pub(crate) const COLUMN: &str = "quick-area-column";
pub(crate) const NEW: &str = "quick-area-new";
/// The column a first message's form is drawn in, and what scrolls it where
/// the sheet is too low for it.
pub(crate) const FORM: &str = "quick-area-form";
const FORM_SCROLL: &str = "quick-area-form-scroll";

/// What the panel and the form say.
pub(crate) const EMPTY_TITLE: &str = "No quick sessions yet";
pub(crate) const EMPTY_ABOUT: &str =
    "Choose an approved project folder and send a message to start a chat without hiring a Fonso.";
pub(crate) const NEW_WORDS: &str = "New quick session\u{2026}";
pub(crate) const FORM_TITLE: &str = "New quick session";
pub(crate) const FORM_ABOUT: &str =
    "Each persona has its own instructions and tools. The chat stays until you delete it.";

/// The column's measures. The column is at most this wide, and keeps this much room
/// from each side of a narrower sheet.
const COLUMN_WIDTH: f32 = 640.;
const COLUMN_MARGIN: f32 = 26.;
/// A window at most this high sets the title smaller and the room under
/// the words tighter, so the panel stays clear of the window's edges.
const SHORT_WINDOW: f32 = 700.;
const TITLE_LINE: f32 = 28.8;
const SHORT_TITLE_SIZE: f32 = 19.;
const SHORT_TITLE_LINE: f32 = 27.36;
/// The title of the panel and of the form, and its smaller face.
const TITLE: TextStyle = PAGE.lh(TITLE_LINE);
const SHORT_TITLE: TextStyle = TextStyle::new(SHORT_TITLE_SIZE, SEMIBOLD).lh(SHORT_TITLE_LINE);
/// The sentence under a title, and the room under it before the button.
const ABOUT: TextStyle = BODY.lh(ABOUT_LINE);
const ABOUT_LINE: f32 = 19.;
const ABOUT_BELOW: f32 = 20.;
const SHORT_ABOUT_BELOW: f32 = 13.;
/// The new session button's width, which its words fit.
const NEW_WIDTH: f32 = 140.;

/// The area for the window drawn, while it stands and shows no session;
/// `None` leaves the main area to the panes of the session or of the page.
pub(crate) fn view(s: &InWindow, cx: &Cx<App>) -> Option<El> {
    let which = s.id();
    let showing = area::showing(s, which).filter(|showing| *showing != Showing::Chat)?;
    let p = &s.palette;
    let short = cx.window_size().1 <= SHORT_WINDOW;
    let body = area::empty(s, which).then(|| empty(p, short));
    let sheet = col()
        .key(SHEET)
        .w_full()
        .h_full()
        .radius(RADIUS_PANEL)
        .fill(p.sheet)
        .border(1., p.pane_rule)
        .border_layout()
        // The same edge a page's pane has on the window's ground.
        .box_shadow(rune::Shadow {
            y: 1.,
            blur: 2.,
            color: p.shadow.alpha(0.04),
            ..rune::Shadow::default()
        })
        .clip_rounded(RADIUS_PANEL);
    let sheet = match showing {
        Showing::Form(id) => sheet.child(form(s, id, short)),
        _ => sheet.center().children(body),
    };
    Some(
        el().key(AREA)
            .grow(1.)
            .shrink()
            .h_full()
            .pr(VIEW_INSET)
            .child(col().w_full().h_full().padding(PANE_INSET).child(sheet)),
    )
}

/// A column of fixed width, in the middle of the sheet.
fn column(key: &'static str) -> (El, El) {
    let frame = row().w_full().px(COLUMN_MARGIN).justify_center();
    let column = col().key(key).w_full().max_w(COLUMN_WIDTH);
    (frame, column)
}

/// The title, in the window's face for its height.
fn title(words: &'static str, short: bool, p: &Palette) -> El {
    text(words)
        .font(if short { SHORT_TITLE } else { TITLE })
        .color(p.ink)
        .role("heading")
        .label(words)
}

/// The sentence under a title, quieter than the title.
fn about(words: &'static str, p: &Palette) -> El {
    text(words).font(ABOUT).color(p.ink_3).wrap().mt(S6)
}

/// The panel saying the window has no quick sessions, and its button.
fn empty(p: &Palette, short: bool) -> El {
    let (frame, column) = column(COLUMN);
    // The button's width, with a row's closer inset so the words fit in the app's
    // face; wider only if they still would not, never cut.
    let words = rune::text::measure(NEW_WORDS, &[], ACTION_LABEL, None)
        .0
        .ceil();
    let button = action::button(p, NEW_WORDS, Weight::Primary, Size::Form, true)
        .key(NEW)
        .w(NEW_WIDTH.max(words + 2. * ACTION_ROW_INSET))
        .px(ACTION_ROW_INSET)
        .on_press(start);
    frame.child(
        column
            .items_center()
            .child(title(EMPTY_TITLE, short, p).align(Align::Center).w_full())
            .child(
                about(EMPTY_ABOUT, p)
                    .align(Align::Center)
                    .w_full()
                    .mb(if short {
                        SHORT_ABOUT_BELOW
                    } else {
                        ABOUT_BELOW
                    }),
            )
            .child(button),
    )
}

/// The first message's form: its heading and what a session is, then its
/// fields. It stands in the middle of the sheet, and scrolls where the sheet
/// is too low for all of it.
fn form(s: &InWindow, id: OpenDraftId, short: bool) -> El {
    let p = &s.palette;
    let (frame, column) = column(FORM);
    let frame = frame.child(
        column
            .child(title(FORM_TITLE, short, p))
            .child(about(FORM_ABOUT, p).w_full().mb(if short {
                SHORT_ABOUT_BELOW
            } else {
                ABOUT_BELOW
            }))
            .children(quick_form::draw(s, id, short)),
    );
    col()
        .key(FORM_SCROLL)
        .w_full()
        .h_full()
        .min_h(0.)
        .scroll(ScrollSpec::default())
        .child(col().w_full().grow(1.).justify_center().child(frame))
        .scroll_bar(&s.kit)
}

/// The status bar's keys while the area shows a form or that there are no
/// sessions, in place of a pane's; the bar names the window's shortcut-key
/// commands after them. A session's panes have a pane's own keys instead.
pub(crate) fn hints(s: &InWindow) -> Option<Vec<(String, &'static str)>> {
    let which = s.id();
    let showing = area::showing(s, which)?;
    // Over the sheet that deletes a session, or the one that changes the
    // personas, the sheet's one key of its own. In that one's list of
    // personas it goes back to the three.
    let dialog = s.window().dialog.as_ref();
    let leaves = dialog
        .and_then(crate::rail::quick_delete::opened)
        .map(|sheet| sheet.leaves())
        .or_else(|| {
            dialog
                .and_then(saves::opened)
                .map(|sheet| match sheet.replacing() {
                    Some(_) => quick_replace::BACK_WORDS,
                    None => quick_personas::CANCEL_WORDS,
                })
        });
    if let Some(leaves) = leaves {
        return Some(vec![("Esc".to_owned(), leaves)]);
    }
    if showing == Showing::Chat {
        return None;
    }
    let mut hints = vec![("Tab".to_owned(), "Next control")];
    if area::empty(s, which) {
        hints.push(("Return".to_owned(), "New session"));
    }
    let choice = &*s.window().quick_sessions;
    if let Showing::Form(_) = showing {
        if choice.form_keys == Keys::Checks {
            return Some(vec![("Return".to_owned(), quick_form::CHECK_AGAIN)]);
        }
        // As the person set Return and Shift+Return in Settings.
        let (sends, breaks) = if input::shift_return_does(s.input.plain) == Does::NewLine {
            ("Return", "Shift Return")
        } else {
            ("Shift Return", "Return")
        };
        if choice.form_keys == Keys::Sends {
            hints.push((sends.to_owned(), "Send"));
        }
        hints.push((breaks.to_owned(), "New line"));
        return Some(hints);
    }
    Some(hints)
}

/// The pane of the session window `which`'s area shows that has the
/// keyboard, itself or through a control inside it.
pub(crate) fn focused_pane(s: &App, which: impl Which) -> Option<u64> {
    area::visit(s, which)?.focused()
}

/// New quick session in the window `tx` runs in: the message written last
/// there and never sent, or else a blank form, in its area with the keyboard
/// in its message box.
pub(crate) fn start(s: &mut App, tx: &mut Tx) {
    let mut opened = None;
    s.cover_page(tx, |s, window| {
        opened = area::open_new(s, window);
        opened.is_some()
    });
    if let Some(id) = opened {
        tx.instant();
        crate::ui::focus_when_shown(tx, quick_form::words_key(id));
    }
}

/// Back in the window `tx` runs in: what its area showed before, or the
/// page under it. A form it goes back to has the keyboard in its message box
/// again.
pub(crate) fn back(s: &mut App, tx: &mut Tx) {
    area::back(s, tx.window_key());
    s.uncover(true, tx);
    if let Some(Showing::Form(id)) = area::showing(s, tx.window_key()) {
        crate::ui::focus_when_shown(tx, quick_form::words_key(id));
    }
    tx.instant();
}

/// The window's keys while its area shows a form or that there are no
/// sessions, once no focused control, open dialog, menu, list of choices or
/// rail panel took them: Return starts a new session where the panel says
/// there are none, and Escape goes Back. Over a session Escape is a pane's key, and one
/// nothing in the panes took does nothing: leaving the message box twice
/// must not leave the session, and with it a message still on its way.
pub(crate) fn key(s: &mut App, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let which = tx.window_key();
    if ev.mods != Mods::default() || matches!(area::showing(s, which), None | Some(Showing::Chat)) {
        return false;
    }
    let window = s.windows.get(which);
    if window.dialog.is_some()
        || window.menu.is_some()
        || crate::ui::picker::open_from(s, which, quick_form::PROJECT)
        || panel::holds_keys(s, which)
    {
        return false;
    }
    match ev.key {
        Key::Enter if area::empty(s, which) => {
            if !tx.key_repeat() {
                start(s, tx);
            }
            true
        }
        Key::Escape => {
            if !tx.key_repeat() {
                back(s, tx);
            }
            true
        }
        _ => false,
    }
}

/// The icon of the New menu's quick session line, from the bundled Lucide
/// set, which the app's fixed marks don't include.
pub(crate) fn new_icon() -> &'static rune::Icon {
    crate::icons::module_icon(Some("message-square-plus"))
}
