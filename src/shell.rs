//! Draws the window frame: page tabs in the title bar, Alfonsos and places
//! in the left rail, and the status bar.

use alfonso_core::model::{Agent, AgentState, Mood, Source, harness_name};
use alfonso_core::panes::approvals_panel as approvals;
use alfonso_core::window_keys::{self, StatusKeys, StatusMode, status_keys};
use alfonso_core::wire::health::Tone;
use rune::{Color, Cx, El, Orientation, TextStyle, col, el, row};

use crate::chat::chat_ref::ChatRef;
use crate::icons;
use crate::palette::Palette;
use crate::rail;
use crate::state::{App, InWindow, WindowId};
use crate::ui::scale::{
    GROUP_ABOVE, GROUP_BELOW, META, RADIUS_CHIP, S2, S4, S6, S8, S10, S12, S16,
};
use crate::ui::{self, MEDIUM, MOD, SEMIBOLD, avatar, badge, icon, key_cap, label};
use crate::views::{self, Component, NodeView as _, Reach};
use alfonso_core::panes::rail::{Heading, Nest, Row, lay_out};
use alfonso_core::views::Page;

/// The title bar's height.
pub const TITLE_BAR: f32 = 44.;
const STATUS_BAR: f32 = 28.;
/// The room between one of the status bar's key hints and the next.
const HINT_GAP: f32 = 14.;
/// The rail's width, collapsed and open.
pub(crate) const RAIL: f32 = 64.;
pub(crate) const RAIL_OPEN: f32 = 236.;
/// How far the open rail indents a report under the Alfonso it reports to,
/// for each level: the column its line is drawn in.
const ELBOW: f32 = 30.;
/// The room at the right of the view. The title bar's controls end where
/// the panes below end.
pub const VIEW_INSET: f32 = 6.;
/// The room around each pane inside the view. Core counts it in each pane's
/// least size, so it is core's.
pub use alfonso_core::views::PANE_INSET;
/// Where macOS's window buttons end, when the system gives no figure.
pub(crate) const WINDOW_BUTTONS_END: f32 = 12. + 54.;

#[derive(Default)]
pub(crate) struct TitleLayout {
    strip: Option<[f32; 4]>,
    /// Where each page's tab was last drawn, by the page's id, so a page
    /// another window moved meanwhile is still found where it is.
    tabs: std::collections::HashMap<String, [f32; 4]>,
}

/// A page's title tab dragged in the window's own title bar. Its release
/// over another tab moves the page there, unless the drag ended first: a
/// page moved or closed in another window ends every title-tab drag.
fn drag_tab(s: &mut App, id: &str, drag: &rune::Drag, tx: &mut rune::Tx) {
    let key = tx.window_key();
    if drag.phase == rune::Phase::Down {
        s.windows.get_mut(key).pages.title_drag = Some(());
        return;
    }
    if drag.phase != rune::Phase::Up
        || s.windows.get_mut(key).pages.title_drag.take().is_none()
        || drag.cancelled()
    {
        return;
    }
    let [x, y] = drag.window_point();
    let layout = &s.windows.get(key).title_layout;
    if !layout.strip.is_some_and(|rect| inside(rect, x, y)) {
        return;
    }
    if let Some(to) = s.views().iter().position(|view| {
        view.reach() == Some(Reach::Tab)
            && layout
                .tabs
                .get(&view.id)
                .is_some_and(|&rect| inside(rect, x, y))
    }) {
        crate::pages::drag(s, key, id, to);
        tx.instant();
    }
}

/// The icon of a page made from `template`.
pub(crate) fn page_icon(template: &str) -> &'static rune::Icon {
    match template {
        "Focus" => &icons::USER,
        "Transcripts" => &icons::MESSAGES_SQUARE,
        "Fleet" => &icons::LAYOUT_DASHBOARD,
        _ => &icons::LAYOUT_GRID,
    }
}

/// The icon of the place called `name`.
pub(crate) fn place_icon(name: &str) -> &'static rune::Icon {
    match name {
        "Rooms" => &icons::MESSAGE_SQUARE,
        "Artifacts" => &icons::FILE,
        "Flows" => &icons::WORKFLOW,
        alfonso_core::panes::catalog::TITLE => icons::module_icon(Some("package")),
        "Computers" => &icons::MONITOR,
        alfonso_core::panes::backup::TITLE => &icons::ARCHIVE,
        crate::panes::sign_ins::TITLE => &icons::KEY_ROUND,
        alfonso_core::panes::projects::TITLE => &icons::FOLDER,
        alfonso_core::magic_context::place::TITLE => &icons::BRAIN,
        "Usage" => &icons::GAUGE,
        "Analytics" => &icons::CHART_LINE,
        _ => &icons::LAYOUT_GRID,
    }
}

/// The title bar: back and forward, the views as tabs, the field that opens
/// the palette, the notices and what needs the person.
pub fn title_bar(s: &InWindow, cx: &mut Cx<App>) -> El {
    // Use the bar's own values rather than tracking the whole fleet model:
    // changing an approval's question cannot change a count or a tab.
    let insets = cx.chrome_insets();
    let compact = compact_title(cx);
    let waiting = Waiting::read(s);
    let arrows = [s.can_go(s.id(), false), s.can_go(s.id(), true)];
    let avatars: Vec<_> = s
        .views()
        .iter()
        .map(|view| match s.groups_shown(s.id(), view).as_slice() {
            [(_, agent)] if view.reach() == Some(Reach::Tab) => {
                s.agent(agent).map(|agent| (agent, s.model.mood(agent)))
            }
            _ => None,
        })
        .collect();
    let creature_inputs: Vec<_> = avatars
        .iter()
        .map(|slot| slot.map(|(agent, mood)| (&agent.id, &agent.name, &agent.creature, mood)))
        .collect();
    let source = s.model.source;
    let inputs = (
        insets.leading.to_bits(),
        insets.trailing.to_bits(),
        &waiting,
        arrows,
        source == Source::Sample,
        creature_inputs,
        (compact, crate::rail::quick_area::stands(s, s.id())),
    );
    rune::memo::region_with("title-bar", inputs, || {
        #[cfg(test)]
        crate::screen_tests::pane_cells::chrome_built("title-bar");
        #[cfg(test)]
        let _reads = crate::screen_tests::arrivals::region("title-bar");
        title_body(s, insets, &waiting, arrows, source, &avatars, compact)
    })
}

/// The room the title bar's own controls have, once the window's buttons
/// are left out, under which its Updates entry and the field that opens
/// the command list show only their marks, so the tabs keep their room.
const TITLE_COMPACT_BELOW: f32 = 1140.;

/// Whether the title bar is too narrow for its controls' words: measured
/// on the window, less what the window's own buttons take of the bar.
pub(crate) fn compact_title(cx: &Cx<App>) -> bool {
    let insets = cx.chrome_insets();
    cx.window_size().0 - insets.leading - insets.trailing < TITLE_COMPACT_BELOW
}

