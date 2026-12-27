//! The Simulator tab of a project's Memories page: which of the project's
//! memories one of its Alfonsos gets with its memory limit, or any Alfonso
//! gets at a limit the person types, as Magic Context chooses them. The tab
//! changes nothing: a new limit only reads again, and "Change the limit
//! in Settings…" opens Settings at the memory limit, where a change is made
//! and approved like any other setting.
//!
//! The tab stands in two sides that scroll apart. On the left, on a grey
//! ground, are the controls (who the list is for, and the limit's number
//! field with the project's saved limit beside it) and under them the band
//! that counts what fits: the headline, the pool's bar and its legend, and
//! the lines on when the list was chosen and what changed since. On the
//! right is the ranked list of memories, each section folded to a few rows
//! until the person unfolds it. Only the controls stop growing on wide
//! screens; the ranked list uses all the space that remains.

mod scenes;

pub(crate) use scenes::SCENES;

use std::rc::Rc;

use alfonso_core::{
    magic_context::{
        memories::{Mark, emphasized_importance},
        panes::{Kind, REFUSED_THERE, change_there, elsewhere_words, not_connected},
        simulator::{self as rules, Answer, Line, Part, Section, Seen, Typed, Who},
    },
    model::{Agent, number},
    panes::settings::{MAGIC_CONTEXT, Page},
    wire::memories::fit::{FitFailure, HIGHEST},
};
use rune::{
    Align, Cursor, El, GrowthSpec, HasPopup, Key, KeyEvent, Mods, ScrollSpec, TextEdit, TextStyle,
    Tx, col, el, row, text, text_input,
};

use super::home::MemoryHome;
use crate::ui::scale::{
    BODY, CONTROL_CHIP, CONTROL_LARGE, CONTROL_REGULAR, HEADING, LABEL, META, RADIUS_CHIP,
    RADIUS_CONTROL, S4, S6, S8, S10, S12, S16, S24, TEXT, TITLE, pill,
};
use crate::{
    icons,
    shown::Shown,
    source::magic_context::simulator::{self as source, Picked},
    state::{App, InWindow, WindowId},
    ui::{avatar, icon, picker},
};

pub(super) const WHO: &str = "mc-sim-who";
pub(super) const FIELD: &str = "mc-sim-limit";
pub(super) const TO_SETTINGS: &str = "mc-sim-settings";
pub(super) const LIST: &str = "mc-sim-list";
/// The left side: the controls and the band, which scroll apart from the
/// list.
pub(super) const SIDE: &str = "mc-sim-side";
const FIELD_BOX: &str = "mc-sim-limit-box";
/// The project's saved limit beside the field, and the line under them
/// that says the field's words aren't a limit.
const SETTING_KEY: &str = "mc-sim-setting";
const LIMIT_ERROR: &str = "mc-sim-limit-error";
const BAND: &str = "mc-sim-band";
const BAND_HEAD: &str = "mc-sim-band-head";
const POOL: &str = "mc-sim-pool";
const READING_KEY: &str = "mc-sim-reading";

/// Split the tab 2:3 until the controls reach their cap. A remaining
/// grow factor below one would leave part of the free width unused.
const SIDE_WEIGHT: f32 = 2.;
const LIST_WEIGHT: f32 = 3.;
const SIDE_MOST: f32 = 430.;
/// The left side's inset from its edges, and the room above its first
/// caption.
const SIDE_X: f32 = 20.;
const SIDE_TOP: f32 = 26.;
/// The room between the who control and the limit's caption, and between
/// the limit and the band's headline.
const SIDE_GAP: f32 = 20.;
/// The who control's widest, and the limit's number field with its edge
/// at its narrowest: it widens for a longer number, as far as the largest
/// limit Magic Context takes. The saved limit stands this far after it.
const WHO_W: f32 = 168.;
const FIELD_W: f32 = 112.;
const SETTING_GAP: f32 = S12;
/// The band's bar, the dots of its legend and each legend row, and the
/// room between the legend and the lines under it.
const BAND_BAR: f32 = 9.;
const DOT: f32 = 8.;
const LEGEND_ROW: f32 = 28.;
const LINES_ABOVE: f32 = 28.;
/// The room above the list's first heading, and the row a heading stands
/// centred in, down to the rule over the section's first row.
const LIST_TOP: f32 = 15.;
const HEADING_ROW: f32 = 44.;
/// A memory row: the room between its rule and its words, between its
/// words and the line under them, and under that line.
const ROW_TOP: f32 = 13.;
const FOOT_GAP: f32 = S6;
const ROW_BOTTOM: f32 = S12;
/// The height of one line of the words' type (`BODY`), so that the place
/// and the importance stand centred on the words' first line.
const FIRST_LINE: f32 = 18.;
/// How many lines of a memory's words a row shows.
const WORDS_LINES: usize = 3;
/// Where a row's place number starts, and where its words start, from the
/// list's inset; a place too wide for that room pushes its row's words on.
const PLACE_X: f32 = S6;
const WORDS_START: f32 = 32.;
/// The column of importance at a row's end, and the room before it.
const SCORE_W: f32 = 66.;
const SCORE_GAP: f32 = 22.;
/// The importance's bar, and the room for its number after it.
const SCORE_BAR: [f32; 2] = [40., 4.];
const SCORE_NUMBER: f32 = 26.;

