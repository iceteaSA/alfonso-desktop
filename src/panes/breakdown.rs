//! What fills a session's context, part by part: an Alfonso's, or a quick
//! session's.

use std::collections::HashMap;

use alfonso_core::context_parts::Row;
use alfonso_core::panes::breakdown::{self as rules, CursorKey, Form, Kind, Shown};
use alfonso_core::panes::context::{self, Figure, Tone};
use alfonso_core::wire::context::SessionRef;
use rune::{
    Anim, Color, Cursor, El, Key, KeyEvent, Mods, ScrollFade, ScrollSpec, Spring, TextStyle, Tx,
    col, el, row, text,
};

use super::context::live::{live_session, quick_answer};
use super::{About, Drawn, fitted_room};
use crate::palette::{Palette, PartColours};
use crate::source::quick_sessions::readers::{Reading, session_of};
use crate::state::{App, InWindow, WindowId};
use crate::ui::scale::{LINE_HEIGHT, S2, S12, TEXT};
use crate::ui::{MEDIUM, REGULAR, SEMIBOLD, label};
use crate::views::Component;

const GUTTER: f32 = 14.;
const END: f32 = 14.;
const STRIP_GAP: f32 = 12.;
const COLUMN_GAP: f32 = 24.;
const ROW_GAP: f32 = 4.;
const SWATCH: f32 = 8.;
const PART_GAP: f32 = 8.;
const SHARE_W: f32 = 42.;
const LEGEND_LINE: f32 = 16.;
const FADE: f32 = 18.;
const LEGEND_SPACING: rules::LegendSpacing = rules::LegendSpacing {
    gutter: GUTTER,
    column_gap: COLUMN_GAP,
    swatch: SWATCH,
    part_gap: PART_GAP,
    share_width: SHARE_W,
};

/// The keyboard's place in each pane's list of parts with a reader. Each
/// window keeps its own, in its `PaneViews`.
#[derive(Default)]
pub struct State(HashMap<u64, (String, usize)>);

impl State {
    /// The place in the list `pane` shows of the session `about`
    /// ([`About::key`]).
    fn cursor(&self, pane: u64, about: &str) -> Option<usize> {
        let (picked_in, at) = self.0.get(&pane)?;
        rules::cursor(about, picked_in, *at)
    }

    pub(crate) fn pick(&mut self, pane: u64, about: &str, at: usize) {
        self.0.insert(pane, (about.into(), at));
    }

    /// Lets go of the panes `gone` names.
    pub(crate) fn forget(&mut self, gone: impl Fn(u64) -> bool) {
        self.0.retain(|pane, _| !gone(*pane));
    }
}

fn cursor_key(key: &Key) -> Option<CursorKey<'_>> {
    Some(match key {
        Key::Up => CursorKey::Up,
        Key::Left => CursorKey::Left,
        Key::Down => CursorKey::Down,
        Key::Right => CursorKey::Right,
        Key::Home => CursorKey::Home,
        Key::End => CursorKey::End,
        Key::Text(text) => CursorKey::Text(text),
        _ => return None,
    })
}

/// A key pressed while the pane holds the keyboard.
pub(super) fn key(s: &mut App, pane: u64, about: &About, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let modified = ev.mods != Mods::default();
    let enter = ev.key == Key::Enter
        && !modified
        && tx.focused() == Some(crate::holder::pane_key(pane).as_str());
    let step = cursor_key(&ev.key).and_then(|key| rules::cursor_step(key, modified));
    if !enter && step.is_none() {
        return false;
    }
    let which = s.windows.id_of(tx.window_key());
    let Some((shown, Some(session))) = shown(s, which, about).and_then(Result::ok) else {
        return false;
    };
    let hosted = rules::hosted(&session);
    let cursor = s
        .windows
        .get(which)
        .panes
        .breakdown
        .cursor(pane, &about.key());
    if enter {
        let Some(row) = shown.picked(cursor, hosted).and_then(Row::of_part) else {
            return false;
        };
        open(s, about, session, row, tx);
        return true;
    }
    let count = shown.openable(hosted).count();
    let Some(at) = step.and_then(|by| rules::next_cursor(cursor, by, count)) else {
        return false;
    };
    let breakdown = &mut s.windows.get_mut(which).panes.breakdown;
    breakdown.pick(pane, &about.key(), at);
    if let Some(part) = shown.picked(Some(at), hosted) {
        tx.scroll_into_view_in(scroll_key(pane), part_key(pane, part));
    }
    true
}

