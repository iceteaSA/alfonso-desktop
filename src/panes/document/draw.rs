//! Drawing shared by the standalone and embedded document readers.

use std::{borrow::Cow, rc::Rc};

use alfonso_core::history::Document;
use alfonso_core::panes::document::source_rows::{self, SourceRow};
use alfonso_core::panes::document::{self as rules, FileCommand, ReaderBody, notes::sending};
use alfonso_core::wire::artifacts::Kind;
use alfonso_core::{links, menus};
use rune::{
    Color, Cursor, El, GrowthSpec, PointerPress, ScrollSpec, TextStyle, Tx, col, row, text,
};
use rune_kit::markdown::Markdown;

use super::{
    Body, Opened, active_mut, changes_view, comparison, front_matter, notes, open_file, open_link,
    outside, picture, retry, select, shown_origin,
};
use crate::panes::reader::{say, words};
use crate::state::InWindow;
use crate::ui::scale::{CONTROL_REGULAR, RADIUS_CONTROL, S2, S4, S6, S8, S10};
use crate::{
    dialog::{Foot, Frame, Ground, Head, frame_text, head_icon_control, line_width},
    icons,
    menu::{self, Item},
    panes::LINE_HEIGHT,
    source_syntax::SourceSyntax,
    state::App,
    ui::{MEDIUM, REGULAR, SEMIBOLD, icon},
};

// Line pitch of the source view.
const SOURCE_HEIGHT: f32 = 20.;
// The list mounts small blocks; each wrapped line in a block gets its own gutter cell.
pub(super) const SOURCE_BLOCK: usize = source_rows::LINES;
/// No wider than one character of the source's text.
const SOURCE_CHARACTER: f32 = 7.;
/// What the key of a line's text starts with, before the line's number.
const SOURCE_CODE: &str = "source-code-";
const PAD: f32 = 14.;
// Keep the existing measure of a line when the reader loses its inner card.
const TEXT_INSET: f32 = 18.;
const ASK_DOCUMENT: &str = "ask-document";

pub(crate) fn frame(s: &InWindow, view: &Opened, [wide, high]: [f32; 2]) -> Frame {
    let window = s.id();
    if let Some(folder) = &view.folder {
        return super::folder::frame(s, view, folder, [wide, high]);
    }
    let p = &s.palette;
    let width = s
        .documents
        .layout
        .width_for(rules::default_width(&view.document), wide);
    super::draw_width(s, width);
    let page = view.page_source().is_some();
    let first_face = first_face(view, page);
    let media = view.compare_from.is_none()
        && matches!(
            view.body,
            Body::Picture { .. } | Body::Video(_) | Body::Pdf(_)
        );
    let notes = visible_notes(view, page);
    let mut head = Head::new(s, as_it_is(&view.title))
        .key_title("document-name")
        .wrap_title();
    head.fill = Some(p.sheet);
    head.tile = Some(
        crate::panes::artifacts::tile::sized_file_tile(file_kind(view, page), p, 32., 8., 16.)
            .a11y_hidden(),
    );
    head.subtitle_content = (!view.detail.is_empty()).then(|| {
        frame_text(as_it_is(&view.detail), 12., 16., REGULAR, p.ink_3)
            .key("document-detail")
            .min_w(0.)
            .shrink()
            .truncate()
    });
    // A reader opened from a list of artifacts says first where its row
    // stands in the list, with the arrows to the rows either side.
    let stepping = super::listed::head(s, view);
    let stepping_width = stepping.as_ref().map_or(0., |(_, width)| *width);
    head.commands.extend(stepping.map(|(control, _)| control));
    if view.find.is_some() {
        let replacing = !rules::find::beside_title(
            width,
            find_fixed_width(true, first_face, notes.is_some()) + stepping_width,
        );
        if let Some(bar) = super::find::bar(s, view, replacing) {
            if replacing {
                head.title_replacement = Some(bar);
            } else {
                head.title_min_width = rules::find::TITLE_MIN_WIDTH;
                head.commands.push(bar);
            }
        }
    }
    // The comment on the whole document, which only Formatted offers, comes
    // first, so the Formatted / Source switch keeps its place when flipped.
    head.commands
        .extend(notes.map(|_move| whole_comment(s, true)));
    head.commands.extend(faces(s, view, page, true));
    head.commands.extend(github_link(s, view, true));
    head.commands.extend(file_commands(s, view, true));

    let foot_height = if notes.is_some() {
        45.
    } else {
        crate::dialog::FOOT_HEIGHT
    };
    // Give the frame the reader's window height, not one full height per body.
    let height = (rules::dialog_height(high) - head.height(width) - foot_height).max(0.);
    let mut notes_footer = None;
    let body = content(s, view, width, height, page, Some(&mut notes_footer));
    let find_hints = view.find_hints(view.field_focused());
    let file_actions = !s.windows.get(window).gate.looks_only() && view.file_job.is_none();
    let hints = if view.is_elsewhere() {
        rules::elsewhere_hints(file_actions)
    } else {
        rules::reader_hints_with_find(
            key_body(view, notes, notes_footer.as_ref()),
            view.attachment_history(&s.model.asks).is_some(),
            file_actions,
            find_hints,
        )
    };
    let mut foot = Foot::new(
        alfonso_core::history::HISTORY_HINT
            .0
            .iter()
            .enumerate()
            .filter_map(|(at, _)| {
                let (chips, _) = alfonso_core::history::HISTORY_HINT;
                s.can_go(window, at == 1)
                    .then(|| (&chips[at..at + 1], if at == 0 { "Back" } else { "Forward" }))
            })
            .chain(hints)
            // The find field's caret takes the arrows while it is open.
            .chain(
                super::listed::hint(s, view).filter(|_| find_hints != rules::find::Hints::Field),
            ),
    );
    if find_hints == rules::find::Hints::Field {
        foot.escape_action(rules::find::CLOSE_LABEL);
    }
    if let Some(notes) = notes {
        if let Some(action) = notes.escape_action() {
            foot.escape_action(action);
        }
        if let Some(footer) = notes_footer {
            notes::frame_footer(s, &mut foot, notes, footer, width);
        }
    }
    foot.fill = Some(p.sheet);
    Frame {
        width,
        label: as_it_is(&view.title),
        ground: Ground::Flat(if media { p.recessed } else { p.sheet }),
        focus_surface: true,
        scroll: false,
        head,
        body: draw(s, view, width, height, body, true),
        foot,
    }
}

