//! Draws the setup sheet: the head, the parts down the left, the step on
//! the right, and the foot's buttons and keys.

use std::sync::Mutex;

use alfonso_core::panes::doctor::{CANT_START, NOT_FOUND, StartFailure};
use alfonso_core::panes::setup::safety;
use alfonso_core::panes::setup::{self as rules, Act, Step};
use alfonso_core::setup::inputs::Entry;
use alfonso_core::setup::state::{Part, SetupState};
use alfonso_core::setup::{PartState, Question, SummaryNote};
use alfonso_core::stack::Unfinished;
use rune::{
    Color, El, PhysicalInput, ScrollSource, ScrollSpec, Span, TextStyle, col, el, row, text,
};

use super::{Opened, STOP_KEY, WORDS};
use crate::dialog::{Foot, FootAction, Frame, Ground, Head, Weight, foot_action, frame_text};
use crate::icons;
use crate::palette::Palette;
use crate::panes::LINE_HEIGHT;
use crate::state::{App, InWindow, Which, WindowId};
use crate::ui::choice_card::{Card, Mark, choice_card};
use crate::ui::scale::{self, S2, S4, S6, S8, S10, S12, S16, S24};
use crate::ui::{MEDIUM, REGULAR, SEMIBOLD, app_icon, icon, pressable};

/// What setup says about itself, and what it says about one part.
const SAYS: f32 = 14.;
const ABOUT_A_PART: f32 = 13.;
/// Twelve lines of an administrator's command (with the top inset) before
/// its box scrolls itself.
const ADMIN_COMMAND_MAX_H: f32 = 12. * 18. + S10;
/// Line height of `scale::CODE` (12 px font with an 18 px line), for key scroll.
const ADMIN_COMMAND_LINE: f32 = 18.;
/// Scroll key of the command box on the needs-an-administrator end page.
const ADMIN_COMMAND_KEY: &str = "setup-admin-command-scroll";
const WIDTH: f32 = 900.;
const MARGIN_X: f32 = 44.;
const MARGIN_Y: f32 = 36.;
/// The body's height when the window has room for it.
const BODY: f32 = 470.;
const PARTS: f32 = 300.;
/// Below this width the sheet shows the step alone.
const NARROW: f32 = 640.;
/// The scrolling list of parts, under the parts column's heading.
pub(super) const PARTS_LIST: &str = "setup-parts-list";

/// The step's own scroll, on the right of the parts.
pub(super) const STEP: &str = "setup-step";

/// The key of part `at`'s row in the parts list.
pub(super) fn part_key(at: usize) -> String {
    format!("setup-part-{at}")
}

/// The key of choice `at` of the open question.
pub(super) fn choice_key(at: usize) -> String {
    format!("{}{at}", super::CHOICE_PREFIX)
}

const ANSWER_KEYS: [&str; 8] = [
    "setup-answer-0",
    "setup-answer-1",
    "setup-answer-2",
    "setup-answer-3",
    "setup-answer-4",
    "setup-answer-5",
    "setup-answer-6",
    "setup-answer-7",
];

/// The key of the foot button that does `act`.
pub(super) fn button_key(act: &Act) -> &'static str {
    match act {
        Act::Answer(Some(at)) => ANSWER_KEYS.get(*at).copied().unwrap_or("setup-answer-more"),
        Act::Answer(None) | Act::LeaveChecklist => "setup-leave",
        Act::AnswerPicked | Act::SendTicked | Act::SendWords => "setup-continue",
        Act::SkipWords => "setup-skip",
        Act::Stop => STOP_KEY,
        Act::TryAgain => "setup-try-again",
        Act::OpenApp => "setup-open-app",
        Act::Start(_) => "setup-start",
        Act::OpenLog => "setup-open-log",
        Act::Close => "setup-close",
        Act::CopyCommand => "setup-copy-command",
    }
}

/// The foot's buttons and keys for where setup is now.
pub(super) fn foot_rules(s: &App, which: impl Which) -> rules::Foot {
    let which_id = s.windows.id_of(which);
    let step = super::step(s);
    let mut foot = super::program_foot(s, &step).unwrap_or_else(|| {
        let ready = words_ready(s, which_id, &step);
        rules::operator_prompt::foot_for(
            super::entry(s),
            &step,
            ready,
            super::state(s).log_path().is_some(),
        )
    });
    if super::copied_now(s, which_id)
        && let Some(button) = foot
            .buttons
            .iter_mut()
            .find(|button| button.act == Act::CopyCommand)
    {
        button.label = rules::operator_prompt::COPIED.to_owned();
    }
    if super::waiting_for_restart(s) {
        foot.waiting_for_restart()
    } else {
        foot
    }
}