/// One line of words in a style from the scale.
fn words(text_: impl Into<String>, style: TextStyle, color: rune::Color) -> El {
    text(text_.into()).font(style).color(color).nowrap()
}

/// The tab's body under the page's heading: the controls and the band on
/// the left, the list on the right, with a rule between them.
pub(super) fn draw(s: &InWindow) -> El {
    let view = &s.magic().view;
    let picked = source::shown(s, view);
    row()
        .w_full()
        .grow(1.)
        .min_h(0.)
        .min_w(0.)
        .child(side(s, picked.as_ref()))
        .child(el().w(1.).fill(s.palette.rule_2))
        .child(list(s, picked.as_ref()))
}

/// The project's saved limit, once Magic Context has said it: the limit its
/// ranking at the limit that applies now was chosen with.
fn saved_limit(s: &InWindow, picked: Option<&Picked>) -> Option<u64> {
    picked
        .and_then(|picked| picked.held(s)?.ranking(&picked.setting))
        .map(|ranking| ranking.fit.limit.tokens)
}

/// Whether the field still holds words the person left it with that aren't
/// a limit Magic Context takes.
fn rejected(s: &InWindow) -> bool {
    let sim = &s.magic().view.simulator;
    sim.rejected.as_deref() == Some(sim.field.text.as_str())
}

/// The Fonso the list is for, if it is for one.
fn picked_agent<'a>(s: &'a InWindow) -> Option<&'a Agent> {
    match source::who(s, s.magic().view) {
        Who::Alfonso(id) => s.model.agents.iter().find(|agent| agent.id == id),
        Who::LimitOnly => None,
    }
}

/// The left side, on its grey ground: who the list is for, the limit's
/// field with the saved limit beside it (under it when the side is too
/// narrow for both), the line saying the field's words aren't a limit when
/// they aren't, then the band once Magic Context has answered. It scrolls
/// on its own when the band runs past its end.
fn side(s: &InWindow, picked: Option<&Picked>) -> El {
    let p = &s.palette;
    let saved = saved_limit(s, picked);
    let seen = picked.and_then(|picked| source::seen(s, s.magic().view, picked));
    let caption = |text_: &str| words(text_, LABEL, p.ink_2);
    let error = rejected(s).then(|| {
        text(rules::OUT_OF_RANGE)
            .key(LIMIT_ERROR)
            .font(TEXT)
            .color(p.danger)
            .role("status")
            .wrap()
            .min_w(0.)
            .w_full()
            .mt(S6)
    });
    col()
        .key(SIDE)
        .w(0.)
        .grow(SIDE_WEIGHT)
        .max_w(SIDE_MOST)
        .min_w(0.)
        .min_h(0.)
        .fill(p.recessed)
        .scroll(ScrollSpec::default())
        .child(
            col()
                .w_full()
                .min_w(0.)
                .px(SIDE_X)
                .pt(SIDE_TOP)
                .pb(S24)
                .child(caption(rules::SEEN_BY))
                .child(who_button(s).mt(S6))
                .child(caption(rules::LIMIT).mt(SIDE_GAP))
                .child(
                    row()
                        .w_full()
                        .min_w(0.)
                        .mt(S6)
                        .flex_wrap()
                        .gaps(S6, SETTING_GAP)
                        .items_center()
                        .child(field(s, saved))
                        .child(setting(s, saved)),
                )
                .children(error)
                .children(seen.map(|seen| {
                    let there = picked.is_some_and(|picked| picked.there.is_some());
                    let computer = picked_agent(s)
                        .filter(|_| there)
                        .map(|agent| super::home::computer(s, agent));
                    band(s, seen, computer.as_deref())
                })),
        )
}

/// The project's saved limit beside the field, numbered as the band numbers
/// tokens; a dash until Magic Context has said it, never a guess.
fn setting(s: &App, saved: Option<u64>) -> El {
    let p = &s.palette;
    row()
        .key(SETTING_KEY)
        .gap(S4)
        .items_center()
        .child(words(rules::SETTING, META, p.ink_3))
        .child(words(rules::amount(saved), TEXT, p.ink_2))
}

/// A control's one-point edge, inside the box its caller sizes: a control's box is
/// measured to the outside of its edge. A `marked` control holds words that can't
/// be used, and its edge takes the danger colour.
fn edged(s: &App, control: El, marked: bool) -> El {
    let p = &s.palette;
    el().h(CONTROL_REGULAR)
        .border(1., if marked { p.danger } else { p.control_rule })
        .border_layout()
        .radius(RADIUS_CONTROL)
        .fill(p.sheet)
        .shadow(1., 2., p.shadow.alpha(0.05))
        .child(control.w_full().h_full())
}

