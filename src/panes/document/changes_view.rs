//! Drawing and scrolling the reader's window onto an opened diff.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

pub(super) use alfonso_core::panes::changes_view as rules;
use alfonso_core::{
    panes::changes_view::{Line, LineKind, Row, Rows, Side},
    unified_diff,
};
use rune::{
    Color, Cursor, El, GrowthSpec, Key, KeyEvent, Live, Mods, ScrollSource, ScrollSpec, Span,
    TextStyle, Tx, col, el, rich, row, text,
};

#[cfg(test)]
use rune_kit::syntax::SyntaxTheme;

use crate::state::InWindow;
use crate::ui::scale::{GROUP_BELOW, RADIUS_CONTROL, S4, S6, S8, S10, S12};
use crate::{
    changes::HunkSyntax,
    palette::Palette,
    panes::LINE_HEIGHT,
    state::App,
    ui::{REGULAR, SEMIBOLD},
};

const CODE: f32 = 11.5;

#[derive(Clone)]
pub(super) struct View(Rc<Opened>);

struct Opened {
    serial: u64,
    changes: unified_diff::Changes,
    syntax: Vec<Vec<HunkSyntax>>,
    counts: Vec<(u64, u64)>,
    rows: RefCell<Rows>,
    top: Cell<usize>,
    offset: Cell<f32>,
    resize_to: Cell<Option<usize>>,
    mark: Cell<usize>,
    mark_colours: Cell<[Color; 2]>,
    file_colours: Vec<[Live<Color>; 2]>,
    #[cfg(test)]
    builds: Cell<usize>,
}

