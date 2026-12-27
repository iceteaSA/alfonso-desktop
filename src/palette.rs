//! Derives the window's colour roles from theme tokens in gamma-encoded
//! sRGB ([`Srgb`]), then converts them to Rune's linear-light [`Color`].

use rune::Color;

pub use alfonso_core::appearance::Accent;
use alfonso_core::model::Agent;

mod kinds;
pub(crate) use kinds::{PartColours, step_json, syntax_theme};

#[cfg(test)]
pub(crate) mod contrast_tests;
#[cfg(test)]
pub(crate) mod fence;

/// A colour in gamma-encoded sRGB, each channel from 0 to 1, opaque.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Srgb {
    pub r: f32,
    pub g: f32,
    pub b: f32,
}

impl Srgb {
    /// A colour from `0xrrggbb`.
    pub const fn rgb(hex: u32) -> Srgb {
        Srgb {
            r: ((hex >> 16) & 0xff) as f32 / 255.,
            g: ((hex >> 8) & 0xff) as f32 / 255.,
            b: (hex & 0xff) as f32 / 255.,
        }
    }

    /// A colour from a `#rrggbb` string, or `fallback` if it doesn't parse.
    pub fn parse(text: &str, fallback: Srgb) -> Srgb {
        let digits = text.strip_prefix('#').unwrap_or(text);
        match u32::from_str_radix(digits, 16) {
            Ok(rgb) if digits.len() == 6 => Srgb::rgb(rgb),
            _ => fallback,
        }
    }

    /// The opaque colour as Rune draws it.
    pub fn color(self) -> Color {
        Color {
            r: rune::theme::srgb_decode(self.r),
            g: rune::theme::srgb_decode(self.g),
            b: rune::theme::srgb_decode(self.b),
            a: 1.,
        }
    }

    /// Hue (0 to 1), saturation and lightness.
    fn hsl(self) -> (f32, f32, f32) {
        let (top, low) = (
            self.r.max(self.g).max(self.b),
            self.r.min(self.g).min(self.b),
        );
        let l = (top + low) / 2.;
        let delta = top - low;
        if delta == 0. {
            return (0., 0., l);
        }
        let s = delta / (1. - (2. * l - 1.).abs());
        let h = if top == self.r {
            ((self.g - self.b) / delta).rem_euclid(6.)
        } else if top == self.g {
            (self.b - self.r) / delta + 2.
        } else {
            (self.r - self.g) / delta + 4.
        };
        (h / 6., s, l)
    }

    fn from_hsl(h: f32, s: f32, l: f32) -> Srgb {
        let c = (1. - (2. * l - 1.).abs()) * s;
        let h6 = h.rem_euclid(1.) * 6.;
        let x = c * (1. - (h6 % 2. - 1.).abs());
        let (r, g, b) = match h6 as u32 {
            0 => (c, x, 0.),
            1 => (x, c, 0.),
            2 => (0., c, x),
            3 => (0., x, c),
            4 => (x, 0., c),
            _ => (c, 0., x),
        };
        let m = l - c / 2.;
        Srgb {
            r: r + m,
            g: g + m,
            b: b + m,
        }
    }

