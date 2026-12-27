//! Drawing the preview: its toolbar above the paper, and on the paper the
//! pages in sight, each where the view puts it. Pages out of sight are not
//! built, so a document of thousands of pages builds no more than one of a
//! few.

use alfonso_core::panes::pdf::{
    View,
    preview::{self as rules, Status},
    toolbar::{self, Toolbar, Widths},
};
use rune::{El, Icon, TextStyle, Tx, col, el, row, text};

use super::{Action, Place, Preview};
use crate::state::{App, InWindow};
use crate::ui::kit;
use crate::ui::scale::{CONTROL_SMALL, LABEL, S4, S8, S16};
use crate::{icons, panes::reader::say};

/// The widest zoom the toolbar shows, to measure its group by.
const WIDEST_ZOOM: &str = "300%";

/// The paper's key, which takes the keyboard.
pub(super) fn paper_key(key: u64) -> String {
    format!("pdf-paper-{key}")
}

/// The preview, `width` points wide. The first draw notes that the preview
/// is shown and wakes the poll, which asks for the page sizes; a draw asks
/// the renderer for nothing itself.
pub(crate) fn draw(s: &InWindow, preview: &Preview, width: f32, place: Place) -> El {
    if !preview.shown.replace(true) {
        s.pdf.wake();
    }
    let key = preview.key;
    let words = match preview.rules.status() {
        Status::Open(view) => {
            return frame(key)
                .child(toolbar(s, view, key, width, place))
                .child(paper(s, preview, Some(view), place));
        }
        Status::Opening => rules::OPENING,
        Status::FileFailed => rules::file_failed(preview.open_in),
        Status::Unavailable => rules::UNAVAILABLE,
    };
    frame(key).child(
        paper(s, preview, None, place).child(
            say(words, &s.palette)
                .key(format!("pdf-{key}-words"))
                .padding(S16),
        ),
    )
}

fn frame(key: u64) -> El {
    col()
        .key(format!("pdf-{key}"))
        .w_full()
        .grow(1.)
        .shrink()
        .min_w(0.)
        .min_h(0.)
}

/// The paper the pages lie on, which takes the wheel, drags and keys once
/// the page sizes are in.
fn paper(s: &InWindow, preview: &Preview, view: Option<&View>, place: Place) -> El {
    let key = preview.key;
    let p = &s.palette;
    let paper = col()
        .key(paper_key(key))
        .w_full()
        .grow(1.)
        .shrink()
        .min_w(0.)
        .min_h(0.)
        .clip_soft(0.)
        .fill(p.recessed)
        .on_layout_tx(move |s: &mut App, [_, _, w, h], tx| {
            super::resize(s, place, key, (w, h), tx);
        });
    let Some(view) = view else {
        return paper;
    };
    let pages = view.in_sight().filter_map(|page| {
        let [x, y, w, h] = view.page_rect(page)?;
        let sheet = el()
            .key(format!("pdf-{key}-page-{page}"))
            .absolute(x, y)
            .size(w, h);
        Some(if preview.rules.shows_failure(page) {
            // The centre of a tall or zoomed page may be far off screen.
            // Keep the page in place and centre the message in its visible part.
            let (width, height) = preview.pane?;
            let left = (-x).max(0.);
            let top = (-y).max(0.);
            let right = (width - x).min(w);
            let bottom = (height - y).min(h);
            sheet.fill(p.sheet).border(1., p.rule).child(
                col()
                    .absolute(left, top)
                    .size((right - left).max(0.), (bottom - top).max(0.))
                    .clip_soft(0.)
                    .center()
                    .px(S8)
                    .child(say(rules::PAGE_FAILED, p).key(format!("pdf-{key}-page-{page}-failed"))),
            )
        } else {
            sheet.pixels(preview.pictures.get(&page).unwrap_or(&preview.paper))
        })
    });
    paper
        .role("group")
        .label(rules::label(preview.open_in))
        .focusable(true)
        .on_key(move |s: &mut App, event, tx| super::key(s, place, key, event, tx))
        .on_wheel(move |s: &mut App, event, tx| super::wheel(s, place, key, event, tx))
        .on_drag(move |s: &mut App, event, tx| super::drag(s, place, key, event, tx))
        .children(pages)
}