fn title_body(
    s: &InWindow,
    insets: rune::ChromeInsets,
    waiting: &Waiting,
    arrows: [bool; 2],
    source: Source,
    avatars: &[Option<(&Agent, Mood)>],
    compact: bool,
) -> El {
    let p = &s.palette;
    let window = s.id();
    let tab = |(index, view): (usize, &Page)| {
        let id = view.id.clone();
        let anchor = format!("view-{id}");
        let menu_key = anchor.clone();
        let on = view.id == s.view().id && !crate::rail::quick_area::stands(s, window);
        // A view of one Alfonso leads with its creature.
        let lead = avatars[index]
            .map(|(agent, mood)| ui::avatar_for(s, agent, mood, source, 18.))
            .unwrap_or_else(|| icon(page_icon(view.template_name()), 14., p.ink_3));
        let open = s
            .window()
            .menu
            .as_ref()
            .is_some_and(|menu| menu.anchored_to(&anchor));
        let (drawn, pressed, menu_page) = (id.clone(), id.clone(), id.clone());
        // A page whose Alfonsos are locked says so after its title, and
        // to a screen reader in its name.
        let name = if view.locked {
            format!("{}, Fonsos locked", view.title())
        } else {
            view.title().to_string()
        };
        let tab = row()
            .key(anchor)
            .role("tab")
            .cursor(rune::Cursor::Pointer)
            .label(name)
            .focusable(true)
            .focus_selected(on)
            .h(30.)
            .pl(9.)
            .pr(S12)
            .gap(7.)
            .center_y()
            .radius(9.)
            // Every tab has the border, clear unless it is the view showing,
            // so choosing a tab moves nothing.
            .border(1., if on { p.rule } else { rune::Color::TRANSPARENT })
            .border_layout()
            .fill(if on {
                p.sheet
            } else {
                rune::Color::TRANSPARENT
            })
            .hover(if on { p.sheet } else { p.sheet_2 })
            .on_drawn_layout(move |s: &mut App, rect| {
                if let Some(window) = s.windows.live_mut(window) {
                    window.title_layout.tabs.insert(drawn.clone(), rect);
                }
            })
            .on_press(move |s: &mut App, tx: &mut rune::Tx| s.press_view(&pressed, tx))
            .on_double_press(|s: &mut App, tx: &mut rune::Tx| {
                crate::pages::act(s, alfonso_core::views::PageAction::Rename, tx)
            })
            .on_secondary_press(move |s: &mut App, _, tx| {
                crate::pages::menu(s, &menu_page, menu_key.clone(), tx)
            })
            .on_drag(move |s: &mut App, drag, tx| drag_tab(s, &id, drag, tx))
            .child(lead)
            .child(label(
                view.title().to_string(),
                13.,
                MEDIUM,
                if on { p.ink } else { p.ink_2 },
            ))
            // The lock sits a little closer to the title than the lead does.
            .children(
                view.locked
                    .then(|| icon(&icons::LOCK, 12., p.ink_3).ml(-2.)),
            );
        crate::menu::trigger(tab, open)
    };
    let tabs = row()
        .key("views")
        // Drag hit boxes change with the bar's layout, but are not drawn.
        // Record them without rebuilding a kept bar after its width changes.
        .on_drawn_layout(move |s: &mut App, rect| {
            if let Some(drawn) = s.windows.live_mut(window) {
                drawn.title_layout.strip = Some(rect);
            }
        })
        .role("tablist")
        .label("Views")
        .focus_group()
        .grow(1.)
        .shrink()
        .min_w(0.)
        // Tabs keep their natural widths; only the strip clips, leaving the right controls visible.
        .clip_rounded(0.)
        .gap(S2)
        .center_y()
        .children(
            s.views()
                .iter()
                .enumerate()
                .filter(|(_, view)| view.reach() == Some(Reach::Tab))
                .map(tab),
        )
        .child(
            row()
                .key("new-page")
                .role("button")
                .label("New page")
                .focusable(true)
                .cursor(rune::Cursor::Pointer)
                .on_press(|s: &mut App, tx: &mut rune::Tx| {
                    crate::pages::act(s, alfonso_core::views::PageAction::New, tx)
                })
                .size(28., 28.)
                .center()
                .radius(8.)
                .hover(p.sheet_2)
                .child(icon(&icons::PLUS, 15., p.ink_3)),
        );
    let arrow =
        |key: &'static str, name: &'static str, shape: &'static rune::Icon, forward: bool| {
            let enabled = arrows[usize::from(forward)];
            let button = row()
                .key(key)
                .role("button")
                .label(name)
                .size(28., 28.)
                .center()
                .radius(8.)
                .disabled(!enabled)
                .focusable(enabled)
                .child(icon(shape, 16., if enabled { p.ink_2 } else { p.ink_4 }));
            if enabled {
                button
                    .keyboard_focus_only()
                    .preserve_focus_on_press(true)
                    .cursor(rune::Cursor::Pointer)
                    .hover(p.sheet_2)
                    .on_press(move |s: &mut App, tx: &mut rune::Tx| s.go(forward, tx))
            } else {
                button
            }
        };
    let arrows = row()
        .gap(S2)
        .child(arrow("go-back", "Go back", &icons::CHEVRON_LEFT, false))
        .child(arrow(
            "go-forward",
            "Go forward",
            &icons::CHEVRON_RIGHT,
            true,
        ));
    row()
        .key("title-bar")
        .w_full()
        .h(TITLE_BAR)
        // macOS draws its window buttons at the left of the bar, so the
        // tabs start well clear of them.
        .pl(if insets.leading > 0. {
            insets.leading.max(WINDOW_BUTTONS_END) + 20.
        } else {
            S12
        })
        .pr(insets.trailing + VIEW_INSET + PANE_INSET)
        .gap(S8)
        .center_y()
        .fill(p.paper)
        // A press on the bare band moves the window.
        .window_drag()
        .child(arrows)
        .child(tabs)
        .children(draw_trailing(s, waiting, compact))
}

fn inside([left, top, width, height]: [f32; 4], x: f32, y: f32) -> bool {
    x >= left && x < left + width && y >= top && y < top + height
}

/// What stands at the title bar's end: the field that opens the palette,
/// the notices, and what needs the person. `compact` shows the Updates
/// entry and the field by their marks alone.
pub(crate) fn trailing(s: &InWindow, compact: bool) -> Vec<El> {
    draw_trailing(s, &Waiting::read(s), compact)
}

/// The title bar needs the counts and the words it shows, not every change
/// to the model, account cards, notices, or the open panel's reached row.
#[derive(Hash)]
struct Waiting {
    unread: Option<u64>,
    notices_open: bool,
    approvals: usize,
    approvals_open: bool,
    soon: Option<approvals::Time>,
    asks: usize,
    notifications_off: bool,
    /// Whether the Updates entry shows: an update can be installed or
    /// waits for a restart, or one is being installed.
    updates: bool,
    /// An update of this computer runs now.
    updating: bool,
}

impl Waiting {
    fn read(s: &InWindow) -> Self {
        let approvals = crate::approvals_panel::ordered(s);
        Self {
            unread: s.data.notices_unread(),
            notices_open: s.window().notices_panel.is_open(),
            approvals: approvals.len(),
            approvals_open: s.window().approvals_panel.is_some(),
            soon: approvals::soonest(&approvals, s.model.now),
            asks: s.model.asks_total(),
            notifications_off: *s.notifications_off,
            updates: s.data.updates.as_ref().is_some_and(|source| {
                source.facts.title_entry() || s.data.update_outside.running()
            }),
            updating: s.data.update_outside.running(),
        }
    }
}

/// The key of the title bar's Updates entry.
pub(crate) const UPDATES_TRIGGER: &str = "title-updates";
/// The height of the Updates entry, as the title bar's other buttons stand.
const TITLE_CONTROL: f32 = 30.;
/// The corners of the Updates entry, as the title bar's other buttons have.
const TITLE_RADIUS: f32 = 9.;
/// The size of the Updates entry's word, as the title bar's other buttons
/// write theirs.
const TITLE_WORDS: f32 = 13.;
/// The Updates entry's arrow in a circle, and the dot after its word.
const UPDATES_MARK: f32 = 16.;
const UPDATES_DOT: f32 = 5.;

/// The title bar's Updates entry, shown only while an update can be
/// installed, waits for a restart or, `updating`, runs. Then its word says
/// so, and it has no dot: nothing waits for the person. A press, or Return or Space while it
/// holds the keyboard, opens Settings' Updates page in this window alone.
/// A `compact` bar shows its mark and dot alone, with its word as the
/// tooltip.
fn updates_entry(p: &Palette, compact: bool, updating: bool) -> El {
    let words = if updating {
        alfonso_core::panes::update::ENTRY
    } else {
        alfonso_core::panes::settings::updates::TITLE
    };
    let dot = el()
        .size(UPDATES_DOT, UPDATES_DOT)
        .radius(ui::scale::pill(UPDATES_DOT))
        .fill(p.info)
        .a11y_hidden();
    let mark = icon(
        crate::panes::settings::updates_glyph(),
        UPDATES_MARK,
        p.ink_2,
    )
    .a11y_hidden();
    let entry = row()
        .key(UPDATES_TRIGGER)
        .role("button")
        .label(words)
        .focusable(true)
        .keyboard_focus_only()
        .cursor(rune::Cursor::Pointer)
        .h(TITLE_CONTROL)
        .center_y()
        .radius(TITLE_RADIUS)
        .fill(p.sheet)
        .border(1., p.rule)
        .border_layout()
        .hover_border(p.rule_2);
    let entry = if compact {
        // The dot sits at the mark's upper right, as it follows the word
        // in the full entry.
        entry
            .w(TITLE_CONTROL)
            .justify_center()
            .help(words)
            .child(mark)
            .children((!updating).then(|| dot.absolute(TITLE_CONTROL - S6 - UPDATES_DOT, S6)))
    } else {
        entry.pl(S10).pr(S8).gap(S6).child(mark).child(
            row()
                .gap(S2)
                .items_start()
                .child(label(words, TITLE_WORDS, MEDIUM, p.ink).a11y_hidden())
                .children((!updating).then(|| dot.mt(S2))),
        )
    };
    ui::pressable(entry, |s: &mut App, tx: &mut rune::Tx| open_updates(s, tx))
}