fn key_body(
    view: &Opened,
    notes: Option<&notes::View>,
    footer: Option<&sending::Footer>,
) -> ReaderBody {
    if view.compare_from.is_some() {
        let mode = view
            .markdown_changes
            .as_ref()
            .map(comparison::View::hint_mode);
        return ReaderBody::Comparison {
            loaded: mode.is_some(),
            formatted: mode.is_some_and(|(formatted, _)| formatted),
            marked: mode.is_some_and(|(_, marked)| marked),
        };
    }
    if let Some(notes) = notes {
        return notes.hint_body(footer.is_some_and(|footer| footer.enabled));
    }
    match &view.body {
        Body::Picture { .. } => view
            .picture
            .can_pan()
            .map_or(ReaderBody::Plain, |pan| ReaderBody::Picture { pan }),
        Body::Changes(changes) => ReaderBody::Changes {
            files: changes.file_count(),
        },
        _ => ReaderBody::Plain,
    }
}

pub(crate) fn in_ask(
    s: &InWindow,
    view: &Opened,
    width: f32,
    height: f32,
    reading: Option<usize>,
    ask: &alfonso_core::model::Ask,
) -> El {
    let p = &s.palette;
    let steps = (!view.is_paired_persona())
        .then(|| rules::attachment_steps(ask, reading))
        .flatten();
    let count = steps.as_ref().map(|steps| steps.label());
    let file_width = width
        - if steps.is_some() {
            2. * rules::FILE_ARROW_WIDTH
        } else {
            0.
        };
    let page = view.page_source().is_some();
    let document = draw(
        s,
        view,
        file_width - 2.,
        height - 32.,
        content(s, view, file_width - 2., height, page, None),
        false,
    )
    .grow(1.)
    .shrink()
    .min_w(0.)
    .border(1., p.rule)
    .border_layout()
    .radius(12.);
    let file = if let Some(steps) = steps {
        let arrow = |key: &'static str,
                     words: &'static str,
                     glyph: &'static rune::Icon,
                     at: Option<usize>| {
            row()
                .w(rules::FILE_ARROW_WIDTH)
                .h_full()
                .center()
                .children(at.map(|at| {
                    button(s, key, words, None)
                        .child(icon(glyph, 16., p.ink_2))
                        .on_press(move |s: &mut App, tx: &mut Tx| {
                            crate::panes::ask_dialog::set_reading(s, Some(at), Some(tx))
                        })
                }))
        };
        row()
            .w_full()
            .min_w(0.)
            .grow(1.)
            .shrink()
            .min_h(0.)
            .child(arrow(
                "previous-file",
                rules::PREVIOUS_FILE,
                &icons::CHEVRON_LEFT,
                steps.previous,
            ))
            .child(document)
            .child(arrow(
                "next-file",
                rules::NEXT_FILE,
                &icons::CHEVRON_RIGHT,
                steps.next,
            ))
    } else {
        document
    };
    col()
        .key(ASK_DOCUMENT)
        .w_full()
        .h(height)
        .min_w(0.)
        .min_h(0.)
        .gap(S8)
        .child(
            row()
                .w_full()
                .center_y()
                .justify_between()
                .child(
                    button(s, "close-attachment", rules::BACK_TO_DETAILS, None)
                        .child(icon(&icons::CHEVRON_LEFT, 14., p.ink_2))
                        .child(words(rules::DETAILS, 12.5, SEMIBOLD, p.ink_2).nowrap())
                        .on_press(move |s: &mut App, tx: &mut Tx| {
                            crate::panes::ask_dialog::set_reading(s, None, Some(tx))
                        }),
                )
                .children(count.map(|count| words(count, 12., REGULAR, p.ink_3).px(S4))),
        )
        .child(file)
        .children(
            super::edges(s.id(), width, rules::Placement::Embedded)
                .into_iter()
                .flatten(),
        )
}

pub(super) fn button(s: &App, key: impl Into<String>, name: &str, words_shown: Option<&str>) -> El {
    let p = &s.palette;
    row()
        .key(key.into())
        .role("button")
        .label(name.to_owned())
        .focusable(true)
        .keyboard_focus_only()
        .cursor(Cursor::Pointer)
        .center_y()
        .min_h(24.)
        .px(S6)
        .gap(S4)
        .radius(RADIUS_CONTROL)
        .hover_fill(p.sheet_3)
        .children(words_shown.map(|name| words(name, 12.5, SEMIBOLD, p.ink_2).nowrap()))
}

pub(super) fn file_menu_key(view: &Opened) -> String {
    format!("document-open-in-{}", view.serial)
}

fn file_kind(view: &Opened, page: bool) -> Kind {
    rules::tile(
        view.shape.as_ref(),
        page,
        matches!(view.body, Body::Link(_)),
        matches!(view.body, Body::Changes(_)),
    )
}