impl View {
    pub(super) fn from_bytes(serial: u64, bytes: &[u8]) -> Result<Self, &'static str> {
        let text = std::str::from_utf8(bytes).map_err(|_| rules::NOT_TEXT)?;
        let changes = unified_diff::parse(text);
        if changes.files.is_empty() {
            return Err(rules::NO_FILES);
        }
        let counts = changes.files.iter().map(rules::counted).collect();
        let syntax = changes
            .files
            .iter()
            .map(|file| {
                let old_name = file.from.as_deref().unwrap_or(&file.path);
                file.hunks
                    .iter()
                    .map(|hunk| HunkSyntax::new(hunk, old_name, &file.path))
                    .collect()
            })
            .collect();
        let rows = RefCell::new(Rows::new(&changes));
        let file_colours = changes
            .files
            .iter()
            .map(|_| std::array::from_fn(|_| Live::new(Color::TRANSPARENT)))
            .collect();
        Ok(Self(Rc::new(Opened {
            serial,
            changes,
            syntax,
            counts,
            rows,
            top: Cell::new(0),
            offset: Cell::new(0.),
            resize_to: Cell::new(None),
            mark: Cell::new(0),
            mark_colours: Cell::new([Color::TRANSPARENT; 2]),
            file_colours,
            #[cfg(test)]
            builds: Cell::new(0),
        })))
    }

    #[cfg(test)]
    pub(super) fn builds(&self) -> usize {
        self.0.builds.get()
    }

    fn viewport(&self) -> String {
        format!("changes-scroll-{}", self.0.serial)
    }

    fn row_key(&self, row: Row) -> String {
        let serial = self.0.serial;
        match row {
            Row::Head(f) => format!("changes-head-{serial}-{f}"),
            Row::Note(f) => format!("changes-note-{serial}-{f}"),
            Row::Hunk(f, h) => format!("changes-hunk-{serial}-{f}-{h}"),
            Row::Line(f, h, at) => format!("changes-row-{serial}-{f}-{h}-{at}"),
            Row::Gap(f) => format!("changes-gap-{serial}-{f}"),
        }
    }

    fn land(&self, at: usize, tx: &mut Tx) {
        if let Some(row) = self.0.rows.borrow().rows().get(at) {
            tx.scroll_key_to(self.row_key(*row), 0.);
        }
    }

    fn go_to(&self, file: usize, tx: &mut Tx) {
        let at = self.0.rows.borrow_mut().go_to(file);
        if let Some(at) = at {
            self.mark(file, self.0.mark_colours.get());
            self.land(at, tx);
        }
    }

    // Scroll-only events can move the viewport without running the view. Bind
    // the file's paint to the scroll so the mark moves in that frame too.
    fn mark(&self, file: usize, colours: [Color; 2]) {
        let old = self.0.mark.replace(file);
        let old_colours = self.0.mark_colours.replace(colours);
        if old != file {
            for colour in &self.0.file_colours[old] {
                colour.set(Color::TRANSPARENT);
            }
        }
        if old != file || old_colours != colours {
            for (live, colour) in self.0.file_colours[file].iter().zip(colours) {
                live.set(colour);
            }
        }
    }

    fn mark_top(&self) {
        let current = self.0.rows.borrow().current(self.0.top.get());
        self.mark(current, self.0.mark_colours.get());
    }

    pub(super) fn file_count(&self) -> usize {
        self.0.changes.files.len()
    }

    pub(super) fn key(&self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        if ev.mods != Mods::default() {
            return false;
        }
        let key = match &ev.key {
            Key::Text(letter) => letter.as_str(),
            Key::Home => "home",
            Key::End => "end",
            Key::Down => "down",
            Key::Up => "up",
            Key::PageDown => "pagedown",
            Key::PageUp => "pageup",
            _ => return false,
        };
        let current = self.0.rows.borrow().current(self.0.top.get());
        match rules::key(key, self.0.changes.files.len(), current) {
            Some(rules::Key::File(file)) => self.go_to(file, tx),
            Some(rules::Key::Scroll(step)) => {
                self.0.rows.borrow_mut().follow_top();
                tx.scroll_to_y(self.viewport(), self.0.offset.get() + step);
            }
            None => return false,
        }
        true
    }

    pub(super) fn draw(&self, s: &InWindow, width: f32) -> El {
        let window = s.id();
        let p = &s.palette;
        let wide = rules::side_by_side(width);
        {
            let mut rows = self.0.rows.borrow_mut();
            if rows.is_side_by_side() != wide {
                let at = rows.relayout(&self.0.changes, wide, self.0.top.get());
                self.0.resize_to.set(Some(at.unwrap_or(0)));
            }
        }
        let rows = self.0.rows.borrow();
        let current = rows.current(self.0.top.get());
        self.mark(current, [p.sheet, p.rule]);
        let files = col()
            .key("changes-files")
            .w(rules::files_width(width))
            .h_full()
            .fill(p.recessed)
            .border_sides([0., 1., 0., 0.], p.rule)
            .border_layout()
            .py(S8)
            .scroll(ScrollSpec::default())
            .child(
                label("FILES", 10.5, SEMIBOLD, p.ink_3, false)
                    .px(S12)
                    // Clear of the first file, whose picked fill would
                    // otherwise run up to the heading's words.
                    .pb(GROUP_BELOW),
            )
            .children(self.0.changes.files.iter().enumerate().map(|(f, file)| {
                let picked = f == current;
                let view = self.clone();
                let (added, removed) = self.0.counts[f];
                row()
                    .key(format!("changes-file-{f}"))
                    .role("button")
                    .label(rules::file_button_words(file))
                    .focusable(false)
                    .preserve_focus_on_press(true)
                    .focus_selected(picked)
                    .gap(S6)
                    .mx(6.)
                    .px(S6)
                    .py(3.)
                    .min_w(0.)
                    .center_y()
                    .radius(RADIUS_CONTROL)
                    .live_fill(&self.0.file_colours[f][0])
                    .border(1., Color::TRANSPARENT)
                    .live_border(&self.0.file_colours[f][1])
                    .border_layout()
                    .hover_fill(p.sheet)
                    .cursor(Cursor::Pointer)
                    .on_press(move |_: &mut App, tx: &mut Tx| view.go_to(f, tx))
                    .child(
                        label(rules::file_list_path(file), CODE, REGULAR, p.ink, true)
                            .key(format!("changes-file-path-{f}"))
                            .grow(1.)
                            .min_w(0.)
                            .shrink()
                            .truncate_head(),
                    )
                    .child(file_totals(file.binary, Some(added), Some(removed), p))
            }));
        let (keys, build, visible) = (self.clone(), self.clone(), self.clone());
        let selectable = !s.windows.get(window).gate.looks_only();
        let list = col()
            .key("changes-rows")
            .w_full()
            .growth(GrowthSpec::default())
            .virtual_rows(
                rows.rows().len(),
                CODE * LINE_HEIGHT,
                move |_: &App, at| keys.row_key(keys.0.rows.borrow().rows()[at]).into(),
                move |s: &App, at| build.draw_row(at, s, selectable),
            )
            .virtual_rows_version((self.0.serial, wide, selectable))
            .on_visible_rows(move |_: &mut App, visible_rows| {
                visible.0.top.set(visible_rows.start);
                visible.mark_top();
                false
            });
        let offset = self.clone();
        let viewport = col()
            .key(self.viewport())
            .w_full()
            .h_full()
            .min_h(0.)
            .min_w(0.)
            .scroll(ScrollSpec::default())
            .on_scroll_offset(move |at| {
                offset.0.offset.set(at.offset[1]);
                if at.source == ScrollSource::Direct {
                    offset.0.rows.borrow_mut().follow_top();
                    offset.mark_top();
                }
            })
            .child(list);
        let measured = self.clone();
        row()
            .key("changes-view")
            .w_full()
            .grow(1.)
            .min_w(0.)
            .min_h(0.)
            .shrink()
            .on_layout_tx(move |_: &mut App, _, tx| {
                // Land from the new rows' layout, not the previous form's
                // row heights, before the resized dialog paints.
                if let Some(at) = measured.0.resize_to.take() {
                    measured.land(at, tx);
                }
                tx.live_only();
            })
            .child(files)
            .child(
                col()
                    .grow(1.)
                    .min_w(0.)
                    .min_h(0.)
                    .shrink()
                    .h_full()
                    .px(S12)
                    .child(viewport),
            )
    }
}

