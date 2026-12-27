//! The step row and the cards it opens, from core's drawing values.

use std::rc::Rc;

use alfonso_core::panes::chat_files;
use alfonso_core::step_log::{
    self, Call, DetailCounts, Line, MessageDetails, Metrics, OpenedStep, Output, PartCard,
    ShownFile, ShownPart, Tone,
};
use alfonso_core::step_speed;
use alfonso_core::wire::{steps::Fared, transcript::Key};
use rune::{
    Anim, Color, Cursor, El, LiveText, Span, Spring, TextStyle, Tx, col, el, rich, row, text,
};

use super::{
    CARD_GAP, CARD_X, CARD_Y, END, FIGURE_NOTE, GUTTER, LOG_ROW, LOG_TIME, Log, ROW_X, head_key,
    open, preview,
};
use crate::icons::{BRAIN, FILE_TEXT, IMAGE};
use crate::palette::{Palette, step_json};
use crate::state::App;
use crate::ui::scale::{LINE_HEIGHT, META, S4, S6, S8, S10, STEP_TIME};
use crate::ui::{BOLD, REGULAR, SEMIBOLD, icon};

const SPEED_SIZE: f32 = 12.;

pub(crate) struct Around<'a> {
    /// The time of a running call, for a dialog to draw.
    pub time: &'a dyn Fn(i64) -> Option<LiveText>,
    pub pane: u64,
    pub key: &'a Log,
    pub id: &'a str,
    pub p: &'a Palette,
}

impl Around<'_> {
    fn part_key(&self, name: &str, part: usize) -> String {
        format!("step-log-{name}-{}-{}-{part}", self.pane, self.id)
    }
}

pub(crate) fn words(words: impl Into<String>, size: f32, weight: f32, ink: Color) -> El {
    text(words.into())
        .font(TextStyle::new(size, weight).lh(size * LINE_HEIGHT))
        .color(ink)
}

pub(crate) fn mono(words: impl Into<String>, size: f32, weight: f32, ink: Color) -> El {
    text(words.into())
        .font(TextStyle::new(size, weight).mono().lh(size * LINE_HEIGHT))
        .color(ink)
}

fn quiet(words_: impl Into<String>, p: &Palette) -> El {
    words(words_, 12., REGULAR, p.ink_3).wrap()
}

fn speed_fits(line: &Line, speed: &str, width: f32) -> bool {
    let measure = |words: &str, size, weight| {
        rune::text::measure(words, &[], TextStyle::new(size, weight), None)
            .0
            .ceil()
    };
    // Let the speed use only spare space: a late report shouldn't cut the
    // message short or push the figures out of their place at the right.
    let used = 2. * GUTTER
        + LOG_TIME
        + 2. * CARD_GAP
        + measure(&line.text, 12.5, REGULAR)
        + line.reasoning.map_or(0., |_| 12. + ROW_X)
        + line
            .from
            .as_deref()
            .map_or(0., |from| measure(from, 12.5, BOLD) + ROW_X)
        + line.figures.as_ref().map_or(0., |counts| {
            measure(&counts.tokens, 12., REGULAR) + 2. * CARD_GAP + 7.
        });
    used + measure(speed, SPEED_SIZE, REGULAR) <= width
}

pub(super) fn render_row(
    line: Line,
    a: &Around<'_>,
    name: Rc<str>,
    picked: bool,
    width: f32,
) -> El {
    let p = a.p;
    let ink = match line.tone {
        Tone::Failed => p.danger,
        Tone::Quiet => p.ink_3,
        Tone::Normal => p.ink,
    };
    let (pane, key, id) = (a.pane, a.key.clone(), a.id.to_string());
    let speed = line
        .speed
        .as_ref()
        .filter(|speed| speed_fits(&line, speed, width));
    let label = match &line.speed {
        Some(speed) => format!("{}; {} {speed}", line.label, step_speed::LABEL),
        None => line.label,
    };
    let head = row()
        .key(head_key(pane, &id))
        .role("button")
        .label(label)
        .focusable(true)
        .tab_index(-1)
        .no_focus_ring()
        .h(LOG_ROW)
        .w_full()
        .px(GUTTER)
        .gap(CARD_GAP)
        .center_y()
        .motion(Spring::NONE)
        .fill(if picked { p.neutral_wash } else { p.sheet })
        .hover(p.sheet_2)
        .hover_motion(Anim::INSTANT, Anim::INSTANT)
        .child(mono(line.time, 12., REGULAR, p.ink_3).w(LOG_TIME).nowrap())
        .child(
            row()
                .center_y()
                .min_w(0.)
                .grow(1.)
                .shrink()
                .gap(ROW_X)
                .children(
                    line.reasoning
                        .map(|reason| icon(&BRAIN, 12., p.reasoning).help(reason)),
                )
                .children(line.from.map(|from| words(from, 12.5, BOLD, ink).nowrap()))
                .child(
                    words(line.text, 12.5, REGULAR, ink)
                        .min_w(0.)
                        .shrink()
                        .truncate(),
                ),
        )
        .children(speed.map(|speed| {
            words(speed, SPEED_SIZE, REGULAR, p.ink_3)
                .key(format!("step-log-speed-{pane}-{id}"))
                .a11y_hidden()
                .nowrap()
        }))
        .on_press(move |s: &mut App, tx: &mut Tx| open(s, pane, &key, &id, &name, tx));
    let mut head = preview::watch(head, a.pane, a.key, a.id);
    if let Some(counts) = line.figures {
        head = head
            .child(
                words(counts.tokens, 12., REGULAR, p.ink_3)
                    .key(format!("step-log-figures-{}-{}", a.pane, a.id))
                    .nowrap()
                    .role("label")
                    .label(counts.tokens_label),
            )
            .child(
                el().size(7., 7.)
                    .radius(3.5)
                    .fill(Colours::of(p).fare(counts.fare))
                    .help(counts.cache_tip),
            );
    }
    col()
        .w_full()
        .border_sides([0., 0., 1., 0.], p.rule)
        .border_layout()
        .child(head)
}