pub(super) fn visible_notes(view: &Opened, page: bool) -> Option<&notes::View> {
    (view.compare_from.is_none()
        && (!page || view.source_face)
        && matches!(view.body, Body::Markdown(_)))
    .then_some(view.notes.as_ref())
    .flatten()
}

fn github_link(s: &App, view: &Opened, framed: bool) -> Option<El> {
    let Document::Changes { media } = &view.document else {
        return None;
    };
    let url = alfonso_core::changes::change_url(media)?;
    let name = changes_view::rules::OPEN_ON_GITHUB;
    Some(
        command(s, "reader-changes-web", name, framed)
            .on_press(move |s: &mut App, tx: &mut Tx| outside::web(s, url.clone(), tx)),
    )
}

fn command(s: &App, key: impl Into<String>, label: &str, framed: bool) -> El {
    if framed {
        button(s, key, label, None)
            .h(CONTROL_REGULAR)
            .child(frame_text(label, 12., 16., MEDIUM, s.palette.ink_2))
    } else {
        button(s, key, label, Some(label))
    }
}

pub(crate) fn open_in_button(s: &InWindow, anchor: String, framed: bool) -> El {
    let window = s.id();
    let p = &s.palette;
    let open = FileCommand::OpenIn;
    let chevron = icon(&icons::CHEVRON_DOWN, 13., p.ink_2);
    let expanded = s
        .windows
        .get(window)
        .menu
        .as_ref()
        .is_some_and(|menu| menu.anchored_to(&anchor));
    let open_in = if framed {
        command(s, anchor, open.label(), true).child(chevron)
    } else {
        // The ask keeps the chevron before the label.
        button(s, anchor, open.label(), None)
            .child(chevron)
            .child(words(open.label(), 12.5, SEMIBOLD, p.ink_2).nowrap())
    };
    crate::menu::trigger(open_in, expanded)
}

pub(crate) fn copy_path_button(s: &App, key: &'static str, copied: bool, framed: bool) -> El {
    let copy = FileCommand::CopyPath;
    let glyph = if copied { &icons::CHECK } else { &icons::COPY };
    if framed {
        head_icon_control(s, key, copy.label(), glyph, false)
    } else {
        button(s, key, copy.label(), None).child(icon(glyph, 14., s.palette.ink_2))
    }
}

fn file_commands(s: &InWindow, view: &Opened, framed: bool) -> impl Iterator<Item = El> {
    let open = (!view.is_elsewhere()).then(|| {
        open_in_button(s, file_menu_key(view), framed).on_press(move |s: &mut App, tx: &mut Tx| {
            outside::file(s, FileCommand::OpenIn, None, tx)
        })
    });
    let copy = copy_path_button(s, "reader-copy-path", view.copied, framed).on_press(
        move |s: &mut App, tx: &mut Tx| outside::file(s, FileCommand::CopyPath, None, tx),
    );
    open.into_iter().chain([copy])
}

pub(super) fn whole_comment(s: &App, framed: bool) -> El {
    let p = &s.palette;
    let key = "comment-whole-document";
    let label = rules::COMMENT_WHOLE;
    let button = if framed {
        command(s, key, label, true)
    } else {
        button(s, key, label, None)
            .min_w(0.)
            .shrink()
            .child(
                words(label, 12.5, SEMIBOLD, p.ink_2)
                    .min_w(0.)
                    .shrink()
                    .wrap(),
            )
            .child(
                words(rules::COMMENT_KEY, 10.5, REGULAR, p.ink_3)
                    .nowrap()
                    .px(S4)
                    .border(1., p.rule)
                    .border_layout()
                    .radius(4.),
            )
    };
    button.on_press(notes::whole)
}

/// Measure the parts that cannot give way when the field sits beside the title.
fn find_fixed_width(framed: bool, first_face: Option<&str>, whole: bool) -> f32 {
    let label = |words| {
        if framed {
            line_width(words, 12., 16., MEDIUM).ceil()
        } else {
            line_width(words, 12.5, 12.5 * LINE_HEIGHT, SEMIBOLD).ceil()
        }
    };
    let open = 12. + 13. + 4. + label(FileCommand::OpenIn.label());
    let faces = first_face.map_or(0., |first| 4. + 24. + label(first) + label(rules::SOURCE));
    let comment = if whole {
        12. + label(rules::COMMENT_WHOLE)
    } else {
        0.
    };
    let extra = u8::from(first_face.is_some()) as f32 + u8::from(whole) as f32;
    let fixed = if framed {
        26. + 32. + 28. + 1. + 28. + (6. + extra) * 12.
    } else {
        let chip = if whole {
            4. + 10. + line_width(rules::COMMENT_KEY, 10.5, 10.5 * LINE_HEIGHT, REGULAR).ceil()
        } else {
            0.
        };
        2. * PAD + 30. + 26. + 4. + (3. + extra) * 8. + chip
    };
    fixed + open + faces + comment + super::find::BUTTON_WIDTH
}

/// A file's name or path to show, with the characters in it that would hide
/// or turn round what it says written out. Whatever opens or copies the file
/// takes the original.
pub(super) fn as_it_is(name: &str) -> String {
    alfonso_core::visible_text::confirmation(name)
}

