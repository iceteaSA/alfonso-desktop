//! The names list over an ask, room or chat's message box.

use alfonso_core::panes::ask_dialog::composer::MentionField;
use alfonso_core::panes::room::mention_picker::{self as rules, Mention, Place, Row};
use alfonso_core::panes::room::mentions::EVERYONE;
use rune::{
    Color, Cursor, Cx, El, Key, KeyEvent, ScrollSpec, Span, TextEdit, TextStyle, Tx, col, el, row,
    text,
};
use rune_kit::TextArea;

use crate::creatures::Drawn;
use crate::panes::{LINE_HEIGHT, ask_dialog, room_posts};
use crate::state::{App, Which};
use crate::ui::scale::{GROUP_ABOVE, GROUP_BELOW, S2, S4, S6, S8, S10};
use crate::ui::{REGULAR, SEMIBOLD, avatar, icon};

const LIST: &str = "mention-list";
const ROWS: &str = "mention-rows";
const EDGE: f32 = 8.;
const GAP: f32 = 6.;
const WIDTH: f32 = 340.;
const ROWS_HEIGHT: f32 = 8. * 38. + 24.;

/// Which box opened the list; its key finds the caret even in a split view.
#[derive(Clone, PartialEq, Eq)]
pub(crate) enum BoxAt {
    Room { pane: u64, room: String },
    Chat { pane: u64, agent: String },
    Ask { ask: String, field: MentionField },
}

impl BoxAt {
    /// The wrapper Rune can report the text field's caret through.
    pub(crate) fn key(&self) -> String {
        match self {
            Self::Room { pane, room } => room_posts::words_key(*pane, room),
            Self::Chat { pane, agent } => format!("chat-words-{pane}-{agent}"),
            Self::Ask { field, .. } => ask_dialog::mention_key(*field).into(),
        }
    }

    fn box_key(&self) -> String {
        match self {
            Self::Room { pane, .. } => room_posts::box_key(*pane),
            Self::Chat { pane, .. } => crate::chat::pane::prompt_key(*pane),
            Self::Ask { field, .. } => ask_dialog::composer_key(*field),
        }
    }

    /// The field the list edits, as the window `which` edits it.
    pub(crate) fn edit<'a>(&self, s: &'a mut App, which: impl Which) -> Option<&'a mut TextEdit> {
        match self {
            Self::Room { pane, room } => room_posts::mention_edit(s, which, *pane, room),
            Self::Chat { agent, .. } => {
                s.composer(agent)?;
                Some(s.chat_draft_field(which, agent, None))
            }
            Self::Ask { ask, field } => ask_dialog::mention_edit(s, which, ask, *field),
        }
    }

    fn keep(&self, s: &mut App, which: impl Which) {
        match self {
            Self::Room { room, .. } => room_posts::keep_draft(s, which, room),
            Self::Chat { agent, .. } => s.keep_chat_draft(which, agent),
            Self::Ask { ask, field } => ask_dialog::keep_mention(s, which, ask, *field),
        }
    }

    pub(crate) fn edited(&self, s: &mut App, which: impl Which) {
        self.keep(s, which);
        changed(s, which, self);
        crate::chat::slash::edited(s, which, self);
    }

    /// Passes the window's edit of the field on to the shared draft, which
    /// every window and the box's own controls read, without keeping it for
    /// the drafts file.
    fn publish(&self, s: &mut App, which: impl Which) {
        match self {
            Self::Room { room, .. } => {
                room_posts::publish_draft(s, which, room);
            }
            Self::Chat { agent, .. } => {
                s.publish_chat_draft(which, agent);
            }
            Self::Ask { ask, field } => ask_dialog::publish_mention(s, which, ask, *field),
        }
    }

    fn visible(&self, s: &App, which: impl Which) -> bool {
        match self {
            Self::Ask { ask, .. } => {
                matches!(&*s.windows.get(which).dialog, Some(crate::dialog::Dialog::Ask(opened)) if &opened.id == ask)
            }
            Self::Room { pane, room } if *pane == crate::dialog::room::PANE => {
                crate::dialog::room::opened(s, which)
                    .is_some_and(|opened| &opened.request.room == room)
            }
            _ => {
                s.windows.get(which).dialog.is_none()
                    && !s.windows.get(which).notices_panel.is_open()
            }
        }
    }
}

#[derive(Default)]
pub(crate) struct Window {
    open: Option<(BoxAt, Mention)>,
    scene_focus: Option<BoxAt>,
}