fn open(s: &mut App, about: &About, session: SessionRef, row: Row, tx: &mut Tx) {
    let Some(name) = about.name(s, tx.window_key()) else {
        return;
    };
    match about {
        About::Agent(_) => crate::dialog::context_part::open(s, name, session, row, tx),
        About::Quick(chat, at) => {
            crate::dialog::context_part::open_quick(s, name, (chat, *at), row, tx);
        }
    }
}

fn press(s: &mut App, about: &About, part: &str, tx: &mut Tx) {
    let which = s.windows.id_of(tx.window_key());
    // A live update may have changed the legend since the press began.
    if let Some((shown, Some(session))) = shown(s, which, about).and_then(Result::ok)
        && shown
            .openable(rules::hosted(&session))
            .any(|offered| offered == part)
        && let Some(row) = Row::of_part(part)
    {
        open(s, about, session, row, tx);
    }
}

pub(super) fn scroll_key(pane: u64) -> String {
    format!("breakdown-scroll-{pane}")
}

fn part_key(pane: u64, part: &str) -> String {
    format!("breakdown-part-{pane}-{part}")
}

/// Gather the pane's data. A live window never substitutes token counts
/// from the built-in design sample for an unread session.
fn shown(
    s: &App,
    which: WindowId,
    about: &About,
) -> Option<Result<(Shown, Option<SessionRef>), String>> {
    let agent = match about {
        About::Agent(agent) => agent,
        About::Quick(chat, _) => {
            let reading = s.data.quick_sessions.readers.of(chat);
            let answer = quick_answer(s, which, reading.and_then(Reading::breakdown));
            return Some(
                rules::live_breakdown(answer).map(|shown| (shown, Some(session_of(chat)))),
            );
        }
    };
    if s.sample() {
        // The sample has no session and so no runner to read parts from.
        return Some(Ok((
            rules::sample_shown(s.agent_model(agent).context()?),
            None,
        )));
    }
    let session = live_session(&s.data, agent);
    Some(
        rules::live_breakdown(context::live_answer(&session, |session| {
            s.data.breakdown(session)
        }))
        .map(|shown| (shown, session.ok())),
    )
}

/// The pane's content for the session `about`, in pane `pane`, which keeps
/// its header however short it is when `headed`.
pub(super) fn pane(s: &InWindow, pane: u64, about: &About, headed: bool) -> Option<Drawn> {
    let (shown, session) = match shown(s, s.id(), about) {
        Some(Ok(shown)) => shown,
        Some(Err(reason)) => {
            let component = Component::Breakdown;
            return Some(super::notice_headed(s, pane, component, &reason, headed));
        }
        None => {
            return Some(Drawn {
                recessed: false,
                column: None,
                body: el(),
                count: None,
                bare: true,
                trailing: None,
            });
        }
    };
    let cursor = s.window().panes.breakdown.cursor(pane, &about.key());
    let mut drawn = draw(
        pane,
        about,
        &shown,
        session.as_ref().is_some_and(rules::hosted),
        // The part the arrows reached shows its wash only while the pane
        // holds the keyboard.
        super::ringed(s, pane, cursor),
        fitted_room(pane, headed),
        &s.palette,
    );
    if !drawn.bare {
        drawn.body = super::noting_scroll(drawn.body, s, pane, Component::Breakdown, about);
    }
    Some(drawn)
}

