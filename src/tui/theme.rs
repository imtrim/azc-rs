use ratatui::style::Color;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Theme {
    #[default]
    GruvboxDark,
    CatppuccinMocha,
    TokyoNight,
    GruvboxLight,
    Terminal,
}

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub bg: Color,
    pub fg: Color,
    pub border: Color,
    pub title: Color,
    pub header: Color,
    pub accent: Color,
    pub success: Color,
    pub warning: Color,
    pub error: Color,
    pub dim: Color,
    pub button_bg: Color,
    pub chip_fg: Color,
    pub count: Color,
}

impl Theme {
    pub const ALL: [Self; 5] =
        [Self::GruvboxDark, Self::CatppuccinMocha, Self::TokyoNight, Self::GruvboxLight, Self::Terminal];

    pub const fn label(self) -> &'static str {
        match self {
            Self::GruvboxDark => "Gruvbox Dark",
            Self::CatppuccinMocha => "Catppuccin Mocha",
            Self::TokyoNight => "Tokyo Night",
            Self::GruvboxLight => "Gruvbox Light",
            Self::Terminal => "Terminal",
        }
    }

    pub fn next(self) -> Self {
        let i = Self::ALL.iter().position(|t| *t == self).unwrap_or(0);
        Self::ALL[(i + 1) % Self::ALL.len()]
    }

    pub const fn palette(self) -> Palette {
        match self {
            Self::GruvboxDark => Palette {
                bg: Color::Rgb(29, 32, 33),
                fg: Color::Rgb(235, 219, 178),
                border: Color::Rgb(102, 92, 84),
                title: Color::Rgb(250, 189, 47),
                header: Color::Rgb(254, 128, 25),
                accent: Color::Rgb(131, 165, 152),
                success: Color::Rgb(184, 187, 38),
                warning: Color::Rgb(250, 189, 47),
                error: Color::Rgb(251, 73, 52),
                dim: Color::Rgb(146, 131, 116),
                button_bg: Color::Rgb(80, 73, 69),
                chip_fg: Color::Rgb(29, 32, 33),
                count: Color::Rgb(211, 134, 155),
            },
            Self::CatppuccinMocha => Palette {
                bg: Color::Rgb(30, 30, 46),
                fg: Color::Rgb(205, 214, 244),
                border: Color::Rgb(88, 91, 112),
                title: Color::Rgb(203, 166, 247),
                header: Color::Rgb(250, 179, 135),
                accent: Color::Rgb(137, 180, 250),
                success: Color::Rgb(166, 227, 161),
                warning: Color::Rgb(249, 226, 175),
                error: Color::Rgb(243, 139, 168),
                dim: Color::Rgb(127, 132, 156),
                button_bg: Color::Rgb(69, 71, 90),
                chip_fg: Color::Rgb(30, 30, 46),
                count: Color::Rgb(245, 194, 231),
            },
            Self::TokyoNight => Palette {
                bg: Color::Rgb(26, 27, 38),
                fg: Color::Rgb(192, 202, 245),
                border: Color::Rgb(65, 72, 104),
                title: Color::Rgb(187, 154, 247),
                header: Color::Rgb(255, 158, 100),
                accent: Color::Rgb(122, 162, 247),
                success: Color::Rgb(158, 206, 106),
                warning: Color::Rgb(224, 175, 104),
                error: Color::Rgb(247, 118, 142),
                dim: Color::Rgb(86, 95, 137),
                button_bg: Color::Rgb(41, 46, 66),
                chip_fg: Color::Rgb(26, 27, 38),
                count: Color::Rgb(125, 207, 255),
            },
            Self::GruvboxLight => Palette {
                bg: Color::Rgb(251, 241, 199),
                fg: Color::Rgb(60, 56, 54),
                border: Color::Rgb(168, 153, 132),
                title: Color::Rgb(175, 58, 3),
                header: Color::Rgb(181, 118, 20),
                accent: Color::Rgb(7, 102, 120),
                success: Color::Rgb(121, 116, 14),
                warning: Color::Rgb(181, 118, 20),
                error: Color::Rgb(157, 0, 6),
                dim: Color::Rgb(124, 111, 100),
                button_bg: Color::Rgb(213, 196, 161),
                chip_fg: Color::Rgb(251, 241, 199),
                count: Color::Rgb(143, 63, 113),
            },
            Self::Terminal => Palette {
                bg: Color::Reset,
                fg: Color::Reset,
                border: Color::DarkGray,
                title: Color::Yellow,
                header: Color::Magenta,
                accent: Color::Cyan,
                success: Color::Green,
                warning: Color::Yellow,
                error: Color::Red,
                dim: Color::DarkGray,
                button_bg: Color::DarkGray,
                chip_fg: Color::Black,
                count: Color::LightMagenta,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cycle_and_labels() {
        let mut t = Theme::default();
        for _ in 0..Theme::ALL.len() {
            assert!(!t.label().is_empty());
            let _ = t.palette();
            t = t.next();
        }
        assert_eq!(t, Theme::default());
    }
}