/// Whether every recovery word setup asks for now has been typed.
pub(super) fn words_ready(s: &App, which: impl Which, step: &Step<'_>) -> bool {
    match step {
        Step::Words(request) => {
            super::opened(s, which).is_some_and(|opened| opened.words.typed() == request.word_count)
        }
        _ => false,
    }
}

/// The foot's hints take words that last as long as the app, and setup's
/// own labels ("Cancel setup", "Skip") come from its stream. Each distinct
/// label is kept once; setup sends a handful, each at most 80 characters.
pub(super) fn lasting(words: &str) -> &'static str {
    static KEPT: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());
    let mut kept = KEPT.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(found) = kept.iter().find(|kept| **kept == words) {
        return found;
    }
    // Past this many, the label stands as the sheet's own word for it.
    if kept.len() >= 64 {
        return rules::CONTINUE;
    }
    let made: &'static str = Box::leak(words.to_owned().into_boxed_str());
    kept.push(made);
    made
}

pub(in crate::dialog) fn words(value: &str, size: f32, weight: f32, ink: Color) -> El {
    text(value)
        .font(TextStyle::new(size, weight).lh((size * LINE_HEIGHT).round()))
        .color(ink)
        .w_full()
        .min_w(0.)
        .wrap()
}

pub(in crate::dialog) fn draw(s: &InWindow, opened: &Opened, window: [f32; 2]) -> Frame {
    let p = &s.palette;
    let which = s.id();
    let state = super::state(s);
    let step = super::step(s);
    let width = (window[0] - 2. * MARGIN_X).clamp(0., WIDTH);
    let sheet_title = if super::entry(s) == Entry::OperatorPrompt {
        rules::operator_prompt::SHEET_TITLE
    } else {
        rules::TITLE
    };
    let mut head = Head::new(s, sheet_title);
    head.tile = Some(app_icon::head());
    head.subtitle = rules::subtitle(state);
    let spec = foot_rules(s, which);
    let mut foot = Foot::new(
        spec.hints
            .iter()
            .map(|(keys, label)| (*keys, lasting(label)))
            .collect::<Vec<_>>(),
    );
    if let Some(label) = spec.escape_hint(&step) {
        foot.escape_action(lasting(label));
    } else {
        foot.hide_escape_hint();
    }
    if super::waiting_for_restart(s) {
        foot.note = Some(rules::WAITING_FOR_RESTART.into());
    }
    foot.actions = spec
        .buttons
        .iter()
        .map(|button| action(s, which, button))
        .collect();
    let body_height =
        (window[1] - 2. * MARGIN_Y - head.height(width) - foot.standard_height()).clamp(0., BODY);
    let body = row()
        .w_full()
        .h(body_height)
        .min_h(0.)
        .children((width >= NARROW && state.parts.len() > 1).then(|| parts(s, opened, state)))
        .child(right(s, opened, &step, state));
    Frame {
        width,
        label: sheet_title.into(),
        ground: Ground::Flat(p.sheet),
        focus_surface: true,
        scroll: false,
        head,
        body,
        foot,
    }
}