fn draw(
    pane: u64,
    about: &About,
    shown: &Shown,
    hosted: bool,
    cursor: Option<usize>,
    room: Option<[f32; 2]>,
    p: &Palette,
) -> Drawn {
    let colours = PartColours::new(p);
    let shape = rules::form(room, &LEGEND_SPACING, || {
        // Even a transparent label contributes to the scroll range. Measure
        // the untruncated text without adding a second legend to the pane.
        let width =
            |words: &str, weight| rune::text::measure(words, &[], legend_font(weight), None).0;
        let (mut name_w, mut size_w) = (0_f32, 0_f32);
        for kind in &shown.kinds {
            name_w = name_w.max(width(&kind.name, REGULAR));
            size_w = size_w.max(width(&kind.size(), SEMIBOLD));
        }
        (name_w, size_w)
    });
    if let Form::Strip { caption } = shape {
        return Drawn {
            recessed: false,
            column: None,
            body: row()
                .key(format!("breakdown-strip-{pane}"))
                .w_full()
                .grow(1.)
                .min_h(0.)
                .center_y()
                .gap(STRIP_GAP)
                .px(GUTTER)
                .child(label(caption.to_uppercase(), 10.5, SEMIBOLD, p.ink_3))
                .child(words(shown.strip_total(), 14., SEMIBOLD, p.ink))
                .child(el().grow(1.).min_w(0.).child(stack(shown, &colours, p))),
            count: None,
            bare: true,
            trailing: None,
        };
    }

    let (columns, show_share) = match shape {
        Form::Card { columns, share } => (usize::from(columns), share),
        _ => (1, true),
    };
    let picked = shown.picked(cursor, hosted);
    let mut legend = col().mt(12.).gap(ROW_GAP);
    for (i, kinds) in shown.kinds.chunks(columns).enumerate() {
        let mut line = row().gap(COLUMN_GAP);
        for kind in kinds {
            let part = PartLine {
                share: show_share.then(|| shown.share(kind)),
                picked: picked == Some(kind.colour.as_str()),
                colour: colours.part(&kind.colour),
            };
            let opens = shown.opens(kind, hosted);
            let label = opens.then(|| kind.legend_label(part.share.as_deref()));
            let mut item = part
                .draw(kind, p)
                .key(part_key(pane, &kind.colour))
                .grow(1.);
            if let Some(label) = label {
                let (about, kind) = (about.clone(), kind.colour.clone());
                item = item
                    .radius(3.)
                    .motion(Spring::NONE)
                    .hover(p.sheet_2)
                    .hover_motion(Anim::INSTANT, Anim::INSTANT)
                    .cursor(Cursor::Pointer)
                    .role("button")
                    .label(label)
                    .focusable(true)
                    .keyboard_focus_only()
                    .on_press(move |s: &mut App, tx: &mut Tx| press(s, &about, &kind, tx));
            }
            line = line.child(item);
        }
        if kinds.len() < columns {
            line = line.child(el().grow(1.).min_w(0.));
        }
        legend = legend.child(line.key(format!("breakdown-legend-{pane}-{i}")));
    }

    let body = col()
        .w_full()
        .px(GUTTER)
        .pt(S2)
        .pb(END)
        .child(stack(shown, &colours, p))
        .child(legend)
        .children(
            shown
                .no_size_line()
                .map(|line| words(line, 11.5, REGULAR, p.ink_3).wrap().mt(10.)),
        )
        .children((shape == Form::Full).then(|| figures(shown, p)));
    Drawn {
        recessed: false,
        column: None,
        body: col()
            .key(scroll_key(pane))
            .w_full()
            .grow(1.)
            .min_h(0.)
            .scroll(ScrollSpec::default())
            .scroll_fade(ScrollFade::strength(FADE).linear().full_at(0.5))
            .child(body),
        count: None,
        bare: false,
        trailing: None,
    }
}

pub(super) fn stack(shown: &Shown, colours: &PartColours, p: &Palette) -> El {
    row()
        .w_full()
        .h(10.)
        .gap(S2)
        .radius(5.)
        .clip_rounded(5.)
        .fill(p.sheet_3)
        .children(shown.segments().map(|(colour, tokens)| {
            el().grow(tokens)
                .min_w(2.)
                .h_full()
                .fill(colours.part(colour))
        }))
}

fn words(value: impl Into<String>, size: f32, weight: f32, color: Color) -> El {
    text(value.into())
        .font(TextStyle::new(size, weight).lh(size * LINE_HEIGHT))
        .color(color)
        .nowrap()
}

fn legend_font(weight: f32) -> TextStyle {
    TextStyle { weight, ..TEXT }
}

fn legend_words(value: impl Into<String>, weight: f32, color: Color) -> El {
    text(value.into())
        .font(legend_font(weight))
        .color(color)
        .nowrap()
}