fn who_button(s: &InWindow) -> El {
    let p = &s.palette;
    let window = s.id();
    let who = source::who(s, s.magic().view);
    let agent = match &who {
        Who::Alfonso(id) => s.model.agents.iter().find(|agent| &agent.id == id),
        Who::LimitOnly => None,
    };
    let name = agent.map_or(rules::NO_ALFONSO, |agent| agent.name.as_str());
    let lead = match agent {
        Some(agent) => avatar(s, agent, 16.).a11y_hidden(),
        None => icon(&icons::USERS, 14., p.ink_2).a11y_hidden(),
    };
    let control = row()
        .key(WHO)
        .test_id("control:who")
        .role("button")
        .label(format!("{}: {name}", rules::SEEN_BY))
        .has_popup(HasPopup::Listbox)
        .expanded(picker::open_from(s, window, WHO))
        .controls(picker::PANEL)
        .focusable(true)
        .cursor(Cursor::Pointer)
        .px(S8)
        .gap(S8)
        .items_center()
        .child(lead)
        .child(
            words(name, BODY, p.ink)
                .min_w(0.)
                .shrink()
                .grow(1.)
                .truncate(),
        )
        .child(icon(&icons::CHEVRONS_UP_DOWN, 12., p.ink_3).a11y_hidden())
        .on_press(open_who)
        .on_key(|s: &mut App, ev, tx| {
            if ev.mods != Mods::default() || !matches!(ev.key, Key::Enter | Key::Down) {
                return false;
            }
            if !tx.key_repeat() {
                open_who(s, tx);
            }
            true
        });
    edged(s, control, false).w_full().max_w(WHO_W)
}

/// Opens the list of the project's Alfonsos, and no Alfonso, under the
/// button.
fn open_who(s: &mut App, tx: &mut Tx) {
    let window = s.windows.id_of(tx.window_key());
    let view = &s.windows.get(tx.window_key()).magic;
    let Some(project) = view.project().map(str::to_owned) else {
        return;
    };
    let current = source::who(s, view);
    let mut choices: Vec<Who> = source::alfonsos(s, &project)
        .into_iter()
        .map(|agent| Who::Alfonso(agent.id.clone()))
        .collect();
    choices.push(Who::LimitOnly);
    let rows = choices
        .iter()
        .map(|who| match who {
            Who::Alfonso(id) => picker::Row {
                line: None,
                label: s
                    .model
                    .agents
                    .iter()
                    .find(|agent| &agent.id == id)
                    .map_or_else(String::new, |agent| agent.name.clone()),
                lead: picker::Lead::Creature(id.clone()),
                mark: None,
            },
            Who::LimitOnly => picker::Row {
                line: None,
                label: rules::NO_ALFONSO.into(),
                lead: picker::Lead::Mark(&icons::USERS),
                mark: None,
            },
        })
        .collect();
    let at = choices.iter().position(|who| *who == current);
    let opened = picker::Opened::new(
        WHO,
        picker::Words {
            list: "Fonsos of this project",
            find: "Find a Fonso",
            none: "No Fonso of this project has that name",
        },
        rows,
        at,
        move |s: &mut App, at, _tx| {
            let Some(who) = choices.get(at).cloned() else {
                return;
            };
            if let Some(state) = s.windows.live_mut(window)
                && state.magic.simulator.who.as_ref() != Some(&who)
            {
                state.magic.simulator.pick(who);
                s.wake_for_poll();
            }
        },
    );
    picker::open(s, opened, tx);
}

/// Moves the window's limit to `value`, and the field with it. The tab
/// reads at the new limit on its next poll.
fn move_limit(s: &mut App, value: u32, tx: &mut Tx) {
    let held = &s.windows.get(tx.window_key()).magic.simulator;
    let words = number(f64::from(value));
    if held.limit == Some(value)
        && !held.typing
        && held.field.text == words
        && held.rejected.is_none()
    {
        return;
    }
    let sim = &mut s.windows.get_mut(tx.window_key()).magic.simulator;
    sim.set_limit(Some(value));
    sim.typing = false;
    sim.field = TextEdit::new(words);
    sim.rejected = None;
    s.wake_for_poll();
}

/// How wide the field stands for the words `typed`: its narrowest, or wide
/// enough for the words and the unit after them, up to the width of the
/// largest limit Magic Context takes; longer words scroll inside it.
fn field_w(typed: &str) -> f32 {
    let width =
        |words: &str, style: TextStyle| rune::text::measure(words, &[], style, None).0.ceil();
    let widest = width(&number(f64::from(HIGHEST)), BODY);
    // A point of edge on each side, the padding on both sides, the gap
    // before the unit, and two points for the caret.
    let around = 2. + 2. * S10 + S6 + 2.;
    (width(typed, BODY).min(widest) + width(rules::TOKENS, TEXT) + around).max(FIELD_W)
}