pub(super) fn action(s: &InWindow, which: WindowId, button: &rules::Button) -> FootAction {
    let weight = match button.weight {
        rules::Weight::Plain => Weight::Plain,
        rules::Weight::PlainDanger => Weight::PlainDanger,
        rules::Weight::Primary => Weight::Primary,
        rules::Weight::Danger => Weight::Danger,
        rules::Weight::Waiting => Weight::Preparing,
    };
    let key = button_key(&button.act);
    let act = button.act.clone();
    let control = foot_action(s, key, &button.label, weight);
    if act == Act::Stop {
        let progress = super::stop_progress(s, which);
        let p = &s.palette;
        let held = p.danger.alpha(0.3);
        return control.bind(move |control| {
            control
                .clip_rounded(6.)
                .children(progress.map(|value| {
                    row()
                        .absolute(0., 0.)
                        .w_full()
                        .h_full()
                        .a11y_hidden()
                        .child(el().grow(value.max(0.001)).h_full().fill(held))
                        .child(el().grow((1. - value).max(0.001)).h_full())
                }))
                .focusable(true)
                .on_press(move |s: &mut App, tx: &mut rune::Tx| {
                    super::act(s, Act::Stop, STOP_KEY, tx)
                })
                .on_drag(move |s: &mut App, drag, tx| match drag.phase {
                    rune::Phase::Down => super::stop_down(s, drag.clicks as usize, tx),
                    rune::Phase::Up => super::stop_up(s, tx),
                    rune::Phase::Move => {}
                })
                .on_key(super::stop_key)
                .on_key_up(super::key_up)
                .on_physical_input(|s: &mut App, input, tx| {
                    if matches!(input, PhysicalInput::FocusLost) {
                        super::focus_lost(s, tx);
                    }
                    false
                })
        });
    }
    if weight == Weight::Preparing {
        return control.bind(|control| control.disabled(true));
    }
    control.bind(move |control| {
        pressable(control.focusable(true), move |s, tx| {
            super::act(s, act.clone(), key, tx)
        })
    })
}

pub(super) fn parts(s: &App, opened: &Opened, state: &SetupState) -> El {
    let p = &s.palette;
    let under_way = rules::under_way(state);
    // A scroll the person makes holds off following the part in progress
    // for a while (`super::follow_parts`). The handler can only leave a
    // mark; the poll it wakes reads the mark with the window's clock.
    let by_hand = opened.by_hand.clone();
    let wake = s.poll_waker();
    col()
        .key("setup-parts")
        .w(PARTS)
        .h_full()
        .min_h(0.)
        .fill(p.recessed)
        .border_sides([0., 1., 0., 0.], p.rule)
        .border_layout()
        // The heading stays put above the list, which scrolls under it,
        // and keeps 8 points between its words and the rows' clipped edge.
        .children(state.plan.as_ref().map(|_| {
            row()
                .w_full()
                .px(14.)
                .pt(14.)
                .pb(S8)
                .child(caption(p, &rules::parts_heading(state.parts.len())).role("heading"))
        }))
        .child(
            col()
                .key(PARTS_LIST)
                .role("list")
                .w_full()
                .min_h(0.)
                .grow(1.)
                .scroll(ScrollSpec::default())
                .on_scroll_offset(move |at| {
                    if at.source == ScrollSource::Direct
                        && !by_hand.replace(true)
                        && let Some(wake) = &wake
                    {
                        wake();
                    }
                })
                .children(
                    state
                        .parts
                        .iter()
                        .enumerate()
                        .map(|(at, part)| part_row(p, part, under_way).key(part_key(at))),
                ),
        )
}

/// A part's row with what it does or came to, as its plan and the stream
/// say.
pub(in crate::dialog) fn part_row(p: &Palette, part: &Part, under_way: bool) -> El {
    part_row_saying(p, part, &rules::part_line(part, under_way))
}

/// A part's row with `line` under its name; an empty one leaves it out.
pub(in crate::dialog) fn part_row_saying(p: &Palette, part: &Part, line: &str) -> El {
    let (glyph, ink) = match &part.state {
        None | Some(PartState::Waiting | PartState::Other(_)) => (&icons::CIRCLE_DASHED, p.ink_4),
        Some(PartState::Working | PartState::ModelDownload) => (&icons::LOADER_CIRCLE, p.ink_2),
        Some(PartState::Done) => (&icons::CIRCLE_CHECK, p.ok),
        Some(PartState::Skipped | PartState::NotNow) => (&icons::CIRCLE_MINUS, p.ink_3),
        Some(PartState::Limited) => (&icons::CIRCLE_ALERT, p.warn),
        Some(PartState::Failed) => (&icons::CIRCLE_X, p.danger),
    };
    let failed = part.state == Some(PartState::Failed);
    let line = Some(line).filter(|line| !line.is_empty());
    let limit = part
        .state
        .is_none()
        .then_some(part.plan.limit.as_deref())
        .flatten();
    let size = (part.state.is_none() && part.plan.download_bytes > 0)
        .then(|| rules::size(part.plan.download_bytes));
    let spoken = [Some(part.plan.name.as_str()), line, limit, size.as_deref()]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(". ");
    let body = col()
        .min_w(0.)
        .grow(1.)
        .shrink()
        .gap(1.)
        .child(
            frame_text(part.plan.name.clone(), 13., 18., MEDIUM, p.ink)
                .min_w(0.)
                .shrink()
                .truncate(),
        )
        .children(
            line.map(|line| words(line, 12., REGULAR, if failed { p.danger } else { p.ink_3 })),
        )
        .children(limit.map(|limit| words(limit, 12., REGULAR, p.ink_3)))
        .children(rules::part_progress(part).map(|done| bar(p, done, 4.).mt(5.)));
    row()
        .role("listitem")
        .label(spoken)
        .w_full()
        .min_w(0.)
        .px(14.)
        .py(S8)
        .gap(S10)
        .child(el().pt(1.).child(icon(glyph, 15., ink)).a11y_hidden())
        .child(body.a11y_hidden())
        .children(size.map(|size| frame_text(size, 12., 16., REGULAR, p.ink_3).a11y_hidden()))
}