fn ask_header(s: &InWindow, view: &Opened, width: f32) -> El {
    let p = &s.palette;
    let page = view.page_source().is_some();
    let whole = visible_notes(view, page).is_some();
    let title = || {
        words(as_it_is(&view.title), 13.5, SEMIBOLD, p.ink)
            .key("document-name")
            .min_w(0.)
            .shrink()
    };
    let detail = || {
        words(as_it_is(&view.detail), 11.5, REGULAR, p.ink_3)
            .key("document-detail")
            .min_w(0.)
            .shrink()
    };
    let tile = || crate::panes::artifacts::tile::file_tile(file_kind(view, page), p);
    let commands = || {
        row()
            .gap(S4)
            .center_y()
            .children(file_commands(s, view, false))
    };
    // The file's name, its type and the Formatted / Source switch on the
    // left; the other controls on the right. Formatted adds a comment on the
    // whole document and Source adds its own controls, so the right end
    // changes when the person flips the switch; the switch stays beside the
    // name. When the header is tight, the right group moves under the name
    // rather than squeezing it.
    let info = row()
        .center_y()
        .gap(S8)
        .child(tile())
        .child(
            col()
                .grow(1.)
                .shrink()
                .min_w(0.)
                .gap(S2)
                .child(title().wrap_anywhere())
                .children((!view.detail.is_empty()).then(|| detail().wrap_anywhere())),
        )
        .children(faces(s, view, page, false));
    let controls = row()
        .center_y()
        .gap(S8)
        .children(github_link(s, view, false))
        .children((!view.is_paired_persona()).then(commands))
        .children(whole.then(|| whole_comment(s, false)));
    let baseline = row()
        .center_y()
        .justify_between()
        .gap(S8)
        .flex_wrap()
        .child(info.min_w(0.).shrink())
        .child(controls)
        .w_full()
        .min_w(0.)
        .px(PAD)
        .py(S10);

    let find = view.find.as_ref().and_then(|_| {
        let replacing = !rules::find::beside_title(
            width,
            find_fixed_width(false, first_face(view, page), whole),
        );
        super::find::bar(s, view, replacing).map(|bar| (bar, replacing))
    });
    let head = if let Some((bar, replacing)) = find {
        let (pad, gap) = if replacing { (4., 6.) } else { (PAD, 8.) };
        let mut row = row().center_y().gap(gap).child(tile());
        if !replacing {
            row = row.child(
                col()
                    .grow(1.)
                    .shrink()
                    .min_w(rules::find::TITLE_MIN_WIDTH)
                    .gap(S2)
                    .child(title().truncate())
                    .children((!view.detail.is_empty()).then(|| detail().truncate())),
            );
        }
        row = row.child(bar);
        if !replacing {
            row = row
                .children(faces(s, view, page, false))
                .children((!view.is_paired_persona()).then(commands))
                .children(whole.then(|| whole_comment(s, false)));
        }
        // The usual header can wrap its comment command or a long title. Keep
        // its measured height without painting or exposing its controls.
        col()
            .w_full()
            .min_w(0.)
            .child(
                baseline
                    .key("document-head-measure")
                    .inert()
                    .a11y_hidden()
                    .opacity(0.),
            )
            .child(row.pin(Some(pad), Some(0.), Some(pad), Some(0.)))
    } else {
        baseline
    };
    head.key("document-header")
        .border_sides([0., 0., 1., 0.], p.rule)
        .border_layout()
}

pub(super) fn content(
    s: &InWindow,
    view: &Opened,
    width: f32,
    height: f32,
    page: bool,
    footer: Option<&mut Option<sending::Footer>>,
) -> El {
    let framed = footer.is_some();
    let reading_width = if framed && matches!(view.body, Body::Markdown(_)) {
        (width - 2. * TEXT_INSET).max(0.)
    } else {
        width
    };
    let unavailable = cfg!(target_os = "linux")
        && page
        && super::native_page::document_unavailable(s, view.serial);
    let content = if let Some(baseline) = &view.compare_from {
        let content = comparison::draw(s, view, baseline);
        if view.markdown_changes.is_some()
            && let Some(file) = &mut view.screen.borrow_mut().file
        {
            file.drawn();
        }
        content
    } else if unavailable && !view.source_face {
        col()
            .w_full()
            .min_h(0.)
            .child(
                words(
                    super::native_page::UNAVAILABLE,
                    13.,
                    REGULAR,
                    s.palette.ink_2,
                )
                .padding(14.),
            )
            .child(body(s, view, reading_width, height, footer))
    } else if page && !view.source_face {
        super::native_page::page(s, view)
    } else {
        body(s, view, reading_width, height, footer)
    };
    if framed
        && !(page && !view.source_face)
        && view.compare_from.is_none()
        && !matches!(
            view.body,
            Body::Picture { .. } | Body::Video(_) | Body::Changes(_) | Body::Pdf(_)
        )
    {
        col()
            .w_full()
            .grow(1.)
            .shrink()
            .min_h(0.)
            .items_center()
            .child(
                col()
                    .w((width - 2. * TEXT_INSET).max(0.))
                    .grow(1.)
                    .shrink()
                    .min_h(0.)
                    .child(content),
            )
    } else {
        content
    }
}

pub(super) fn draw(
    s: &InWindow,
    view: &Opened,
    width: f32,
    height: f32,
    body: El,
    framed: bool,
) -> El {
    let reads = view.shows(s.id());
    let p = &s.palette;
    col()
        .key("document-view")
        .w_full()
        .h(height)
        .min_w(0.)
        .min_h(0.)
        .shrink()
        .children(reads)
        .children((!framed).then(|| ask_header(s, view, width)))
        .children(revisions(s, view, framed))
        .children(view.action_error.as_ref().map(|words| {
            // In line with what the body says in words.
            let side = if framed { TEXT_INSET + PAD } else { PAD };
            say(words, p).wrap_anywhere().px(side).py(PAD)
        }))
        .child(
            col()
                .grow(1.)
                .shrink()
                .min_h(0.)
                .min_w(0.)
                .w_full()
                .child(body),
        )
        .fill(if framed { Color::TRANSPARENT } else { p.sheet })
}

