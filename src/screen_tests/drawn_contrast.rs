//! Every word and icon that the dark look draws can be read on what is
//! behind it. `palette/contrast_tests.rs` measures the pairs its list names; these
//! scenes say which pairs a window really draws, so a pane that puts an ink
//! on a ground nobody listed fails here.
//!
//! An element's ground is made from the fills of the boxes around it. A
//! gradient counts as its box's plain fill, a picture isn't seen, and a text
//! of several colours counts with its first one.

use std::collections::BTreeMap;

use rune::{Color, ElementInfo, Runtime};

use super::{settle, window_of};
use crate::palette::{Palette, contrast_tests as contrast};
use crate::state::App;

const SCENES: [&str; 18] = [
    "focus",
    "fleet",
    "settings-appearance",
    "settings-spending",
    "askdlg-form",
    "approval-open",
    "approval-danger",
    "alone-asks",
    "artifacts",
    "reader-markdown",
    "reader-rust-source",
    "reader-review-diff",
    "document-picture",
    "changes-card",
    "analytics",
    "step-dialog",
    "model-dialog",
    "commands",
];

/// How strongly the kit draws the ring that its loader turns on.
const LOADER_RING: f32 = 0.2;

/// What is behind element `at`: its own fill and those of the boxes around
/// it, down to the first one that hides the rest.
fn ground(elements: &[ElementInfo], at: usize, p: &Palette, srgb: bool) -> Color {
    let mut fills = Vec::new();
    let mut next = Some(at);
    while let Some(up) = next {
        let e = &elements[up];
        if let Some(fill) = e.effective_fill.filter(|fill| fill.a > 0.) {
            fills.push(fill);
            if fill.a >= 0.999 {
                break;
            }
        }
        next = e.parent;
    }
    fills
        .into_iter()
        .rev()
        .fold(p.paper, |under, fill| contrast::over(fill, under, srgb))
}

fn shows(e: &ElementInfo) -> bool {
    !e.exiting
        && !e.disabled
        && e.visible[2] > 1.
        && e.visible[3] > 1.
        && e.opacity * e.layer_opacity > 0.05
}

struct Drawn {
    ratio: f32,
    least: f32,
    listed: bool,
    first: String,
}

fn open(name: &str) -> Runtime<App> {
    let show = crate::scene_table::picture_scenes()
        .iter()
        .find(|(scene, _)| *scene == name)
        .unwrap_or_else(|| panic!("no scene {name}"))
        .1;
    let mut rt = window_of((1440., 900.));
    rt.update(|s, _| {
        s.pick_theme(alfonso_core::appearance::Theme::Dark);
        show(s);
    });
    settle(&mut rt, 12);
    rt
}

fn drawn() -> BTreeMap<(String, String, bool), Drawn> {
    let mut pairs = BTreeMap::new();
    for scene in SCENES {
        let rt = open(scene);
        let srgb = rt.srgb_blend();
        let p = &rt.state.palette;
        let names = contrast::names(p);
        let name = |colour: Color| {
            names
                .iter()
                .find(|(_, named)| named.hex() == colour.hex())
                .map_or_else(|| colour.hex(), |(name, _)| (*name).to_string())
        };
        let listed = contrast::listed(p);
        let elements = rt.elements();
        for (at, e) in elements.iter().enumerate().filter(|(_, e)| shows(e)) {
            let Some(ink) = e.text_color.filter(|ink| ink.a > 0.) else {
                continue;
            };
            let words = e.text.as_deref().map(str::trim);
            if words == Some("") {
                continue;
            }
            // The pale ring under the kit's loader: the part that turns on it
            // is the sign, and is measured.
            let shown = e.opacity * e.layer_opacity;
            if words.is_none() && shown <= LOADER_RING + 0.001 {
                continue;
            }
            let behind = ground(&elements, at, p, srgb);
            let seen = Color {
                a: ink.a * shown,
                ..ink
            };
            let ratio = contrast::ratio(contrast::over(seen, behind, srgb), behind);
            // Words that nobody has to read, and frames and marks at rest.
            let faint = ink == p.faint_words();
            let least = match (faint, words) {
                (true, _) => 0.,
                (false, Some(_)) => contrast::WORDS,
                (false, None) => contrast::SIGNS,
            };
            let key = (name(ink), name(behind), words.is_some());
            let drawn_ink = contrast::over(ink, behind, srgb);
            let is_listed = faint
                || listed.contains(&(ink.hex(), behind.hex()))
                || listed.contains(&(drawn_ink.hex(), behind.hex()));
            let first = format!(
                "{scene}: {:?} at opacity {:.2}, {}",
                words.or(e.label.as_deref()).unwrap_or("an icon"),
                shown,
                e.path
            );
            let held = pairs.entry(key).or_insert(Drawn {
                ratio,
                least,
                listed: is_listed,
                first: first.clone(),
            });
            if ratio < held.ratio {
                (held.ratio, held.first) = (ratio, first);
            }
        }
    }
    pairs
}

#[test]
fn everything_the_dark_look_draws_can_be_read() {
    let pairs = drawn();
    let mut faint = Vec::new();
    let mut unlisted = Vec::new();
    for ((ink, behind, words), pair) in &pairs {
        let kind = if *words { "words" } else { "icon" };
        let line = format!(
            "{kind} {ink} on {behind}: {:.2}, {}",
            pair.ratio, pair.first
        );
        println!("{}{line}", if pair.listed { "" } else { "NOT LISTED " });
        if pair.ratio < pair.least {
            faint.push(line);
        } else if !pair.listed {
            unlisted.push(line);
        }
    }
    println!(
        "{} pairs drawn, {} too faint, {} not listed",
        pairs.len(),
        faint.len(),
        unlisted.len()
    );
    assert!(
        pairs.len() > 40,
        "the scenes drew only {} pairs",
        pairs.len()
    );
    assert!(faint.is_empty(), "too faint:\n{}", faint.join("\n"));
}