    /// The relative luminance, as WCAG measures it.
    fn luminance(self) -> f32 {
        let linear = |v: f32| {
            if v <= 0.039_28 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(self.r) + 0.7152 * linear(self.g) + 0.0722 * linear(self.b)
    }
}

/// How far toward the sheet an Alfonso pane's fade starts: halfway.
const PANE_FADE_START: f32 = 0.5;

/// `a` moved toward `b` by `t`, 0 being `a` and 1 being `b`.
pub fn mix(a: Srgb, b: Srgb, t: f32) -> Srgb {
    let lerp = |x: f32, y: f32| x + (y - x) * t;
    Srgb {
        r: lerp(a.r, b.r),
        g: lerp(a.g, b.g),
        b: lerp(a.b, b.b),
    }
}

/// The WCAG contrast ratio between two colours.
fn contrast(a: Srgb, b: Srgb) -> f32 {
    let (a, b) = (a.luminance(), b.luminance());
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// `colour` made darker on a light `ground` or lighter on a dark one, keeping
/// its hue, until text in it reads at `ratio` or its lightness reaches its
/// limit.
pub(crate) fn readable(colour: Srgb, ground: Srgb, ratio: f32) -> Srgb {
    let darker = ground.luminance() > 0.18;
    let (h, s, mut l) = colour.hsl();
    let mut colour = colour;
    while contrast(colour, ground) < ratio && (if darker { l > 0. } else { l < 1. }) {
        l = if darker {
            (l - 0.01).max(0.)
        } else {
            (l + 0.01).min(1.)
        };
        colour = Srgb::from_hsl(h, s, l);
    }
    colour
}

/// Theme tokens from which the window's colour roles are derived.
#[derive(Clone, Copy, Debug)]
pub struct Theme {
    pub dark: bool,
    pub foreground: Srgb,
    pub background: Srgb,
    pub popover: Srgb,
    pub muted: Srgb,
    pub muted_foreground: Srgb,
    /// The header row of a table.
    pub table_head: Srgb,
    /// A table's row under the pointer.
    pub table_hover: Srgb,
    pub secondary: Srgb,
    pub border: Srgb,
    pub primary: Srgb,
    pub ring: Srgb,
    pub blue: Srgb,
    pub cyan: Srgb,
    pub magenta: Srgb,
    pub yellow: Srgb,
    pub red: Srgb,
    pub green: Srgb,
    pub light_hues: Hues,
    pub danger: Srgb,
    pub success: Srgb,
    /// The sheet that dims the window behind a dialog.
    pub overlay: Color,
    /// What is picked, the main button and the keyboard ring while Ink is
    /// the accent; none means the ink itself.
    pub mark: Option<Srgb>,
    /// A link's words while Ink is the accent; none means the ink itself.
    pub link: Option<Srgb>,
}

impl Theme {
    pub fn from_choice(choice: alfonso_core::appearance::Theme) -> Self {
        match choice {
            alfonso_core::appearance::Theme::Light => Self::DEFAULT_LIGHT,
            alfonso_core::appearance::Theme::Warm => Self::WARM_LIGHT,
            alfonso_core::appearance::Theme::Dark => Self::DARK,
        }
    }

    /// The default light theme uses `#fcfcfc` instead of pure white to reduce glare.
    pub const DEFAULT_LIGHT: Theme = Theme {
        dark: false,
        foreground: Srgb::rgb(0x0a0a0a),
        background: Srgb::rgb(0xfcfcfc),
        popover: Srgb::rgb(0xfcfcfc),
        muted: Srgb::rgb(0xf5f5f5),
        muted_foreground: Srgb::rgb(0x737373),
        table_head: Srgb::rgb(0xfafafa),
        table_hover: Srgb::rgb(0xf5f5f5),
        secondary: Srgb::rgb(0xe5e5e5),
        border: Srgb::rgb(0xe5e5e5),
        primary: Srgb::rgb(0x171717),
        ring: Srgb::rgb(0xa3a3a3),
        blue: Srgb::rgb(0x2563eb),
        cyan: Srgb::rgb(0x0891b2),
        magenta: Srgb::rgb(0x9333ea),
        yellow: Srgb::rgb(0xca8a04),
        // The base colours are the 600 swatches on light sheets
        // and the 400 swatches on dark sheets, not danger or success.
        red: Srgb::rgb(0xdc2626),
        green: Srgb::rgb(0x16a34a),
        light_hues: Hues {
            blue: Srgb::rgb(0x60a5fa),
            red: Srgb::rgb(0xf87171),
            magenta: Srgb::rgb(0xc084fc),
            yellow: Srgb::rgb(0xfacc15),
            green: Srgb::rgb(0x4ade80),
            cyan: Srgb::rgb(0x22d3ee),
        },
        danger: Srgb::rgb(0xef4444),
        success: Srgb::rgb(0x22c55e),
        overlay: Color {
            r: 0.,
            g: 0.,
            b: 0.,
            a: 0.05,
        },
        mark: None,
        link: None,
    };

    pub const WARM_LIGHT: Theme = Theme {
        foreground: Srgb::rgb(0x1c1b19),
        background: Srgb::rgb(0xf7f4ee),
        popover: Srgb::rgb(0xffffff),
        muted: Srgb::rgb(0xf2eee7),
        muted_foreground: Srgb::rgb(0x6b665f),
        table_head: Srgb::rgb(0xfaf8f4),
        table_hover: Srgb::rgb(0xf2eee7),
        secondary: Srgb::rgb(0xede9e1),
        border: Srgb::rgb(0xe7e3db),
        primary: Srgb::rgb(0x1c1b19),
        ring: Srgb::rgb(0xa19c94),
        ..Theme::DEFAULT_LIGHT
    };

    /// Matte blue-grey surfaces over a near-black ground, with one pale
    /// blue for what is picked. Amber, red and green are for signs only.
    pub const DARK: Theme = Theme {
        dark: true,
        foreground: Srgb::rgb(0xe8eef4),
        background: Srgb::rgb(0x0c0e12),
        popover: Srgb::rgb(0x15181d),
        muted: Srgb::rgb(0x232931),
        muted_foreground: Srgb::rgb(0x96a3b1),
        table_head: Srgb::rgb(0x232931),
        table_hover: Srgb::rgb(0x232931),
        secondary: Srgb::rgb(0x2f3640),
        border: Srgb::rgb(0x353c47),
        primary: Srgb::rgb(0xcfebff),
        ring: Srgb::rgb(0xcfebff),
        blue: Srgb::rgb(0x86b9d9),
        cyan: Srgb::rgb(0xa9ebff),
        magenta: Srgb::rgb(0xbfb8d9),
        yellow: Srgb::rgb(0xffc777),
        red: Srgb::rgb(0xff8a8a),
        green: Srgb::rgb(0x9ed58e),
        light_hues: Hues {
            blue: Srgb::rgb(0x86b9d9),
            red: Srgb::rgb(0xff8a8a),
            magenta: Srgb::rgb(0xbfb8d9),
            yellow: Srgb::rgb(0xffc777),
            green: Srgb::rgb(0x9ed58e),
            cyan: Srgb::rgb(0xa9ebff),
        },
        danger: Srgb::rgb(0xff8a8a),
        success: Srgb::rgb(0x9ed58e),
        overlay: Color {
            r: 0.,
            g: 0.,
            b: 0.,
            a: 0.35,
        },
        mark: Some(Srgb::rgb(0xcfebff)),
        link: Some(Srgb::rgb(0xa9ebff)),
    };
}

/// How far apart in lightness the window's ground and the panes' sheets must
/// be for the panes to stand out.
const APART: f32 = 0.02;

fn accent_hue(accent: Accent) -> Option<Srgb> {
    match accent {
        Accent::Ink => None,
        Accent::Blue => Some(Srgb::rgb(0x2563eb)),
        Accent::Violet => Some(Srgb::rgb(0x7c3aed)),
    }
}

/// The colour roles. Each is kept both as Rune draws it and, for the ones
/// other colours are mixed from, in encoded sRGB.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    /// Which accent supplied the coloured roles.
    pub accent: Accent,
    /// The window's ground.
    pub paper: Color,
    /// A pane's surface.
    pub sheet: Color,
    /// A plain popover's surface, before separating the pane and window grounds.
    pub popover: Color,
    /// The surface of a panel that floats over panes: a menu, a date picker,
    /// a title-bar panel. A step brighter than a pane's sheet, so the panel
    /// reads as lying above the sheet it covers and not as part of it.
    pub raised: Color,
    /// A surface set into a pane, and the fill under the pointer.
    pub sheet_2: Color,
    /// The page of a pane whose cards stand on it: a little under a sheet, so
    /// that the cards rise from it.
    pub recessed: Color,
    /// The quietest fill: chips and counts.
    pub sheet_3: Color,
    /// The header row of a table in formatted text.
    pub table_head: Color,
    /// A row of such a table while the pointer is over it.
    pub table_hover: Color,
    /// A message from the person in a chat.
    pub bubble: Color,
    /// Text, strongest to faintest. `ink_3` is the faintest that can be read.
    pub ink: Color,
    pub ink_2: Color,
    pub ink_3: Color,
    /// Icons, dots, frames and bars, never words: its contrast with the page
    /// is 1.6 to 1, and small words need 4.5 to be read. The few words that
    /// may be so faint take `faint_words`.
    pub ink_4: Color,
    /// Text that stays readable on the page and on selected rows. A
    /// warning's words take `page_warning` everywhere; `warn` is for its
    /// icons, dots, bars and washes.
    pub page_note: Color,
    pub page_warning: Color,
    pub page_error: Color,
    /// The model's reasoning, quieter than the reply it leads to.
    pub reasoning: Color,
    /// Hairlines, lighter and stronger.
    pub rule: Color,
    pub rule_2: Color,
    /// The fill of the main button on a form, dialog or card.
    pub main_fill: Color,
    pub(crate) action_hover: Color,
    pub(crate) action_pressed: Color,
    pub(crate) action_rule: Color,
    /// The words and glyphs reversed out of the main button's fill.
    pub main_ink: Color,
    /// The main fill in the window's connection notice.
    pub(crate) notice_main_fill: Color,
    /// The keyboard ring around a control.
    pub control_ring: Color,
    /// The ring around the item the arrow keys reached or a field being typed in.
    /// With Ink, drawn items keep the app's ink and kit fields keep the theme foreground.
    pub item_ring: Color,
    /// A hairline drawn on the window's ground rather than on a sheet.
    pub ground_rule: Color,
    /// The edge of a pane: a sheet's rim where it meets the window's ground,
    /// a little darker than that ground.
    pub pane_rule: Color,
    /// A picked radio, checkbox, switch track or slider mark.
    pub picked_mark: Color,
    /// The wash behind a picked option.
    pub picked_wash: Color,
    /// The outline of the card, row or step that is picked or that the
    /// keyboard has reached.
    pub picked_rule: Color,
    /// The picked edge on chips and cards that use a strong outline.
    pub picked_rule_strong: Color,
    /// The picked edge on chips that use a faint outline.
    pub picked_rule_soft: Color,
    /// The edge showing an applied filter; Ink keeps the chip's resting hairline.
    pub active_filter_rule: Color,
    /// The words of a link.
    pub link_ink: Color,
    /// A neutral highlight for a reached list row or a status badge.
    pub neutral_wash: Color,
    /// A quiet neutral outline for transient controls, not a picked edge.
    pub neutral_rule: Color,
    pub text_selection: Color,
    /// The ground behind text found in a document.
    pub found_text: Color,
    /// The stronger ground behind the current match in a document.
    pub found_current: Color,
    /// What waits on the person: an ask, an approval, "on you" on a board.
    /// One amber family, and never the accent: it keeps its colour whatever
    /// accent is chosen. The quiet pair is the ground and outline of an
    /// ask's card in a chat once the ask is over.
    pub ask: Color,
    pub ask_ink: Color,
    /// A picked radio or checkbox and the "Recommended" word on an ask's
    /// choices: the family's strongest orange, brighter than `ask_ink`,
    /// which stays the colour of small text.
    pub ask_mark: Color,
    pub ask_wash: Color,
    pub ask_rule: Color,
    pub ask_wash_quiet: Color,
    pub ask_rule_quiet: Color,
    /// A marked event, such as context being reduced or a new reply arriving.
    pub info: Color,
    pub info_wash: Color,
    pub info_rule: Color,
    /// A bar or square with nothing to say yet.
    pub idle: Color,
    pub danger: Color,
    pub ok: Color,
    pub warn: Color,
    /// Quota bars for a limit with room left, running tight, or used up.
    pub bar_ok: Color,
    pub bar_part: Color,
    pub bar_bad: Color,
    /// What dims the window behind an open dialog.
    pub overlay: Color,
    /// The faint edge of a control at rest.
    pub control_rule: Color,
    /// What a raised card, knob or dialog casts, at the alpha of its place:
    /// the ink on light sheets, black on dark ones, where ink would glow.
    pub shadow: Color,
    /// The ring that marks the edge of a floating panel: stronger on dark,
    /// where the panel's shadow can't be seen.
    pub floating_ring: Color,
    pub attachment_shadow: Color,
    /// The play mark and running time stay legible on any video frame.
    pub media_badge_fill: Color,
    pub media_badge_ink: Color,
    /// Text reversed out of a filled label.
    pub pane_letter_ink: Color,
    /// Logos may use transparent pixels and assume a white surface even in dark mode.
    pub package_logo_ground: Color,
    pub room_named_ink: Color,
    /// The ground behind a group of steps in the run chart.
    pub run_group: Color,
    pub chat_sunken: Color,
    pub chat_hover: Color,
    pub chat_seal: Color,
    pub context_hatch: Color,
    /// The frosted glass of the round button that jumps to a conversation's
    /// newest message. White in the light themes, so the blurred
    /// conversation behind it reads as frosted rather than tinted; in a
    /// dark one white would be the brightest thing in the window, so the
    /// glass takes the quietest fill.
    pub newest_round_glass: Color,
    /// The Analytics link keeps its original blue when Ink is chosen.
    pub analytics_more: Color,
    /// Line fill and changed-word mark, from the same ink.
    pub diff_removed: (Color, Color),
    pub diff_added: (Color, Color),
    /// Colours for distinguishing kinds, such as file tiles.
    pub hues: Hues,
    /// The roles other colours are mixed from, in encoded sRGB.
    pub raw: Raw,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hues {
    pub blue: Srgb,
    pub red: Srgb,
    pub magenta: Srgb,
    pub yellow: Srgb,
    pub green: Srgb,
    pub cyan: Srgb,
}

/// The see-through brain's own colours ([`Palette::brain`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BrainTints {
    /// The outer brain's glass where it faces the viewer.
    pub glass: Color,
    /// The outer brain's glass at its edges, where it is seen edge on.
    pub glass_edge: Color,
    /// The outer brain's folds.
    pub fold: Color,
    /// The parts inside the brain, where they face the viewer.
    pub deep_glass: Color,
    /// The parts inside the brain, at their edges.
    pub deep_edge: Color,
    /// The dots of the net drawn over the brain, and the cells.
    pub dot: Color,
    /// The lines of that net, and the fibres of the nerves.
    pub strand: Color,
    /// The soft shadow the brain floats over.
    pub floor_shadow: Color,
}

/// The colours of the card that stands beside System Settings
/// ([`PermissionCard::colours`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PermissionCard {
    pub(crate) sheet: Color,
    pub(crate) edge: Color,
    pub(crate) ink: Color,
    /// The last line, quieter than the others.
    pub(crate) ink_2: Color,
    /// The words that start a line, the program's grip and the keyboard ring.
    pub(crate) accent: Color,
    /// The program's tile and its edge.
    pub(crate) tile: Color,
    pub(crate) tile_edge: Color,
    /// The disc of the × and the cross on it.
    pub(crate) close: Color,
    pub(crate) close_mark: Color,
}