pub(in crate::dialog) fn bar(p: &Palette, done: f32, height: f32) -> El {
    row()
        .w_full()
        .h(height)
        .radius(height / 2.)
        .fill(p.sheet_3)
        .a11y_hidden()
        .child(
            el().h_full()
                .w(0.)
                .grow(done.max(0.001))
                .radius(height / 2.)
                .fill(p.bar_part),
        )
        .child(el().h_full().w(0.).grow((1. - done).max(0.001)))
}

pub(super) fn title(p: &Palette, value: &str) -> El {
    words(value, 20., SEMIBOLD, p.ink)
        .role("heading")
        .label(value.to_owned())
}

/// What a question says over its choices, each heading with its text close
/// under it.
fn body(p: &Palette, question: &Question) -> Vec<El> {
    rules::passages(question)
        .into_iter()
        .flat_map(|passage| {
            let lines = passage
                .lines
                .into_iter()
                .map(|line| words(line, SAYS, REGULAR, p.ink_2));
            match passage.heading {
                None => lines.collect::<Vec<_>>(),
                Some(heading) => vec![
                    col()
                        .w_full()
                        .min_w(0.)
                        .gap(S4)
                        .child(
                            words(heading, SAYS, SEMIBOLD, p.ink)
                                .role("heading")
                                .label(heading.to_owned()),
                        )
                        .children(lines),
                ],
            }
        })
        .collect()
}

fn sentences<'a>(p: &'a Palette, lines: &'a [String]) -> impl Iterator<Item = El> + 'a {
    lines
        .iter()
        .filter(|line| !line.is_empty())
        .map(|line| words(line, 14., REGULAR, p.ink_2))
}

pub(super) fn notice(p: &Palette, line: &str, ink: Color, glyph: &'static rune::Icon) -> El {
    row()
        .role("note")
        .label(line.to_owned())
        .w_full()
        .min_w(0.)
        .px(S12)
        .py(S10)
        .gap(S10)
        .radius(8.)
        .fill(p.sheet_2)
        .border(1., p.rule)
        .border_layout()
        .child(el().pt(1.).child(icon(glyph, 15., ink)).a11y_hidden())
        .child(
            col()
                .min_w(0.)
                .grow(1.)
                .shrink()
                .child(words(line, 13., REGULAR, p.ink_2).a11y_hidden()),
        )
}