fn first_face(view: &Opened, page: bool) -> Option<&'static str> {
    if page {
        Some(rules::PAGE)
    } else {
        view.markdown_source().map(|_| rules::FORMATTED)
    }
}

pub(super) fn faces(s: &App, view: &Opened, page: bool, framed: bool) -> Option<El> {
    if !page {
        let source = view.markdown_source()?;
        return Some(face_switch(
            s,
            "document-face",
            rules::FORMATTED,
            source,
            framed,
            |s, show, tx| {
                if super::active(s, tx.window_key()).and_then(Opened::markdown_source)
                    == Some(!show)
                    && let Some(view) = active_mut(&mut s.windows.get_mut(tx.window_key()).dialog)
                {
                    view.pick_markdown_face(show, tx);
                }
            },
        ));
    }
    Some(face_switch(
        s,
        "document-face",
        rules::PAGE,
        view.source_face,
        framed,
        |s, show, tx| {
            if super::active(s, tx.window_key()).is_some_and(|view| view.source_face != show)
                && let Some(view) = active_mut(&mut s.windows.get_mut(tx.window_key()).dialog)
            {
                view.source_face = show;
                if !view.searchable() && view.find.is_some() {
                    *view.find = None;
                    crate::ui::focus(tx, crate::dialog::SURFACE);
                }
            }
        },
    ))
}

/// Tabs for a rendered document and its source, keyed by their labels.
/// Both readers use the same keyboard and screen reader behavior here.
pub(in crate::panes) fn face_switch(
    s: &App,
    key: &str,
    formatted: &str,
    source: bool,
    framed: bool,
    pick: impl Fn(&mut App, bool, &mut Tx) + Clone + 'static,
) -> El {
    let p = &s.palette;
    let tab = |show| {
        let name = if show { rules::SOURCE } else { formatted };
        let pick = pick.clone();
        command(s, format!("{key}-{name}"), name, framed)
            .role("tab")
            // Tells a screen reader which of the two is showing.
            .focus_selected(source == show)
            .fill(if source == show {
                p.sheet
            } else {
                Color::TRANSPARENT
            })
            .on_press(move |s: &mut App, tx: &mut Tx| pick(s, show, tx))
    };
    row()
        .padding(S2)
        .radius(8.)
        .fill(p.sheet_2)
        .child(tab(false))
        .child(tab(true))
}