impl PermissionCard {
    /// The same in every theme and with every accent: the card floats over
    /// another program's window, not over the app's own, and is always light.
    pub(crate) fn colours() -> Self {
        let rgb = |hex| Srgb::rgb(hex).color();
        Self {
            sheet: rgb(0xffffff),
            edge: rgb(0xcdd2d4),
            ink: rgb(0x1d2427),
            ink_2: rgb(0x465053),
            accent: rgb(0x0e655e),
            tile: rgb(0xe8f6f2),
            tile_edge: rgb(0xb5dad2),
            close: rgb(0x808080),
            close_mark: rgb(0xffffff),
        }
    }
}

/// The roles that tints are mixed from ([`Palette::raw`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Raw {
    pub paper: Srgb,
    pub sheet: Srgb,
    pub sheet_2: Srgb,
    pub ink: Srgb,
    pub ink_2: Srgb,
    pub ink_3: Srgb,
    pub rule: Srgb,
}

impl Palette {
    /// A rail control keeps this fill while its panel is open.
    pub(crate) fn rail_pressed(&self) -> Color {
        mix(self.raw.paper, self.raw.ink, 0.09).color()
    }

    /// `ink`, the colour of an icon, a dot or a wash, for the words beside
    /// it. The yellow of a warning's mark is too light to read as text.
    pub(crate) fn in_words(&self, ink: Color) -> Color {
        if ink == self.warn {
            self.page_warning
        } else {
            ink
        }
    }