struct PartLine {
    share: Option<String>,
    picked: bool,
    colour: Color,
}

impl PartLine {
    fn draw(self, kind: &Kind, p: &Palette) -> El {
        let mut line = row()
            .min_w(0.)
            .h(LEGEND_LINE)
            .center_y()
            .gap(PART_GAP)
            .child(el().size(SWATCH, SWATCH).radius(2.).fill(self.colour))
            .child(
                legend_words(&kind.name, REGULAR, p.ink_2)
                    .grow(1.)
                    .min_w(0.)
                    .shrink()
                    .truncate(),
            )
            .child(legend_words(kind.size(), SEMIBOLD, p.ink))
            .children(self.share.map(|share| {
                row()
                    .w(SHARE_W)
                    .justify_end()
                    .child(legend_words(share, REGULAR, p.ink_3))
            }));
        if self.picked {
            line = line.fill(p.neutral_wash);
        }
        line
    }
}

fn figures(shown: &Shown, p: &Palette) -> El {
    col()
        .gap(7.)
        .mt(16.)
        .pt(S12)
        .border_sides([1., 0., 0., 0.], p.rule)
        .border_layout()
        .children(shown.figures().map(|f| figure(f, p)))
}

fn figure(f: Figure, p: &Palette) -> El {
    row()
        .justify_between()
        .center_y()
        .gap(14.)
        .child(words(f.name, 12., REGULAR, p.ink_3))
        .child(
            words(
                f.words,
                12.,
                MEDIUM,
                if f.tone == Tone::Warn {
                    p.page_warning
                } else {
                    p.ink
                },
            )
            .wrap()
            .shrink(),
        )
}

#[cfg(test)]
mod scroll_tests;

#[cfg(test)]
mod tests {
    use alfonso_core::live_context::home_session;
    use rune::Runtime;

    use super::*;
    use crate::dialog::{Dialog, context_part::Recorded, work::scene::recorded_part};
    use crate::holder::pane_key;
    use crate::palette::Theme;
    use crate::screen_tests::{click, labelled, rect_of, settle, top_of, window_of};

    #[test]
    fn the_live_part_swatches_and_aliases() {
        let colours = PartColours::new(&Palette::of(&Theme::DEFAULT_LIGHT));
        for (i, a) in [
            "notices",
            "user_messages",
            "notes",
            "unknown",
            "system_prompt",
        ]
        .into_iter()
        .enumerate()
        {
            for b in [
                "notices",
                "user_messages",
                "notes",
                "unknown",
                "system_prompt",
            ]
            .into_iter()
            .skip(i + 1)
            {
                assert_ne!(colours.part(a), colours.part(b), "{a}, {b}");
            }
        }
        for (a, b) in [
            ("system", "system_prompt"),
            ("compart", "history_summaries"),
            ("profile", "user_profile"),
            ("conv", "history_raw"),
            ("tools", "tool_calls_results"),
            ("defs", "tool_definitions"),
        ] {
            assert_eq!(colours.part(a), colours.part(b), "{a}, {b}");
        }
    }

    // Two parts once differed by a few steps of one channel and read as one
    // colour in the bar. Every two parts must differ by enough to tell apart.
    #[test]
    fn no_two_parts_look_alike() {
        let parts = [
            "system_prompt",
            "history_summaries",
            "memory",
            "user_profile",
            "history_raw",
            "tool_calls_results",
            "tool_definitions",
            "project_docs",
            "last_user_message",
            "unattributed",
            "reasoning",
            "user_messages",
            "notices",
            "notes",
        ];
        for theme in [Theme::DEFAULT_LIGHT, Theme::DARK] {
            let swatches = PartColours::swatches(&Palette::of(&theme));
            // In steps of an 8-bit channel, as a screen shows them.
            let channels = |part: &str| {
                let swatch = swatches[PartColours::index(part)];
                [swatch.r, swatch.g, swatch.b].map(|channel| (channel * 255.).round() as i32)
            };
            for (i, a) in parts.into_iter().enumerate() {
                for b in parts.into_iter().skip(i + 1) {
                    let (x, y) = (channels(a), channels(b));
                    let apart = (0..3).map(|c| (x[c] - y[c]).abs()).max().unwrap();
                    assert!(apart >= 30, "{a} and {b} differ by {apart} at most");
                }
            }
        }
    }