fn body(
    s: &InWindow,
    view: &Opened,
    width: f32,
    height: f32,
    footer: Option<&mut Option<sending::Footer>>,
) -> El {
    let window = s.id();
    let p = &s.palette;
    let framed = footer.is_some();
    let body = match &view.body {
        Body::Video(bundle) => super::native_page::document_video(s, view.serial, bundle),
        Body::Pdf(preview) => crate::panes::pdf::draw(s, preview, width, super::PDF),
        Body::Changes(changes) => changes.draw(s, width),
        Body::Reading => say(rules::READING, p).padding(PAD),
        Body::Say(reason, again) => {
            let scoped = view.is_paired_persona().then_some(view.serial);
            col()
                .padding(PAD)
                .gap(S10)
                .child(say(reason, p).wrap_anywhere())
                .children(again.then(|| {
                    row().child(
                        button(s, "reader-retry", rules::TRY_AGAIN, Some(rules::TRY_AGAIN))
                            .on_press(move |s: &mut App, tx: &mut Tx| {
                                if scoped.is_none_or(|serial| {
                                    super::active(s, tx.window_key())
                                        .is_some_and(|view| view.serial == serial)
                                }) {
                                    retry(s, tx);
                                }
                            }),
                    )
                }))
        }
        Body::Elsewhere(on) => col()
            .key("document-elsewhere")
            .padding(PAD)
            .gap(S6)
            .child(say(on, p).wrap_anywhere())
            .child(say(rules::ONLY_HERE, p).wrap_anywhere()),
        Body::Link(url) => {
            let href = url.clone();
            col()
                .padding(PAD)
                .gap(S10)
                .child(
                    say(url, p)
                        .wrap_anywhere()
                        .selectable(!s.windows.get(window).gate.looks_only()),
                )
                .child(
                    row().child(
                        button(s, "reader-open-link", rules::OPEN_IN_BROWSER, None)
                            .role("link")
                            .child(
                                words(rules::OPEN_IN_BROWSER, 12.5, SEMIBOLD, p.quiet_link_ink())
                                    .nowrap(),
                            )
                            .on_press(move |s: &mut App, tx: &mut Tx| {
                                outside::web(s, href.clone(), tx)
                            }),
                    ),
                )
        }
        Body::Markdown(content) => markdown_body(s, view, content, width, height, footer),
        Body::Source {
            lines,
            rows,
            note,
            row: at,
            syntax,
            ..
        } => {
            let syntax = syntax
                .get_or_init(|| {
                    Rc::new(SourceSyntax::new(
                        &view.title,
                        lines.iter().map(String::as_str),
                    ))
                })
                .clone();
            let key = super::find::source_scroll(view.serial);
            let mounted = key.clone();
            let (lines, rows) = (lines.clone(), rows.clone());
            let named = at.map(|row| row as usize);
            let initial = named.map(|i| i.min(lines.len().saturating_sub(1)));
            let heights = rows.heights(SOURCE_HEIGHT, (width / SOURCE_CHARACTER).max(1.));
            let opens = initial.map(|line| rows.opens_at(line));
            let (count, cut) = (rows.len(), rows.is_cut());
            let copied = (lines.clone(), rows.clone());
            let marks = view
                .find
                .as_ref()
                .map(|find| find.source_marks())
                .unwrap_or_default();
            let list = col()
                .key(format!("{key}-lines"))
                .w_full()
                .min_w(0.)
                .growth(GrowthSpec::default())
                .virtual_rows(
                    count,
                    SOURCE_HEIGHT * SOURCE_BLOCK as f32,
                    |_: &App, i| Cow::Owned(format!("source-block-{i}")),
                    move |s: &App, i| {
                        // Rune builds the rows in sight later, handing each the app.
                        let s = &InWindow::new(s, window);
                        #[cfg(test)]
                        crate::screen_tests::kept_rows::List::DocumentSource.built();
                        source_row(s, rows.get(i), &lines, named, &syntax, &marks)
                    },
                )
                .virtual_rows_version((
                    view.serial,
                    view.find.as_ref().map(|find| find.source_version()),
                ));
            // Only a file with a line in pieces needs a guess for each row,
            // and a copy that puts those pieces together again.
            let list = if cut {
                list.virtual_row_estimates(move |_: &App, i| heights[i])
                    .virtual_row_estimates_version((view.serial, width.to_bits()))
                    .virtual_document_copy(view.serial, move |range| {
                        let [from, to] = [range.start(), range.end()].map(|end| {
                            let mut keys = end.child_path().split('/');
                            let number = keys.find_map(|key| key.strip_prefix(SOURCE_CODE));
                            let line = number.and_then(|number| number.parse::<usize>().ok());
                            (end.row_index(), line.map(|n| n - 1), end.byte_offset())
                        });
                        let (lines, rows) = &copied;
                        rows.copied(lines, from, to)
                    })
            } else {
                list
            };
            let folder = rules::link_folder(&view.document);
            let scoped = view.is_paired_persona();
            let scroll = col()
                .key(key)
                .w_full()
                .grow(1.)
                .shrink()
                .min_h(0.)
                .scroll(ScrollSpec::default())
                .selection_group(true)
                .on_secondary_press(move |s: &mut App, point, tx| {
                    selection_menu(s, point, tx, folder.as_deref(), scoped);
                })
                .child(list);
            let scroll = if let Some((row, within)) = opens {
                scroll.on_mount(move |_: &mut App, tx| {
                    let within = within as f32 * SOURCE_HEIGHT;
                    if cut {
                        // The heights of the pieces above are a guess until
                        // they are laid out, so the row is asked for itself.
                        let row = format!("{mounted}-lines/source-block-{row}");
                        tx.scroll_key_to(row, -within);
                    } else {
                        let above = row as f32 * SOURCE_BLOCK as f32 * SOURCE_HEIGHT;
                        tx.scroll_to_instant(mounted.clone(), 0., above + within);
                    }
                })
            } else {
                scroll
            };
            col()
                .w_full()
                .grow(1.)
                .shrink()
                .min_h(0.)
                .children(
                    note.as_ref()
                        .map(|note| words(note, 11.5, REGULAR, p.ink_3).px(PAD).pb(S6).wrap()),
                )
                .child(scroll)
        }
        Body::Picture { bytes, size } => col()
            .key("reader-image")
            .w_full()
            .grow(1.)
            .shrink()
            .min_h(0.)
            .padding(if framed { 0. } else { PAD })
            .gap(S6)
            .child(picture::draw(s, view, bytes.clone(), *size))
            .children((!framed).then(|| words(rules::IMAGE_KEYS, 11., REGULAR, p.ink_3).wrap())),
    };
    if matches!(
        view.body,
        Body::Markdown(_) | Body::Source { .. } | Body::Changes(_)
    ) && let Some(file) = &mut view.screen.borrow_mut().file
    {
        file.drawn();
    }
    body
}

fn source_row(
    s: &InWindow,
    drawn: &SourceRow,
    lines: &[String],
    named: Option<usize>,
    syntax: &SourceSyntax,
    marks: &super::find::SourceMarks,
) -> El {
    let window = s.id();
    let p = &s.palette;
    let theme = crate::palette::syntax_theme(&s.kit);
    let mono = TextStyle::new(12., REGULAR).mono().lh(SOURCE_HEIGHT);
    col()
        .w_full()
        .min_w(0.)
        .children(drawn.parts(lines).map(|(line, bytes)| {
            let code = &lines[line][bytes.clone()];
            let number = line + 1;
            // The later pieces of a long line go on under its one number.
            let first = bytes.start == 0;
            let mut row = row()
                .w_full()
                .min_w(0.)
                .min_h(SOURCE_HEIGHT)
                .gap(S10)
                .px(S8);
            if named == Some(line) {
                row = row.fill(p.sheet_3);
                if first {
                    row = row.key(format!("source-line-{number}"));
                }
            }
            let label = if first {
                number.to_string()
            } else {
                String::new()
            };
            row.child(text(label).font(mono).color(p.ink_3).w(48.).nowrap())
                .child(
                    text(code)
                        .key(format!("{SOURCE_CODE}{number}"))
                        .font(mono)
                        .color(p.ink)
                        .grow(1.)
                        .min_w(0.)
                        .shrink()
                        .wrap_anywhere()
                        .spans(syntax.spans_in(&theme, line, bytes.clone()))
                        .text_highlights(marks.within(s, line, bytes))
                        .selectable(!s.windows.get(window).gate.looks_only()),
                )
        }))
}

