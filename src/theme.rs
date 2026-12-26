//! Rune's kit in this app's colours. The kit's parts (its tab strip, sidebar,
//! buttons, fields, Markdown, scroll bars) each draw with the tokens of a
//! [`Kit`]. This maps those tokens to the window's palette so kit controls
//! and custom elements share the same colours.

use rune_kit::{CheckboxColors, Kit, PaletteFocus, PaletteSeed, SegmentedMetrics, SwitchLook};

use crate::palette::{Accent, Palette, Theme};

/// Construct the palette and kit together, leaving the existing pair alone
/// if the colour roles haven't changed.
pub fn window(theme: &Theme, accent: Accent, previous: Option<&Palette>) -> Option<(Palette, Kit)> {
    let palette = Palette::with(theme, accent);
    (previous != Some(&palette)).then(|| (palette, kit(theme, &palette)))
}

fn kit(theme: &Theme, p: &Palette) -> Kit {
    #[cfg(test)]
    BUILDS.set(BUILDS.get() + 1);
    let mut kit = Kit::from_palette_focus(
        PaletteSeed {
            bg: theme.background.color(),
            fg: theme.foreground.color(),
            accent: p.picked_mark,
        },
        if p.accent == Accent::Ink && theme.mark.is_none() {
            PaletteFocus::Ink
        } else {
            PaletteFocus::Custom(p.item_ring)
        },
    );
    // Keep the opacity of selected text and code highlights, and the
    // existing shadows and outlines of the kit parts already in use.
    let prior = Kit::neutral(theme.dark);
    kit.blend_over = None;
    kit.ring = None;
    kit.elevation = prior.elevation;
    // A checkbox's look also sets its box's size, corners and border width.
    // The accent below replaces its three checked colours and keeps the
    // kit's box; its unchecked colours stay unset, so they still come from
    // the kit's final colours when it is drawn. Taken here because the
    // kit's colours are borrowed to be changed from the next line on.
    let checkbox = CheckboxColors::kit(&kit);
    let c = &mut kit.c;
    // Grounds: the window, then a pane's sheet, then fills set into it.
    c.bg_deep = p.paper;
    c.page = p.sheet;
    c.bg_base = p.sheet;
    c.layer_02 = p.sheet_2;
    c.layer_03 = p.sheet_3;
    c.layer_04 = p.sheet_3;
    c.surface_base = p.sheet;
    c.surface_weak = p.sheet_2;
    c.surface_hover = p.sheet_2;
    c.surface_raised = p.sheet;
    c.surface_raised_base = p.sheet;
    c.surface_raised_hover = p.sheet_2;
    c.surface_float = p.sheet;
    // The product lights a control under the pointer, on the window's ground
    // and on a sheet alike, rather than darkening it.
    c.hover = p.sheet_2;
    c.pressed = p.sheet_3;
    // Text and icons, strongest to faintest.
    c.text_base = p.ink;
    c.text_strong = p.ink;
    c.text_muted = p.ink_2;
    c.text_weak = p.ink_3;
    c.text_faint = p.ink_3;
    c.icon_base = p.ink_2;
    c.icon_muted = p.ink_3;
    c.icon_faint = p.ink_4;
    c.icon_weaker = p.ink_4;
    // Hairlines.
    c.border_muted = p.rule;
    c.border_weak = p.rule;
    c.border_base = p.rule_2;
    c.border_hover = p.rule_2;
    c.border_strong = p.ground_rule;
    // Inline fields, task lists and submit buttons already use these neutral
    // colours. Keep their contrast when the surrounding controls change.
    c.surface_disabled = prior.c.surface_disabled;
    c.border_disabled = prior.c.border_disabled;
    c.border_active = prior.c.border_active;
    c.std_border = prior.c.std_border;
    c.std_icon = prior.c.std_icon;
    c.std_text = prior.c.std_text;
    // Code blocks blend this colour into variable names.
    c.text_contrast = prior.c.text_contrast;
    c.submit_fg = prior.c.submit_fg;
    c.submit_icon = prior.c.submit_icon;
    c.submit_hover = prior.c.submit_hover;
    if p.accent != Accent::Ink {
        c.bg_icon_button_contrast = p.main_fill;
        c.submit_fg = p.main_ink;
        c.submit_icon = p.main_ink;
        kit.metrics.checkbox = Some(CheckboxColors {
            fill: p.picked_wash,
            border: p.picked_rule,
            mark: p.picked_mark,
            ..checkbox
        });
    }
    c.warning.bg = prior.c.warning.bg;
    c.warning.border = prior.c.warning.border;
    c.success.bg = prior.c.success.bg;
    c.success.border = prior.c.success.border;
    c.danger.bg = prior.c.danger.bg;
    c.danger.border = prior.c.danger.border;
    c.info.bg = prior.c.info.bg;
    c.info.border = prior.c.info.border;
    // The kit also uses this token for text selection, which stays neutral.
    // Formatted links take their colour from the app's Markdown style.
    c.text_accent = p.ink;
    c.icon_accent = p.picked_mark;
    // A sheet-coloured knob stays light against the ink track in light mode
    // and dark against it when the palette reverses.
    c.knob = p.sheet;
    c.knob_on = c.knob;
    c.danger.fg = p.danger;
    c.warning.fg = p.warn;
    c.success.fg = p.ok;
    // The window sets the default family. Regular controls already use 13
    // points; subtle badges use the 12-point style. The 11-point style is
    // left as it is, because the window frame drawn from the kit
    // (`Frame::Kit`, in `shell_kit`) sets its rail's labels and counts in it.
    kit.ty.text_small_medium = kit.ty.text_xsmall_medium.lh(16.);
    kit.metrics.switch_look = Some(SwitchLook::flat(&kit));
    // A choice in a pane's 32-point header: 24 points leave it room above
    // and below, and the picked segment sits in a 2-point groove with
    // corners that follow the track's, not flush against its edge. The
    // same 2 points stand between segments: with none, a segment lit under
    // the pointer touched the picked one and painted over its edge.
    kit.metrics.segmented = Some(SegmentedMetrics {
        height: 24.,
        padding_x: 10.,
        radius: 7.,
        inset: 2.,
        gap: 2.,
    });
    kit
}

