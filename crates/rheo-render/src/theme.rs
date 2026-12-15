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

    /// For those who turned transparency off.
    pub fn opaque(self) -> Self {
        Self {
            surface: self.surface.with_opacity(100),
            ..self
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `color` over an opaque background.
    fn over(color: Color, background: Color) -> [f32; 3] {
        let ([r, g, b, opacity], behind) = (color.channels(), background.channels());
        let mix = |top: f32, below: f32| top * opacity + below * (1.0 - opacity);
        [mix(r, behind[0]), mix(g, behind[1]), mix(b, behind[2])]
    }

    /// As defined by WCAG.
    fn contrast(a: [f32; 3], b: [f32; 3]) -> f32 {
        let luminance = |color: [f32; 3]| {
            let linear = color.map(|c| {
                if c <= 0.04045 {
                    c / 12.92
                } else {
                    ((c + 0.055) / 1.055).powf(2.4)
                }
            });
            0.2126 * linear[0] + 0.7152 * linear[1] + 0.0722 * linear[2]
        };
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn text_can_be_read_over_any_wallpaper() {
        for (name, theme) in [("dark", Theme::DARK), ("light", Theme::LIGHT)] {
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
    fn opacity_can_be_removed() {
        assert_eq!(Theme::DARK.opaque().surface.channels()[3], 1.0);
        assert_eq!(Color::rgb(0xFF0000).channels(), [1.0, 0.0, 0.0, 1.0]);
    }
}