pub(super) fn right(s: &InWindow, opened: &Opened, step: &Step<'_>, state: &SetupState) -> El {
    let p = &s.palette;
    let lacking = super::lacking(s, step);
    // With one part there is nothing to count, and the box that asks for the
    // password says what is going on.
    let counts = state.parts.len() > 1;
    let done_line = counts.then(|| words(&rules::done_line(state), 14., REGULAR, p.ink_2));
    let mut column = step_column();
    // An error setup sent about the last answer stands above the question
    // it asks again.
    if matches!(
        step,
        Step::Plan { .. } | Step::Question(_) | Step::Checklist(_) | Step::Words(_)
    ) && let Some(error) = &state.error
    {
        column = column.child(notice(p, &error.sentence, p.danger, &icons::CIRCLE_X));
    }
    column = match step {
        Step::Done => column.child(
            row()
                .gap(S10)
                .center_y()
                .child(icon(&icons::CIRCLE_CHECK, 22., p.ok).a11y_hidden())
                .child(title(p, rules::DONE).shrink().min_w(0.)),
        ),
        _ if lacking.is_some() => column.child(title(p, rules::DIDNT_RUN)),
        Step::Prompt(_) if !counts => column,
        Step::Working if !counts => column.child(title(p, rules::WORKING_ON_ONE)),
        _ => column.children(rules::title(step).map(|value| title(p, &value))),
    };
    column = match step {
        Step::Starting | Step::Stopping | Step::NothingChanged => column,
        Step::Plan { plan, question } => {
            let version = state
                .start
                .as_ref()
                .and_then(|start| start.version.as_deref());
            let go = question
                .choices
                .get(question.selected.unwrap_or(0))
                .map_or("", |choice| choice.label.as_str());
            column
                .child(words(
                    &rules::plan_line(plan, version),
                    14.,
                    REGULAR,
                    p.ink_2,
                ))
                .children(body(p, question))
                .child(words(&rules::plan_note(go), 13., REGULAR, p.ink_3))
        }
        Step::Question(question) if rules::radio_choices(question).is_empty() => {
            column.children(body(p, question))
        }
        Step::Question(question) if safety::explained(question) => column
            .children(body(p, question))
            .child(super::safety::draw(s, opened, question)),
        Step::Question(question) => {
            let current = super::current(s, s.id(), question);
            column
                .children(body(p, question))
                .child(col().w_full().gap(S8).pt(S6).children(
                    question.choices.iter().enumerate().map(|(at, choice)| {
                        choice_card(
                            s,
                            Card {
                                key: choice_key(at),
                                label: &choice.label,
                                detail: &choice.detail,
                                mark: Mark::Radio(at == current),
                                current: at == current,
                                aside: None,
                                note: None,
                                danger: choice.tone.is_some(),
                            },
                            move |s, tx| super::pick(s, at, tx),
                        )
                    }),
                ))
        }
        Step::Checklist(question) => column
            .children(body(p, question))
            .child(checklist(s, question)),
        Step::Unanswerable(question) => column.children(body(p, question)).children(
            question
                .choices
                .iter()
                .map(|choice| words(&choice.label, 14., MEDIUM, p.ink)),
        ),
        Step::Words(request) => column
            .children(sentences(p, &request.body))
            .child(
                crate::ui::secret_words::grid(
                    s,
                    &opened.words,
                    WORDS,
                    {
                        let which = s.id();
                        move |s, at| super::word_field(s, which, at)
                    },
                    |_, _, _| false,
                )
                .pt(S4),
            )
            .child(words(
                &rules::words_note(request.word_count),
                12.,
                REGULAR,
                p.ink_3,
            )),
        Step::Prompt(sentence) => {
            column
                .children(done_line)
                .child(prompt(p, sentence, rules::PROMPT_NOTE))
        }
        Step::Working => {
            let done = state
                .parts
                .iter()
                .filter(|part| {
                    matches!(
                        part.state,
                        Some(
                            PartState::Done
                                | PartState::Limited
                                | PartState::Skipped
                                | PartState::NotNow
                        )
                    )
                })
                .count();
            let share = done as f32 / state.parts.len().max(1) as f32;
            column
                .children(done_line)
                .children(counts.then(|| bar(p, share, 6.)))
                .child(words(rules::KEEP_USING, 13., REGULAR, p.ink_3))
        }
        Step::Done => column
            .children(
                super::open_page(s, step)
                    .and_then(|page| page.sentence())
                    .map(|line| {
                        text(line)
                            .font(scale::BODY)
                            .color(p.danger)
                            .w_full()
                            .min_w(0.)
                            .wrap()
                            .key("setup-open-status")
                            .role("status")
                            .label(line.to_owned())
                    }),
            )
            .children(missing(p, state, &s.data.unfinished))
            .children(
                rules::protection_line(state)
                    .map(|line| words(&line, ABOUT_A_PART, REGULAR, p.ink_2)),
            )
            .children(next(p, step, state)),
        Step::Stopped | Step::Unfinished => column
            .children(rules::stopped_line(state).map(|line| words(&line, SAYS, REGULAR, p.ink_2)))
            .children(next(p, step, state)),
        Step::PartFailed(part) => column.children(
            rules::failure_line(part, state).map(|text| words(text, 14., REGULAR, p.ink_2)),
        ),
        Step::OperatorPromptDone(part) => column
            .children(
                part.text
                    .as_deref()
                    .filter(|text| !text.trim().is_empty())
                    .map(|line| words(line, SAYS, REGULAR, p.ink_2)),
            )
            .children(
                rules::protection_line(state)
                    .map(|line| words(&line, ABOUT_A_PART, REGULAR, p.ink_2)),
            ),
        Step::OperatorPromptLimited(part) => {
            let column = column.children(
                part.text
                    .as_deref()
                    .filter(|text| !text.trim().is_empty())
                    .map(|line| words(line, SAYS, REGULAR, p.ink_2)),
            );
            if let Some(command) = rules::operator_prompt::needs_admin_command(part) {
                column.child(admin_command_box(p, command))
            } else {
                column.children(
                    rules::protection_line(state)
                        .map(|line| words(&line, ABOUT_A_PART, REGULAR, p.ink_2)),
                )
            }
        }
        Step::Refused(error) => {
            // Setup's own errors can start with a small letter.
            let sentence = alfonso_core::phrases::capitalized(&error.sentence);
            column.child(words(&sentence, 14., REGULAR, p.ink_2))
        }
        Step::TooOld | Step::CantRun(_) if lacking.is_some() => {
            column.children(lacking.map(|lacking| words(lacking.sentence(), 14., REGULAR, p.ink_2)))
        }
        Step::NoResult => column.child(words(rules::NO_RESULT_NOTE, 14., REGULAR, p.ink_2)),
        Step::TooOld => column.child(words(
            rules::operator_prompt::too_old_note(super::entry(s)),
            14.,
            REGULAR,
            p.ink_2,
        )),
        Step::CantRun(failure) => column.child(words(
            match failure {
                StartFailure::NotFound(_) => NOT_FOUND,
                StartFailure::CantStart(_) => CANT_START,
            },
            14.,
            REGULAR,
            p.ink_2,
        )),
    };
    // Setup's notices stay in sight whatever it shows.
    column = column.children(
        state
            .notices
            .iter()
            .map(|line| notice(p, line, p.ink_3, &icons::CIRCLE_ALERT)),
    );
    if foot_rules(s, s.id())
        .buttons
        .iter()
        .any(|button| button.act == Act::OpenLog)
        && let Some(failure) = opened.open_failure.failure()
    {
        column = column.child(crate::ui::open_failure::draw(
            s,
            failure,
            "setup-open-failure",
            0,
        ));
    }
    step_scroll(column)
}