/// Looks for a query in the field after Rune applies an edit or moves its caret.
fn changed(s: &mut App, which: impl Which, at: &BoxAt) {
    let before = s
        .windows
        .get(which)
        .composer_mentions
        .open
        .as_ref()
        .filter(|(held, _)| held == at)
        .map(|(_, mention)| mention);
    let find = |edit: &TextEdit, place: Place<'_>| {
        Mention::find(
            before,
            &edit.text,
            edit.focus,
            edit.pills().map(|(range, _)| range),
            place,
            &s.model,
        )
    };
    let mention = match at {
        BoxAt::Room { room, .. } => room_posts::mention_editor(s, which, room)
            .and_then(|edit| find(edit, Place::Room(&room_posts::mentionable(s, room)))),
        BoxAt::Chat { agent, .. } => s
            .chat_editor(which, agent)
            .and_then(|chat| find(&chat.editor.draft.after, Place::Fleet)),
        BoxAt::Ask { ask, field } => ask_dialog::mention_field(s, which, ask, *field)
            .and_then(|edit| find(edit, field.place())),
    };
    // No list before and none now: nothing to store, and storing `None`
    // over `None` is still a write that builds every pane reading the list.
    if mention.is_none() && s.windows.get(which).composer_mentions.open.is_none() {
        return;
    }
    s.windows.get_mut(which).composer_mentions.open = mention.map(|mention| (at.clone(), mention));
}

/// Closes only the list opened by this field, when it loses the keyboard.
pub(crate) fn blurred(s: &mut App, which: impl Which, at: &BoxAt) {
    if is_open(s, which, at) {
        close(s, which);
    }
}

/// Whether this box owns the names list, so its pointer controls can keep
/// the field's focus until the control decides what happens to the draft.
pub(crate) fn is_open(s: &App, which: impl Which, at: &BoxAt) -> bool {
    s.windows
        .get(which)
        .composer_mentions
        .open
        .as_ref()
        .is_some_and(|(held, _)| held == at)
}

/// The keys and changes of the editor continue to run through Rune. Watch
/// both text and caret changes so a list never completes a stale range.
pub(crate) fn watch(area: TextArea, at: BoxAt) -> TextArea {
    let selection = at.clone();
    area.on_change(move |s: &mut App, tx| at.edited(s, tx.window_key()))
        .on_input_selection(move |s: &mut App, tx| changed(s, tx.window_key(), &selection))
}

/// The wrapper whose key anchors the names and whose blur dismisses them.
pub(crate) fn field(el: El, at: BoxAt) -> El {
    let mount = at.clone();
    el.key(at.key())
        .on_mount(move |s: &mut App, tx| {
            if s.windows
                .get(tx.window_key())
                .composer_mentions
                .scene_focus
                .as_ref()
                == Some(&mount)
            {
                s.windows
                    .get_mut(tx.window_key())
                    .composer_mentions
                    .scene_focus = None;
                crate::ui::focus(tx, mount.key());
            }
        })
        .on_focus_within_change(move |s: &mut App, focused, tx| {
            if !focused {
                blurred(s, tx.window_key(), &at);
                crate::chat::slash::blurred(s, tx.window_key(), &at);
            }
        })
}

/// Sets the draft and focus for a screenshot scene without sending a message.
pub(crate) fn scene(s: &mut App, at: BoxAt, query: Option<&str>) {
    if let Some(query) = query
        && let Some(edit) = at.edit(s, crate::state::SCENE)
    {
        edit.insert(query);
        at.publish(s, crate::state::SCENE);
        changed(s, s.windows.first_id(), &at);
        crate::chat::slash::edited(s, s.windows.first_id(), &at);
    }
    s.windows
        .get_mut(s.windows.first_id())
        .composer_mentions
        .scene_focus = Some(at);
}

fn close(s: &mut App, which: impl Which) {
    s.windows.get_mut(which).composer_mentions.open = None;
}

fn pick(s: &mut App, index: Option<usize>, tx: &mut Tx) {
    let Some((at, mention)) = s
        .windows
        .get_mut(tx.window_key())
        .composer_mentions
        .open
        .take()
    else {
        return;
    };
    let Some(edit) = at.edit(s, tx.window_key()) else {
        return;
    };
    let Some(picked) = mention.pick(index, &edit.text) else {
        return;
    };
    edit.undo_group(|edit| {
        let id = picked.offer.agent.as_deref().unwrap_or(EVERYONE);
        edit.replace_with_pill(picked.range.clone(), id, &picked.offer.text());
        if !picked.space_follows {
            edit.insert(" ");
        }
        edit.set_selection(picked.caret(), picked.caret());
    });
    at.keep(s, tx.window_key());
    // The field keeps the keyboard while its names list is open: the list's
    // keys reach it through the field, and a press on a name leaves focus
    // where it is. Focus is asked for only when it went elsewhere. Asking
    // for focus the field already holds would decide its ring again, and a
    // Return or an arrow, which moved no focus, would light one.
    if !tx.focus_within(&at.key()) {
        crate::ui::focus(tx, at.key());
    }
}