/// The limit's number field. A screen reader hears the saved limit with
/// it, or why its words can't be used while they can't.
fn field(s: &InWindow, saved: Option<u64>) -> El {
    let p = &s.palette;
    let window = s.id();
    let sim = &s.magic().view.simulator;
    let marked = rejected(s);
    let mut input = text_input(&sim.field, BODY)
        .key(FIELD)
        .label(format!("{} in {}", rules::LIMIT, rules::TOKENS))
        .single_line()
        .color(p.ink)
        .caret(p.ink, p.text_selection)
        .align(Align::End)
        .min_w(0.)
        .grow(1.)
        .shrink()
        .on_edit(move |s: &mut App| {
            s.wake_for_poll();
            let sim = &mut s.windows.get_mut(window).magic.simulator;
            sim.typing = true;
            &mut sim.field
        })
        .on_submit(|s: &mut App, tx| settle_field(s, tx))
        .on_focus_change(|s: &mut App, focused, tx| {
            if !focused {
                settle_field(s, tx);
            }
        })
        .on_input_key(|s: &mut App, ev, tx| {
            if ev.key == Key::Tab && !(ev.mods.cmd || ev.mods.ctrl || ev.mods.alt || ev.mods.logo) {
                super::place::next_control(s, ev.mods.shift, tx);
                true
            } else {
                false
            }
        });
    if marked {
        input = input.invalid(true).description_static(rules::OUT_OF_RANGE);
    } else if let Some(saved) = saved {
        input = input.description(rules::setting_words(saved));
    }
    edged(
        s,
        row()
            .key(FIELD_BOX)
            .test_id("control:limit")
            .px(S10)
            .gap(S6)
            .items_center()
            .child(input)
            .child(words(rules::TOKENS, TEXT, p.ink_3).a11y_hidden()),
        marked,
    )
    .w(field_w(&sim.field.text))
}

/// Ends typing in the field: a limit Magic Context takes takes effect,
/// empty words give way to the limit shown, and any other words stay in
/// the field, marked, with the list left at the last limit that was one.
/// Nothing is settled in a window that has closed, or whose tab started
/// afresh while the person was typing.
fn settle_field(s: &mut App, tx: &mut Tx) {
    if !s.windows.has(tx.window_key()) {
        return;
    }
    let sim = &s.windows.get(tx.window_key()).magic.simulator;
    if !sim.typing {
        return;
    }
    let typed = sim.field.text.clone();
    let marked = sim.rejected.as_deref() == Some(typed.as_str());
    match rules::typed_limit(&typed) {
        Typed::Limit(value) => move_limit(s, value, tx),
        Typed::Empty => {
            let sim = &mut s.windows.get_mut(tx.window_key()).magic.simulator;
            sim.typing = false;
            sim.field = TextEdit::default();
            sim.rejected = None;
            s.wake_for_poll();
        }
        Typed::Invalid if !marked => {
            s.windows.get_mut(tx.window_key()).magic.simulator.rejected = Some(typed);
        }
        Typed::Invalid => {}
    }
}

/// How tall a row of the list is taken to be before it is built: a memory
/// whose words take two lines.
const ROW_ESTIMATE: f32 = 87.;

/// One plain line where the list's first heading goes, while Magic Context
/// reads or once it refused the read.
fn note(s: &App, words_text: &str) -> El {
    let p = &s.palette;
    col().w_full().min_w(0.).px(S24).pt(LIST_TOP).child(
        row()
            .w_full()
            .min_w(0.)
            .min_h(HEADING_ROW)
            .items_center()
            .child(
                text(words_text)
                    .key(READING_KEY)
                    .font(TEXT)
                    .color(p.ink_3)
                    .wrap()
                    .min_w(0.)
                    .grow(1.)
                    .shrink(),
            ),
    )
}