/// Also used by the call dialog so written Markdown looks like a read document.
pub(crate) fn markdown(
    s: &InWindow,
    content: String,
    on_link: impl Fn(&mut App, &str, &mut Tx) + 'static,
) -> El {
    // No dialog that shows a text this way has a menu of its own.
    let markdown = look(s, Markdown::new(content.clone()), false, None);
    let markdown = crate::ui::links::linked_alone(s, markdown, &content, None, on_link);
    built(s, markdown)
}

pub(crate) fn file_markdown(
    s: &InWindow,
    content: &str,
    on_link: impl Fn(&mut App, &str, &mut Tx) + 'static,
) -> El {
    let Some(matter) = rules::markdown_line::front_matter(content) else {
        return markdown_with(s, Markdown::new(content), (content, None), on_link);
    };
    let body = matter.markdown();
    let markdown = Markdown::new(body.clone());
    col()
        .w_full()
        .min_w(0.)
        .child(front_matter::draw(s, &matter))
        .child(markdown_with(s, markdown, (&body, None), on_link))
}

/// `content`, made from the text `source`, whose relative links start from
/// `folder`.
pub(super) fn markdown_with(
    s: &InWindow,
    content: Markdown,
    (source, folder): (&str, Option<&str>),
    on_link: impl Fn(&mut App, &str, &mut Tx) + 'static,
) -> El {
    let content = look(s, content, false, None);
    built(
        s,
        crate::ui::links::linked(s, content, source, folder, on_link),
    )
}

fn built(s: &InWindow, content: Markdown) -> El {
    content.build(&s.kit).w_full().min_w(0.)
}

/// `diagrams` is the width of the text and a key for this document, for a
/// view that draws its Mermaid fences. Without it they stay code.
fn look(
    s: &InWindow,
    content: Markdown,
    finding: bool,
    diagrams: Option<(f32, String)>,
) -> Markdown {
    let window = s.id();
    let mut style = crate::ui::markdown_fonts(
        crate::ui::markdown_style(s),
        TextStyle::new(14., REGULAR).lh(14. * LINE_HEIGHT),
    )
    .text(s.palette.ink);
    if finding {
        let p = &s.palette;
        style = style
            .highlight_bg(p.found_text)
            .highlight_current_bg(p.found_current)
            .highlight_current_ring(Some((p.ink, 1.)));
    }
    let content = match diagrams {
        Some((width, id)) => crate::ui::with_diagrams(content, style, width, id),
        None => content.style(style),
    };
    content
        .html_as_text(true)
        // A window that a script drives selects nothing: a selection is what
        // Copy takes, and a scripted run must put nothing of the person's
        // documents on their clipboard.
        .selectable(!s.windows.get(window).gate.looks_only())
        .tasks_read_only()
        .wrap_anywhere(true)
}

fn selection_menu(
    s: &mut App,
    point: PointerPress,
    tx: &mut Tx,
    folder: Option<&str>,
    scoped: bool,
) {
    use menus::Row;

    const LABEL: &str = "Document commands";
    let Some(selected) = menu::selection(tx) else {
        // Only a link under the pointer has commands then.
        return menu::Opened::show_at(s, tx, point, LABEL, None::<Row<Item>>, |item| item);
    };
    let scoped = scoped || super::active(s, tx.window_key()).is_some_and(Opened::is_paired_persona);
    let file = (!scoped)
        .then(|| links::selected_file(&selected, folder))
        .flatten();
    // Copy uses the window's selection, but this menu quotes only its own file.
    let quote = tx
        .text_selection()
        .filter(|selection| {
            !scoped
                && !selection.texts().is_empty()
                && selection
                    .texts()
                    .iter()
                    .all(|text| text.path().split('/').any(|key| key == ASK_DOCUMENT))
        })
        .and_then(|_| crate::panes::ask_dialog::attachment_quote(s, tx.window_key(), &selected));
    let mut rows = vec![Row::Command(Item::copy(menus::COPY, selected))];
    rows.extend(quote.map(Row::Command));
    if let Some(file) = file {
        let label = file.label();
        rows.extend([
            Row::Separator,
            Row::Command(Item::action(label, move |s, tx| {
                if !super::active(s, tx.window_key()).is_some_and(Opened::is_paired_persona) {
                    let origin = shown_origin(s, tx);
                    open_file(s, file.path, (file.line, file.last_line), origin, tx);
                }
            })),
        ]);
    }
    menu::Opened::show_at(s, tx, point, LABEL, rows, |item| item);
    // The menu owns the passage now; leave no selection behind it.
    tx.clear_text_selection();
}

/// The room beside a document's text: on each side, and where notes can be
/// pinned to it, on its left and right.
const MARKDOWN_INSET: f32 = 18.;
const NOTED_LEFT: f32 = 48.;
const NOTED_RIGHT: f32 = 36.;