    fn breakdown_window(size: (f32, f32)) -> Runtime<App> {
        let mut rt = window_of(size);
        let agent = crate::rail::order(&rt.state.model, None)[0].id.clone();
        rt.update(move |s, _| s.show_pane_alone(agent, Component::Breakdown));
        rt.frame(0.);
        settle(&mut rt, 3);
        rt
    }

    #[test]
    fn the_short_window_has_only_a_caption_total_and_bar_the_tall_one_has_figures() {
        let strip = breakdown_window((760., 150.));
        assert!(rect_of(&strip, "breakdown-strip-2").is_some());
        assert!(top_of(&strip, "BREAKDOWN").is_some());
        assert!(top_of(&strip, "326k").is_some());
        for absent in ["CONTEXT BREAKDOWN", "Conversation", "Hygiene"] {
            assert!(top_of(&strip, absent).is_none(), "{absent}");
        }

        let full = breakdown_window((520., 900.));
        assert!(rect_of(&full, "breakdown-strip-2").is_none());
        let y = |words| top_of(&full, words).unwrap();
        assert!(y("CONTEXT BREAKDOWN") < y("Conversation"));
        assert!(y("Conversation") < y("Tool calls"));
        assert!(y("Tool calls") < y("Total"));
        assert!(y("Total") < y("Hygiene"));
        assert!(y("Hygiene") < y("Pending drops"));
    }

    fn live_window(size: (f32, f32)) -> Runtime<App> {
        let mut rt = window_of(size);
        rt.update(|s, _| crate::live_breakdown_scene(s));
        settle(&mut rt, 3);
        rt
    }

    // On a live window the pane draws Magic Context's own breakdown of the
    // home session, largest part first, and the sample's figures are gone.
    #[test]
    fn a_live_window_draws_the_sessions_own_breakdown() {
        let full = live_window((520., 900.));
        let y = |words| top_of(&full, words).unwrap_or_else(|| panic!("missing {words:?}"));
        assert!(y("CONTEXT BREAKDOWN") < y("Reasoning"));
        assert!(y("Reasoning") < y("Tool calls"));
        assert!(y("Tool calls") < y("System prompt"));
        // Measured at nothing in the pinned reply, so it has no row.
        assert!(top_of(&full, "Memories").is_none());
        // The sample's own figures are not a live session's.
        assert!(top_of(&full, "326k").is_none());
        assert!(top_of(&full, "Hygiene").is_none());

        // Magic Context's own parts open for any session it manages. The
        // prompt opens too, because the pinned session is on a runner that
        // can serve it. A part with no reader is no button.
        for opens in ["history_summaries", "project_docs", "system_prompt"] {
            assert_eq!(part(&full, opens).unwrap().role, "button", "{opens}");
        }
        assert_ne!(part(&full, "reasoning").unwrap().role, "button");
    }

    fn part(rt: &Runtime<App>, kind: &str) -> Option<rune::ElementInfo> {
        let key = part_key(2, kind);
        rt.elements()
            .into_iter()
            .find(|element| element.key.as_deref() == Some(&key) && !element.exiting)
    }

    fn calls(rt: &Runtime<App>) -> &[Recorded] {
        rt.state.data.context_part_calls.as_deref().unwrap()
    }

    fn send_key(rt: &mut Runtime<App>, key: Key) {
        rt.key(KeyEvent {
            key,
            mods: Mods::default(),
        });
        settle(rt, 3);
    }

    fn click_part(rt: &mut Runtime<App>, kind: &str) {
        let rect = part(rt, kind).unwrap().rect;
        click(rt, rect);
        settle(rt, 3);
    }

    fn context_window() -> Runtime<App> {
        let mut rt = window_of((1100., 1000.));
        rt.update(|s, tx| {
            s.data.context_part_calls = Some(Vec::new());
            crate::breakdown_part_scene(s, Row::ToolDefinitions, false, false);
            tx.focus(pane_key(2), false);
        });
        settle(&mut rt, 4);
        rt
    }