/// What a press on the Updates entry does: opens Settings' Updates page in
/// the window the press was made in, and in no other.
pub(crate) fn open_updates(s: &mut App, tx: &mut rune::Tx) {
    crate::panes::settings::open(s, alfonso_core::panes::settings::Page::Updates, tx);
}

fn draw_trailing(s: &App, waiting: &Waiting, compact: bool) -> Vec<El> {
    let p = &s.palette;
    // Only the Updates entry needs the room a compact bar makes; without
    // it the bar stays as it always was.
    let compact = compact && waiting.updates;
    // The words the field shows, which a compact bar keeps as its tooltip.
    let placeholder = "Commands, Fonsos, views";
    // Looks like a search field; a press opens the command list's field.
    let search = row()
        .key("search")
        .role("button")
        .label("Commands, Fonsos and views")
        // Focusable for a screen reader alone, as the rail's places are: its
        // shortcut is the keyboard's way here.
        .focusable(true)
        .tab_index(-1)
        .press_on_return()
        .keyboard_focus_only()
        .preserve_focus_on_press(true)
        .h(30.)
        .px(S10)
        .gap(S8)
        .center_y()
        .radius(9.)
        .fill(p.sheet)
        .border(1., p.rule)
        .border_layout()
        .hover_border(p.rule_2)
        .child(icon(&icons::SEARCH, 14., p.ink_3))
        .children((!compact).then(|| {
            label(placeholder, 13., ui::REGULAR, p.ink_3)
                .grow(1.)
                .shrink()
                .truncate()
        }))
        .child(key_cap(format!("{MOD}K"), p))
        .on_press(|s: &mut App, tx: &mut rune::Tx| {
            tx.instant();
            crate::panes::commands::open(s, tx.window_key());
        });
    // A compact bar shows the field's mark and shortcut alone, so the tabs
    // keep their room; it works as the whole field does.
    let search = if compact {
        search.help(placeholder)
    } else {
        // Wide enough for the whole placeholder beside "Ctrl+K".
        search.w(290.)
    };
    let mut bar = Vec::new();
    if waiting.updates {
        bar.push(updates_entry(p, compact, waiting.updating));
    }
    bar.push(search);
    // Shown once Prefrontal has sent the person's notices, so a Prefrontal
    // that serves none shows no button.
    if let Some(unread) = waiting.unread {
        let mut notices = row()
            .key(crate::notices_panel::TRIGGER)
            .role("button")
            .label(match unread {
                0 => "Notices".to_string(),
                1 => "Notices, 1 unread".to_string(),
                n => format!("Notices, {n} unread"),
            })
            .h(30.)
            .px(S10)
            .gap(S6)
            .center_y()
            .radius(9.)
            .fill(p.sheet)
            .border(1., if waiting.notices_open { p.ink } else { p.rule })
            .border_layout()
            .hover_border(p.rule_2)
            .cursor(rune::Cursor::Pointer)
            // Focusable for a screen reader alone, as the rail's places are.
            .focusable(true)
            .tab_index(-1)
            .press_on_return()
            .keyboard_focus_only()
            .preserve_focus_on_press(true)
            .on_press(crate::notices_panel::toggle)
            .child(icon(&icons::INBOX, 14., p.ink_2))
            .child(label("Notices", 13., MEDIUM, p.ink));
        if unread > 0 {
            notices = notices.child(
                row()
                    .min_w(18.)
                    .h(17.)
                    .px(5.)
                    .center()
                    .radius(8.5)
                    .fill(p.ink)
                    .child(label(unread.to_string(), 11., SEMIBOLD, p.sheet)),
            );
        }
        bar.push(notices);
    }
    if waiting.approvals > 0 {
        bar.push(
            row()
                .key(crate::approvals_panel::TRIGGER)
                .role("button")
                .label(approvals::spoken_label(
                    waiting.approvals,
                    waiting.soon.as_ref(),
                ))
                .expanded(waiting.approvals_open)
                .h(30.)
                .px(S10)
                .gap(S6)
                .center_y()
                .radius(9.)
                // The one coloured button of the title bar, in the colour of
                // what waits on the person.
                .fill(p.ask_wash)
                .border(
                    1.,
                    if waiting.approvals_open {
                        p.ask_ink
                    } else {
                        p.ask_rule
                    },
                )
                .border_layout()
                .cursor(rune::Cursor::Pointer)
                .focusable(true)
                .keyboard_focus_only()
                .preserve_focus_on_press(true)
                .on_press(crate::approvals_panel::toggle_button)
                .child(icon(&icons::SHIELD_CHECK, 14., p.ask_ink))
                .child(label(
                    approvals::button_label(waiting.approvals),
                    13.,
                    MEDIUM,
                    p.ask_ink,
                ))
                .children(
                    waiting
                        .soon
                        .as_ref()
                        .map(|time| label(&time.words, 12., MEDIUM, p.danger)),
                ),
        );
    }
    if waiting.asks > 0 {
        let bell = if waiting.notifications_off {
            &icons::BELL_OFF
        } else {
            &icons::BELL
        };
        let words = approvals::ask_label(waiting.asks);
        let button = row()
            .key("asks")
            .role("button")
            .label(&words)
            .h(30.)
            .px(S10)
            .gap(S6)
            .center_y()
            .radius(9.)
            .fill(p.sheet)
            .border(1., p.rule)
            .border_layout()
            .hover_border(p.rule_2)
            .cursor(rune::Cursor::Pointer)
            .focusable(true)
            .keyboard_focus_only()
            .child(icon(bell, 14., p.ink_2).key(format!("asks-{}", bell.name)))
            .child(label(words, 13., MEDIUM, p.ink))
            .on_press(|s: &mut App, tx: &mut rune::Tx| s.open_view_keyed(views::NEEDS_PLACE, tx));
        bar.push(if waiting.notifications_off {
            button.help("Notifications are off for Alfonso in the system’s settings")
        } else {
            button
        });
    }
    bar
}

/// The rail: its header (the title, Filter and sort, and New, with the tag
/// of an applied filter; collapsed, one button for both), then the window's
/// Alfonsos in the order its rail list sets (or, when its filter matches
/// none, words saying so and a button that clears it) and any the view
/// shows from outside it, the line the person drags to share the rail, then
/// the places with Settings last (those past the line folded into More),
/// and the switch between the rail's two widths. Collapsed, it shows
/// creatures and icons; open, also names and what each Alfonso runs in.
pub fn rail(s: &InWindow, cx: &Cx<App>) -> El {
    // Rune builds the rail again only when a cell it read was written. The
    // one thing it shows that no cell holds is how each held notice's end
    // reads against the clock ("until 3pm"), so those words are worked out
    // here, on every run of the window's view as before, and the rail is
    // built again when they change.
    let holds: Vec<_> = s
        .model
        .agents
        .iter()
        .filter_map(|agent| {
            let (_, until) = agent.dnd_chip(s.model.now, s.zone())?;
            Some((
                agent.id.clone(),
                RailHold {
                    until,
                    asleep: agent.sleep().map(|sleep| sleep.words(s.zone())),
                },
            ))
        })
        .collect();
    let height = cx.window_size().1;
    rune::memo::region_with("rail", (&holds, height.to_bits()), || {
        #[cfg(test)]
        crate::screen_tests::pane_cells::chrome_built("rail");
        #[cfg(test)]
        let _reads = crate::screen_tests::arrivals::region("rail");
        rail_body(s, &holds, height)
    })
}

#[derive(Hash)]
struct RailHold {
    until: String,
    asleep: Option<String>,
}