/// The line naming a day over the first step written on it
/// ([`step_log::day_line`]), drawn as a room draws its day lines: the rows
/// under it show their time alone.
pub(crate) fn day_line(day: String, p: &Palette) -> El {
    row().w_full().justify_center().pt(14.).pb(S6).child(
        words(day, 11., REGULAR, p.ink_3)
            .nowrap()
            .px(S10)
            .py(3.)
            .fill(p.rule)
            .radius(14.),
    )
}

/// The line that marks where the selected run starts in a run's
/// transcript opened from Analytics' Runs, in its chat and among its
/// steps: its words between two rules.
pub(crate) fn run_divider(said: String, p: &Palette) -> El {
    let rule = || {
        el().grow(1.)
            .min_w(0.)
            .border_sides([1., 0., 0., 0.], p.rule)
            .border_layout()
    };
    row()
        .w_full()
        .min_w(0.)
        .center_y()
        .gap(S10)
        .child(rule())
        .child(text(said).font(META).color(p.ink_3).nowrap())
        .child(rule())
}

pub(crate) fn body(opened: OpenedStep, a: &Around<'_>) -> El {
    match opened {
        OpenedStep::RunnerWritten(detail) => el()
            .px(GUTTER)
            .pt(ROW_X)
            .pb(END)
            .child(quiet(detail, a.p).selectable(true)),
        OpenedStep::Message(message) => details(*message, a),
    }
}

fn details(message: MessageDetails, a: &Around<'_>) -> El {
    let p = a.p;
    let copy = message.id.clone();
    let footer = row()
        .gap(ROW_X)
        .center_y()
        .child(
            mono(message.id.clone(), 12., REGULAR, p.ink_3)
                .nowrap()
                .selectable(true),
        )
        .child(
            words(message.ordinal, 12., REGULAR, p.ink_3)
                .grow(1.)
                .min_w(0.)
                .shrink()
                .truncate(),
        )
        .child(
            row()
                .px(ROW_X)
                .radius(4.)
                .border(1., p.rule_2)
                .border_layout()
                .role("button")
                .label("Copy id")
                .focusable(true)
                .on_press(move |s: &mut App, tx: &mut Tx| {
                    crate::panes::document::copy_text(s, copy.clone(), tx)
                })
                .child(words("Copy id", 12., REGULAR, p.ink_3).nowrap()),
        );
    let speed = message.speed.map(|speed| speed_line(speed, p));
    let (counts, speed) = match message.counts {
        Some(DetailCounts::Reported(figure)) => (Some(metrics(figure, speed, p)), None),
        Some(DetailCounts::Missing(words)) => (Some(quiet(words, p)), speed),
        None => (None, speed),
    };
    col()
        .w_full()
        .px(GUTTER)
        .pt(ROW_X)
        .pb(END)
        .gap(CARD_GAP)
        .children(counts)
        .children(speed)
        .children(message.status.map(|(status, reason)| {
            let line = quiet(status, p);
            if let Some(reason) = reason {
                line.help(reason)
            } else {
                line
            }
        }))
        .children(message.parts.into_iter().map(|part| shown_part(part, a)))
        .children(files(
            message.files,
            &format!("step-log-files-{}-{}", a.pane, a.id),
            a.key,
            p,
        ))
        .child(footer)
}