/// The right side: the ranked list, built only near sight, or one line
/// while Magic Context reads or after it refused. It scrolls on its own.
fn list(s: &InWindow, picked: Option<&Picked>) -> El {
    let window = s.id();
    let view = &s.magic().view;
    let pane = col().key(LIST).w(0.).grow(LIST_WEIGHT).min_h(0.).min_w(0.);
    let Some(seen) = picked.and_then(|picked| source::seen(s, view, picked)) else {
        let refused = picked.and_then(|picked| match picked.held(s)?.answer(picked.query()) {
            Some(Answer::Refused(failure)) => Some((picked, failure)),
            _ => None,
        });
        // Of a Fonso on another computer it says where the memories are
        // rather than that a read failed, or that there are none.
        let elsewhere = picked_agent(s).and_then(|agent| {
            let why = match (super::home::of(s, agent), refused) {
                (
                    MemoryHome::Away {
                        connected: false, ..
                    },
                    _,
                ) => not_connected(&super::home::computer(s, agent)),
                (
                    MemoryHome::There(_),
                    Some((picked, FitFailure::Other(_) | FitFailure::UnknownProject { .. })),
                ) => {
                    let held = s.data.magic_context.at(picked.place())?;
                    held.why_failed
                        .clone()
                        .unwrap_or_else(|| REFUSED_THERE.into())
                }
                _ => return None,
            };
            let computer = super::home::computer(s, agent);
            Some(elsewhere_words(
                Kind::Memories,
                &agent.name,
                &computer,
                &why,
            ))
        });
        let refused = refused.and_then(|(_, failure)| rules::refused_words(failure));
        let said = elsewhere.as_deref().or(refused);
        return pane.child(note(s, said.unwrap_or(rules::READING)));
    };
    let unfolded = |section: Section| view.simulator.unfolded.contains(&section);
    let lines: Rc<Vec<Line>> = Rc::new(rules::lines(seen, unfolded));
    let keys = lines.clone();
    pane.scroll(ScrollSpec::default()).child(
        col()
            .w_full()
            .min_w(0.)
            .px(S24)
            .pt(LIST_TOP)
            .pb(S24)
            .growth(GrowthSpec::default())
            .virtual_rows(
                lines.len(),
                ROW_ESTIMATE,
                move |_: &App, at| format!("slot-{}", keys[at].key()).into(),
                move |s: &App, at| {
                    // Rune builds the rows in sight later, handing each the app.
                    let s = &InWindow::new(s, window);
                    list_line(s, lines[at])
                },
            )
            .virtual_rows_version((
                Shown::version(&s.data.magic_context),
                Shown::version(&s.window().magic),
                s.model.now,
            ))
            // Rows just past the end are built too, so a section's end
            // stands where it will when the person scrolls to it.
            .virtual_overscan(0.3, 0.2)
            .on_visible_rows(move |s: &mut App, range| {
                if let Some(state) = s.windows.live_mut(window)
                    && state.magic.simulator.sight != range
                {
                    Shown::quiet(&mut state.magic).simulator.sight = range;
                    s.wake_for_poll();
                }
                false
            }),
    )
}

fn list_line(s: &InWindow, line: Line) -> El {
    let view = &s.magic().view;
    let Some(picked) = source::shown(s, view) else {
        return el();
    };
    let Some(seen) = source::seen(s, view, &picked) else {
        return el();
    };
    match line {
        Line::Heading(section) => heading(s, seen, section),
        Line::Above(section, count) => fold(s, line, section, rules::above_words(count)),
        Line::More(section, count, lowest) => {
            fold(s, line, section, rules::more_words(count, lowest))
        }
        Line::Memory { section, at, place } => {
            memory(s, (seen, picked.held(s)), line, section, at, place)
        }
        Line::Pending { place, .. } => pending(s, line, place),
    }
}

/// A line of the list under its rule: every row and fold line of a section starts
/// with one, and the section's last line has none under it.
fn ruled(s: &App, inner: El) -> El {
    col()
        .w_full()
        .min_w(0.)
        .border_sides([1., 0., 0., 0.], s.palette.rule_2)
        .border_layout()
        .child(inner)
}

/// What fits, under the limit: the headline (with the way to Settings
/// under it when the limit shown isn't the one that applies), the pool's
/// sentence, its bar and the legend down the side, then the lines on when
/// the list was chosen and what changed since.
///
/// For a Fonso on a paired computer, `computer` names it: its limit is set
/// there, so the way to this computer's Settings gives way to a line that
/// says so.
fn band(s: &InWindow, seen: Seen, computer: Option<&str>) -> El {
    let p = &s.palette;
    let band = rules::band(seen, s.zone());
    let line = |text_: String| {
        text(text_)
            .font(TEXT)
            .color(p.ink_3)
            .wrap()
            .min_w(0.)
            .w_full()
    };
    let bar = row()
        .key(POOL)
        .test_id("pool")
        .w_full()
        .h(BAND_BAR)
        .min_w(0.)
        .fill(part_colour(s, Part::Unused))
        .a11y_hidden()
        .children(
            band.bar
                .iter()
                .filter(|share| share.part != Part::Unused)
                .map(|share| {
                    el().w(0.)
                        .grow(share.tokens as f32)
                        .h_full()
                        .fill(part_colour(s, share.part))
                }),
        )
        .child(el().w(0.).grow(band.bar[3].tokens as f32));
    let legend = col()
        .w_full()
        .min_w(0.)
        .children(band.bar.iter().map(|share| {
            row()
                .w_full()
                .min_w(0.)
                .h(LEGEND_ROW)
                .gap(S8)
                .items_center()
                .child(
                    el().size(DOT, DOT)
                        .radius(pill(DOT))
                        .fill(part_colour(s, share.part))
                        .a11y_hidden(),
                )
                .child(
                    words(share.part.words(), TEXT, p.ink_2)
                        .min_w(0.)
                        .shrink()
                        .truncate(),
                )
                .child(el().grow(1.))
                .child(words(number(share.tokens as f64), LABEL, p.ink))
        }));
    let mut inner = col()
        .key(BAND)
        .test_id("band")
        .w_full()
        .min_w(0.)
        .pt(SIDE_GAP)
        .child(
            text(band.head)
                .font(HEADING)
                .color(p.ink)
                .key(BAND_HEAD)
                .test_id("band:head")
                .wrap()
                .min_w(0.)
                .w_full(),
        )
        .children(band.to_settings.then(|| match computer {
            Some(computer) => line(change_there(computer)).mt(S8),
            None => row().w_full().min_w(0.).mt(S8).child(to_settings(s)),
        }));
    let counted = !band.pool.is_empty();
    if counted {
        inner = inner
            .child(line(band.pool).mt(S8))
            .child(bar.mt(S16))
            .child(legend.mt(S8));
    }
    for (at, text_) in band.lines.into_iter().enumerate() {
        let above = match (at, counted) {
            (0, true) => LINES_ABOVE,
            (0, false) => S8,
            _ => S10,
        };
        inner = inner.child(line(text_).mt(above));
    }
    inner
}

