/// Color with transparency.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Color {
    /// `0xRRGGBB`.
    pub rgb: u32,
    /// Opacity, from 0 to 100.
    pub opacity: u8,
}

impl Color {
    /// Opaque color from `0xRRGGBB`.
    pub const fn rgb(rgb: u32) -> Self {
        Self { rgb, opacity: 100 }
    }

    /// The same color with another opacity.
    pub const fn with_opacity(self, opacity: u8) -> Self {
        Self { opacity, ..self }
    }

    /// How it is seen over an opaque color.
    fn over(self, background: Self) -> Self {
        let ([r, g, b, opacity], behind) = (self.channels(), background.channels());
        let mix = |top: f32, below: f32| top * opacity + below * (1.0 - opacity);
        let mixed = [mix(r, behind[0]), mix(g, behind[1]), mix(b, behind[2])];
        Self::rgb(mixed.iter().fold(0, |rgb, channel| {
            rgb << 8 | (channel * 255.0).round() as u32
        }))
    }

    /// Red, green, blue and opacity, from 0 to 1.
    pub fn channels(self) -> [f32; 4] {
        let channel = |shift: u32| ((self.rgb >> shift) & 0xFF) as f32 / 255.0;
        let opacity = f32::from(self.opacity.min(100)) / 100.0;
        [channel(16), channel(8), channel(0), opacity]
    }
}

/// Colors chosen by the user in the high contrast mode of Windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SystemColors {
    /// Behind text.
    pub window: Color,
    /// Text.
    pub text: Color,
    /// Behind what is selected.
    pub highlight: Color,
    /// Text of what is selected.
    pub highlight_text: Color,
}

/// Colors by purpose; see `docs/design/design-system.md`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Theme {
    /// Behind everything.
    pub surface: Color,
    /// Under the mouse.
    pub raised: Color,
    /// Main text.
    pub text: Color,
    /// Secondary text.
    pub muted: Color,
    /// Behind what is active.
    pub accent: Color,
    /// Text of what is active.
    pub on_accent: Color,
    /// Border of what has the keyboard focus.
    pub focus: Color,
}

impl Theme {
    /// Light text on a dark surface.
    pub const DARK: Self = Self {
        surface: Color::rgb(0x1B1D21).with_opacity(90),
        raised: Color::rgb(0x3A3F48),
        text: Color::rgb(0xECEEF1),
        muted: Color::rgb(0xB4BAC4),
        accent: Color::rgb(0x5FB3A8),
        on_accent: Color::rgb(0x101214),
        focus: Color::rgb(0xFFFFFF),
    };

    /// Dark text on a light surface.
    pub const LIGHT: Self = Self {
        surface: Color::rgb(0xF6F7F9).with_opacity(92),
        raised: Color::rgb(0xFFFFFF),
        text: Color::rgb(0x1B1D21),
        muted: Color::rgb(0x4A515B),
        accent: Color::rgb(0x1F7A70),
        on_accent: Color::rgb(0xFFFFFF),
        focus: Color::rgb(0x000000),
    };

    /// Light text on pure black, which turns off the pixels of some screens.
    pub const AMOLED: Self = Self {
        surface: Color::rgb(0x000000),
        raised: Color::rgb(0x24272C),
        ..Self::DARK
    };

    /// The same theme with another color for what is active. Its text is the
    /// one that reads best over it.
    pub fn with_accent(self, accent: Color) -> Self {
        let inks = [Color::rgb(0x000000), Color::rgb(0xFFFFFF)];
        let [dark, light] = inks.map(|ink| contrast(ink, accent));
        Self {
            accent,
            on_accent: if dark >= light { inks[0] } else { inks[1] },
            ..self
        }
    }

    /// Only the colors that the user chose, never translucent.
    pub fn high_contrast(colors: SystemColors) -> Self {
        Self {
            surface: colors.window,
            raised: colors.window,
            text: colors.text,
            muted: colors.text,
            accent: colors.highlight,
            on_accent: colors.highlight_text,
            focus: colors.text,
        }
    }