/// The command an administrator can run in a box of its own: monospaced,
/// never soft-wrapped (its own line breaks only), scrolling by itself when
/// taller than about twelve lines and with arrow keys once focused.
fn admin_command_box(p: &Palette, command: &str) -> El {
    let viewport = col()
        .key(ADMIN_COMMAND_KEY)
        .role("region")
        .label("Command an administrator can run")
        .w_full()
        .min_w(0.)
        .max_h(ADMIN_COMMAND_MAX_H)
        .scroll(ScrollSpec::default())
        .child(
            row().min_w(0.).px(S12).py(S10).child(
                text(command.to_owned())
                    .font(scale::CODE)
                    .color(p.ink)
                    .nowrap(),
            ),
        );
    let viewport =
        crate::ui::scrolled_by_keys(viewport, ADMIN_COMMAND_KEY.to_owned(), ADMIN_COMMAND_LINE);
    // Border and fill go on a plain wrapper rather than on the scroll
    // viewport itself, so the frame surrounds the scrolling lines.
    col()
        .w_full()
        .min_w(0.)
        .radius(scale::RADIUS_CONTROL)
        .fill(p.sheet_2)
        .border(1., p.rule)
        .border_layout()
        .child(viewport)
}

/// The step's own column: its inset and the room between its parts.
pub(super) fn step_column() -> El {
    col().w_full().min_w(0.).px(28.).py(S24).gap(14.)
}

/// The step's column inside the scroll that holds it when it is taller
/// than the window.
pub(super) fn step_scroll(column: El) -> El {
    col()
        .key(STEP)
        .min_w(0.)
        .grow(1.)
        .shrink()
        .h_full()
        .scroll(ScrollSpec::default())
        .child(column)
}