fn part_colour(s: &App, part: Part) -> rune::Color {
    let p = &s.palette;
    match part {
        Part::AboutYou => p.ink_3,
        Part::Workspace => p.ink_4,
        Part::Project => p.hues.blue.color(),
        // The side's ground is `sheet_2`, so the room left takes the
        // stronger rule to show against it.
        Part::Unused => p.rule_2,
    }
}

fn to_settings(s: &App) -> El {
    let p = &s.palette;
    crate::ui::pressable(
        row()
            .key(TO_SETTINGS)
            .role("button")
            .label(rules::CHANGE_IN_SETTINGS)
            .focusable(true)
            .cursor(Cursor::Pointer)
            .min_w(0.)
            .shrink()
            .child(
                words(rules::CHANGE_IN_SETTINGS, LABEL, p.hues.blue.color())
                    .min_w(0.)
                    .shrink()
                    .truncate(),
            ),
        |s, tx| {
            crate::panes::settings::open_at(
                s,
                Page::Module(MAGIC_CONTEXT.into()),
                rules::BUDGET_SETTING,
                tx,
            )
        },
    )
}

/// A section's heading at the list's inset, its count after it, and for
/// the memories left out, why. It is not a control: a section unfolds
/// from its fold lines.
fn heading(s: &App, seen: Seen, section: Section) -> El {
    let p = &s.palette;
    let line = Line::Heading(section);
    let count = seen.shown.count(section);
    row()
        .w_full()
        .min_w(0.)
        .pt(if section == Section::Out { S8 } else { 0. })
        .child(
            row()
                .key(line.key())
                .w_full()
                .min_w(0.)
                .h(HEADING_ROW)
                .gap(S8)
                .items_center()
                .role("heading")
                .label(section.words())
                .child(words(section.words(), TITLE, p.ink))
                .child(words(rules::amount(count), TEXT, p.ink_3))
                .children((section == Section::Out).then(|| {
                    words(rules::LEFT_OUT_WHY, TEXT, p.ink_3)
                        .min_w(0.)
                        .shrink()
                        .truncate()
                })),
        )
}

/// "28 above" or "26 more": the rows of a folded section it doesn't show,
/// as a line of the list at the place numbers' inset. Pressing it, or
/// Return, unfolds the section in place.
fn fold(s: &InWindow, line: Line, section: Section, words_text: String) -> El {
    let p = &s.palette;
    let key = line.key();
    let control = row()
        .key(key.clone())
        .role("button")
        .label(words_text.clone())
        .expanded(false)
        .focusable(true)
        .cursor(Cursor::Pointer)
        .w_full()
        .min_w(0.)
        .h(CONTROL_LARGE)
        .px(PLACE_X)
        .items_center()
        .child(words(words_text, TEXT, p.ink_3));
    // Under a rule of its own, so the list's row keeps its key apart from
    // the control's.
    ruled(
        s,
        crate::ui::pressable(control, move |s, tx| unfold(s, section, tx))
            .on_key(move |s: &mut App, ev, tx| row_step(s, ev, &key, tx)),
    )
}

fn unfold(s: &mut App, section: Section, tx: &mut Tx) {
    if s.windows
        .get(tx.window_key())
        .magic
        .simulator
        .unfolded
        .contains(&section)
    {
        return;
    }
    s.windows
        .get_mut(tx.window_key())
        .magic
        .simulator
        .unfolded
        .insert(section);
    // The keyboard stays in the section, on its first row.
    let window = s.windows.id_of(tx.window_key());
    let first = list_lines(s, window).into_iter().find(|line| {
        matches!(*line, Line::Memory { section: at, .. } | Line::Pending { section: at, .. } if at == section)
    });
    if let Some(first) = first {
        reveal(tx, first.key());
    }
    s.wake_for_poll();
}

/// The list's lines as the window shows them now.
fn list_lines(s: &App, window: WindowId) -> Vec<Line> {
    let view = &s.windows.get(window).magic;
    let Some(picked) = source::shown(s, view) else {
        return Vec::new();
    };
    let Some(seen) = source::seen(s, view, &picked) else {
        return Vec::new();
    };
    rules::lines(seen, |section| view.simulator.unfolded.contains(&section))
}

/// Scrolls the list to the row holding `key` and gives it the keyboard.
fn reveal(tx: &mut Tx, key: String) {
    tx.scroll_into_view_in(LIST, format!("slot-{key}"));
    crate::ui::focus_when_shown(tx, key);
}