impl View {
    fn draw_row(&self, at: usize, s: &App, selectable: bool) -> El {
        let p = &s.palette;
        #[cfg(test)]
        self.0.builds.set(self.0.builds.get() + 1);
        let rows = self.0.rows.borrow();
        let Some(row_kind) = rows.rows().get(at).copied() else {
            return el();
        };
        let file = |f: usize| &self.0.changes.files[f];
        match row_kind {
            Row::Head(f) => {
                let file = file(f);
                let (added, removed) = self.0.counts[f];
                el().w_full().pt(if f == 0 { S8 } else { 0. }).child(
                    row()
                        .w_full()
                        .min_w(0.)
                        .center_y()
                        .gap(S8)
                        .px(S10)
                        .py(S8)
                        .corners([8., 8., 0., 0.])
                        .border(1., p.rule)
                        .border_layout()
                        .fill(p.sheet_2)
                        .child(
                            path(&file.path, file.from.as_deref(), 12., SEMIBOLD, p)
                                .grow(1.)
                                .shrink(),
                        )
                        .child(file_totals(file.binary, Some(added), Some(removed), p)),
                )
            }
            Row::Note(f) => frame(p)
                .px(S10)
                .py(S6)
                .child(label(rules::note_words(file(f)), CODE, REGULAR, p.ink_3, false).wrap()),
            Row::Hunk(f, h) => frame(p).fill(p.sheet_2).px(S10).py(3.).child(
                label(
                    rules::hunk_words(&file(f).hunks[h]),
                    11.,
                    REGULAR,
                    p.ink_3,
                    true,
                )
                .min_w(0.)
                .wrap_anywhere(),
            ),
            Row::Line(f, h, at) => {
                let hunk = &file(f).hunks[h];
                let syntax = &self.0.syntax[f][h];
                let theme = crate::palette::syntax_theme(&s.kit);
                let line = if rows.is_side_by_side() {
                    let (old, new) = rows.pair(f, h, at);
                    let half = |index: Option<usize>, side, name| {
                        let layout = index.map(|i| rules::half_line(&hunk.lines[i], side));
                        let body = match layout {
                            Some(line) => {
                                let spans = syntax.spans(&theme, side, &line);
                                code_cells(&[Some(line.number)], line, p, spans, selectable)
                            }
                            None => el().fill(p.sheet_2),
                        };
                        body.key(format!("changes-{name}-{f}-{h}-{at}"))
                            .w(0.)
                            .grow(1.)
                            .shrink()
                            .min_w(0.)
                    };
                    row()
                        .w_full()
                        .min_w(0.)
                        .child(half(old, Side::Old, "old"))
                        .child(el().w(1.).fill(p.rule))
                        .child(half(new, Side::New, "new"))
                } else {
                    let line = &hunk.lines[at];
                    let (old, new) = rules::line_numbers(line);
                    let text = rules::whole_line(line);
                    let spans = syntax.spans(&theme, rules::whole_side(line), &text);
                    code_cells(&[old, new], text, p, spans, selectable)
                        .key(format!("changes-line-{f}-{h}-{at}"))
                };
                frame(p).child(line)
            }
            Row::Gap(_) => el().w_full().pb(rules::FILE_GAP).child(
                frame(p)
                    .h(8.)
                    .corners([0., 0., 8., 8.])
                    .border_sides([0., 1., 1., 1.], p.rule)
                    .border_layout(),
            ),
        }
    }
}