fn rail_body(s: &InWindow, holds: &[(String, RailHold)], height: f32) -> El {
    let p = &s.palette;
    let window = s.id();
    let open = *s.window().rail_open;
    // The open rail lists the window's quick sessions in place of its Fonsos
    // once the window chose them. Collapsed, it keeps its Fonsos, and the
    // choice waits for the rail to open again.
    let sessions = open && s.window().quick_sessions.sessions;
    let shown = s.shown_agents();
    let current = s.current_agent();
    let counts = s.model.need_counts();
    let mut list = Vec::new();
    let mut first_workspace = true;
    let laid = lay_out(&s.model, &s.window().rail_list, &shown);
    // A filter that matches no Alfonso says so where the Alfonsos would be,
    // above any the view shows from outside it, once the fleet has answered.
    let unmatched = laid.stops.is_empty() && rail::filter_answered(s, window);
    // While the Sessions list shows, no Fonso row is built.
    let rows = if sessions { Vec::new() } else { laid.rows };
    let mut lines = rows.into_iter().peekable();
    while let Some(line) = lines.next() {
        match line {
            Row::Heading(heading) => {
                let between = !matches!(heading, Heading::Workspace(_)) || !first_workspace;
                if matches!(heading, Heading::Workspace(_)) {
                    first_workspace = false;
                }
                let project = matches!(heading, Heading::Project(_));
                // A heading over Alfonsos keeps clear of the first one, whose
                // picked or hovered fill would otherwise run up to its words;
                // a workspace's heading over a project's stays close to it.
                let below = if matches!(lines.peek(), Some(Row::Alfonso(..))) {
                    GROUP_BELOW
                } else {
                    S2
                };
                let words = match heading {
                    Heading::Workspace(name) => name.to_uppercase(),
                    Heading::Outside => "ALSO IN THIS VIEW".to_string(),
                    Heading::Project(name) => name,
                };
                if open {
                    list.push(
                        row()
                            .w_full()
                            .pt(if project { S6 } else { GROUP_ABOVE })
                            .pb(below)
                            .pl(if project { S10 } else { S6 })
                            .child(
                                label(words, if project { 11. } else { 10. }, SEMIBOLD, p.ink_3)
                                    .truncate(),
                            ),
                    );
                } else if between && !project {
                    // Collapsed, a thin line stands between workspaces.
                    list.push(el().w(28.).h(1.).my(4.).fill(p.ground_rule));
                }
            }
            Row::Gap => {
                if open {
                    list.push(el().h(6.));
                }
            }
            Row::Alfonso(agent, nest) => {
                let on = current == Some(agent.id.as_str());
                let in_view = !on && shown.contains(&agent.id.as_str());
                let needs = counts.get(agent.id.as_str()).copied().unwrap_or(0);
                let id = agent.id.clone();
                let menu_id = id.clone();
                let double_id = id.clone();
                let key_id = id.clone();
                let held = holds
                    .iter()
                    .find(|(held, _)| *held == agent.id)
                    .map(|(_, hold)| hold);
                let cell = rail_alfonso(s, agent, (open, on, in_view), needs, held, &nest)
                    .on_press(move |s: &mut App, tx: &mut rune::Tx| {
                        if tx.press_point().is_some() && tx.mods().cmd {
                            crate::layout_mode::toggle_rail_group(s, &id, tx);
                        } else {
                            s.press_alfonso(&id, tx);
                        }
                    })
                    // The first click of a double click picks the Alfonso,
                    // as any click does, and the second opens its details.
                    // A Cmd-click adds the Alfonso to the page's group or
                    // takes it out instead of picking it, so a Cmd double
                    // click opens nothing.
                    .on_double_press(move |s: &mut App, tx: &mut rune::Tx| {
                        if !tx.mods().cmd {
                            rail_details(s, &double_id, tx);
                        }
                    })
                    .on_key(move |s: &mut App, ev: &rune::KeyEvent, tx| {
                        rail_return(s, &key_id, ev, tx)
                    })
                    .on_secondary_press(move |s: &mut App, point, tx| {
                        rail_menu(s, &menu_id, [point.x, point.y], tx);
                    });
                // A screen reader lists the details among the row's
                // actions, where they can open.
                let cell = if crate::dialog::details::can_open(s, &agent.id) {
                    let action_id = agent.id.clone();
                    cell.a11y_action(
                        "open-details",
                        "Open details",
                        move |s: &mut App, tx: &mut rune::Tx| {
                            pick_and_open_details(s, &action_id, tx)
                        },
                    )
                } else {
                    cell
                };
                // Open, a report stands indented under the Alfonso it
                // reports to, joined to it by a thin line.
                if open && nest.depth() > 0 {
                    list.push(
                        row()
                            .w_full()
                            .child(elbow(&nest.lines, p))
                            .child(el().grow(1.).min_w(0.).child(cell)),
                    );
                } else {
                    list.push(cell);
                }
            }
        }
    }
    let alfonsos = col()
        .key("rail-alfonsos")
        .role("listbox")
        .label("Fonsos")
        .orientation(Orientation::Vertical)
        .focus_group()
        .w_full()
        .grow(1.)
        .min_h(0.)
        .pt(S4)
        .pb(S8)
        .px(if open { S8 } else { 0. })
        .gap(if open { S2 } else { S6 })
        .scroll(rune::ScrollSpec::default())
        // The list fades into the ground at an edge with more beyond it.
        .scroll_edge_fade(18.)
        .on_focus_within_change(crate::rail::split::alfonso_keyboard);
    let alfonsos = if open {
        alfonsos
    } else {
        alfonsos.items_center()
    }
    .children(list);
    // The fixed rows leave the rest to the Alfonsos and places. Fold the
    // places before layout: waiting for the first layout let the last row
    // cover the rail switch for a frame, including on a resize. The
    // header's height is known before layout too.
    let top = rail::head::height(s, window);
    let foot_height = S10 + rail::split::metrics(open).place + S12;
    let room = height - TITLE_BAR - STATUS_BAR - top - foot_height;
    let parts = col().key("rail-parts").w_full().grow(1.).min_h(0.);
    let parts = if open { parts } else { parts.items_center() };
    // The Sessions list ignores the Fonso filter, so it never says that
    // nothing matches it.
    let parts = if sessions {
        parts.child(rail::sessions::list(s))
    } else {
        parts
            .children(unmatched.then(|| no_matches(s, open)))
            .child(alfonsos)
    }
    .child(crate::rail::split::line(s))
    .child(crate::rail::split::places_part(s, room));
    let toggle = rail_button(
        "toggle-rail".to_string(),
        if open {
            "Collapse the rail"
        } else {
            "Expand the rail"
        },
        if open {
            &icons::PANEL_LEFT_CLOSE
        } else {
            &icons::PANEL_LEFT_OPEN
        },
        false,
        open,
        open.then(|| key_cap(format!("{MOD}\\"), p)),
        p,
    )
    .on_press(move |s: &mut App| {
        let rail = &mut s.windows.get_mut(window).rail_open;
        **rail = !**rail;
    });
    // Collapsing the rail is the rail's own control, not a place, so it
    // never folds.
    let foot = col().px(if open { S8 } else { 0. });
    let foot = if open { foot } else { foot.items_center() }.child(toggle);
    let mut rail = col()
        .key("rail")
        .w(if open { RAIL_OPEN } else { RAIL })
        .h_full()
        .pb(S12)
        .on_key(crate::rail::split::key)
        .on_focus_within_change(crate::rail::split::keyboard);
    if !open {
        rail = rail.items_center();
    }
    rail.child(rail::head::draw(s))
        .child(parts)
        .child(el().h(S10))
        .child(foot)
}

/// What the rail shows in place of its Alfonsos when the window's filter
/// matches none of them: open, the words and a Clear filters button;
/// collapsed, with no room for words, one button that says both when
/// spoken or pointed at. It stands outside the list of Alfonsos, so the
/// keys of a rail Alfonso are never offered on it.
fn no_matches(s: &InWindow, open: bool) -> El {
    if open {
        return rail::no_matches(s, "rail-no-matches".to_owned(), rail::RAIL_CLEAR);
    }
    let drawn = s.window().rail_list.choices.clone();
    rail_button(
        rail::clear_key(rail::RAIL_CLEAR, &drawn),
        rail::NO_MATCHES_CLEAR,
        &icons::X,
        false,
        false,
        None,
        &s.palette,
    )
    .keyboard_focus_only()
    .preserve_focus_on_press(true)
    .help(rail::NO_MATCHES_CLEAR)
    .on_press(move |s: &mut App, tx: &mut rune::Tx| {
        rail::clear_filters(s, tx, &drawn);
    })
}

/// The columns beside a report in the open rail, one for each level it is
/// indented, as `lines` gives them (see [`Nest`]). In its own column,
/// the line drops from under its supervisor's creature and turns to its own;
/// it runs on down when a later report of the same supervisor follows. In an
/// outer column, the line of a supervisor further up passes by while a later
/// report of that one is still to come.
fn elbow(lines: &[bool], p: &Palette) -> El {
    // A row is 52 pt tall with 2 pt between rows, and a creature 40 pt tall
    // centred 26 pt in from the row's left and top. So a line 1 pt wide sits
    // at 25.5 pt, starts at the creature above's foot, 8 pt over this row's
    // top, and reaches the next row's top 54 pt down. Its turn runs 9 pt,
    // to just short of this row's creature, 6 pt into the row.
    const ROW: f32 = 52.;
    const AT: f32 = 25.5;
    const ABOVE: f32 = 8.;
    const NEXT: f32 = ROW + S2;
    const STROKE: f32 = 1.;
    const TURN: f32 = 9.;
    let down = |to: f32| {
        el().absolute(AT, -ABOVE)
            .w(STROKE)
            .h(to + ABOVE)
            .fill(p.ink_4)
    };
    let last = lines.len().saturating_sub(1);
    row()
        .h(ROW)
        .children(lines.iter().enumerate().map(|(level, more)| {
            let column = el().w(ELBOW).h(ROW);
            if level == last {
                column
                    .child(down(if *more { NEXT } else { ROW / 2. + 0.5 }))
                    .child(el().absolute(AT, ROW / 2.).w(TURN).h(STROKE).fill(p.ink_4))
            } else if *more {
                column.child(down(NEXT))
            } else {
                column
            }
        }))
}