/// Up and Down move between the list's rows and fold lines.
fn row_step(s: &mut App, ev: &KeyEvent, key: &str, tx: &mut Tx) -> bool {
    if ev.mods != Mods::default() || !matches!(ev.key, Key::Up | Key::Down) {
        return false;
    }
    let window = s.windows.id_of(tx.window_key());
    let stops: Vec<String> = list_lines(s, window)
        .into_iter()
        .filter(|line| !matches!(line, Line::Heading(_)))
        .map(|line| line.key())
        .collect();
    let Some(at) = stops.iter().position(|stop| stop == key) else {
        return false;
    };
    let next = if ev.key == Key::Up {
        at.checked_sub(1)
    } else {
        Some(at + 1).filter(|&next| next < stops.len())
    };
    if let Some(next) = next {
        let next = stops[next].clone();
        let held = &s.windows.get(tx.window_key()).magic.simulator;
        if held.row.as_deref() != Some(next.as_str()) {
            s.windows.get_mut(tx.window_key()).magic.simulator.row = Some(next.clone());
        }
        reveal(tx, next);
    }
    true
}

/// A memory under its rule: its place, its words on up to three lines with
/// its importance at their end, and the line under them with its kind,
/// marks and size.
fn memory(
    s: &InWindow,
    (seen, held): (Seen, Option<&rules::Held>),
    line: Line,
    section: Section,
    at: usize,
    place: u64,
) -> El {
    let p = &s.palette;
    let Some(candidate) = seen.shown.rows(section).nth(at) else {
        return el();
    };
    let read = held.and_then(|held| held.words.get(&candidate.id)?.as_ref());
    let said = candidate
        .text
        .as_deref()
        .or(read.map(|memory| memory.content.as_str()));
    let out = section == Section::Out;
    let mark = read.and_then(|memory| {
        if memory.safety_critical == Some(true) {
            Some(Mark::Safety)
        } else if memory.status == "permanent" {
            Some(Mark::Permanent)
        } else {
            None
        }
    });
    let new = section == Section::In && seen.is_new(candidate.id);
    let kind = rules::kind_words(&candidate.category);
    let words_el = match said {
        Some(said) => text(said)
            .font(BODY)
            .color(if out { p.ink_3 } else { p.ink })
            .wrap()
            .wrap_anywhere()
            .max_lines(WORDS_LINES),
        None => words(rules::READING, BODY, p.ink_3),
    };
    let top = row()
        .w_full()
        .min_w(0.)
        .items_start()
        .child(
            col()
                .w(0.)
                .grow(1.)
                .min_w(0.)
                .child(words_el.min_w(0.).w_full()),
        )
        .child(el().w(SCORE_GAP))
        .child(importance(s, candidate.importance, out));
    let foot = row()
        .w_full()
        .min_w(0.)
        .mt(FOOT_GAP)
        .gap(S12)
        .items_center()
        .child(words(kind.clone(), META, p.ink_3))
        .children(mark.map(|mark| mark_el(s, mark)))
        .children(new.then(|| new_chip(s, seen.shown.fit.limit.tokens)))
        .child(el().grow(1.))
        .child(words(rules::tokens_words(candidate.tokens), META, p.ink_3));
    let key = line.key();
    let mut spoken = vec![
        place.to_string(),
        said.unwrap_or(rules::READING).to_owned(),
        kind,
    ];
    spoken.extend(mark.map(|mark| mark.words().to_owned()));
    if new {
        spoken.push(rules::new_at_words(seen.shown.fit.limit.tokens));
    }
    spoken.push(importance_words(candidate.importance));
    spoken.push(rules::tokens_words(candidate.tokens));
    let window = s.id();
    let focused_key = key.clone();
    ruled(
        s,
        row()
            .key(key.clone())
            .role("listitem")
            .label(spoken.join(", "))
            .focusable(true)
            .w_full()
            .min_w(0.)
            .pt(ROW_TOP)
            .pb(ROW_BOTTOM)
            .items_start()
            .child(place_column(s, place))
            .child(col().w(0.).grow(1.).min_w(0.).child(top).child(foot))
            .on_focus_change(move |s: &mut App, focused, _| {
                if focused
                    && let Some(state) = s.windows.live_mut(window)
                    && state.magic.simulator.row.as_deref() != Some(focused_key.as_str())
                {
                    Shown::quiet(&mut state.magic).simulator.row = Some(focused_key.clone());
                }
            })
            .on_key(move |s: &mut App, ev, tx| row_step(s, ev, &key, tx)),
    )
    // The row with its rule: the box a row is measured in.
    .test_id(format!("memory:{}", candidate.id))
}

/// A row's place in the whole list, at the place numbers' inset and on the
/// words' first line. A place wider than its room pushes the words on
/// rather than running into them.
fn place_column(s: &App, place: u64) -> El {
    row()
        .min_w(WORDS_START)
        .h(FIRST_LINE)
        .pl(PLACE_X)
        .pr(S4)
        .items_center()
        .child(words(place.to_string(), TEXT, s.palette.ink_3).a11y_hidden())
}