fn frame(p: &Palette) -> El {
    el().w_full()
        .min_w(0.)
        .fill(p.sheet)
        .border_sides([0., 1., 0., 1.], p.rule)
        .border_layout()
}

fn style(size: f32, weight: f32, mono: bool) -> TextStyle {
    let style = TextStyle::new(size, weight).lh(size * LINE_HEIGHT);
    if mono { style.mono() } else { style }
}

fn label(words: impl Into<String>, size: f32, weight: f32, ink: Color, mono: bool) -> El {
    text(words.into())
        .font(style(size, weight, mono))
        .color(ink)
}

pub(crate) fn path(path: &str, from: Option<&str>, size: f32, weight: f32, p: &Palette) -> El {
    let (from, name) = rules::path_line(path, from);
    row()
        .gap(S4)
        .min_w(0.)
        .shrink()
        .center_y()
        .children(from.map(|from| {
            label(from, size, weight, p.ink_3, true)
                .min_w(0.)
                .shrink()
                .truncate()
        }))
        .children(from.map(|_| label("\u{2192}", size, weight, p.ink_3, true).nowrap()))
        .child(
            label(name, size, weight, p.ink, true)
                .min_w(0.)
                .shrink()
                .truncate(),
        )
}

pub(crate) fn file_totals(
    binary: bool,
    added: Option<u64>,
    removed: Option<u64>,
    p: &Palette,
) -> El {
    if binary {
        return label(rules::BINARY, 10.5, REGULAR, p.ink_3, false).nowrap();
    }
    let (added, removed) = rules::totals(added, removed);
    row()
        .gap(5.)
        .center_y()
        .children(added.map(|n| label(n, CODE, REGULAR, p.ok, false).nowrap()))
        .children(removed.map(|n| label(n, CODE, REGULAR, p.danger, false).nowrap()))
}

