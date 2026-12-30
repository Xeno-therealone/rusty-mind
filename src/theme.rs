//! The colour palettes the app can wear.
//!
//! Every theme is the same design seen through different colours: the layout
//! never changes, only these values do.

use iced::{Color, Theme};

use serde::{Deserialize, Serialize};

/// A complete set of colours. The extra slots beyond iced's `Palette` exist
/// so the app's own widgets can stay consistent across themes.
#[derive(Debug, Clone, Copy)]
pub struct Skin {
    /// The page behind everything.
    pub bg: Color,
    /// Panels and cards resting on the page.
    pub surface: Color,
    /// Cards lifted above the page, or the active tab.
    pub raised: Color,
    /// Hairlines and inactive button edges.
    pub border: Color,
    /// Highlights and focus rings.
    pub border_strong: Color,
    /// Body text.
    pub text: Color,
    /// Headings and idea text.
    pub text_strong: Color,
    /// Secondary information: timestamps, counts, hints.
    pub muted: Color,
    /// The quietest level, for empty-state copy.
    pub faint: Color,
    /// The theme's signature colour.
    pub accent: Color,
    /// Anything drawn on top of `accent`.
    pub on_accent: Color,
    /// `accent` at low strength, for hover washes and selection.
    #[allow(dead_code)]
    pub accent_soft: Color,
    /// Failures.
    pub danger: Color,
    /// Saved / success state.
    pub success: Color,
    /// Shadow colour.
    pub shadow: Color,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum AppTheme {
    /// Burnt orange and charcoal, taken from the app icon.
    #[default]
    Ember,
    /// The same orange on paper.
    Parchment,
    /// Deep sea blue.
    Harbor,
    /// Muted violet.
    Dusk,
    /// Neutral graphite.
    Graphite,
    /// The app's original cool grey-blue.
    TokyoNight,
    /// Deep green with a jade accent.
    Emerald,
    /// Near-black plum with a crimson accent.
    Ruby,
}

impl AppTheme {
    pub const ALL: [AppTheme; 8] = [
        AppTheme::Ember,
        AppTheme::Parchment,
        AppTheme::Harbor,
        AppTheme::Dusk,
        AppTheme::Graphite,
        AppTheme::TokyoNight,
        AppTheme::Emerald,
        AppTheme::Ruby,
    ];

    pub fn label(self) -> &'static str {
        match self {
            AppTheme::Ember => "Ember",
            AppTheme::Parchment => "Parchment",
            AppTheme::Harbor => "Harbor",
            AppTheme::Dusk => "Dusk",
            AppTheme::Graphite => "Graphite",
            AppTheme::TokyoNight => "Tokyo Night",
            AppTheme::Emerald => "Emerald",
            AppTheme::Ruby => "Ruby",
        }
    }