    /// Where the keyboard lands when a part of the context opens: on the
    /// reader's surface, which takes its arrow keys.
    #[test]
    fn context_part_opening_focus() {
        let mut rt = context_window();
        click_part(&mut rt, "tool_definitions");
        assert!(matches!(
            &*rt.state.windows.first().dialog,
            Some(Dialog::ContextPart(_))
        ));
        rt.update(|_, tx| assert_eq!(tx.focused(), Some(crate::dialog::SURFACE)));
    }

    #[test]
    fn pressing_tool_definitions_reads_the_pane_alfonsos_home_session() {
        let mut rt = context_window();
        let agent = (*rt.state.windows.first().focus).clone();
        let name = rt.state.agent(&agent).unwrap().name.clone();
        let row = part(&rt, "tool_definitions").unwrap();
        assert_eq!(row.role, "button");
        assert!(
            row.label
                .unwrap()
                .starts_with("Tool definitions, ~45k tokens, ")
        );
        click_part(&mut rt, "tool_definitions");
        assert!(
            matches!(
                &*rt.state.windows.first().dialog,
                Some(Dialog::ContextPart(_))
            ),
            "pressing the Tool definitions row did not open the context-part reader"
        );
        let [call] = calls(&rt) else {
            panic!("opening must start exactly one read")
        };
        assert_eq!(call.request.row, Row::ToolDefinitions);
        assert_eq!(call.request.session.harness, "broca");
        assert_eq!(call.request.session.runner, "broca");
        assert_eq!(call.request.session.session, "s-long");
        call.answer
            .send(Ok(recorded_part(Row::ToolDefinitions)))
            .unwrap();
        settle(&mut rt, 4);
        // Whether `words` show under the element keyed `under`. The
        // dialog's head names whose part this is; the reader's body holds
        // the part itself.
        let has = |under: &str, words: &str| {
            let under = format!("/{under}/");
            rt.elements().iter().any(|el| {
                !el.exiting
                    && el.path.contains(&under)
                    && [el.text.as_deref(), el.label.as_deref()]
                        .into_iter()
                        .flatten()
                        .any(|text| text.replace(['\u{2066}', '\u{2069}'], "").contains(words))
            })
        };
        assert!(
            has(crate::dialog::HEAD, &name),
            "the reader's head should name the pane's Fonso"
        );
        assert!(has("context-part", "Run a shell command (fixture)."));
        assert!(rect_of(&rt, "context-part-params").is_some());
    }

    /// Going back to a part of the context reopens the reader, which reads
    /// the part again rather than showing the earlier answer, and picks the
    /// tool the person had picked once that read lands.
    #[test]
    fn back_reopens_tool_definitions_read_again_on_the_picked_tool() {
        use alfonso_core::history::Shown;
        let mut rt = context_window();
        click_part(&mut rt, "tool_definitions");
        calls(&rt)[0]
            .answer
            .send(Ok(recorded_part(Row::ToolDefinitions)))
            .unwrap();
        settle(&mut rt, 4);
        let pick = |rt: &Runtime<App>| match rt.state.place().dialogs.last() {
            Some(Shown::ContextPart(reading)) => reading.pick.clone(),
            _ => None,
        };
        let first = pick(&rt);
        send_key(&mut rt, Key::Down);
        let picked = pick(&rt);
        assert!(
            picked.is_some() && picked != first,
            "Down picked no other tool"
        );
        send_key(&mut rt, Key::Escape);
        assert!(rt.state.windows.first().dialog.is_none());
        crate::screen_tests::go_in_history(&mut rt, false);
        assert!(
            matches!(
                &*rt.state.windows.first().dialog,
                Some(Dialog::ContextPart(_))
            ),
            "Back did not reopen the reader"
        );
        assert_eq!(calls(&rt).len(), 2, "the reopened reader read nothing");
        calls(&rt)[1]
            .answer
            .send(Ok(recorded_part(Row::ToolDefinitions)))
            .unwrap();
        settle(&mut rt, 4);
        assert_eq!(pick(&rt), picked, "the read again lost the picked tool");
    }