/// Return on an Alfonso's row in the rail, which is the keyboard's double
/// click: it picks the Alfonso, if it isn't picked, and opens its details.
/// Space only picks, as a click does. A held Return opens them once.
fn rail_return(s: &mut App, id: &str, ev: &rune::KeyEvent, tx: &mut rune::Tx) -> bool {
    if ev.key != rune::Key::Enter || ev.mods != rune::Mods::default() {
        return false;
    }
    if !tx.key_repeat() {
        pick_and_open_details(s, id, tx);
    }
    true
}

/// Picks the Alfonso `id` in the window, unless it is picked already, and
/// opens its details.
fn pick_and_open_details(s: &mut App, id: &str, tx: &mut rune::Tx) {
    if s.current_agent(tx.window_key()) != Some(id) {
        s.press_alfonso(id, tx);
    }
    rail_details(s, id, tx);
}

/// Opens the details of the Alfonso `id` from its rail row, unless the
/// window shows them already: a press or key that lands before the dialog
/// takes the keyboard leaves the open dialog as it is.
fn rail_details(s: &mut App, id: &str, tx: &mut rune::Tx) {
    if crate::dialog::details::shown_agent(s, tx.window_key()) != Some(id) {
        crate::dialog::details::open(s, id, tx);
    }
}

pub(crate) fn rail_menu(s: &mut App, id: &str, point: [f32; 2], tx: &mut rune::Tx) {
    // The group row is bound to a page, an action and a group as this
    // window sees them now, and keeps them while the menu is open.
    let group = crate::layout_mode::rail_group(s, tx.window_key(), id);
    if let Some(menu) = make_rail_menu(s, id, point, group, None) {
        menu.show(s, tx);
    }
}

fn make_rail_menu(
    s: &App,
    id: &str,
    point: [f32; 2],
    group: Option<alfonso_core::menus::RailGroup>,
    previous: Option<&[alfonso_core::menus::Row<alfonso_core::menus::WindowRailAction>]>,
) -> Option<crate::menu::Opened> {
    use crate::menu::{Item, Opened};
    use alfonso_core::menus::{RailAction, Row, WindowRailAction, window_rail};
    let agent = s.model.agent(id)?;
    // Stop everything acts through this computer, which can't for an
    // Alfonso read from another one.
    let can_open_stop = s.data.chat_of(id).is_some() && !s.data.out_of_hand(id);
    let mut rows = window_rail(
        agent,
        group.clone(),
        can_open_stop,
        crate::windows::opens_windows(),
        s.model.now,
        s.zone(),
        (s.data.dnd_refusals(id).iter().cloned(), |refused| {
            s.data.dnd_refusal_words(agent, refused)
        }),
    );
    if !crate::dialog::details::can_open(s, id) {
        rows.retain(|row| *row != Row::Command(WindowRailAction::Agent(RailAction::Details)));
    }
    if previous == Some(rows.as_slice()) {
        return None;
    }
    let mut menu = Opened::from_rows_at(point, "Alfonso commands", rows.clone(), |action| {
        let label = action.label(&agent.name);
        let id = id.to_owned();
        let reviewed = match &action {
            WindowRailAction::Agent(RailAction::ClearHold(kind)) => Some(
                crate::source::dnd_writes::Reviewed::new(&s.data, agent, *kind),
            ),
            _ => None,
        };
        Item::action(label, move |s, tx| match action.clone() {
            WindowRailAction::Agent(RailAction::Show) => s.press_alfonso(&id, tx),
            WindowRailAction::OpenInNewWindow => crate::windows::open_for(s, tx, &id),
            WindowRailAction::Agent(RailAction::Details) => {
                crate::panes::commands::details_after_menu(s, id.clone(), tx)
            }
            WindowRailAction::Group(group) => {
                crate::layout_mode::act_on_rail_group(s, &id, &group, tx);
            }
            WindowRailAction::Agent(RailAction::HoldFor(kind)) => {
                rail_hold_times(s, &id, kind, point, tx)
            }
            WindowRailAction::Agent(RailAction::ClearHold(kind)) => {
                if let Some(reviewed) = &reviewed {
                    crate::source::dnd_writes::pick(s, tx, reviewed, kind.clear());
                }
            }
            WindowRailAction::Agent(RailAction::StopEverything) => {
                crate::dialog::stop_everything::open(
                    s,
                    crate::dialog::one_holder::By::Press(tx),
                    &id,
                )
            }
            // The rows above carry the group row bound to this window.
            WindowRailAction::Agent(RailAction::ToggleGroup) => {}
        })
    })?;
    menu.rail_rows = Some((id.to_owned(), rows, group));
    Some(menu)
}

/// Makes every window's open rail menu again when what it offers changed.
pub(crate) fn refresh_rail_menu(s: &mut App) -> bool {
    let mut changed = false;
    for window in s.windows.ids() {
        changed |= refresh_rail_menu_in(s, window);
    }
    changed
}

fn refresh_rail_menu_in(s: &mut App, window: WindowId) -> bool {
    let Some(menu) = s.windows.get(window).menu.as_ref() else {
        return false;
    };
    let Some((agent, rows, group)) = &menu.rail_rows else {
        return false;
    };
    let Some(point) = menu.point() else {
        return false;
    };
    if let Some(next) = make_rail_menu(s, agent, point, group.clone(), Some(rows)) {
        *s.windows.get_mut(window).menu = Some(next);
        return true;
    }
    false
}

pub(crate) fn rail_hold_times(
    s: &mut App,
    id: &str,
    kind: alfonso_core::dnd::HoldKind,
    point: [f32; 2],
    tx: &mut rune::Tx,
) {
    use crate::menu::{Item, Opened};
    let Some(agent) = s.model.agent(id) else {
        return;
    };
    let rows = alfonso_core::menus::hold_times(kind, &agent.name, s.model.now, s.zone());
    let title = match kind {
        alfonso_core::dnd::HoldKind::DoNotDisturb => "Do not disturb times",
        alfonso_core::dnd::HoldKind::Sleep => "Sleep times",
    };
    let reviewed = crate::source::dnd_writes::Reviewed::new(&s.data, agent, kind);
    if let Some(menu) = Opened::from_rows_at(point, title, rows, |(when, change)| {
        let reviewed = reviewed.clone();
        Item::action(when.label(kind), move |s, tx| {
            crate::source::dnd_writes::pick(s, tx, &reviewed, change)
        })
    }) {
        let id = id.to_owned();
        menu.highlight_first()
            .back_to(move |s, tx| rail_menu(s, &id, point, tx))
            .show(s, tx);
    }
}

/// A button on the rail: an icon, and the sheet behind it while `on`.
/// Collapsed it is square with `mark` at its corner; open it is a row with
/// its name and `mark` at the end.
pub(crate) fn rail_button(
    key: String,
    name: &str,
    shape: &'static rune::Icon,
    on: bool,
    open: bool,
    mark: Option<El>,
    p: &Palette,
) -> El {
    let button = row()
        .key(key)
        .role("button")
        .label(name.to_string())
        // A screen reader puts the focus on what it is about to press. Tab
        // doesn't stop here: it would go through the whole rail on the pages
        // where it steps from control to control, and each of these has a key
        // or a row in the command list. A press of the pointer leaves the
        // keyboard to what it opens.
        .focusable(true)
        .tab_index(-1)
        .keyboard_focus_only()
        .press_on_return()
        .center_y()
        .radius(if open { 10. } else { 12. })
        // The border is always there, clear unless on, so nothing moves.
        .border(1., if on { p.rule } else { rune::Color::TRANSPARENT })
        .border_layout()
        .fill(if on {
            p.sheet
        } else {
            rune::Color::TRANSPARENT
        })
        .hover(if on { p.sheet } else { p.sheet_2 })
        .child(icon(
            shape,
            if open { 17. } else { 18. },
            if on { p.ink } else { p.ink_3 },
        ));
    let height = rail::split::metrics(open).place;
    if open {
        let button = button.w_full().h(height).px(S12).gap(S10).child(
            label(
                name.to_string(),
                13.,
                MEDIUM,
                if on { p.ink } else { p.ink_2 },
            )
            .grow(1.)
            .shrink()
            .truncate(),
        );
        match mark {
            Some(mark) => button.child(mark),
            None => button,
        }
    } else {
        let button = button.size(height, height).justify_center();
        match mark {
            Some(mark) => button.child(mark.absolute(height - 19., 1.)),
            None => button,
        }
    }
}