    pub fn palette(self) -> Skin {
        match self {
            AppTheme::Ember => Skin {
                bg: rgb(0x15, 0x11, 0x0f),
                surface: rgb(0x1e, 0x19, 0x16),
                raised: rgb(0x2a, 0x22, 0x1d),
                border: rgb(0x3a, 0x2e, 0x26),
                border_strong: rgb(0x5a, 0x46, 0x38),
                text: rgb(0xe8, 0xdd, 0xd3),
                text_strong: rgb(0xf7, 0xf0, 0xe9),
                muted: rgb(0xa3, 0x94, 0x87),
                faint: rgb(0x76, 0x69, 0x5f),
                accent: rgb(0xe0, 0x68, 0x2a),
                on_accent: rgb(0x1a, 0x0e, 0x07),
                accent_soft: rgb(0x3a, 0x22, 0x16),
                danger: rgb(0xe0, 0x5a, 0x4f),
                success: rgb(0x7c, 0xbf, 0x6b),
                shadow: rgba(0, 0, 0, 0.4),
            },
            AppTheme::Parchment => Skin {
                bg: rgb(0xf3, 0xed, 0xe4),
                surface: rgb(0xfd, 0xfa, 0xf5),
                raised: rgb(0xff, 0xff, 0xff),
                border: rgb(0xdf, 0xd3, 0xc4),
                border_strong: rgb(0xc0, 0xac, 0x98),
                text: rgb(0x3a, 0x30, 0x28),
                text_strong: rgb(0x1f, 0x18, 0x12),
                muted: rgb(0x7a, 0x6b, 0x5d),
                faint: rgb(0x9c, 0x8d, 0x7e),
                accent: rgb(0xc4, 0x55, 0x1b),
                on_accent: rgb(0xff, 0xfb, 0xf6),
                accent_soft: rgb(0xf6, 0xe2, 0xd4),
                danger: rgb(0xb4, 0x3a, 0x2e),
                success: rgb(0x3f, 0x7d, 0x3a),
                shadow: rgba(60, 40, 20, 0.18),
            },
            AppTheme::Harbor => Skin {
                bg: rgb(0x0b, 0x12, 0x18),
                surface: rgb(0x12, 0x1b, 0x23),
                raised: rgb(0x1a, 0x26, 0x30),
                border: rgb(0x25, 0x35, 0x42),
                border_strong: rgb(0x35, 0x4c, 0x5e),
                text: rgb(0xd2, 0xe2, 0xec),
                text_strong: rgb(0xef, 0xf7, 0xfc),
                muted: rgb(0x82, 0x9a, 0xaa),
                faint: rgb(0x5f, 0x74, 0x83),
                accent: rgb(0x3f, 0xa9, 0xf5),
                on_accent: rgb(0x03, 0x12, 0x1e),
                accent_soft: rgb(0x14, 0x2d, 0x40),
                danger: rgb(0xe2, 0x63, 0x5c),
                success: rgb(0x5c, 0xc0, 0x8a),
                shadow: rgba(0, 0, 0, 0.42),
            },
            AppTheme::Dusk => Skin {
                bg: rgb(0x12, 0x0f, 0x18),
                surface: rgb(0x1a, 0x16, 0x22),
                raised: rgb(0x24, 0x1e, 0x2e),
                border: rgb(0x33, 0x2b, 0x40),
                border_strong: rgb(0x4b, 0x3f, 0x5e),
                text: rgb(0xe0, 0xd8, 0xec),
                text_strong: rgb(0xf5, 0xf0, 0xfa),
                muted: rgb(0x94, 0x89, 0xa5),
                faint: rgb(0x6c, 0x63, 0x7a),
                accent: rgb(0xb4, 0x8c, 0xf2),
                on_accent: rgb(0x14, 0x0c, 0x22),
                accent_soft: rgb(0x2b, 0x20, 0x40),
                danger: rgb(0xe0, 0x67, 0x7a),
                success: rgb(0x6f, 0xc0, 0x9a),
                shadow: rgba(0, 0, 0, 0.4),
            },
            AppTheme::Emerald => Skin {
                bg: rgb(0x08, 0x14, 0x10),
                surface: rgb(0x0f, 0x1e, 0x18),
                raised: rgb(0x16, 0x2b, 0x22),
                border: rgb(0x1f, 0x3b, 0x2f),
                border_strong: rgb(0x2f, 0x57, 0x45),
                text: rgb(0xcf, 0xe8, 0xda),
                text_strong: rgb(0xee, 0xf9, 0xf2),
                muted: rgb(0x82, 0xa2, 0x93),
                faint: rgb(0x5f, 0x7d, 0x6e),
                accent: rgb(0x2f, 0xc6, 0x7e),
                on_accent: rgb(0x04, 0x14, 0x0d),
                accent_soft: rgb(0x14, 0x33, 0x26),
                danger: rgb(0xe0, 0x6b, 0x61),
                success: rgb(0x6f, 0xd8, 0x9c),
                shadow: rgba(0, 0, 0, 0.42),
            },
            AppTheme::Ruby => Skin {
                bg: rgb(0x15, 0x08, 0x0b),
                surface: rgb(0x1f, 0x0e, 0x13),
                raised: rgb(0x2b, 0x14, 0x1b),
                border: rgb(0x3b, 0x1d, 0x26),
                border_strong: rgb(0x57, 0x2c, 0x39),
                text: rgb(0xea, 0xd2, 0xd8),
                text_strong: rgb(0xfa, 0xef, 0xf2),
                muted: rgb(0xa8, 0x84, 0x8e),
                faint: rgb(0x7d, 0x5d, 0x67),
                accent: rgb(0xf0, 0x4a, 0x5e),
                on_accent: rgb(0x1a, 0x05, 0x09),
                accent_soft: rgb(0x3a, 0x16, 0x1e),
                danger: rgb(0xf2, 0x5d, 0x4c),
                success: rgb(0x7c, 0xc4, 0x8a),
                shadow: rgba(0, 0, 0, 0.45),
            },
            AppTheme::TokyoNight => Skin {
                bg: rgb(0x1a, 0x1b, 0x26),
                surface: rgb(0x23, 0x25, 0x33),
                raised: rgb(0x29, 0x2e, 0x42),
                border: rgb(0x33, 0x38, 0x4d),
                border_strong: rgb(0x47, 0x4d, 0x66),
                text: rgb(0xc0, 0xca, 0xf5),
                text_strong: rgb(0xd5, 0xdb, 0xf5),
                muted: rgb(0x8a, 0x91, 0xb2),
                faint: rgb(0x68, 0x6e, 0x8c),
                accent: rgb(0x7a, 0xa2, 0xf7),
                on_accent: rgb(0x12, 0x16, 0x24),
                accent_soft: rgb(0x2b, 0x32, 0x4c),
                danger: rgb(0xf7, 0x76, 0x8e),
                success: rgb(0x9e, 0xce, 0x6a),
                shadow: rgba(0, 0, 0, 0.4),
            },
            AppTheme::Graphite => Skin {
                bg: rgb(0x11, 0x12, 0x13),
                surface: rgb(0x19, 0x1a, 0x1c),
                raised: rgb(0x23, 0x25, 0x27),
                border: rgb(0x32, 0x34, 0x37),
                border_strong: rgb(0x4a, 0x4d, 0x51),
                text: rgb(0xdb, 0xdd, 0xdf),
                text_strong: rgb(0xf3, 0xf4, 0xf5),
                muted: rgb(0x92, 0x95, 0x99),
                faint: rgb(0x68, 0x6b, 0x6f),
                accent: rgb(0xd9, 0xdc, 0xdf),
                on_accent: rgb(0x14, 0x15, 0x16),
                accent_soft: rgb(0x2a, 0x2c, 0x2f),
                danger: rgb(0xe0, 0x62, 0x5a),
                success: rgb(0x7f, 0xc0, 0x86),
                shadow: rgba(0, 0, 0, 0.4),
            },
        }
    }