    #[test]
    fn a_breakdown_row_without_a_reader_is_plain_and_pressing_it_does_nothing() {
        let mut rt = context_window();
        let row = part(&rt, "reasoning").unwrap();
        assert_ne!(row.role, "button");
        assert!(row.label.is_none());
        assert!(!row.focusable);
        click_part(&mut rt, "reasoning");
        assert!(rt.state.windows.first().dialog.is_none());
        assert!(calls(&rt).is_empty());
    }

    #[test]
    fn without_a_hosting_runner_the_pane_still_opens_magic_context_parts() {
        let mut rt = live_window((520., 900.));
        let agent = (*rt.state.windows.first().focus).clone();
        let mut session = live_session(&rt.state.data, &agent).unwrap();
        let mut reply = rt
            .state
            .data
            .breakdowns
            .of(&session)
            .unwrap()
            .as_ref()
            .unwrap()
            .clone();
        // Give the tools a visible size so this checks the missing runner,
        // rather than the rule that omits a part with no size.
        reply
            .parts
            .iter_mut()
            .find(|part| part.part == "tool_definitions")
            .unwrap()
            .tokens = Some(20);
        session.runner.clone_from(&session.harness);
        rt.update(|s, _| {
            s.data.context_part_calls = Some(Vec::new());
            crate::stage_context_breakdown(s, &agent, &session, reply);
            let home = home_session(&agent, &s.data.residences).unwrap();
            s.data
                .runners
                .answered(home, Ok(None), None, std::time::Instant::now());
        });
        settle(&mut rt, 3);
        for runner_part in ["system_prompt", "tool_definitions"] {
            assert_ne!(part(&rt, runner_part).unwrap().role, "button");
            click_part(&mut rt, runner_part);
            assert!(rt.state.windows.first().dialog.is_none());
        }
        assert!(calls(&rt).is_empty());
        click_part(&mut rt, "history_summaries");
        let [call] = calls(&rt) else {
            panic!("the compartments should start one read")
        };
        assert_eq!(call.request.row, Row::Compartments);
        assert_eq!(call.request.session, session);
    }

    #[test]
    fn drawing_the_breakdown_and_moving_its_cursor_do_not_read_a_part() {
        let mut rt = context_window();
        assert!(
            calls(&rt).is_empty(),
            "drawing the legend started a part read"
        );
        send_key(&mut rt, Key::Down);
        send_key(&mut rt, Key::Home);
        assert!(
            calls(&rt).is_empty(),
            "moving the cursor started a part read"
        );
        assert!(rt.state.windows.first().dialog.is_none());
    }

    #[test]
    fn a_failed_home_part_read_keeps_the_breakdown_and_try_again_reads_the_same_part() {
        let mut rt = context_window();
        click_part(&mut rt, "system_prompt");
        let [call] = calls(&rt) else {
            panic!("opening must start exactly one read")
        };
        assert_eq!(call.request.row, Row::SystemPrompt);
        call.answer
            .send(Err("Chat Views didn’t answer in time.".into()))
            .unwrap();
        settle(&mut rt, 4);
        assert!(top_of(&rt, "Chat Views didn’t answer in time.").is_some());
        assert!(part(&rt, "tool_definitions").is_some());
        let retry = labelled(&rt, "Try again").unwrap();
        click(&mut rt, retry);
        settle(&mut rt, 3);
        let [first, second] = calls(&rt) else {
            panic!("Try again must start one more read")
        };
        assert_eq!(first.request, second.request);
        second
            .answer
            .send(Ok(recorded_part(Row::SystemPrompt)))
            .unwrap();
        settle(&mut rt, 4);
        assert!(labelled(&rt, "Try again").is_none());
        assert!(rect_of(&rt, "context-part-summary").is_some());
    }

    // With no breakdown, a live pane explains why instead of using sample data.
    #[test]
    fn a_live_window_with_no_breakdown_says_why() {
        let mut rt = live_window((520., 900.));
        let agent = crate::rail::order(&rt.state.model, None)[0].id.clone();
        let home = home_session(&agent, &rt.state.data.residences).unwrap();
        let session = rt.state.data.runners.context_ref(home).unwrap();

        rt.update(|s, _| {
            let reads = &mut s.data.breakdowns;
            let mut unmanaged = reads.of(&session).unwrap().as_ref().unwrap().clone();
            unmanaged.managed = false;
            reads.apply(&session, Ok(unmanaged));
        });
        rt.frame(0.);
        assert!(top_of(&rt, "Magic Context doesn’t manage this session.").is_some());
        assert!(top_of(&rt, "Reasoning").is_none());

        rt.update(|s, _| s.data.breakdowns.keep(|_| false));
        rt.frame(0.);
        assert!(top_of(&rt, "Reading…").is_some());

        rt.update(|s, _| {
            s.data.residences.rows.remove(&agent);
        });
        rt.frame(0.);
        assert!(top_of(&rt, "This Fonso has no session to read.").is_some());
        assert!(top_of(&rt, "326k").is_none());
    }