    /// The accent to draw something over `surface` and whatever is behind it, or
    /// the color of the text if it would not be told apart well enough.
    pub fn accent_over(self, surface: Color, least: f32) -> Color {
        let behind = [0x000000, 0xFFFFFF].map(|rgb| surface.over(Color::rgb(rgb)));
        let legible = behind.map(|behind| contrast(self.accent, behind) >= least);
        if legible == [true; 2] {
            self.accent
        } else {
            self.text
        }
    }

    /// For those who turned transparency off.
    pub fn opaque(self) -> Self {
        Self {
            surface: self.surface.with_opacity(100),
            ..self
        }
    }
}

/// How well one color is told apart from another, from 1 to 21, as defined by
/// WCAG. Both count as opaque.
pub fn contrast(a: Color, b: Color) -> f32 {
    let luminance = |color: Color| {
        let [red, green, blue, _] = color.channels().map(|c| {
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        });
        0.2126 * red + 0.7152 * green + 0.0722 * blue
    };
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `color` over an opaque background.
    fn over(color: Color, background: Color) -> Color {
        color.over(background)
    }

    #[test]
    fn text_can_be_read_over_any_wallpaper() {
        for (name, theme) in [
            ("dark", Theme::DARK),
            ("light", Theme::LIGHT),
            ("amoled", Theme::AMOLED),
        ] {
            for wallpaper in [0x000000, 0xFFFFFF] {
                let surface = over(theme.surface, Color::rgb(wallpaper));
                for (what, ink) in [("text", theme.text), ("muted", theme.muted)] {
                    let ratio = contrast(over(ink, ink), surface);
                    assert!(ratio >= 4.5, "{name} {what} {wallpaper:06x}: {ratio}");
                }
                let focus = contrast(over(theme.focus, theme.focus), surface);
                assert!(focus >= 3.0, "{name} focus: {focus}");
            }
            for (what, ink, behind) in [
                ("active", theme.on_accent, theme.accent),
                ("hovered", theme.text, theme.raised),
                ("hovered muted", theme.muted, theme.raised),
            ] {
                let ratio = contrast(over(ink, ink), over(behind, behind));
                assert!(ratio >= 4.5, "{name} {what}: {ratio}");
            }
        }
    }

    #[test]
    fn any_color_can_be_the_accent() {
        // Enough steps to find the worst ones.
        let levels = || (0..=0xFF).step_by(15);
        for (red, green, blue) in
            levels().flat_map(|r| levels().flat_map(move |g| levels().map(move |b| (r, g, b))))
        {
            let accent = Color::rgb(red << 16 | green << 8 | blue);
            let theme = Theme::DARK.with_accent(accent);
            let ratio = contrast(theme.on_accent, theme.accent);
            assert!(ratio >= 4.5, "{accent:?}: {ratio}");
        }
    }

    #[test]
    fn the_accent_is_drawn_only_where_it_is_seen() {
        for theme in [Theme::DARK, Theme::LIGHT, Theme::AMOLED] {
            for accent in [theme.accent, theme.surface, Color::rgb(0x808080)] {
                let ink = theme.with_accent(accent).accent_over(theme.surface, 3.0);
                for wallpaper in [0x000000, 0xFFFFFF] {
                    let surface = over(theme.surface, Color::rgb(wallpaper));
                    assert!(contrast(over(ink, ink), surface) >= 3.0);
                }
            }
        }
        let accent = Theme::DARK.accent;
        assert_eq!(Theme::DARK.accent_over(Theme::DARK.surface, 4.5), accent);
    }

    #[test]
    fn opacity_can_be_removed() {
        assert_eq!(Theme::DARK.opaque().surface.channels()[3], 1.0);
        assert_eq!(Color::rgb(0xFF0000).channels(), [1.0, 0.0, 0.0, 1.0]);
    }
}