fn measure(words: &str, style: TextStyle) -> f32 {
    rune::text::measure(words, &[], style, None).0.ceil()
}

/// The toolbar, in the widest form that fits `width`: both groups on one
/// row, the zoom group on a second row, or icons and a short count.
fn toolbar(s: &InWindow, view: &View, key: u64, width: f32, place: Place) -> El {
    let p = &s.palette;
    let count = view.count();
    let fit_words = s.kit.ty.text_xsmall_medium;
    let widths = Widths {
        pane: width - 2. * S8,
        pages: 2. * CONTROL_SMALL + measure(&toolbar::widest_page_label(count), LABEL) + 2. * S4,
        zoom: 2. * CONTROL_SMALL
            + measure(WIDEST_ZOOM, LABEL)
            + measure(rules::FIT_WIDTH, fit_words)
            + 2. * S16
            + 3. * S4,
        gap: S16,
    };
    let form = toolbar::toolbar(widths);
    let compact = form == Toolbar::Compact;
    let tool = |suffix: &str, name: &'static str, glyph: &'static Icon, enabled, action| {
        kit::icon_button(s, name, glyph, false, enabled, move |s, tx: &mut Tx| {
            super::act(s, place, key, action, tx);
        })
        .key(format!("pdf-{key}-{suffix}"))
        .help(name)
        .press_on_return()
    };
    let words = |suffix: &str, words: String| {
        text(words)
            .key(format!("pdf-{key}-{suffix}"))
            .font(LABEL)
            .color(p.ink_2)
            .nowrap()
    };
    let count_words = if compact {
        toolbar::compact_page_label(view.page(), count)
    } else {
        toolbar::page_label(view.page(), count)
    };
    let pages = row()
        .center_y()
        .gap(S4)
        .child(tool(
            "previous",
            rules::PREVIOUS_PAGE,
            &icons::CHEVRON_UP,
            view.can_go_previous(),
            Action::Previous,
        ))
        .child(words("count", count_words))
        .child(tool(
            "next",
            rules::NEXT_PAGE,
            &icons::CHEVRON_DOWN,
            view.can_go_next(),
            Action::Next,
        ));
    let fit = if compact {
        tool(
            "fit",
            rules::FIT_WIDTH,
            &icons::MAXIMIZE_2,
            !view.fits(),
            Action::Fit,
        )
    } else {
        crate::ui::action::compact(s, rules::FIT_WIDTH, None, !view.fits(), move |s, tx| {
            super::act(s, place, key, Action::Fit, tx);
        })
        .key(format!("pdf-{key}-fit"))
        .press_on_return()
    };
    let zoom = row()
        .center_y()
        .gap(S4)
        .child(tool(
            "zoom-out",
            rules::ZOOM_OUT,
            &icons::MINUS,
            view.can_zoom_out(),
            Action::ZoomOut,
        ))
        .child(words("zoom", view.zoom_label()))
        .child(tool(
            "zoom-in",
            rules::ZOOM_IN,
            &icons::PLUS,
            view.can_zoom_in(),
            Action::ZoomIn,
        ))
        .child(fit);
    let bar = match form {
        Toolbar::Row => row()
            .center_y()
            .justify_between()
            .gap(S16)
            .child(pages)
            .child(zoom),
        Toolbar::TwoRows => col()
            .gap(S4)
            .child(pages)
            .child(row().w_full().justify_end().child(zoom)),
        // Every control stays reachable however narrow the pane: what
        // doesn't fit goes to the next line.
        Toolbar::Compact => row()
            .center_y()
            .justify_between()
            .flex_wrap()
            .gap(S4)
            .child(pages)
            .child(zoom),
    };
    bar.key(format!("pdf-{key}-toolbar"))
        .w_full()
        .min_w(0.)
        .px(S8)
        .py(S4)
}
