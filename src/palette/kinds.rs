//! Each view keeps its own ordered swatches for kinds of things.

use alfonso_core::context_map::Kind as MapKind;
use alfonso_core::step_log::Syntax;
use alfonso_core::wire::artifacts::Kind as FileKind;
use alfonso_core::{analytics::spend::Series, panes::context_map::tool_hue};
use rune::Color;
use rune_kit::{Kit, syntax::SyntaxTheme};

use super::{Palette, Srgb, Theme, mix, readable};

/// The syntax swatches belong to the kit; read them the same way in every
/// source and diff viewer rather than remapping individual token kinds.
pub(crate) fn syntax_theme(kit: &Kit) -> SyntaxTheme {
    SyntaxTheme::from_kit(kit)
}

/// The step log's JSON swatches are distinct from the kit's syntax theme.
pub(crate) fn step_json(kind: Syntax, p: &Palette) -> Color {
    if p.sheet_is_dark() {
        return match kind {
            Syntax::Key => p.hues.magenta,
            Syntax::String => p.hues.green,
            Syntax::Number => p.hues.yellow,
            Syntax::Boolean => p.hues.blue,
        }
        .color();
    }
    let theme = Theme::DEFAULT_LIGHT;
    match kind {
        Syntax::Key => theme.magenta,
        Syntax::String => Srgb::rgb(0x16a34a),
        Syntax::Number => theme.yellow,
        Syntax::Boolean => theme.blue,
    }
    .color()
}

impl Palette {
    /// The wash and accent for a room's badge.
    pub(crate) fn room_tint(&self, hue: f32) -> (Srgb, Srgb) {
        let hsb = |saturation: f32, brightness: f32| {
            let lightness = brightness * (1. - saturation / 2.);
            Srgb::from_hsl(
                hue,
                (brightness - lightness) / lightness.min(1. - lightness),
                lightness,
            )
        };
        if self.sheet_is_dark() {
            (hsb(0.38, 0.15), hsb(0.425, 0.82))
        } else {
            (hsb(0.13, 0.985), hsb(0.5, 0.6))
        }
    }

    pub(crate) fn room_badge_rule(&self, tint: Color) -> Color {
        tint.alpha(0.22)
    }

    /// Context Map swatches are lighter here than the breakdown swatches so
    /// that a whole tile can wear the colour without obscuring its label.
    pub(crate) fn context_map_kind(&self, kind: &MapKind) -> Color {
        let (hue, saturation) = match kind {
            MapKind::SystemPrompt => (220., 0.18),
            MapKind::ToolDefinitions => (212., 0.28),
            MapKind::Memories => (172., 0.32),
            MapKind::ProjectDocs => (40., 0.28),
            MapKind::Profile => (330., 0.30),
            MapKind::RunnerNotes => (194., 0.34),
            MapKind::Head(_) => (200., 0.18),
            // The summaries' hue, stronger: both are history written short.
            MapKind::SuperSummary => (252., 0.72),
            MapKind::Summary => (252., 0.42),
            MapKind::YourText => (40., 0.78),
            MapKind::Notice => (0., 0.),
            MapKind::Reply => (108., 0.38),
            MapKind::Reasoning => (222., 0.22),
            MapKind::Tool(tool) => (tool_hue(tool), 0.62),
            MapKind::File => (28., 0.36),
            MapKind::Other | MapKind::Earlier | MapKind::NotBrokenDown => (0., 0.),
        };
        let dark = self.sheet_is_dark();
        let lightness = match (kind, dark) {
            (MapKind::NotBrokenDown | MapKind::Earlier, false) => 0.9,
            (MapKind::NotBrokenDown | MapKind::Earlier, true) => 0.24,
            (_, false) => 0.8,
            (_, true) => 0.32,
        };
        let saturation = if dark { saturation * 0.6 } else { saturation };
        map_hsl(hue, saturation, lightness).color()
    }

    pub(crate) fn folder_ink(&self) -> Color {
        self.hues.blue.color()
    }

    /// The fill and glyph ink for a file type.
    pub(crate) fn file_tile(&self, kind: FileKind) -> (Color, Color) {
        let hues = self.hues;
        let hue = match kind {
            FileKind::Markdown | FileKind::Text => Some(hues.blue),
            FileKind::Page => Some(hues.magenta),
            FileKind::Image | FileKind::Pdf => Some(hues.red),
            FileKind::Video => Some(hues.cyan),
            FileKind::Diff => Some(hues.green),
            FileKind::Link => Some(hues.yellow),
            FileKind::Code | FileKind::Other => None,
        };
        self.file_tile_tones(hue)
    }