/// Handles the list's keys before the field can submit or the window can move focus.
pub(crate) fn key(s: &mut App, event: &KeyEvent, tx: &mut Tx) -> bool {
    if s.windows.get(tx.window_key()).menu.is_some()
        || !s
            .windows
            .get(tx.window_key())
            .composer_mentions
            .open
            .as_ref()
            .is_some_and(|(at, _)| at.visible(s, tx.window_key()))
    {
        return false;
    }
    let Some((at, mention)) = s
        .windows
        .get_mut(tx.window_key())
        .composer_mentions
        .open
        .as_mut()
    else {
        return false;
    };
    if !tx.focus_within(&at.key()) {
        return false;
    }
    let mods = event.mods;
    let plain = !mods.cmd && !mods.alt && !mods.ctrl && !mods.logo;
    // No name matches what was typed: Enter and Tab have nothing to pick,
    // and they must not fall through to the field, where Enter sends the
    // message. The list stays, saying why; Esc or more typing moves on.
    if mention.offered.is_empty() {
        return match event.key {
            Key::Enter if !mods.shift => true,
            Key::Tab if plain => true,
            Key::Escape if plain => {
                close(s, tx.window_key());
                true
            }
            _ => false,
        };
    }
    match event.key {
        Key::Up | Key::Down if plain && !mods.shift => {
            mention.step(if event.key == Key::Up { -1 } else { 1 });
            tx.instant();
            tx.scroll_into_view_in(ROWS, row_key(mention.at));
        }
        Key::Enter if !mods.shift => pick(s, None, tx),
        Key::Tab if plain => pick(s, None, tx),
        Key::Escape if plain => close(s, tx.window_key()),
        _ => return false,
    }
    true
}

/// Shows the names in a field's words as chips when the field takes words
/// it was not typed into: words another window wrote, or a draft kept from
/// earlier. The field's caret stays where it stood. The chips are how the
/// words show, not an edit of this window's, so they leave nothing to undo.
pub(crate) fn chips_again(model: &alfonso_core::model::Model, edit: &mut TextEdit) {
    let (anchor, focus) = (edit.anchor, edit.focus);
    put_chips(model, edit);
    edit.set_selection(anchor, focus);
    edit.clear_history();
}

fn put_chips(model: &alfonso_core::model::Model, edit: &mut TextEdit) {
    let text = edit.text.clone();
    for (range, offer) in rules::saved_picks(&text, false, &model.agents) {
        let Some(id) = offer.agent.as_deref() else {
            continue;
        };
        let words = text[range.clone()].to_owned();
        edit.replace_with_pill(range, id, &words);
    }
}

/// Gives the field's mention chips their creatures and colours. Their text
/// still contains the `@`, which is what the message sends and copies.
pub(crate) fn chips(s: &App, edit: &TextEdit, area: TextArea) -> TextArea {
    let points = chip_picture_points(&s.kit);
    let images: std::collections::HashMap<_, _> = edit
        .pills()
        .filter_map(|(_, id)| {
            let agent = s.agent(id)?;
            match s
                .creatures
                .of(agent, s.model.mood(agent), s.model.source, points)
            {
                Drawn::Picture(image) => Some((id.to_string(), image.pixels().clone())),
                _ => None,
            }
        })
        .collect();
    area.pill_colors(s.palette.sheet_3, Some(s.palette.ink))
        .pill_icon(|id| (id == EVERYONE).then_some(&crate::icons::USERS))
        .pill_image(move |id| images.get(id).cloned())
}

fn chip_picture_points(kit: &rune_kit::Kit) -> f32 {
    let style = kit
        .metrics
        .text_area
        .unwrap_or_else(|| rune_kit::TextAreaMetrics::kit(kit))
        .style;
    rune::text::PillMetrics::new(style.size).icon
}