    // A two-column legend must keep descending size across each row, not
    // down each column, and hide shares only when the pane is too narrow.
    #[test]
    fn the_card_lays_out_in_size_order_across_columns_and_hides_shares_only_in_the_narrow_pair() {
        for (width, second_column, share) in
            [(760., true, true), (480., true, false), (340., false, true)]
        {
            let card = breakdown_window((width, 300.));
            let y = |words| top_of(&card, words).unwrap();
            if second_column {
                assert_eq!(y("Conversation"), y("Tool calls"), "{width}");
                assert!(y("Tool calls") < y("Compartments"), "{width}");
                assert_eq!(y("Compartments"), y("System"), "{width}");
            } else {
                assert!(y("Conversation") < y("Tool calls"), "{width}");
            }
            assert_eq!(top_of(&card, "43%").is_some(), share, "{width}");
            assert!(top_of(&card, "Total").is_none(), "{width}");
        }
    }

    #[test]
    fn return_opens_the_cursor_row_and_escape_returns_the_keyboard_to_the_same_pick() {
        // The design sample opens nothing: it has no session to read from.
        let mut sample = breakdown_window((520., 900.));
        let memories = part(&sample, "memory").unwrap();
        assert_ne!(memories.role, "button");
        click(&mut sample, memories.rect);
        assert!(sample.state.windows.first().dialog.is_none());

        // The pinned session's parts with a reader are, largest first, the
        // system prompt, the compartments and the project's docs.
        let mut rt = live_window((520., 900.));
        let shown = crate::rail::order(&rt.state.model, None)[0].id.clone();
        rt.update(|s, tx| {
            s.data.context_part_calls = Some(Vec::new());
            tx.focus(pane_key(2), false);
        });
        settle(&mut rt, 3);
        assert!(top_of(&rt, "Open part").is_some());
        let picked = |rt: &Runtime<App>| part(rt, "history_summaries").unwrap();
        assert_eq!(picked(&rt).role, "button");
        assert_eq!(picked(&rt).fill, Color::TRANSPARENT);
        for key in [Key::Down, Key::Text("j".into())] {
            send_key(&mut rt, key);
        }
        assert_eq!(
            rt.state.windows.first().panes.breakdown.cursor(2, &shown),
            Some(1)
        );
        assert_eq!(
            rt.state
                .windows
                .first()
                .panes
                .breakdown
                .cursor(2, "another-alfonso"),
            None
        );
        assert_eq!(picked(&rt).fill, rt.state.palette.neutral_wash);
        assert_eq!(part(&rt, "project_docs").unwrap().fill, Color::TRANSPARENT);
        send_key(&mut rt, Key::Enter);
        let [call] = calls(&rt) else {
            panic!("Return must start one read")
        };
        assert_eq!(call.request.row, Row::Compartments);
        assert_eq!(call.request.session.harness, "opencode2");
        assert_eq!(call.request.session.runner, "thalamus-harness");
        assert_eq!(call.request.session.session, "s");
        assert!(matches!(
            &*rt.state.windows.first().dialog,
            Some(Dialog::ContextPart(_))
        ));
        send_key(&mut rt, Key::Escape);
        assert!(rt.state.windows.first().dialog.is_none());
        rt.update(|_, tx| assert_eq!(tx.focused(), Some(pane_key(2).as_str())));
        assert_eq!(picked(&rt).fill, rt.state.palette.neutral_wash);
        send_key(&mut rt, Key::Down);
        assert_eq!(
            part(&rt, "project_docs").unwrap().fill,
            rt.state.palette.neutral_wash
        );
    }
}