    /// For words that nobody has to read: the name of something that can't be
    /// picked or pressed now, the number of a line of code, and the dot, dash
    /// or arrow between words. Why something can't be picked, when it was and
    /// how many there are take `ink_3`.
    pub(crate) fn faint_words(&self) -> Color {
        self.ink_4
    }

    /// Failure text for a write that can be tried again is a warning, not a final error.
    pub fn write_failure(&self, reason: &str) -> Color {
        if alfonso_core::wire::busy_write(reason) {
            self.page_warning
        } else {
            self.danger
        }
    }

    fn sheet_is_dark(&self) -> bool {
        let Srgb { r, g, b } = self.raw.sheet;
        (r.max(g).max(b) + r.min(g).min(b)) / 2. < 0.5
    }

    /// The accent read from a creature, with quiet ink for missing data.
    /// Creatures' accents are made for light sheets; a dark one lifts those
    /// that would sink into it.
    pub fn agent_accent(&self, accent: Option<&str>) -> Srgb {
        let accent = accent.map_or(self.raw.ink_3, |hex| Srgb::parse(hex, self.raw.ink_2));
        if self.sheet_is_dark() {
            readable(accent, self.raw.sheet_2, 3.)
        } else {
            accent
        }
    }

    /// A creature's pale tint as the base of its washes. On dark sheets,
    /// use the same hue with 15% brightness and 38% saturation.
    fn agent_wash(&self, tint: &str) -> Srgb {
        let light = Srgb::parse(tint, self.raw.sheet);
        if tint.is_empty() || !self.sheet_is_dark() {
            return light;
        }
        let top = light.r.max(light.g).max(light.b);
        let low = light.r.min(light.g).min(light.b);
        let value = 0.15;
        let chroma = value * 0.38;
        let base = value - chroma;
        if top == low {
            // Neutral grey has no hue; use zero (red) for the conversion.
            return Srgb {
                r: value,
                g: base,
                b: base,
            };
        }
        let channel = |c| base + chroma * ((c - low) / (top - low));
        Srgb {
            r: channel(light.r),
            g: channel(light.g),
            b: channel(light.b),
        }
    }

    /// The top of an Alfonso pane's fade to the sheet. It starts halfway
    /// from the Alfonso's ground to the sheet, so a pane is only lightly
    /// tinted under its head: at full strength the colour sat behind the
    /// whole summary and read heavier than the cards beside it.
    pub fn summary_wash(&self, agent: &Agent) -> Color {
        let ground = self
            .ground(agent)
            .unwrap_or_else(|| mix(self.agent_wash(&agent.tint), self.raw.sheet, 0.6));
        mix(ground, self.raw.sheet, PANE_FADE_START).color()
    }

    pub fn fleet_wash(&self, agent: &Agent) -> Color {
        self.ground(agent)
            .unwrap_or_else(|| mix(self.agent_wash(&agent.tint), self.raw.sheet, 0.66))
            .color()
    }

    /// The ask dialog's wash is lighter than a card's: even a creature's
    /// background is mixed toward the dialog's paper, as the pale tint is.
    pub fn ask_dialog_wash(&self, agent: &Agent) -> Color {
        let base = agent.ground.as_deref().unwrap_or(&agent.tint);
        mix(self.agent_wash(base), self.raw.paper, 0.45).color()
    }

    /// The creature's own background colour, shown as it is, as the phone
    /// shows it, when its type has one. The pale tint of a creature without
    /// one is lightened further toward the sheet by each place that shows it.
    fn ground(&self, agent: &Agent) -> Option<Srgb> {
        agent
            .ground
            .as_deref()
            .map(|ground| self.agent_wash(ground))
    }