#[cfg(test)]
#[test]
fn mention_chip_picture_has_a_native_size() {
    use crate::palette::{Accent, Theme};
    let (_, kit) = crate::theme::window(&Theme::DEFAULT_LIGHT, Accent::Ink, None).unwrap();
    let points = chip_picture_points(&kit);
    assert!(
        crate::creatures::POINT_SIZES
            .iter()
            .any(|&size| f32::from(size) == points),
        "Rune paints the mention chip at {points} points, which has no native avatar size"
    );
}

/// Paints known names as chips in a sent ask while leaving their text selectable.
pub(crate) fn sent(s: &App, which: impl crate::state::Which, words: &str) -> rune_kit::Markdown {
    use alfonso_core::panes::room;
    use alfonso_core::references::{self, MENTION_PREFIX};
    let person = s
        .picked_room_feed(which)
        .read
        .as_ref()
        .and_then(|read| read.as_ref().ok())
        .and_then(room::person_name);
    let known: Vec<_> = references::find(words, None)
        .into_iter()
        .filter(|reference| reference.kind == references::MENTION)
        .map(|reference| reference.target)
        .filter(|name| room::mention(name, &s.model.agents, person).is_some())
        .collect();
    let (ink, wash, rule) = (s.palette.ink, s.palette.sheet_3, s.palette.rule);
    let names = known.clone();
    rune_kit::Markdown::new(references::linked(words, None))
        .html_as_text(true)
        .link_menu(false)
        .link_style(move |href| {
            let name = href.strip_prefix(MENTION_PREFIX)?;
            let mut span = Span::new(0, 0);
            span.color = Some(ink);
            if names.iter().any(|known| known == name) {
                span = span.bg(wash, 3.);
                span.weight = Some(SEMIBOLD);
            }
            Some((span, rune::LinkPaint::new().color(ink)))
        })
        .link_ring(move |href| {
            let name = href.strip_prefix(MENTION_PREFIX)?;
            known
                .iter()
                .any(|known| known == name)
                .then_some((rule, 1.))
        })
}

fn row_key(index: usize) -> String {
    format!("mention-name-{index}")
}

fn line(words: impl Into<String>, size: f32, weight: f32, colour: Color) -> El {
    text(words.into())
        .font(TextStyle::new(size, weight).lh(size * LINE_HEIGHT))
        .color(colour)
}

/// The list belongs to its box. A real press inside the box still reaches
/// the control it names. Outside it, the press only puts away the list.
fn outside(layer: &mut Vec<El>, [wide, high]: [f32; 2], [x, y, w, h]: [f32; 4]) {
    let x0 = x.clamp(0., wide);
    let x1 = (x + w).clamp(x0, wide);
    let y0 = y.clamp(0., high);
    let y1 = (y + h).clamp(y0, high);
    let regions = [
        [0., 0., wide, y0],
        [0., y0, x0, y1 - y0],
        [x1, y0, wide - x1, y1 - y0],
        [0., y1, wide, high - y1],
    ];
    for (at, [left, top, w, h]) in regions.into_iter().enumerate() {
        layer.push(
            el().key(format!("mention-outside-{at}"))
                .absolute(left, top)
                .size(w, h)
                .role("none")
                // It only puts the list away, so it keeps the arrow, not
                // the hand the window gives whatever takes a press.
                .cursor(rune::Cursor::Default)
                .preserve_focus_on_press(true)
                .press_on_down()
                .on_background_press(|s: &mut App, tx: &mut Tx| close(s, tx.window_key()))
                .on_secondary_press(|s: &mut App, _, tx| close(s, tx.window_key())),
        );
    }
}

/// Mounts the names over the window body, never as a child of the message box.
pub(crate) fn draw(s: &App, which: impl Which, cx: &Cx<App>, layer: &mut Vec<El>) {
    if s.windows.get(which).dialog.is_none()
        && let Some([wide, high]) = cx.layout_size("kit-root")
    {
        draw_in(s, which, cx, [0., 0., wide, high], layer);
    }
}

/// Adds the list inside the dialog's modal surface so the rows take presses.
pub(crate) fn draw_dialog(s: &App, which: impl Which, cx: &Cx<App>, layer: &mut Vec<El>) {
    if let Some(bounds) = cx.layout(crate::dialog::SURFACE) {
        draw_in(s, which, cx, bounds, layer);
    }
}