fn part_card(index: usize, a: &Around<'_>) -> El {
    col()
        .key(a.part_key("part", index))
        .w_full()
        .gap(ROW_X)
        .px(CARD_X)
        .py(CARD_Y)
        .border(1., a.p.rule)
        .border_layout()
        .radius(ROW_X)
        .fill(a.p.sheet)
}

fn shown_part(part: ShownPart, a: &Around<'_>) -> El {
    let ShownPart { index, card } = part;
    let (title, body) = match card {
        PartCard::Call(content) => return call(*content, index, a),
        PartCard::Quiet { title, text } => (title, quiet(text, a.p).selectable(true)),
        PartCard::Text { title, body, lines } => {
            let body = shown_text(body, false, index, a);
            let body = if let Some(lines) = lines {
                col().gap(S4).child(body).children(
                    lines
                        .into_iter()
                        .map(|line| quiet(line, a.p).selectable(true)),
                )
            } else {
                body
            };
            (title, body)
        }
    };
    part_card(index, a)
        .child(words(title, 12., SEMIBOLD, a.p.ink))
        .child(body)
}

fn shown_text(output: Output, failed: bool, index: usize, a: &Around<'_>) -> El {
    let output_key = a.part_key("output-text", index);
    col()
        .w_full()
        .gap(ROW_X)
        .child(code(output.text, output.json, failed, a.p).key(output_key.clone()))
        .children(output.more.map(|more| {
            words(more.clone(), 12., REGULAR, a.p.ink)
                .self_start()
                .key(a.part_key("output", index))
                .role("button")
                .label(more)
                .focusable(true)
                .on_press(move |s: &mut App, tx: &mut Tx| {
                    tx.keep_on_screen(output_key.clone());
                    crate::dialog::step::show_output(s, tx.window_key(), index);
                })
        }))
}

fn call(content: Call, index: usize, a: &Around<'_>) -> El {
    let p = a.p;
    let label = |name| words(name, 11., REGULAR, p.ink_3);
    let running = content.running_since.and_then(a.time);
    let figures = match running {
        // Only the number counts on. It stands where the time comes that the call
        // took.
        Some(time) => row()
            .child(
                text("")
                    .font(STEP_TIME.features("'tnum' 1"))
                    .color(p.ink_3)
                    .nowrap()
                    .live_text_reflow(&time)
                    .a11y_hidden(),
            )
            .child(quiet(format!("\u{a0}\u{b7} {}", content.size), p)),
        None => quiet(content.figures(), p),
    };
    let mut card = part_card(index, a)
        .child(
            row()
                .justify_between()
                .center_y()
                .child(mono(content.tool, 12., SEMIBOLD, p.ink).selectable(true))
                .child(figures),
        )
        .children(content.about.map(|name| quiet(name, p)))
        .child(label(content.input_label))
        .children(content.arguments_note.map(|note| quiet(note, p)))
        .child(match content.input {
            Ok((text, json)) => code(text, json, false, p).key(a.part_key("input", index)),
            Err(note) => quiet(note, p),
        });
    if let Some((title, output)) = content.output {
        card = card
            .child(label(title))
            .child(shown_text(output, content.failed, index, a));
    }
    if let Some((title, note)) = content.output_unloaded {
        card = card.child(label(title)).child(quiet(note, p));
    }
    card.children(files(content.files, &a.part_key("media", index), a.key, p))
}

fn code(text: String, json: bool, failed: bool, p: &Palette) -> El {
    let spans = if json && !failed {
        step_log::syntax(&text)
            .into_iter()
            .map(|(range, kind)| Span::new(range.start, range.end).color(step_json(kind, p)))
            .collect()
    } else {
        Vec::new()
    };
    el().w_full()
        .padding(ROW_X)
        .radius(ROW_X)
        .fill(p.sheet_2)
        .child(
            // Text wraps at its element's width, and left to itself that
            // width is the longest line's: the element takes the box's
            // width so a long line wraps inside the box. A command, a path
            // or a line of JSON often has no space to break at, so a word
            // too long for a line breaks inside itself.
            rich(text, spans)
                .font(TextStyle::new(12., REGULAR).mono().lh(12. * 1.3))
                .color(if failed { p.danger } else { p.ink_2 })
                .w_full()
                .min_w(0.)
                .wrap_anywhere()
                .selectable(true),
        )
}