pub(crate) fn code_cells(
    numbers: &[Option<u32>],
    line: Line<'_>,
    p: &Palette,
    spans: Vec<Span>,
    selectable: bool,
) -> El {
    let (tint, mark) = match line.kind {
        LineKind::Same => (Color::TRANSPARENT, Color::TRANSPARENT),
        LineKind::Removed => p.diff_removed,
        LineKind::Added => p.diff_added,
    };
    let (words, spans) = expanded_diff_spans(&line, spans, mark);
    let shown = if words.is_empty() {
        " ".to_owned()
    } else {
        words
    };
    row()
        .w_full()
        .min_w(0.)
        .items_start()
        .fill(tint)
        .children(numbers.iter().map(|number| {
            row().w(40.).pr(S6).justify_end().children(
                number.map(|n| label(n.to_string(), CODE, REGULAR, p.faint_words(), true).nowrap()),
            )
        }))
        .child(
            el().w(14.)
                .child(label(line.sign, CODE, REGULAR, p.ink_3, true).nowrap()),
        )
        .child(
            rich(shown, spans)
                .font(style(CODE, REGULAR, true))
                .color(p.ink)
                .grow(1.)
                .shrink()
                .min_w(0.)
                .pr(S8)
                .wrap_anywhere()
                .selectable(selectable),
        )
}

fn expanded_diff_spans(line: &Line<'_>, mut spans: Vec<Span>, mark: Color) -> (String, Vec<Span>) {
    if !line.text.contains('\t') || spans.is_empty() {
        let (words, ranges) = rules::expand_tabs(line.text, line.words);
        spans.extend(
            ranges
                .into_iter()
                .map(|range| Span::new(range.start, range.end).bg(mark, 0.)),
        );
        return (words, spans);
    }
    // The lexer works on the original text. Move its ranges and the changed
    // words to the same displayed characters after expanding tabs.
    let ranges: Vec<_> = spans
        .iter()
        .map(|span| span.start as usize..span.end as usize)
        .chain(line.words.iter().cloned())
        .collect();
    let (words, ranges) = rules::expand_tabs(line.text, &ranges);
    let (syntax, marks) = ranges.split_at(spans.len());
    for (span, range) in spans.iter_mut().zip(syntax) {
        span.start = range.start as u32;
        span.end = range.end as u32;
    }
    spans.extend(
        marks
            .iter()
            .map(|range| Span::new(range.start, range.end).bg(mark, 0.)),
    );
    (words, spans)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune_kit::syntax::Syntax;

    #[test]
    fn diff_sides_keep_their_own_comments_and_tabbed_changes_keep_marks() {
        let changes = unified_diff::parse(concat!(
            "--- a/sample.rs\n+++ b/sample.rs\n@@ -1,3 +1,3 @@\n",
            "-/* old\n+// new\n \tlet print = 1;\n-*/\n+let y = 2;\n",
        ));
        let hunk = &changes.files[0].hunks[0];
        let syntax = HunkSyntax::new(hunk, "sample.rs", "sample.rs");
        let theme = SyntaxTheme::neutral(true);
        let context = &hunk.lines[2];
        let old = rules::half_line(context, Side::Old);
        let mut new = rules::half_line(context, Side::New);
        assert!(
            syntax
                .spans(&theme, Side::Old, &old)
                .iter()
                .all(|span| span.color == Some(theme.color(Syntax::Comment)))
        );
        assert!(!syntax.spans(&theme, Side::Old, &old).is_empty());
        let changed = 13..14;
        new.words = std::slice::from_ref(&changed);
        let highlight = syntax.spans(&theme, Side::New, &new);
        let mark = rune_kit::Kit::neutral(true).c.success.icon;
        let (shown, spans) = expanded_diff_spans(&new, highlight, mark);
        assert_eq!(shown, "    let print = 1;");
        assert!(
            spans.contains(&Span::new(16, 17).color(theme.color(Syntax::Number))),
            "the new side's number is not part of the old side's comment: {spans:?}"
        );
        assert!(spans.contains(&Span::new(16, 17).bg(mark, 0.)));
    }
}