    /// A little of the group's Alfonso tint tells adjacent groups apart
    /// without drawing attention away from their panes.
    pub fn layout_group_wash(&self, tint: Srgb) -> Color {
        mix(self.raw.paper, tint, 0.06).color()
    }

    /// The ink that reads on a filled part of this colour. A see-through colour
    /// is a tint of the page, so the page's own ink reads on it.
    pub fn ink_on(&self, colour: Color) -> Color {
        // Black and white read equally well on this luminance.
        const EVEN: f32 = 0.18;
        if colour.a < 1. {
            self.ink
        } else if colour.luminance() > EVEN {
            Color::BLACK
        } else {
            Color::WHITE
        }
    }

    /// The fill and dot of a line that stands on an Alfonso's own ground, as
    /// its pane's "A newer plan waits": the sheet, partly see-through, so
    /// the creature's colour shows under it whatever that colour is, and a
    /// dot in the creature's colour, as its Working chip has. A fixed hue
    /// such as the info blue clashed with most creatures' grounds.
    pub fn on_ground_line(&self, tint: Srgb) -> (Color, Color) {
        let sheet = self.raw.sheet.color();
        let fill = Color {
            a: sheet.a * 0.6,
            ..sheet
        };
        (fill, self.working_chip(tint).0)
    }

    pub fn active_segment(&self, tint: Srgb) -> Color {
        mix(tint, self.raw.sheet, 0.55).color()
    }

    /// Working chip ink and fill. Lift the ink on a dark sheet for contrast.
    pub fn working_chip(&self, tint: Srgb) -> (Color, Color) {
        let tint = if self.sheet_is_dark() {
            mix(tint, Srgb::rgb(0xffffff), 0.35)
        } else {
            tint
        };
        (tint.color(), mix(tint, self.raw.sheet, 0.89).color())
    }

    /// The kit's perceptual diff mix, on the pane's sheet rather than the
    /// recessed surface behind segmented controls. Returns added, then removed.
    pub fn markdown_diff_fills(&self, kit: &rune_kit::Kit) -> (Color, Color) {
        let sheet = self.sheet.to_oklab();
        let amount = if kit.dark { 0.11 } else { 0.14 };
        let fill = |hue: Color| {
            let hue = hue.to_oklab();
            Color::from_oklab(std::array::from_fn(|i| {
                if i == 3 {
                    sheet[i]
                } else {
                    sheet[i] + (hue[i] - sheet[i]) * amount
                }
            }))
        };
        (fill(kit.c.success.icon), fill(kit.c.danger.icon))
    }

    /// The ground of a bubble an agent speaks in: the agent's own colour
    /// (`accent`), 2.5% of it over the sheet. Pale enough that the words
    /// read as on the sheet, strong enough that the bubble stands on the
    /// page without an outline.
    pub fn reply_bubble(&self, accent: Srgb) -> Color {
        mix(accent, self.raw.sheet, 0.975).color()
    }

    /// The same bubble while the keyboard has picked it: its ground a step
    /// darker (6% of the ink over it), so the pick shows without an outline.
    pub fn picked_reply_bubble(&self, accent: Srgb) -> Color {
        mix(self.raw.ink, mix(accent, self.raw.sheet, 0.975), 0.94).color()
    }

    pub fn of(theme: &Theme) -> Palette {
        Self::with(theme, Accent::Ink)
    }

    /// The round swatch identifying an accent choice, before contrast adjustments.
    pub fn accent_swatch(&self, accent: Accent) -> Color {
        accent_hue(accent).map_or(self.ink, Srgb::color)
    }

    /// The link drawn as a quiet button keeps its muted words under Ink.
    pub fn quiet_link_ink(&self) -> Color {
        if self.accent == Accent::Ink {
            self.ink_2
        } else {
            self.link_ink
        }
    }

    /// The see-through brain's glass and the net drawn over it. Each is a light
    /// blue-grey written as the sheet with shares of ink and of the theme's own blue
    /// (`hues.blue`). The blue is the theme's, not the accent's, so picking another
    /// accent never recolours the brain; starting from the sheet keeps the glass pale
    /// over a dark sheet too.
    pub fn brain(&self) -> BrainTints {
        let tint = |ink: f32, blue: f32| {
            mix(
                mix(self.raw.sheet, self.raw.ink, ink / (1. - blue)),
                self.hues.blue,
                blue,
            )
            .color()
        };
        BrainTints {
            glass: tint(0.015, 0.085),
            glass_edge: tint(0.246, 0.384),
            fold: tint(0.214, 0.304),
            deep_glass: tint(0.043, 0.121),
            deep_edge: tint(0.232, 0.3),
            dot: tint(0.247, 0.512),
            strand: tint(0.162, 0.299),
            floor_shadow: tint(0.597, 0.192),
        }
    }