#[cfg(test)]
thread_local! {
    static BUILDS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{palette::Srgb, screen_tests::window};

    #[test]
    fn the_on_switch_knob_has_at_least_three_to_one_contrast_with_its_track() {
        let rt = window();
        let c = &rt.state.kit.c;
        assert_eq!(c.knob_on, c.knob);
        let (knob, track) = (c.knob_on.luminance(), c.bg_accent.luminance());
        let contrast = (knob.max(track) + 0.05) / (knob.min(track) + 0.05);
        assert!(
            contrast >= 3.,
            "on switch knob/track contrast is {contrast:.2}:1"
        );
    }

    #[test]
    fn window_builds_its_kit_once_and_rebuilds_only_when_the_palette_changes() {
        let before = BUILDS.get();
        let mut rt = window();
        assert_eq!(BUILDS.get(), before + 1);
        for _ in 0..2 {
            rt.invalidate();
            rt.frame(0.);
        }
        let theme = Theme::DEFAULT_LIGHT;
        assert!(super::window(&theme, Accent::Ink, Some(&rt.state.palette)).is_none());
        assert_eq!(BUILDS.get(), before + 1);
        assert_eq!(rt.state.kit.c.border_focus, theme.foreground.color());
        assert_eq!(rt.state.kit.c.bg_accent, rt.state.palette.ink);

        let theme = Theme {
            foreground: Srgb::rgb(0x202020),
            ..theme
        };
        rt.update(|s, _| {
            let (palette, kit) = super::window(&theme, Accent::Ink, Some(&s.palette)).unwrap();
            *s.palette = palette;
            *s.kit = kit;
        });
        rt.frame(0.);
        assert_eq!(rt.state.kit.c.border_focus, theme.foreground.color());
        assert!(super::window(&theme, Accent::Ink, Some(&rt.state.palette)).is_none());
        assert_eq!(BUILDS.get(), before + 2);
    }
}