fn draw_in(
    s: &App,
    which: impl Which,
    cx: &Cx<App>,
    [left_edge, top_edge, wide, high]: [f32; 4],
    layer: &mut Vec<El>,
) {
    let Some((at, mention)) = &s.windows.get(which).composer_mentions.open else {
        return;
    };
    if !at.visible(s, which) {
        return;
    }
    let (Some([x, y, _, _]), Some([box_x, box_y, box_w, box_h])) =
        (cx.caret(&at.key()), cx.layout(&at.box_key()))
    else {
        return;
    };
    let p = &s.palette;
    let width = WIDTH.min((wide - 2. * EDGE).max(0.));
    let left = (x - left_edge - 14.).min(wide - width - EDGE).max(EDGE);
    let bottom = (high - (y - top_edge) + GAP).clamp(EDGE, (high - 52.).max(EDGE));
    let rows_height = ROWS_HEIGHT.min((high - bottom - EDGE - 42.).max(0.));
    outside(
        layer,
        [wide, high],
        [box_x - left_edge, box_y - top_edge, box_w, box_h],
    );
    let names = col()
        .key(ROWS)
        .w_full()
        .max_h(rows_height)
        .min_h(0.)
        .shrink()
        .scroll(ScrollSpec::default())
        .children(mention.rows().into_iter().enumerate().map(|(at, item)| {
            match item {
                // A caption keeps clear of the names above it and of the first
                // name under it, whose reached fill would otherwise touch it.
                Row::Caption(words) => line(words, 10.5, SEMIBOLD, p.ink_3)
                    .px(S10)
                    .pt(if at == 0 { 5. } else { GROUP_ABOVE })
                    .pb(GROUP_BELOW),
                Row::Name(index, offer) => {
                    let detail = offer.detail(&s.model);
                    let spoken = offer.label(&detail);
                    let (matched, _) = mention.highlight(offer);
                    let name = line(
                        &offer.handle,
                        13.,
                        SEMIBOLD,
                        if offer.outside { p.ink_3 } else { p.ink },
                    );
                    let name = if matched.is_empty() {
                        name
                    } else {
                        name.spans(vec![Span::new(0, matched.len()).bg(p.warn.alpha(0.28), 2.)])
                    };
                    let face = offer
                        .agent
                        .as_deref()
                        .and_then(|id| s.agent(id))
                        .map_or_else(
                            || {
                                row()
                                    .size(26., 26.)
                                    .radius(13.)
                                    .fill(p.sheet_2)
                                    .center()
                                    .child(icon(&crate::icons::USERS, 14., p.ink_2))
                            },
                            |agent| avatar(s, agent, 26.),
                        );
                    let reached = index == mention.at;
                    row()
                        .key(row_key(index))
                        .role("listitem")
                        .label(spoken)
                        .focus_selected(reached)
                        .position_in_set(index + 1, mention.offered.len())
                        .preserve_focus_on_press(true)
                        .cursor(Cursor::Pointer)
                        .gap(S10)
                        .px(S10)
                        .py(5.)
                        .radius(8.)
                        .center_y()
                        .fill(if reached {
                            p.sheet_2
                        } else {
                            Color::TRANSPARENT
                        })
                        .child(face)
                        .child(
                            col()
                                .grow(1.)
                                .min_w(0.)
                                .shrink()
                                .child(name.truncate())
                                .children(
                                    (!detail.is_empty())
                                        .then(|| line(detail, 12., REGULAR, p.ink_3).truncate()),
                                ),
                        )
                        .on_press(move |s: &mut App, tx: &mut Tx| pick(s, Some(index), tx))
                }
            }
        }))
        .children(mention.no_name().map(|words| {
            line(words.clone(), 13., REGULAR, p.ink_2)
                .key("mention-none")
                .role("status")
                .label(words)
                .px(S10)
                .py(S8)
        }));
    let foot = row()
        .gap(14.)
        .px(S10)
        .pt(S6)
        .pb(S2)
        .mt(4.)
        .child(
            el().pin(Some(0.), Some(0.), Some(0.), None)
                .h(1.)
                .fill(p.rule),
        )
        .children(mention.hints().iter().map(|&(key, what)| {
            row()
                .gap(S4)
                .min_w(0.)
                .shrink()
                .center_y()
                .child(crate::ui::key_cap(key, p))
                .child(line(what, 11., REGULAR, p.ink_3).truncate())
        }));
    layer.push(crate::ui::floating(
        col()
            .key(LIST)
            .role("list")
            .label(rules::LABEL)
            .pin(Some(left), None, None, Some(bottom))
            .w(width)
            .padding(S6)
            .instant_changes()
            .preserve_focus_on_press(true)
            .child(names)
            .child(foot),
        p,
        12.,
    ));
}
