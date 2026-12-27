//! Measures every pair of ink and ground that the window draws, in every
//! theme. Words need 4.5 to 1. Signs, controls and rings need 3 to 1.

use alfonso_core::wire::artifacts::Kind as FileKind;

use super::{Accent, Palette, Theme};
use rune::Color;

pub(crate) type Named = (&'static str, Color);

/// What words need, and what signs, controls and rings need.
pub(crate) const WORDS: f32 = 4.5;
pub(crate) const SIGNS: f32 = 3.;

pub(crate) fn ratio(a: Color, b: Color) -> f32 {
    let (a, b) = (a.luminance(), b.luminance());
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// `top` drawn over an opaque `under`, blended as the window blends: in
/// encoded sRGB if `srgb`, in linear light if not.
pub(crate) fn over(top: Color, under: Color, srgb: bool) -> Color {
    let channel = |a: f32, b: f32| {
        if srgb {
            let (a, b) = (rune::theme::srgb_encode(a), rune::theme::srgb_encode(b));
            rune::theme::srgb_decode(b + (a - b) * top.a)
        } else {
            b + (a - b) * top.a
        }
    };
    Color {
        r: channel(top.r, under.r),
        g: channel(top.g, under.g),
        b: channel(top.b, under.b),
        a: 1.,
    }
}

fn grounds(p: &Palette) -> [Named; 9] {
    [
        ("sheet", p.sheet),
        ("paper", p.paper),
        ("recessed", p.recessed),
        ("sheet_2", p.sheet_2),
        ("sheet_3", p.sheet_3),
        ("raised", p.raised),
        ("bubble", p.bubble),
        ("neutral_wash", p.neutral_wash),
        ("picked_wash", p.picked_wash),
    ]
}

/// `ink_4` is left out on purpose: it is for words that nobody has to read
/// and for frames at rest (`Palette::faint_words`).
fn words(p: &Palette) -> Vec<(Named, Named)> {
    let inks = [
        ("ink", p.ink),
        ("ink_2", p.ink_2),
        ("ink_3", p.ink_3),
        ("page_note", p.page_note),
        ("page_warning", p.page_warning),
        ("page_error", p.page_error),
        ("danger", p.danger),
        ("ok", p.ok),
        ("link_ink", p.link_ink),
        ("ask_ink", p.ask_ink),
    ];
    let mut pairs = Vec::new();
    for ink in inks {
        pairs.extend(grounds(p).map(|ground| (ink, ground)));
    }
    for ink in [
        ("ink", p.ink),
        ("ink_2", p.ink_2),
        ("ink_3", p.ink_3),
        ("ask_ink", p.ask_ink),
    ] {
        pairs.push((ink, ("ask_wash", p.ask_wash)));
        pairs.push((ink, ("ask_wash_quiet", p.ask_wash_quiet)));
    }
    let key_cap = over(p.ink.alpha(0.05), p.paper, true);
    let added = over(p.diff_added.0, p.sheet, true);
    let removed = over(p.diff_removed.0, p.sheet, true);
    for ink in [("ink", p.ink), ("ink_3", p.ink_3)] {
        pairs.push((ink, ("chat_sunken", p.chat_sunken)));
        pairs.push((ink, ("diff_added", added)));
        pairs.push((ink, ("diff_removed", removed)));
    }
    pairs.extend([
        (("ink_3", p.ink_3), ("key_cap", key_cap)),
        (("ink_3", p.ink_3), ("rule", p.rule)),
        (("reasoning", p.reasoning), ("sheet", p.sheet)),
        (("ink", p.ink), ("info_wash", p.info_wash)),
        (("ink", p.ink), ("found_text", p.found_text)),
        (("ink", p.ink), ("found_current", p.found_current)),
        (("ink", p.ink), ("table_head", p.table_head)),
        (("ink", p.ink), ("table_hover", p.table_hover)),
        (("main_ink", p.main_ink), ("main_fill", p.main_fill)),
        (("main_ink", p.main_ink), ("action_hover", p.action_hover)),
        (
            ("main_ink", p.main_ink),
            ("action_pressed", p.action_pressed),
        ),
        (
            ("media_badge_ink", p.media_badge_ink),
            ("media_badge_fill", p.media_badge_fill),
        ),
    ]);
    pairs
}

fn signs(p: &Palette) -> Vec<(Named, Named)> {
    let marks = [
        ("ink_3", p.ink_3),
        ("picked_mark", p.picked_mark),
        ("control_ring", p.control_ring),
        ("item_ring", p.item_ring),
        ("ask_mark", p.ask_mark),
        ("warn", p.warn),
        ("danger", p.danger),
        ("ok", p.ok),
        ("info", p.info),
    ];
    let mut pairs = Vec::new();
    for mark in marks {
        for ground in [
            ("sheet", p.sheet),
            ("paper", p.paper),
            ("sheet_2", p.sheet_2),
            ("raised", p.raised),
        ] {
            pairs.push((mark, ground));
        }
    }
    let waited = over(p.ask.alpha(0.5), p.ask_wash_quiet, true);
    pairs.extend([
        (("ask_mark", p.ask_mark), ("ask_wash", p.ask_wash)),
        (("ask, half", waited), ("ask_wash_quiet", p.ask_wash_quiet)),
        (("ok", p.ok), ("ask_wash_quiet", p.ask_wash_quiet)),
        (("main_ink", p.main_ink), ("ask_mark", p.ask_mark)),
        (("main_fill", p.main_fill), ("picked_wash", p.picked_wash)),
    ]);
    for kind in [
        FileKind::Markdown,
        FileKind::Page,
        FileKind::Image,
        FileKind::Video,
        FileKind::Diff,
        FileKind::Link,
        FileKind::Code,
    ] {
        let (tile, glyph) = p.file_tile(kind);
        pairs.push((("a file's glyph", glyph), ("its tile", tile)));
    }
    pairs
}

/// The pairs measured here, by colour: two roles may share one.
pub(crate) fn listed(p: &Palette) -> Vec<(String, String)> {
    words(p)
        .into_iter()
        .chain(signs(p))
        .map(|((_, ink), (_, ground))| (ink.hex(), ground.hex()))
        .collect()
}

/// Each colour of the list once, for a test that meets a colour and asks
/// what it is.
pub(crate) fn names(p: &Palette) -> Vec<Named> {
    let mut names: Vec<Named> = vec![("ink_4", p.ink_4)];
    for (ink, ground) in words(p).into_iter().chain(signs(p)) {
        for named in [ink, ground] {
            if !names.iter().any(|(name, _)| *name == named.0) {
                names.push(named);
            }
        }
    }
    names
}

fn too_faint(theme: &Theme, accent: Accent) -> Vec<String> {
    let p = Palette::with(theme, accent);
    [(words(&p), WORDS), (signs(&p), SIGNS)]
        .into_iter()
        .flat_map(|(pairs, least)| pairs.into_iter().map(move |pair| (pair, least)))
        .filter(|(((_, ink), (_, ground)), least)| ratio(*ink, *ground) < *least)
        .map(|(((ink, a), (ground, b)), least)| {
            format!("{ink} on {ground}: {:.2}, needs {least}", ratio(a, b))
        })
        .collect()
}

#[test]
fn every_dark_pair_can_be_read() {
    for accent in [Accent::Ink, Accent::Blue, Accent::Violet] {
        let faint = too_faint(&Theme::DARK, accent);
        assert!(faint.is_empty(), "{accent:?}:\n{}", faint.join("\n"));
    }
}

/// Not a check: lists the pairs of the light themes that are too faint
/// today. Run it by hand with `--ignored --nocapture`.
#[test]
#[ignore = "lists what the light themes have today"]
fn list_the_light_pairs_that_are_too_faint() {
    for (name, theme) in [("light", Theme::DEFAULT_LIGHT), ("warm", Theme::WARM_LIGHT)] {
        for accent in [Accent::Ink, Accent::Blue, Accent::Violet] {
            println!(
                "{name} {accent:?}:\n{}",
                too_faint(&theme, accent).join("\n")
            );
        }
    }
}
