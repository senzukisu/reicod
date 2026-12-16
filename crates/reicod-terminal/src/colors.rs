//! Turning terminal colors (named, 256-color index, true color) into RGB.

use alacritty_terminal::term::color::Colors;
use alacritty_terminal::vte::ansi::{Color, NamedColor};

pub use alacritty_terminal::vte::ansi::Rgb;

/// Colors the terminal starts with; programs may override them via OSC.
#[derive(Debug, Clone, PartialEq)]
pub struct Palette {
    /// The 16 ANSI colors: 8 normal, then 8 bright.
    pub ansi: [Rgb; 16],
    pub foreground: Rgb,
    pub background: Rgb,
    pub cursor: Rgb,
}

const fn rgb(hex: u32) -> Rgb {
    Rgb {
        r: (hex >> 16) as u8,
        g: (hex >> 8) as u8,
        b: hex as u8,
    }
}

impl Palette {
    pub fn dark() -> Self {
        Self {
            ansi: [
                rgb(0x1e2127),
                rgb(0xe06c75),
                rgb(0x98c379),
                rgb(0xd19a66),
                rgb(0x61afef),
                rgb(0xc678dd),
                rgb(0x56b6c2),
                rgb(0xabb2bf),
                rgb(0x5c6370),
                rgb(0xe06c75),
                rgb(0x98c379),
                rgb(0xe5c07b),
                rgb(0x61afef),
                rgb(0xc678dd),
                rgb(0x56b6c2),
                rgb(0xffffff),
            ],
            foreground: rgb(0xc8ccd4),
            background: rgb(0x1b1d23),
            cursor: rgb(0x74ade8),
        }
    }

    pub fn light() -> Self {
        Self {
            ansi: [
                rgb(0x24292f),
                rgb(0xcf222e),
                rgb(0x116329),
                rgb(0x9a6700),
                rgb(0x0969da),
                rgb(0x8250df),
                rgb(0x1b7c83),
                rgb(0x6e7781),
                rgb(0x57606a),
                rgb(0xa40e26),
                rgb(0x1a7f37),
                rgb(0x633c01),
                rgb(0x218bff),
                rgb(0xa475f9),
                rgb(0x3192aa),
                rgb(0x8c959f),
            ],
            foreground: rgb(0x1f2328),
            background: rgb(0xffffff),
            cursor: rgb(0x0969da),
        }
    }

    /// RGB for a cell color. `overrides` are colors the program set itself.
    pub fn resolve(&self, color: Color, overrides: &Colors) -> Rgb {
        match color {
            Color::Spec(rgb) => rgb,
            Color::Indexed(ix) => overrides[ix as usize].unwrap_or_else(|| self.indexed(ix)),
            Color::Named(name) => overrides[name].unwrap_or_else(|| self.named(name)),
        }
    }

    /// The xterm 256-color table: 16 ANSI, a 6×6×6 cube, 24 grays.
    pub fn indexed(&self, ix: u8) -> Rgb {
        match ix {
            0..=15 => self.ansi[ix as usize],
            16..=231 => {
                let ix = ix - 16;
                let level = |v: u8| if v == 0 { 0 } else { v * 40 + 55 };
                Rgb {
                    r: level(ix / 36),
                    g: level(ix / 6 % 6),
                    b: level(ix % 6),
                }
            }
            232..=255 => {
                let v = (ix - 232) * 10 + 8;
                Rgb { r: v, g: v, b: v }
            }
        }
    }

    fn named(&self, name: NamedColor) -> Rgb {
        use NamedColor::*;
        match name {
            Foreground | BrightForeground => self.foreground,
            DimForeground => dim(self.foreground),
            Background => self.background,
            Cursor => self.cursor,
            DimBlack | DimRed | DimGreen | DimYellow | DimBlue | DimMagenta | DimCyan
            | DimWhite => dim(self.ansi[name as usize - DimBlack as usize]),
            // the 16 ANSI names are 0..16
            other => self.ansi[(other as usize).min(15)],
        }
    }
}

fn dim(c: Rgb) -> Rgb {
    let f = |v: u8| (v as u16 * 2 / 3) as u8;
    Rgb {
        r: f(c.r),
        g: f(c.g),
        b: f(c.b),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xterm_256_table() {
        let p = Palette::dark();
        assert_eq!(p.indexed(1), p.ansi[1]);
        assert_eq!(p.indexed(16), Rgb { r: 0, g: 0, b: 0 });
        assert_eq!(p.indexed(196), Rgb { r: 255, g: 0, b: 0 });
        assert_eq!(
            p.indexed(231),
            Rgb {
                r: 255,
                g: 255,
                b: 255
            }
        );
        assert_eq!(p.indexed(232), Rgb { r: 8, g: 8, b: 8 });
        assert_eq!(
            p.indexed(255),
            Rgb {
                r: 238,
                g: 238,
                b: 238
            }
        );
    }

    #[test]
    fn program_overrides_win() {
        let p = Palette::dark();
        let mut overrides = Colors::default();
        assert_eq!(
            p.resolve(Color::Named(NamedColor::Red), &overrides),
            p.ansi[1]
        );
        assert_eq!(
            p.resolve(Color::Named(NamedColor::BrightBlue), &overrides),
            p.ansi[12]
        );
        overrides[NamedColor::Red] = Some(rgb(0x123456));
        assert_eq!(
            p.resolve(Color::Named(NamedColor::Red), &overrides),
            rgb(0x123456)
        );
        assert_eq!(p.resolve(Color::Indexed(1), &overrides), rgb(0x123456));
    }
}