/// A row of an unfolded section whose page Magic Context hasn't answered
/// yet.
fn pending(s: &App, line: Line, place: u64) -> El {
    let p = &s.palette;
    let key = line.key();
    ruled(
        s,
        row()
            .key(key.clone())
            .role("listitem")
            .label(format!("{place}, {}", rules::READING))
            .focusable(true)
            .w_full()
            .min_w(0.)
            // With the one-point rule over it, as tall as a row is taken
            // to be, so the list doesn't jump when the page lands.
            .h(ROW_ESTIMATE - 1.)
            .pt(ROW_TOP)
            .items_start()
            .child(place_column(s, place))
            .child(words(rules::READING, BODY, p.ink_3))
            .on_key(move |s: &mut App, ev, tx| row_step(s, ev, &key, tx)),
    )
}

fn importance_words(importance: Option<Option<i64>>) -> String {
    match importance {
        Some(Some(value)) => format!("importance {value}"),
        Some(None) => rules::NOT_SET.into(),
        None => "\u{2014}".into(),
    }
}

/// How much a memory matters, at the row's end on its first line: a short
/// bar filled to its importance out of 100 and the number, stronger for an
/// important memory in the context; "Not set" for one Magic Context hasn't
/// scored, a dash when the answer didn't say.
fn importance(s: &App, importance: Option<Option<i64>>, out: bool) -> El {
    let p = &s.palette;
    let line = row().w(SCORE_W).h(FIRST_LINE).items_center().justify_end();
    match importance {
        Some(Some(value)) => {
            let (style, ink, fill) = if emphasized_importance(Some(value)) && !out {
                (LABEL, p.ink_2, p.ink_3)
            } else {
                (TEXT, p.ink_3, p.ink_4)
            };
            let share = value.clamp(0, 100) as f32 / 100.;
            let [bar_w, bar_h] = SCORE_BAR;
            line.child(
                row()
                    .size(bar_w, bar_h)
                    .radius(pill(bar_h))
                    .fill(p.rule_2)
                    .a11y_hidden()
                    .child(
                        el().size(bar_w * share, bar_h)
                            .radius(pill(bar_h))
                            .fill(fill),
                    ),
            )
            .child(
                row()
                    .w(SCORE_NUMBER)
                    .justify_end()
                    .child(words(value.to_string(), style, ink)),
            )
        }
        Some(None) => line.child(words(rules::NOT_SET, TEXT, p.ink_3)),
        None => line.child(words("\u{2014}", TEXT, p.faint_words())),
    }
}

fn mark_el(s: &App, mark: Mark) -> El {
    let p = &s.palette;
    let (icon_kind, ink) = match mark {
        Mark::Safety => (&icons::SHIELD_ALERT, p.danger),
        Mark::Permanent => (&icons::PIN, p.ink_2),
    };
    row()
        .gap(S4)
        .items_center()
        .child(icon(icon_kind, 12., ink).a11y_hidden())
        .child(words(mark.words(), META, ink))
}

/// The mark on a memory that fits only at the limit shown, not at the one
/// that applies now.
fn new_chip(s: &App, limit: u64) -> El {
    let p = &s.palette;
    row()
        .h(CONTROL_CHIP)
        .px(S6)
        .radius(RADIUS_CHIP)
        .items_center()
        .fill(p.ok.alpha(0.12))
        .child(words(rules::new_at_words(limit), LABEL, p.ok))
}

/// The tab's controls in Tab order: who, the limit's field, the way to
/// Settings when the band offers it, then the list's fold lines and one of
/// its rows (the one last focused, else the first). The left side's
/// controls name it, so the side scrolls to the one the keyboard reaches.
pub(super) fn controls(s: &InWindow, controls: &mut Vec<(String, Option<&'static str>)>) {
    controls.push((WHO.into(), Some(SIDE)));
    controls.push((FIELD.into(), Some(SIDE)));
    let view = &s.magic().view;
    let Some(picked) = source::shown(s, view) else {
        return;
    };
    let Some(seen) = source::seen(s, view, &picked) else {
        return;
    };
    if picked.there.is_none() && rules::band(seen, s.zone()).to_settings {
        controls.push((TO_SETTINGS.into(), Some(SIDE)));
    }
    let lines = rules::lines(seen, |section| view.simulator.unfolded.contains(&section));
    let rows: Vec<String> = lines
        .iter()
        .filter(|line| matches!(line, Line::Memory { .. } | Line::Pending { .. }))
        .map(Line::key)
        .collect();
    let current = view
        .simulator
        .row
        .clone()
        .filter(|key| rows.contains(key))
        .or_else(|| rows.first().cloned());
    for line in &lines {
        let key = line.key();
        if matches!(line, Line::Above(..) | Line::More(..)) || current.as_ref() == Some(&key) {
            controls.push((key, Some(LIST)));
        }
    }
}