/// The files a step carried, as chips. A file whose bytes the chat's host
/// stores opens in the reader, as the same chip does in the chat. A quick
/// session's opens nothing: the reader asks for a file by the chat's harness
/// and session, which may be another chat's.
fn files(files: Vec<ShownFile>, key: &str, log: &Log, p: &Palette) -> Option<El> {
    let chat: Key = log.listed();
    (!files.is_empty()).then(|| {
        row()
            .flex_wrap()
            .gap(S6)
            .children(files.into_iter().enumerate().map(|(at, file)| {
                let is_image = file.is_image();
                let name = file.bytes.map_or_else(
                    || file.name.clone(),
                    |bytes| format!("{} · {}", file.name, alfonso_core::sizes::size(bytes)),
                );
                let chip = row()
                    .key(format!("{key}-file-{at}"))
                    .h(28.)
                    .gap(S6)
                    .px(S8)
                    .center_y()
                    .radius(6.)
                    .fill(p.sheet_2)
                    .border(1., p.rule)
                    .border_layout()
                    .child(icon(
                        if is_image { &IMAGE } else { &FILE_TEXT },
                        13.,
                        p.ink_3,
                    ))
                    .child(words(name, 11.5, REGULAR, p.ink_2).max_w(220.).truncate());
                // Only a stored digest gives a file something to open.
                match chat_files::chip_document(&file, Some(&chat)) {
                    Some(document) => chip
                        .role("button")
                        .label(chat_files::chip_open_label(&file.name))
                        .focusable(true)
                        .keyboard_focus_only()
                        .cursor(Cursor::Pointer)
                        .hover(p.sheet_3)
                        .hover_border(p.ink_4)
                        .on_press(move |s: &mut App, tx: &mut Tx| {
                            crate::panes::document::open(s, document.clone(), Some(tx))
                        }),
                    None => chip,
                }
            }))
    })
}

/// "Speed  Fast asked for, Standard used", and why the used one is missing.
fn speed_line(speed: step_speed::Fact, p: &Palette) -> El {
    col()
        .gap(S4)
        .child(
            row()
                .gap(ROW_X)
                .child(words(step_speed::LABEL, SPEED_SIZE, REGULAR, p.ink))
                .child(
                    words(speed.words, SPEED_SIZE, REGULAR, p.ink_2)
                        .min_w(0.)
                        .shrink()
                        .wrap_anywhere(),
                ),
        )
        .children(speed.note.map(|note| quiet(note, p)))
}

/// The step's counts in a card of their own, with its speed as the last fact
/// before the sentences about estimates.
fn metrics(figure: Metrics, speed: Option<El>, p: &Palette) -> El {
    let colors = Colours::of(p);
    let bar = row()
        .w_full()
        .h(6.)
        .radius(3.)
        .clip_rounded(3.)
        .fill(p.sheet_3)
        .children(
            [colors.cached, colors.part, colors.new]
                .into_iter()
                .zip(figure.bar)
                .filter_map(|(color, share)| {
                    share.map(|share| el().h_full().w_frac(share).fill(color))
                }),
        );
    col()
        .gap(ROW_X)
        .padding(CARD_X)
        .border(1., p.rule)
        .border_layout()
        .radius(ROW_X)
        .fill(p.sheet)
        .child(
            // In a narrow pane the two don't fit one line: the finish
            // reason goes under the model's name.
            row()
                .flex_wrap()
                .gap(ROW_X)
                .justify_between()
                .center_y()
                .child(words(figure.model, 12., REGULAR, p.ink))
                .child(quiet(figure.finish, p)),
        )
        .child(bar)
        .child(col().children(figure.table.into_iter().map(|line| {
            row()
                .w_full()
                .gap(ROW_X)
                .center_y()
                .child(words(line.label, 12., REGULAR, p.ink).grow(1.))
                .child(words(line.count, 12., REGULAR, p.ink).nowrap())
                .child(quiet(line.note, p).w(FIGURE_NOTE).min_w(0.).shrink())
        })))
        .child(
            row()
                .gap(ROW_X)
                .center_y()
                .child(words(figure.cache_label, 12., REGULAR, p.ink))
                .child(words(
                    figure.cache,
                    12.,
                    REGULAR,
                    // A step that can't be judged is neither good nor bad
                    // news: its words are plain, not a verdict's colour.
                    match figure.fare {
                        Fared::Unjudged => p.ink_2,
                        fare => colors.fare(fare),
                    },
                )),
        )
        .children(speed)
        .children(
            figure
                .estimates
                .into_iter()
                .map(|sentence| quiet(sentence, p)),
        )
}

struct Colours {
    ok: Color,
    part: Color,
    bad: Color,
    new: Color,
    cached: Color,
}

impl Colours {
    fn of(p: &Palette) -> Self {
        Self {
            ok: p.ok,
            part: p.warn,
            bad: p.danger,
            new: p.idle,
            cached: p.ok,
        }
    }

    fn fare(&self, fare: Fared) -> Color {
        match fare {
            Fared::Hit => self.ok,
            Fared::Part => self.part,
            Fared::Bust => self.bad,
            Fared::Unjudged => self.new,
        }
    }
}