fn markdown_body(
    s: &InWindow,
    view: &Opened,
    content: &str,
    width: f32,
    height: f32,
    footer: Option<&mut Option<sending::Footer>>,
) -> El {
    let folder = rules::link_folder(&view.document);
    let scoped = view.is_paired_persona();
    let space = col().key("noted-document").min_w(0.);
    let link_folder = folder.clone();
    let on_link = move |s: &mut App, href: &str, tx: &mut Tx| {
        let scoped =
            scoped || super::active(s, tx.window_key()).is_some_and(Opened::is_paired_persona);
        if !scoped {
            let origin = shown_origin(s, tx);
            open_link(s, href, origin, link_folder.as_deref(), tx);
        } else if let links::Target::Web(url) = links::target(href) {
            // A path or artifact id in a paired file is not a local route.
            outside::web(s, url, tx);
        }
    };
    let scroll = col()
        .key(super::find::MARKDOWN_SCROLL)
        .w_full()
        .grow(1.)
        .shrink()
        .min_h(0.)
        .scroll(ScrollSpec::default());
    let menu = move |s: &mut App, point, tx: &mut Tx| {
        selection_menu(s, point, tx, folder.as_deref(), scoped);
    };
    let linked = view.markdown_link();
    let finding = view.find.is_some() || linked.is_some_and(|link| !link.marks.is_empty());
    let matter = rules::markdown_line::front_matter(content);
    let metadata = matter.as_ref().map(|matter| front_matter::draw(s, matter));
    let text = matter.as_ref().map_or_else(
        || content.to_owned(),
        rules::markdown_line::FrontMatter::markdown,
    );
    let tips_folder = rules::link_folder(&view.document);
    let source = text.clone();
    let markdown = || {
        let markdown = Markdown::new(source.clone());
        match linked {
            Some(link) => markdown.block_keys([(link.block_start, super::find::LINK_BLOCK)]),
            None => markdown,
        }
    };
    // Let even the last linked block reach the top of the viewport.
    let tail = || linked.map(|_| col().h(height));
    let marks = view.markdown_marks();
    let diagrams = |inset: f32| {
        Some((
            (width - inset).max(1.),
            format!("document-diagram-{}", view.serial),
        ))
    };
    let Some(notes) = view.notes.as_ref() else {
        #[cfg(all(test, tests_in = "document", not(debug_assertions)))]
        use super::markdown_link_tests::timing::{Stage, checkpoint};
        #[cfg(all(test, tests_in = "document", not(debug_assertions)))]
        if linked.is_some() {
            checkpoint(Stage::Building);
        }
        let markdown = look(
            s,
            markdown().highlights(marks),
            finding,
            diagrams(2. * MARKDOWN_INSET),
        );
        let folder = tips_folder.as_deref();
        let markdown = crate::ui::links::linked(s, markdown, &text, folder, on_link);
        let markdown = built(s, markdown);
        #[cfg(all(test, tests_in = "document", not(debug_assertions)))]
        if linked.is_some() {
            checkpoint(Stage::Built);
        }
        return scroll
            .child(
                space
                    .px(MARKDOWN_INSET)
                    .py(PAD)
                    .children(metadata)
                    .child(markdown)
                    .children(tail()),
            )
            .on_secondary_press(menu);
    };
    let margin = if rules::notes_beside(width) {
        rules::NOTES_MARGIN
    } else {
        0.
    };
    let diagrams = diagrams(NOTED_LEFT + NOTED_RIGHT + margin);
    notes::panels(
        s,
        notes,
        content,
        width,
        scroll,
        footer,
        move |notes, key| {
            let content = markdown().track_source(true).highlights(
                marks.chain(notes.into_iter().map(|(range, mark)| (vec![range], mark))),
            );
            let content = look(s, content, finding, diagrams);
            let folder = tips_folder.as_deref();
            let content = crate::ui::links::linked(s, content, &text, folder, on_link);
            space
                .pl(NOTED_LEFT)
                .pr(NOTED_RIGHT)
                .pt(26.)
                .pb(80.)
                .children(metadata)
                .child(built(s, content).key(key))
                .children(tail())
                .on_secondary_press(menu)
        },
    )
}

fn revisions(s: &App, view: &Opened, framed: bool) -> Option<El> {
    let history = view.attachment_history(&s.model.asks)?;
    let Document::Attachment { artifact, .. } = &view.document else {
        return None;
    };
    let p = &s.palette;
    let chip =
        |key: String, words: String, chosen: bool, document: Document, compare: Option<String>| {
            command(s, key, &words, framed)
                .fill(if chosen { p.sheet_3 } else { p.sheet_2 })
                .on_press(move |s: &mut App, tx: &mut Tx| {
                    select(s, tx.window_key(), document.clone(), compare.clone())
                })
        };
    let versions = history.versions();
    let selected = view.compare_from.is_none();
    let as_was = rules::version_mode(artifact == history.latest());
    let compare = view
        .compare_from
        .clone()
        .unwrap_or_else(|| history.baseline(&view.document, view.last_opened.as_deref()));
    let version_chips = versions.iter().enumerate().rev().filter_map(|(at, v)| {
        let doc = history.version(at)?;
        Some(chip(
            format!("reader-version-{at}"),
            v.label(at, at + 1 == versions.len(), s.zone()),
            v.artifact == *artifact,
            doc,
            None,
        ))
    });
    // The switch between a version and its changes is offered only for a
    // file whose changes can be drawn.
    let modes = rules::compares_as_text(&view.document).then(|| {
        [
            chip(
                "reader-as-it-was".into(),
                as_was.into(),
                selected,
                view.document.clone(),
                None,
            ),
            chip(
                "reader-changes-since".into(),
                rules::CHANGES_SINCE.into(),
                !selected,
                view.document.clone(),
                Some(compare),
            ),
        ]
    });
    let strip = col()
        .key("reader-versions")
        .w_full()
        .min_w(0.)
        .px(PAD)
        .py(S4)
        .gap(S4);
    Some(if framed {
        // The list can grow with each new version without crowding the fixed head.
        strip
            .fill(p.sheet)
            .border_sides([0., 0., 1., 0.], p.rule)
            .border_layout()
            .scroll_x()
            .child(
                row()
                    .gap(S4)
                    .children(version_chips)
                    .children(modes.into_iter().flatten()),
            )
    } else {
        strip
            .child(row().gap(S4).min_w(0.).children(version_chips))
            .children(modes.map(|modes| row().gap(S4).children(modes)))
    })
}