/// An Alfonso on the rail: collapsed, its creature in a square cell; open, a
/// row with its creature, its name, and chips for the computer it lives on
/// and the harness it runs in. The one in focus has the sheet behind it and
/// a bar in its colour at the rail's edge, any other the view shows a
/// fainter bar; a count of what waits on the person, or a dot while it
/// works, sits on it. `shown` is whether the rail is open, the Alfonso is
/// the one in focus, and it is in view elsewhere. `nest` is how it stands to
/// the Alfonso it reports to: open, a row indented under that Alfonso keeps
/// its bar at the rail's edge, and one that isn't names it under its own.
fn rail_alfonso(
    s: &InWindow,
    agent: &Agent,
    shown: (bool, bool, bool),
    needs: usize,
    held: Option<&RailHold>,
    nest: &Nest,
) -> El {
    use alfonso_core::panes::chat_start;

    let p = &s.palette;
    let (open, on, in_view) = shown;
    let tint = ui::accent(Some(agent), p);
    let start = s.data.chat_start(&agent.id);
    let working = start.is_none() && agent.state == AgentState::Working && needs == 0;
    let indent = if open {
        ELBOW * nest.depth() as f32
    } else {
        0.
    };
    // The bar is always there, clear unless the Alfonso is in focus or in
    // view, and it is the cell's last child. A cell then holds the same
    // parts in the same order whatever its state. Rune tells a cell's parts
    // apart by their order, so a bar that came and went ahead of the others
    // made each of them look like a different part that had moved.
    let bar = el()
        .key(format!("rail-bar-{}", agent.id))
        .absolute(
            if open { -9. - indent } else { -7. },
            if open { 12. } else { 14. },
        )
        .w(3.)
        .h(if open { 52. - 24. } else { 50. - 28. })
        .radius(2.)
        .fill(if on {
            tint.color()
        } else if in_view {
            tint.color().alpha(0.4)
        } else {
            rune::Color::TRANSPARENT
        });
    // The dot of an Alfonso at work, at `x`, `y` from the top-left of what
    // it sits on.
    let dot = |x: f32, y: f32| {
        el().absolute(x, y)
            .size(7., 7.)
            .radius(3.5)
            .fill(tint.color())
            .outline(2., 0., if on { p.sheet } else { p.paper })
    };
    let refusals = s.data.dnd_refusals(&agent.id);
    let asleep = held.and_then(|hold| hold.asleep.as_deref());
    let mut status = held.map(|hold| match asleep {
        Some(words) => format!("{} is {words}.", agent.name),
        None => format!("Do not disturb {}", hold.until),
    });
    for refused in refusals {
        let words = s.data.dnd_refusal_words(agent, refused);
        status = Some(status.map_or_else(
            || words.clone(),
            |status| format!("{}. {words}", status.trim_end_matches('.')),
        ));
    }
    let spoken = status.as_ref().map_or_else(
        || agent.name.clone(),
        |status| {
            if asleep.is_some() {
                status.clone()
            } else {
                format!("{}, {status}", agent.name)
            }
        },
    );
    let spoken = match start {
        Some(start) => format!(
            "{}, {}",
            spoken.trim_end_matches('.'),
            chat_start::short(start)
        ),
        None => spoken,
    };
    // Whom it reports to is said whether or not the row is drawn under it.
    let spoken = match nest.reports_to {
        Some(supervisor) => format!("{}, reports to {supervisor}", spoken.trim_end_matches('.')),
        None => spoken,
    };
    // A sleeping Alfonso's creature is dimmed. Each draw below names its own
    // size, so the test that every avatar slot has a native size can read it.
    let creature = |image: El| {
        if asleep.is_some() {
            image.opacity(0.5)
        } else {
            image
        }
    };
    let hold_icon = if asleep.is_some() {
        if agent.sleep().is_some_and(|sleep| {
            sleep.person().is_none() && sleep.other().is_some_and(|c| c.claim == "restart")
        }) {
            &icons::TIMER
        } else {
            &icons::MOON
        }
    } else {
        &icons::BELL_OFF
    };
    let cell = row()
        .key(format!("rail-{}", agent.id))
        .role("option")
        .label(spoken)
        .focusable(true)
        .focus_selected(on)
        .center_y()
        // The border is always there, clear unless in focus.
        .border(1., if on { p.rule } else { rune::Color::TRANSPARENT })
        .border_layout()
        .fill(if on {
            p.sheet
        } else {
            rune::Color::TRANSPARENT
        })
        .hover(if on { p.sheet } else { p.sheet_2 });
    let cell = if let Some(status) = status {
        cell.help(status)
    } else {
        cell
    };
    if !open {
        let mut cell = cell
            .size(50., 50.)
            .justify_center()
            .radius(15.)
            .child(creature(avatar(s, agent, 46.)));
        if needs > 0 {
            cell = cell.child(badge(needs, p).absolute(50. - 19., 2.));
        }
        if working {
            cell = cell.child(dot(50. - 5. - 7., 50. - 6. - 7.));
        }
        let mark = if !refusals.is_empty() {
            Some((&icons::TRIANGLE_ALERT, p.danger))
        } else {
            held.map(|_| (hold_icon, p.ink_2))
        };
        if let Some((mark, ink)) = mark {
            cell = cell.child(
                el().key(format!("rail-hold-mark-{}", agent.id))
                    .absolute(31., 31.)
                    .size(18., 18.)
                    .radius(9.)
                    .center()
                    .fill(p.paper)
                    .border(1., p.rule)
                    .border_layout()
                    .child(icon(mark, 11., ink))
                    .a11y_hidden(),
            );
        }
        return cell.child(bar);
    }
    let mut creature = el().size(40., 40.).child(creature(avatar(s, agent, 40.)));
    if working {
        creature = creature.child(dot(40. + 2. - 7., 40. + 1. - 7.));
    }
    let mut name = row().gap(S6).min_w(0.).center_y().child(
        label(agent.name.clone(), 12.5, SEMIBOLD, p.ink)
            .key(format!("rail-name-{}", agent.id))
            .truncate(),
    );
    if asleep.is_some() {
        name = name.shrink();
    }
    // Sleep takes precedence over Do not disturb in what the row shows, and
    // its moon remains even if the attempt to change the sleep failed.
    let quiet_refused = refusals
        .iter()
        .any(|refused| refused.change.hold() == alfonso_core::dnd::HoldKind::DoNotDisturb);
    if let Some(hold) = held.filter(|_| asleep.is_some() || !quiet_refused) {
        let until = &hold.until;
        name = name.child(
            row()
                .gap(3.)
                .center_y()
                .child(icon(hold_icon, 11., p.ink_3))
                .children(
                    (!until.is_empty() && until != alfonso_core::dnd::UNTIL_TURNED_OFF).then(
                        || {
                            label(
                                until.strip_prefix("until ").unwrap_or(until),
                                10.5,
                                ui::REGULAR,
                                p.ink_3,
                            )
                        },
                    ),
                ),
        );
    }
    if let Some(refused) = refusals
        .iter()
        .max_by_key(|refused| refused.change.hold() == alfonso_core::dnd::HoldKind::Sleep)
    {
        name = name.shrink().child(
            row()
                .key(format!("rail-hold-mark-{}", agent.id))
                .gap(3.)
                .center_y()
                .child(icon(&icons::TRIANGLE_ALERT, 11., p.danger))
                .child(label(refused.mark(), 10.5, ui::REGULAR, p.danger))
                .a11y_hidden(),
        );
    }
    // Quiet words under the name, as every state beside a title is drawn:
    // no box, which would read as a button and showed only on the picked row.
    let chip = || row().h(17.).gap(3.).center_y();
    // The second line's distance from the name, whichever line it is, and
    // the size of its words.
    const UNDER_NAME: f32 = 3.;
    const LINE_TEXT: f32 = 10.5;
    let mut chips = Vec::new();
    // The computer comes first: its chip is usually the icon alone, the same
    // width on every row, while harness names differ in length.
    if let Some((computer, _)) = agent.computer_chip(None) {
        let mut chip = chip().child(icon(&icons::MONITOR, 10., p.ink_3));
        if let Some(computer) = computer {
            chip = chip.child(label(computer, 10.5, ui::REGULAR, p.ink_3));
        }
        chips.push(chip);
    }
    let harness = harness_name(&agent.harness);
    if !harness.is_empty() {
        chips.push(chip().child(label(harness, 10.5, ui::REGULAR, p.ink_3)));
    }
    let mut words = col().grow(1.).shrink().child(name);
    // The Alfonso it reports to, when the row isn't drawn under it, leads
    // the line under the name: an arrow and its name, which gives way first
    // when the line runs short.
    let supervisor = nest.elsewhere().map(|supervisor| {
        chip()
            .min_w(0.)
            .shrink()
            .child(icon(&icons::CORNER_DOWN_RIGHT, 10., p.ink_3))
            .child(
                label(supervisor, LINE_TEXT, ui::REGULAR, p.ink_3)
                    .min_w(0.)
                    .shrink()
                    .truncate(),
            )
    });
    // An open move to another harness, stuck included, takes the line under
    // the name: the chips would name the harness it is leaving. So does a
    // move to another computer, which the chips would name as it leaves.
    let moving = alfonso_core::panes::details_dialog::harness::rail_line(
        s.data
            .residence(&agent.id)
            .and_then(|row| row.switch.as_ref()),
    )
    .or_else(|| alfonso_core::panes::details_dialog::computer::rail_line(agent.place.as_ref()));
    if let Some(start) = start {
        let ink = if chat_start::failed(start) {
            p.ink_2
        } else {
            p.ink_3
        };
        words = words.child(
            row()
                .mt(UNDER_NAME)
                .gap(S8)
                .min_w(0.)
                .shrink()
                .children(supervisor)
                .child(
                    label(chat_start::short(start), LINE_TEXT, ui::REGULAR, ink)
                        .min_w(0.)
                        .shrink()
                        .truncate(),
                ),
        );
    } else if let Some(moving) = moving {
        let moving = label(moving, 10.5, ui::REGULAR, p.ink_3)
            .key(format!("rail-moving-{}", agent.id))
            .min_w(0.)
            .shrink()
            .truncate();
        words = words.child(match supervisor {
            Some(supervisor) => row()
                .mt(UNDER_NAME)
                .gap(S8)
                .min_w(0.)
                .child(supervisor)
                .child(moving),
            None => moving.mt(UNDER_NAME),
        });
    } else if chips.is_empty() && supervisor.is_none() {
        // An Alfonso with no session has no harness to name; its project
        // stands in.
        words = words.child(label(agent.project.clone(), 11., ui::REGULAR, p.ink_3).truncate());
    } else {
        if chips.is_empty() {
            chips.push(
                chip().min_w(0.).shrink().child(
                    label(agent.project.clone(), LINE_TEXT, ui::REGULAR, p.ink_3)
                        .min_w(0.)
                        .shrink()
                        .truncate(),
                ),
            );
        }
        words = words.child(
            row()
                .mt(UNDER_NAME)
                .gap(S8)
                .min_w(0.)
                .children(supervisor)
                .children(chips),
        );
    }
    let mut cell = cell
        .w_full()
        .h(52.)
        .px(S6)
        .gap(S10)
        .radius(13.)
        .child(creature)
        .child(words);
    if needs > 0 {
        cell = cell.child(badge(needs, p));
    }
    cell.child(bar)
}