    pub fn with(theme: &Theme, accent: Accent) -> Palette {
        let (fg, bg) = (theme.foreground, theme.background);
        let (paper, sheet) = apart(bg, theme.popover, fg, theme.dark);
        let (ease, quiet) = if theme.dark {
            (0.063, 0.48)
        } else {
            (0.053, 0.543)
        };
        let (h, s, l) = sheet.hsl();
        let bubble = if theme.dark {
            Srgb::from_hsl(h, s, (l + 0.05).min(1.))
        } else {
            Srgb::from_hsl(h, s, (l - 4. / 255.).max(0.))
        };
        // The same share of the ground makes an ink harder to read on a dark
        // ground than on a light one, so a dark theme mixes in less of it.
        let (second, faint) = if theme.dark {
            (0.17, 0.7)
        } else {
            (0.29, 0.79)
        };
        let ink_2 = mix(fg, bg, second);
        // One green and one red for every pane: the green of a cached step
        // is the green of a finished item and of a quota with room left.
        // On a dark sheet a row of full bars must not outshine the words, so
        // there the green moves toward the sheet and not toward the text.
        let good = if theme.dark {
            mix(theme.green, sheet, 0.2)
        } else {
            mix(theme.green, fg, 0.2)
        };
        let amber = Srgb::rgb(0xa16207);
        // Eyes tell two dark tones apart less well than two light ones, so a
        // dark hairline keeps more of the border's colour.
        let rule = mix(theme.border, sheet, if theme.dark { 0.2 } else { 0.45 });
        let info = mix(theme.blue, sheet, 0.15);
        let ink = mix(fg, sheet, ease);
        let (found_text, found_current) = if theme.dark {
            (Srgb::rgb(0x433a17), Srgb::rgb(0x5d4514))
        } else {
            (Srgb::rgb(0xfff1ae), Srgb::rgb(0xfbd36b))
        };
        // Blue and Violet were chosen on light sheets. A dark theme lifts them
        // until their marks and words stand out on its lightest fill too.
        let lifted = |hue, ratio| {
            if theme.dark {
                readable(hue, theme.secondary, ratio)
            } else {
                hue
            }
        };
        let hue = accent_hue(accent).map(|hue| lifted(hue, 3.));
        let mark = hue.or(theme.mark).unwrap_or(ink);
        let readable_ink = hue.map_or(mark, |hue| readable(lifted(hue, 4.5), sheet, 4.5));
        let link = hue.map_or(theme.link.unwrap_or(ink), |_| readable_ink);
        // What waits on the person: its small words, its strongest mark, the
        // ground and outline of its card, and the quiet pair of the two.
        let (ask_ink, ask_mark, ask_wash, ask_rule, ask_wash_quiet, ask_rule_quiet) = if theme.dark
        {
            let over = |share| mix(theme.yellow, sheet, share);
            (
                theme.yellow,
                theme.yellow,
                over(0.9),
                over(0.65),
                over(0.95),
                over(0.82),
            )
        } else {
            (
                amber,
                Srgb::rgb(0xd67f24),
                Srgb::rgb(0xfff3e1),
                Srgb::rgb(0xf4d5b0),
                Srgb::rgb(0xfff9f1),
                Srgb::rgb(0xf7e6d0),
            )
        };
        // Keep the label readable even when the accent is already close to
        // the contrast limit. Pressing moves away from the label's colour.
        let deepest = if theme.dark {
            Srgb::rgb(0xffffff)
        } else {
            Srgb::rgb(0)
        };
        // The warm theme has a darker recessed page than its window ground.
        // The default light theme reverses that order, so check both surfaces.
        let on_page = |ink| readable(readable(ink, paper, 4.5), theme.muted, 4.5).color();
        let edge = mix(mark, sheet, 0.67);
        let hues = if theme.dark {
            theme.light_hues
        } else {
            Hues {
                blue: theme.blue,
                red: theme.red,
                magenta: theme.magenta,
                yellow: theme.yellow,
                green: theme.green,
                cyan: theme.cyan,
            }
        };
        Palette {
            accent,
            paper: paper.color(),
            sheet: sheet.color(),
            popover: theme.popover.color(),
            raised: if theme.dark {
                mix(sheet, fg, 0.05).color()
            } else {
                Srgb::rgb(0xffffff).color()
            },
            sheet_2: theme.muted.color(),
            recessed: if theme.dark {
                mix(paper, sheet, 0.5).color()
            } else {
                theme.muted.color()
            },
            sheet_3: theme.secondary.color(),
            media_badge_fill: Theme::DEFAULT_LIGHT.primary.color(),
            media_badge_ink: Theme::DEFAULT_LIGHT.background.color(),
            table_head: theme.table_head.color(),
            table_hover: theme.table_hover.color(),
            bubble: bubble.color(),
            ink: mix(fg, sheet, ease).color(),
            ink_2: ink_2.color(),
            ink_3: theme.muted_foreground.color(),
            ink_4: mix(fg, bg, faint).color(),
            page_note: on_page(theme.muted_foreground),
            page_warning: on_page(theme.yellow),
            page_error: on_page(theme.red),
            reasoning: mix(fg, sheet, quiet).color(),
            rule: rule.color(),
            rule_2: theme.border.color(),
            main_fill: readable_ink.color(),
            action_hover: readable(mix(readable_ink, sheet, 0.15), sheet, 4.5).color(),
            action_pressed: mix(readable_ink, deepest, if hue.is_none() { 1. } else { 0.25 })
                .color(),
            action_rule: mix(sheet, ink, 0.25).color(),
            main_ink: sheet.color(),
            notice_main_fill: hue.map_or(theme.primary, |_| readable_ink).color(),
            control_ring: hue.or(theme.mark).unwrap_or(theme.ring).color(),
            item_ring: mark.color(),
            ground_rule: mix(paper, fg, 0.14).color(),
            pane_rule: mix(paper, fg, 0.06).color(),
            picked_mark: mark.color(),
            picked_wash: mix(mark, sheet, if hue.is_some() { 0.90 } else { 0.93 }).color(),
            picked_rule: hue
                .map_or(mix(mark, sheet, 0.5), |_| {
                    picked_outline(readable_ink, sheet, rule, theme.border)
                })
                .color(),
            picked_rule_strong: mark.color(),
            picked_rule_soft: hue.map_or(mix(mark, sheet, 0.8), |_| edge).color(),
            active_filter_rule: hue.map_or(rule, |_| edge).color(),
            link_ink: link.color(),
            neutral_wash: mix(ink, sheet, 0.93).color(),
            neutral_rule: mix(ink, sheet, 0.8).color(),
            text_selection: ink.color().alpha(0.2),
            found_text: readable(found_text, ink, 4.5).color(),
            found_current: readable(found_current, ink, 4.5).color(),
            ask: theme.yellow.color(),
            ask_ink: ask_ink.color(),
            ask_mark: ask_mark.color(),
            ask_wash: ask_wash.color(),
            ask_rule: ask_rule.color(),
            ask_wash_quiet: ask_wash_quiet.color(),
            ask_rule_quiet: ask_rule_quiet.color(),
            info: info.color(),
            info_wash: mix(info, sheet, 0.84).color(),
            info_rule: mix(info, sheet, 0.45).color(),
            idle: mix(theme.border, fg, 0.12).color(),
            danger: theme.red.color(),
            ok: good.color(),
            warn: theme.yellow.color(),
            bar_ok: good.color(),
            bar_part: theme.yellow.color(),
            bar_bad: theme.red.color(),
            overlay: theme.overlay,
            control_rule: ink.color().alpha(0.25),
            shadow: if theme.dark {
                Color::BLACK
            } else {
                ink.color()
            },
            floating_ring: ink.color().alpha(if theme.dark { 0.12 } else { 0.04 }),
            attachment_shadow: Color::BLACK.alpha(if theme.dark { 0.3 } else { 0.05 }),
            pane_letter_ink: Color::WHITE,
            package_logo_ground: Color::WHITE,
            room_named_ink: Color::WHITE,
            run_group: mix(theme.muted, paper, 0.5).color(),
            chat_sunken: mix(sheet, ink, 0.03).color(),
            chat_hover: mix(sheet, ink, 0.06).color(),
            chat_seal: Srgb::rgb(0xe2_54_26).color(),
            context_hatch: Color::WHITE.alpha(if theme.dark { 0.12 } else { 0.55 }),
            newest_round_glass: if theme.dark {
                theme.secondary.color().alpha(0.72)
            } else {
                Color::WHITE.alpha(0.62)
            },
            analytics_more: hue.map_or(hues.blue, |_| readable_ink).color(),
            diff_removed: (theme.red.color().alpha(0.08), theme.red.color().alpha(0.24)),
            diff_added: (good.color().alpha(0.10), good.color().alpha(0.28)),
            hues,
            raw: Raw {
                paper,
                sheet,
                sheet_2: theme.muted,
                ink: mix(fg, sheet, ease),
                ink_2,
                ink_3: theme.muted_foreground,
                rule,
            },
        }
    }
}