/// The parts setup finished that can't do all of their work yet, and what
/// else `ck` lists as left undone.
fn missing(p: &Palette, state: &SetupState, unfinished: &[Unfinished]) -> Option<El> {
    let parts = rules::missing(state, unfinished);
    (!parts.is_empty()).then(|| {
        col()
            .w_full()
            .gap(S8)
            .pt(S6)
            .child(caption(p, rules::NOT_READY).role("heading"))
            .children(parts.into_iter().map(|(name, text)| {
                row()
                    .w_full()
                    .min_w(0.)
                    .gap(S10)
                    .child(
                        el().pt(1.)
                            .child(icon(&icons::CIRCLE_ALERT, 15., p.warn))
                            .a11y_hidden(),
                    )
                    .child(named(p, name, &text).grow(1.).shrink())
            }))
    })
}

/// A sentence with the name of what it is about in front.
fn named(p: &Palette, name: &str, text: &str) -> El {
    words(
        &format!("{name} \u{b7} {text}"),
        ABOUT_A_PART,
        REGULAR,
        p.ink_2,
    )
    .spans(vec![Span::new(0, name.len()).weight(SEMIBOLD).color(p.ink)])
}

/// Setup's follow-ups for the closing summary, under the "Next" heading.
fn next(p: &Palette, step: &Step<'_>, state: &SetupState) -> Option<El> {
    let mut notes = rules::follow_ups(step, state).peekable();
    notes.peek().is_some().then(|| {
        col()
            .w_full()
            .gap(S4)
            .pt(S6)
            .child(caption(p, rules::NEXT).role("heading"))
            .children(notes.map(|sent| note(p, sent)))
    })
}

/// The small words over a part of the step, in capitals.
pub(super) fn caption(p: &Palette, value: &str) -> El {
    frame_text(value.to_owned(), 11., 14., SEMIBOLD, p.ink_3)
}

/// One follow-up: its name before its sentence when it has one, and its
/// quieter lines under it.
fn note(p: &Palette, sent: &SummaryNote) -> El {
    let said = rules::note_words(sent);
    let sentence = match said.name {
        Some(name) => named(p, name, said.text),
        None => words(said.text, 13., REGULAR, p.ink_2),
    };
    col().w_full().min_w(0.).gap(S2).child(sentence).children(
        said.lines
            .iter()
            .filter(|line| !line.trim().is_empty())
            .map(|line| {
                text(line)
                    .font(scale::TOOL_DESCRIPTION)
                    .color(p.ink_3)
                    .w_full()
                    .min_w(0.)
                    .wrap()
            }),
    )
}

/// The box that says a prompt of the system's own waits, with `ck`'s
/// sentence for it and what waits until it is answered.
pub(in crate::dialog) fn prompt(p: &Palette, sentence: &str, note: &str) -> El {
    row()
        .role("status")
        .label(format!("{}. {sentence} {note}", rules::PROMPT_TITLE,))
        .w_full()
        .min_w(0.)
        .px(S16)
        .py(14.)
        .gap(S12)
        .radius(10.)
        .fill(p.ask_wash)
        .border(1., p.ask_rule)
        .border_layout()
        .child(icon(&icons::LOCK, 18., p.ask_ink).a11y_hidden())
        .child(
            col()
                .min_w(0.)
                .grow(1.)
                .shrink()
                .gap(S4)
                .a11y_hidden()
                .child(words(rules::PROMPT_TITLE, 14., SEMIBOLD, p.ink))
                .child(words(sentence, 13., REGULAR, p.ink_2))
                .child(words(note, 12., REGULAR, p.ink_3)),
        )
}

fn checklist(s: &InWindow, question: &Question) -> El {
    let which = s.id();
    let ticks = super::ticks(s, which, question);
    let current = super::current(s, which, question);
    col()
        .w_full()
        .gap(S8)
        .pt(S6)
        .children(question.choices.iter().enumerate().map(|(at, choice)| {
            let mark = if choice.locked {
                Mark::Locked
            } else {
                Mark::Tick(ticks.is_ticked(at))
            };
            // Absent is not zero: a size setup doesn't give shows a dash.
            let size = choice
                .download_bytes
                .map_or_else(|| "—".to_owned(), rules::size);
            choice_card(
                s,
                Card {
                    key: choice_key(at),
                    label: &choice.label,
                    detail: &choice.detail,
                    mark,
                    current: current == at,
                    aside: Some(size),
                    note: ticks.needed_by(question, at),
                    danger: choice.tone.is_some(),
                },
                move |s, tx| super::toggle(s, at, tx),
            )
        }))
}