    fn file_tile_tones(&self, hue: Option<Srgb>) -> (Color, Color) {
        match hue {
            Some(hue) => {
                let fill = mix(hue, self.raw.sheet, 0.86);
                (fill.color(), readable(hue, fill, 3.).color())
            }
            None => (
                mix(self.raw.ink_3, self.raw.sheet, 0.88).color(),
                self.ink_2,
            ),
        }
    }

    /// Keep the quota and spend lines in the same theme colour order.
    pub(crate) fn analytics_series(&self, series: Series) -> Color {
        let h = self.hues;
        match series {
            Series::Named(i) => [h.blue, h.green, h.yellow, h.magenta, h.cyan, h.red]
                .get(i)
                .map_or(self.ink_3, |hue| hue.color()),
            Series::Unnamed => self.ink_4,
        }
    }

    /// Heat shading at `weight`, the cell's value as a share of the largest.
    pub(crate) fn heat(&self, weight: f64) -> Color {
        self.hues.blue.color().alpha((0.06 + 0.5 * weight) as f32)
    }
}

// Keep the map's calculations in degrees so swatches round as they did
// when their hue was authored in degrees.
fn map_hsl(hue: f32, s: f32, l: f32) -> Srgb {
    let c = (1. - (2. * l - 1.).abs()) * s;
    let sector = hue / 60.;
    let x = c * (1. - (sector % 2. - 1.).abs());
    let (r, g, b) = match sector as u32 {
        0 => (c, x, 0.),
        1 => (x, c, 0.),
        2 => (0., c, x),
        3 => (0., x, c),
        4 => (x, 0., c),
        _ => (c, 0., x),
    };
    let offset = l - c / 2.;
    Srgb {
        r: r + offset,
        g: g + offset,
        b: b + offset,
    }
}

/// Parts that belong together share a hue, strong for larger parts and pale
/// for smaller ones. Tool calls and compartments use distinct hues because
/// they are usually the largest parts and touch in the bar.
pub(crate) struct PartColours([Color; 14]);

impl PartColours {
    pub(crate) fn new(p: &Palette) -> Self {
        Self(Self::swatches(p).map(Srgb::color))
    }

    pub(crate) fn swatches(p: &Palette) -> [Srgb; 14] {
        if p.sheet_is_dark() {
            return Self::dark_swatches(p);
        }
        let t = Theme::DEFAULT_LIGHT;
        let red = Srgb::rgb(0xdc2626);
        let green = Srgb::rgb(0x16a34a);
        let over_sheet = |base, share| mix(base, p.raw.sheet, share);
        [
            over_sheet(t.magenta, 0.25),
            over_sheet(green, 0.2),
            over_sheet(green, 0.55),
            over_sheet(t.yellow, 0.25),
            over_sheet(red, 0.2),
            over_sheet(t.blue, 0.15),
            over_sheet(t.cyan, 0.2),
            over_sheet(t.yellow, 0.6),
            over_sheet(red, 0.6),
            over_sheet(t.muted_foreground, 0.55),
            over_sheet(t.blue, 0.6),
            over_sheet(red, 0.4),
            over_sheet(t.magenta, 0.55),
            // Orange tells the runner's notes from reasoning's pale blue.
            over_sheet(Srgb::rgb(0xea580c), 0.45),
        ]
    }

    /// The same parts in the dark theme's hues. Those lie closer together
    /// than the light ones, so the paler parts have shares of their own that
    /// keep every two parts apart.
    fn dark_swatches(p: &Palette) -> [Srgb; 14] {
        let t = Theme::DARK;
        let over_sheet = |base, share| mix(base, p.raw.sheet, share);
        [
            over_sheet(t.magenta, 0.25),
            over_sheet(t.green, 0.2),
            over_sheet(t.green, 0.55),
            over_sheet(t.yellow, 0.25),
            over_sheet(t.red, 0.2),
            over_sheet(t.blue, 0.2),
            over_sheet(t.cyan, 0.2),
            over_sheet(t.yellow, 0.8),
            over_sheet(t.red, 0.6),
            over_sheet(t.muted_foreground, 0.65),
            over_sheet(t.blue, 0.55),
            over_sheet(t.red, 0.45),
            over_sheet(t.magenta, 0.5),
            over_sheet(mix(t.red, t.yellow, 0.8), 0.4),
        ]
    }

    pub(crate) fn part(&self, kind: &str) -> Color {
        self.0[Self::index(kind)]
    }

    pub(crate) fn index(kind: &str) -> usize {
        match kind {
            "system" | "system_prompt" => 0,
            "compart" | "history_summaries" => 1,
            "memory" => 2,
            "profile" | "user_profile" => 3,
            "conv" | "history_raw" => 4,
            "tools" | "tool_calls_results" => 5,
            "project_docs" => 7,
            "last_user_message" => 8,
            "unattributed" => 9,
            "reasoning" => 10,
            "user_messages" => 11,
            "notices" => 12,
            "notes" => 13,
            _ => 6,
        }
    }
}