    /// The iced theme handed to widgets that the app doesn't style itself,
    /// so their built-in defaults follow the same palette.
    pub fn iced(self) -> Theme {
        let palette = self.palette();

        Theme::custom(
            self.label(),
            iced::theme::Palette {
                background: palette.bg,
                text: palette.text,
                primary: palette.accent,
                success: palette.success,
                warning: palette.accent,
                danger: palette.danger,
            },
        )
    }
}

const fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color::from_rgb(
        r as f32 / 255.0,
        g as f32 / 255.0,
        b as f32 / 255.0,
    )
}

const fn rgba(r: u8, g: u8, b: u8, a: f32) -> Color {
    Color::from_rgba(
        r as f32 / 255.0,
        g as f32 / 255.0,
        b as f32 / 255.0,
        a,
    )
}

/// fades a colour towards transparent, for washes and disabled text.
pub fn fade(color: Color, alpha: f32) -> Color {
    Color { a: color.a * alpha, ..color }
}

/// Mixes two colours; `t` of 1 gives `to`.
pub fn mix(from: Color, to: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);

    Color::from_rgba(
        from.r + (to.r - from.r) * t,
        from.g + (to.g - from.g) * t,
        from.b + (to.b - from.b) * t,
        from.a + (to.a - from.a) * t,
    )
}