/// Use the lightest touch of accent that still distinguishes the selected
/// outline from the stronger of the two resting borders.
fn picked_outline(accent: Srgb, sheet: Srgb, rule: Srgb, rule_2: Srgb) -> Srgb {
    let distance = |colour: Srgb| (colour.luminance() - sheet.luminance()).abs();
    let minimum = 3. * distance(rule).max(distance(rule_2));
    for percent in 33..100 {
        let edge = mix(sheet, accent, percent as f32 / 100.);
        if distance(edge) >= minimum {
            return edge;
        }
    }
    accent
}

/// The window's ground and the panes' sheet: the theme's background and
/// popover colours, unless they sit too close to set the panes apart. Then
/// one moves: in a light theme the ground, toward the text; in a dark one the
/// ground toward black, or for a sheet already near black the sheet toward
/// the text.
fn apart(background: Srgb, sheet: Srgb, text: Srgb, dark: bool) -> (Srgb, Srgb) {
    let (lightness, sheet_l) = (background.hsl().2, sheet.hsl().2);
    if (sheet_l - lightness).abs() >= APART {
        (background, sheet)
    } else if !dark {
        (mix(sheet, text, 0.06), sheet)
    } else if sheet_l > 0.12 {
        (mix(sheet, Srgb::rgb(0), 0.25), sheet)
    } else {
        (background, mix(sheet, text, 0.05))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(colour: Color) -> String {
        colour.hex()[..7].to_string()
    }

    /// A line on an Alfonso's ground, as "A newer plan waits", takes that
    /// Alfonso's colour for its dot and lets the ground show through its
    /// fill, so it never draws one fixed hue over every creature.
    #[test]
    fn a_line_on_an_alfonsos_ground_takes_its_colour() {
        let p = Palette::with(&Theme::DEFAULT_LIGHT, Accent::Blue);
        for tint in [Srgb::rgb(0x2f9e5b), Srgb::rgb(0xb0426e)] {
            let (fill, dot) = p.on_ground_line(tint);
            assert_eq!(dot, p.working_chip(tint).0);
            assert_ne!(dot, p.info);
            assert!(fill.a < 1., "the fill lets the ground show through");
            assert_ne!(fill, p.info_wash);
        }
    }

    /// A pane starts its fade halfway from the Alfonso's ground to the
    /// sheet, never at the ground itself, which a card uses whole.
    #[test]
    fn an_alfonso_panes_fade_starts_halfway_to_the_sheet() {
        let p = Palette::with(&Theme::DEFAULT_LIGHT, Accent::Blue);
        let mut agent = alfonso_core::model::Model::sample(0).agents.remove(0);
        agent.ground = Some("#f3ddf8".into());
        let ground = p.ground(&agent).expect("the Fonso has a ground");
        let top = p.summary_wash(&agent);
        assert_eq!(hex(top), hex(mix(ground, p.raw.sheet, 0.5).color()));
        assert_ne!(hex(top), hex(ground.color()));
    }

    #[test]
    fn picked_outline_stands_apart_from_resting_hairlines() {
        let dark = Theme {
            dark: true,
            foreground: Srgb::rgb(0xe9e9e9),
            background: Srgb::rgb(0x151515),
            popover: Srgb::rgb(0x1e1e1e),
            border: Srgb::rgb(0x353535),
            ..Theme::DEFAULT_LIGHT
        };
        for (name, theme) in [
            ("light", Theme::DEFAULT_LIGHT),
            ("warm", Theme::WARM_LIGHT),
            ("dark", dark),
        ] {
            for accent in [Accent::Ink, Accent::Blue, Accent::Violet] {
                let p = Palette::with(&theme, accent);
                let sheet = p.sheet.luminance();
                let distance = |rule: Color| (rule.luminance() - sheet).abs();
                // Compare with the stronger resting border so both are covered.
                let resting = distance(p.rule).max(distance(p.rule_2));
                let picked = distance(p.picked_rule);
                assert!(
                    picked >= 3. * resting,
                    "{name} {accent:?} picked outline distance {picked:.3} is less than three times the resting distance {resting:.3}"
                );
                let contrast = |a: Color, b: Color| {
                    let (a, b) = (a.luminance(), b.luminance());
                    (a.max(b) + 0.05) / (a.min(b) + 0.05)
                };
                assert!(
                    contrast(p.link_ink, p.sheet) >= 4.5,
                    "{name} {accent:?} link contrast"
                );
                assert_eq!(p.main_ink, p.sheet);
                assert_ne!(p.action_pressed, p.main_fill);
                for fill in [p.action_hover, p.action_pressed] {
                    assert!(
                        contrast(p.main_ink, fill) >= 4.5,
                        "{name} {accent:?} action feedback"
                    );
                }
                assert!(
                    contrast(p.main_ink, p.main_fill) >= 4.5,
                    "{name} {accent:?} button contrast"
                );
                // A picked row's secondary words (a sheet row's subtitle)
                // are drawn in the second ink on the picked wash.
                let ratio = contrast(p.ink_2, p.picked_wash);
                assert!(
                    ratio >= 4.5,
                    "{name} {accent:?} picked row subtitle contrast {ratio:.2}"
                );
                assert_ne!(p.found_text, p.found_current);
                for ground in [p.found_text, p.found_current] {
                    assert!(contrast(p.ink, ground) >= 4.5, "{name} find mark contrast");
                    assert_ne!(ground, p.text_selection);
                }
            }
        }
    }

    /// A warning's words stand on a pane, on the window's ground and on the
    /// warning's own wash, and an empty field's words on the field, all at 11
    /// points and up.
    #[test]
    fn a_warnings_words_and_an_empty_fields_are_readable_in_both_themes() {
        for (name, theme) in [("light", Theme::DEFAULT_LIGHT), ("warm", Theme::WARM_LIGHT)] {
            let p = Palette::of(&theme);
            let contrast = |a: Color, b: Color| {
                let (a, b) = (a.luminance(), b.luminance());
                (a.max(b) + 0.05) / (a.min(b) + 0.05)
            };
            let wash = |share| mix(p.raw.sheet, theme.yellow, share).color();
            for ground in [
                p.sheet,
                p.paper,
                p.sheet_2,
                wash(0.08),
                wash(0.1),
                wash(0.14),
            ] {
                let ratio = contrast(p.page_warning, ground);
                assert!(ratio >= 4.5, "{name} on {}: {ratio:.2}", hex(ground));
            }
            for field in [p.sheet, p.raised] {
                let ratio = contrast(p.ink_3, field);
                assert!(ratio >= 4.5, "{name} in {}: {ratio:.2}", hex(field));
            }
            assert_eq!(p.in_words(p.warn), p.page_warning);
            assert_eq!(p.in_words(p.danger), p.danger);
        }
    }

    #[test]
    fn both_light_themes_keep_the_sheet_lighter_than_the_ground() {
        for theme in [Theme::DEFAULT_LIGHT, Theme::WARM_LIGHT] {
            let p = Palette::of(&theme);
            let difference = p.raw.sheet.hsl().2 - p.raw.paper.hsl().2;
            assert!(
                difference >= APART,
                "{theme:?}: lightness gap {difference:.3}"
            );
        }
        let warm = Palette::of(&Theme::WARM_LIGHT);
        assert_eq!(hex(warm.paper), "#f7f4ee");
        assert_eq!(hex(warm.sheet), "#ffffff");
    }

    #[test]
    fn a_dark_sheet_takes_the_dark_wash_of_the_same_hue() {
        let tint = "#f6ebe1";
        let mut palette = Palette::of(&Theme::DEFAULT_LIGHT);
        assert_eq!(palette.agent_wash(tint), Srgb::rgb(0xf6ebe1));
        palette.raw.sheet = Srgb::rgb(0x1e1e1e);
        let dark = palette.agent_wash(tint);
        assert_eq!(dark.r, 0.15);
        assert!((dark.g - 0.120_143).abs() < 0.000_001);
        assert!((dark.b - 0.093).abs() < 0.000_001);
        assert_eq!(palette.agent_wash(""), palette.raw.sheet);
    }

    // An agent's bubble has no outline, so its ground must be told from
    // the sheet, and it must stay pale enough to read as the sheet with a
    // little of the agent's colour.
    #[test]
    fn an_agents_bubble_is_its_colour_very_pale_on_the_sheet() {
        let palette = Palette::of(&Theme::DEFAULT_LIGHT);
        let (green, purple) = (Srgb::rgb(0x2f_9e_44), Srgb::rgb(0x7c_3a_ed));
        let of = |accent| hex(palette.reply_bubble(accent));
        assert_ne!(of(green), hex(palette.sheet));
        assert_ne!(of(green), of(purple), "each Fonso's bubble is its own");
        assert_ne!(
            of(green),
            hex(palette.bubble),
            "a Fonso's bubble is told from the person's"
        );
        let ground = mix(green, palette.raw.sheet, 0.975);
        let step = |a: f32, b: f32| (a - b).abs();
        let far = step(ground.r, palette.raw.sheet.r)
            .max(step(ground.g, palette.raw.sheet.g))
            .max(step(ground.b, palette.raw.sheet.b));
        assert!(far < 0.03, "the ground left the sheet by {far}");
    }

    #[test]
    fn default_light_gives_the_products_colours() {
        let palette = Palette::of(&Theme::DEFAULT_LIGHT);
        assert_eq!(hex(palette.sheet), "#fcfcfc");
        // The sheet moved 6% toward the text.
        assert_eq!(hex(palette.paper), "#ededed");
        assert_eq!(hex(palette.ink), "#171717");
        assert_eq!(hex(palette.ink_2), "#505050");
        assert_eq!(hex(palette.ink_3), "#737373");
        assert_eq!(hex(palette.ink_4), "#c9c9c9");
        assert_eq!(hex(palette.rule), "#efefef");
        assert_eq!(hex(palette.rule_2), "#e5e5e5");
        assert_eq!(hex(palette.ground_rule), "#cecece");
        // The accent is the ink, so what is picked has no hue.
        let accent = palette.picked_mark;
        assert!(accent.r == accent.g && accent.g == accent.b);
        // What waits on the person is amber, whatever the accent.
        assert_eq!(hex(palette.ask_ink), "#a16207");
        // One green and one red, in a bar as in a mark.
        assert_eq!(palette.bar_ok, palette.ok);
        assert_eq!(palette.bar_bad, palette.danger);
        assert_eq!(hex(palette.bubble), "#f8f8f8");
    }
}