/// The status bar: the keys for where focus is on the left, and the link to
/// Subconscious and where the data comes from on the right.
pub fn status_bar(s: &InWindow) -> El {
    // Everything the bar shows is in cells, so Rune builds it again only
    // when one it read was written.
    rune::memo::region("status", || {
        #[cfg(test)]
        crate::screen_tests::pane_cells::chrome_built("status");
        #[cfg(test)]
        let _reads = crate::screen_tests::arrivals::region("status");
        status_body(s)
    })
}

fn status_body(s: &InWindow) -> El {
    let p = &s.palette;
    let detail_pane = s
        .window()
        .chat_detail_open
        .as_ref()
        .map(|opened| opened.pane);
    // A quick session's panes stand in place of the page's.
    let visit = crate::source::quick_sessions::area::visit(s, s.id());
    let (held, root) = match visit {
        Some(visit) => (visit.focused(), visit.tree()),
        None => (*s.window().focused_pane, &s.view().root),
    };
    let focused = detail_pane
        .or(held)
        .and_then(|pane| root.panes().into_iter().find(|(id, _)| *id == pane));
    // The person types in a chat's or a room's message box. A letter is text
    // there, not one of the pane's shortcuts, and a chat's commands need the
    // shortcut key.
    let typing = focused.is_some_and(|(pane, component)| {
        matches!(component, Component::Chat | Component::Room)
            && detail_pane != Some(pane)
            && *s.window().chat_typing == Some(pane)
    });
    let mut pane_keys = focused.map(|(pane, component)| {
        let hidden = crate::unbuilt_keys::unbuilt_keys(component);
        let hints = match component {
            Component::Chat if detail_pane == Some(pane) => alfonso_core::pane_keys::CHAT_DETAIL,
            Component::Chat => {
                let chat = match visit {
                    Some(visit) => ChatRef::Quick(&visit.shown.chat),
                    None => {
                        let subject = root.pane_subject(pane);
                        ChatRef::Agent(subject.map_or("", |(_, agent)| agent))
                    }
                };
                return if typing {
                    crate::chat::shortcuts::hints(s, pane, chat)
                } else {
                    crate::chat::pane::hints(s, s.id(), pane, chat)
                };
            }
            Component::Room if typing => alfonso_core::pane_keys::ROOM_TYPING,
            Component::Reader => {
                let agent = s.view().root.pane_subject(pane).map(|(_, agent)| agent);
                crate::panes::reader::hints(s, s.id(), agent)
            }
            Component::FlowDetails => crate::panes::flow_details::hints(s, s.id()),
            Component::Catalog => crate::panes::catalog::hints(s),
            Component::Package => crate::panes::catalog::side_hints(s),
            Component::Backup => crate::panes::backup::hints(s),
            Component::Computers => crate::panes::computers::hints(s, pane),
            Component::Projects => crate::panes::projects::hints(s),
            // Its keys change the part a small pane has no room for.
            Component::Stats if !crate::panes::stats::may_show_details(pane) => &[],
            Component::Analytics => match s.data.analytics.tab {
                alfonso_core::analytics::Tab::Budgets => alfonso_core::pane_keys::BUDGETS,
                alfonso_core::analytics::Tab::Runs
                    if crate::source::runs_tab::window(s, s.id())
                        .is_some_and(|runs| runs.blocked().is_some()) =>
                {
                    alfonso_core::pane_keys::RUNS_BLOCKED
                }
                alfonso_core::analytics::Tab::Runs => alfonso_core::pane_keys::RUNS_TAB,
                _ => component.pane_keys(),
            },
            Component::Settings
                if *crate::panes::settings::shown_page(s, s.id())
                    == alfonso_core::panes::settings::Page::Appearance =>
            {
                if s.panes.settings.icon_focused {
                    alfonso_core::pane_keys::APP_ICON
                } else {
                    alfonso_core::pane_keys::appearance(s.panes.settings.theme_focused)
                }
            }
            _ => component.pane_keys(),
        };
        let mut keys = hints
            .iter()
            .copied()
            .filter(|(key, _)| !hidden.contains(key))
            .collect::<Vec<_>>();
        if component == Component::Artifacts && s.view().title() == "Artifacts" {
            keys.extend([("f", "Show another project or Fonso"), ("m", "Show more")]);
        }
        if component == Component::Computers {
            crate::panes::computers::local_network::add_hint(s, &mut keys);
            crate::panes::computers::add_phone_hints(s, focused.map(|(pane, _)| pane), &mut keys);
        }
        if component == Component::FlowDetails {
            crate::panes::flow_details::add_toggle_hints(s, s.id(), &mut keys);
        }
        if !typing && crate::panes::stops::any(s, component, pane) {
            let what = match component {
                Component::RoomList | Component::Room | Component::RoomMembers => {
                    "Reach room controls"
                }
                _ => "Reach the buttons",
            };
            keys.push(("Tab", what));
        }
        keys
    });
    let navigating = s.navigated_pane(s.id()).is_some();
    // The key that starts moving between a session's panes is one of the pane
    // that has the keyboard itself, not of a control inside it.
    if let Some(visit) = visit
        && detail_pane.is_none()
        && visit.rooted().is_some()
        && visit.rooted() == visit.focused()
        && let Some(keys) = &mut pane_keys
    {
        keys.push(window_keys::PANES);
    }
    let session = crate::rail::quick_area::hints(s);
    let start = crate::panes::start::shows(s, s.id()).is_some();
    let mode = if start {
        StatusMode::Start
    } else if navigating {
        StatusMode::Panes {
            zoomed: visit.is_some_and(|visit| visit.zoomed().is_some()),
        }
    } else if visit.is_some() && focused.is_some() {
        // The pane's own keys, and of the window's only those on the
        // shortcut key: Tab goes from control to control here, and no pane
        // of the page can be jumped to.
        StatusMode::Typing
    } else if visit.is_some() || session.is_some() {
        StatusMode::Covered
    } else if s.window().layout.on {
        StatusMode::Layout
    } else if *s.window().pane_letters {
        StatusMode::PickPane
    } else if typing {
        StatusMode::Typing
    } else {
        StatusMode::Normal
    };
    let StatusKeys {
        caption,
        mut hints,
        way_out,
    } = status_keys(
        mode,
        if s.window().rail_split.keyboard {
            Some((
                window_keys::RAIL,
                if s.window().rail_split.on_alfonso {
                    window_keys::RAIL_ALFONSO_KEYS
                } else {
                    window_keys::RAIL_KEYS
                },
            ))
        } else {
            focused
                .zip(pane_keys.as_deref())
                .map(|((_, pane), keys)| (pane.title(), keys))
        },
        MOD,
    );
    // Over a quick session its own keys come first, and the window's
    // shortcut-key commands follow them.
    hints.splice(0..0, session.into_iter().flatten());
    if *s.window().pointer_led
        && !typing
        && detail_pane.is_none()
        && matches!(mode, StatusMode::Normal | StatusMode::Typing)
        && focused
            .is_some_and(|(_, component)| matches!(component, Component::Chat | Component::Room))
    {
        hints.retain(|(key, _)| {
            key != "1–4" && !matches!(key.as_bytes(), [b'a'..=b'z' | b'0'..=b'9'])
        });
    }
    if mode == StatusMode::Layout {
        hints.retain(|(key, _)| !crate::unbuilt_keys::UNBUILT_LAYOUT.contains(&key.as_str()));
    }
    let hint = |(index, (key, what)): (usize, (String, &'static str))| {
        row()
            .key(format!("status-hint-{index}"))
            .a11y_hidden()
            .h(STATUS_BAR)
            .gap(S6)
            .center_y()
            .child(ui::bar_key(key, p))
            .child(status_text(what, 11.5, ui::REGULAR, p.ink_3))
    };
    let last = hints.len();
    // To a screen reader the keys are one text, not a piece for each key cap
    // and each word.
    let spoken_keys = {
        let keys = hints
            .iter()
            .map(|(key, what)| format!("{key} {what}"))
            .chain(way_out.map(|(key, what)| format!("{key} {what}")))
            .collect::<Vec<_>>()
            .join(", ");
        match &caption {
            Some(caption) => format!("{caption}: {keys}"),
            None => keys,
        }
    };
    // Each hint takes the bar's full height. Hints that don't fit move to the
    // next line, entirely below the clip, instead of being cut at the right.
    let keys = row()
        .min_w(0.)
        .shrink()
        .h(STATUS_BAR)
        .gap(HINT_GAP)
        .flex_wrap()
        .clip_rounded(0.)
        // Which pane the keys are for, as quiet as a pane's caption.
        .children(caption.map(|caption| {
            row()
                .h(STATUS_BAR)
                .center_y()
                .a11y_hidden()
                .child(status_text(caption, 10., SEMIBOLD, p.ink_3).key("status-caption"))
        }))
        .children(hints.into_iter().enumerate().map(hint));
    let left = match way_out {
        None => keys.key("status-keys").w(0.).grow(1.).mr(16.),
        // The way out stands after the others and outside the clip that hides
        // those without room.
        Some((key, what)) => row()
            .key("status-keys")
            .w(0.)
            .min_w(0.)
            .grow(1.)
            .shrink()
            .h(STATUS_BAR)
            .mr(16.)
            .gap(HINT_GAP)
            .child(keys)
            .child(hint((last, (key.to_owned(), what)))),
    };
    let left = left.role("label").label(spoken_keys);
    let status = s.data.health.status_with(
        &s.data.link,
        s.data.disk_reading(),
        s.data.permission_setup.hints.shown().len()
            + crate::source::routing_page::paid::needs_attention(s),
    );
    let status = status
        .while_restarting(s.data.update_outside.restarting)
        .while_reopening(crate::module_health::recovery::restarted::status(s, s.id()));
    let dot = match status.tone {
        Tone::Quiet => p.ink_4,
        Tone::Healthy => p.ok,
        Tone::Attention => p.warn,
        Tone::Danger => p.danger,
    };
    let spoken = status.label();
    let mut link = row().key("link").gap(S6).center_y();
    if let Some(attention) = status.attention {
        link = link.child(
            row()
                .gap(S4)
                .center_y()
                .child(icon(&icons::TRIANGLE_ALERT, 11., p.warn))
                .child(status_text(attention, 11.5, SEMIBOLD, p.page_warning)),
        );
    }
    let link = link
        .child(el().size(7., 7.).radius(3.5).fill(dot))
        .child(status_text(status.text, 11.5, ui::REGULAR, p.ink_3));
    let link = if status.opens_modules {
        // The bar's word has no tab stop; the command list is its keyboard path.
        link.role("button")
            .label(spoken)
            .focusable(false)
            .preserve_focus_on_press(true)
            .radius(5.)
            .hover(p.sheet_3)
            .cursor(rune::Cursor::Pointer)
            .on_press(crate::module_health::open)
    } else {
        link
    };
    let link = if let Some(reason) = status.reason {
        link.help(reason)
    } else {
        link
    };
    // Where the data comes from, so the window never passes the sample off
    // as live.
    let source = row().key("source").child(status_text(
        if s.sample() { "Sample data" } else { "Live" },
        11.5,
        SEMIBOLD,
        p.ink_2,
    ));
    row()
        .key("status")
        .role("status")
        // A status bar is read on request. By its role alone Rune would have
        // every change of a key or of the modules' health spoken in the middle
        // of whatever the person is listening to.
        .live_region(rune::LiveRegion::Off)
        .label("Status")
        .w_full()
        .h(STATUS_BAR)
        .px(S16)
        .center_y()
        .child(left)
        .child(
            row()
                .gap(S10)
                .center_y()
                .children(updated(s))
                .child(link)
                .child(source),
        )
}

/// The keys of what the bar says after an update: the link to the release
/// notes, and the button that puts the line away.
pub(crate) const WHATS_NEW: &str = "status-whats-new";
pub(crate) const UPDATED_CLOSE: &str = "status-updated-close";

/// "Updated to 0.1.1 · What's new", in one window for a day at most after
/// the first start of a newer version, until it is pressed or closed. It is
/// as quiet as the words beside it. Unlike them it has no other place in
/// the app, so its controls take the keyboard themselves.
fn updated(s: &InWindow) -> Option<El> {
    use alfonso_core::app_update as rules;
    let p = &s.palette;
    let news = s.app_update.news(s.id())?;
    let words = |words: String, ink: Color| rune::text(words).font(META).color(ink).nowrap();
    let control = |control: El, key: &'static str, label: &'static str| {
        control
            .key(key)
            .role("button")
            .label(label)
            .focusable(true)
            .keyboard_focus_only()
            .center_y()
            .radius(RADIUS_CHIP)
            .hover(p.sheet_3)
            .cursor(rune::Cursor::Pointer)
    };
    let notes = news.notes.clone().map(|notes| {
        let link = control(row(), WHATS_NEW, rules::WHATS_NEW)
            .child(words(rules::WHATS_NEW.into(), p.ink_2));
        ui::pressable(link, move |s: &mut App, tx: &mut rune::Tx| {
            crate::source::app_update::close_news(s);
            crate::panes::document::web(s, notes.url().to_owned(), tx);
        })
    });
    let close = control(row(), UPDATED_CLOSE, rules::DISMISS)
        .size(S16, S16)
        .center()
        .child(icon(&icons::X, 11., p.ink_3).a11y_hidden());
    Some(
        row()
            .key("status-updated")
            .gap(S6)
            .center_y()
            .child(words(rules::updated(&news.version), p.ink_3))
            .children(notes.is_some().then(|| words("\u{b7}".into(), p.ink_3)))
            .children(notes)
            .child(ui::pressable(close, |s: &mut App, _: &mut rune::Tx| {
                crate::source::app_update::close_news(s);
            })),
    )
}

fn status_text(words: impl Into<String>, size: f32, weight: f32, ink: Color) -> El {
    label(words, size, weight, ink)
        .font(TextStyle::new(size, weight).lh(size * crate::panes::LINE_HEIGHT))
}
