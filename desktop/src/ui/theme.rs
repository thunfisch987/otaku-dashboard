use gpui_kit::{FontWeight, Rgba, rgb};

pub const SANS: &str = "Bricolage Grotesque";
pub const MONO: &str = "DM Mono";

pub fn paper() -> Rgba {
    rgb(0xf2e8d5)
}
pub fn paper_2() -> Rgba {
    rgb(0xfbf5e8)
}
pub fn paper_3() -> Rgba {
    rgb(0xe7d9be)
}
pub fn ink() -> Rgba {
    rgb(0x19140f)
}
pub fn ink_2() -> Rgba {
    rgb(0x3b3128)
}
pub fn muted() -> Rgba {
    rgb(0x6f6255)
}
pub fn red() -> Rgba {
    rgb(0xde3a22)
}
pub fn red_2() -> Rgba {
    rgb(0xb72a17)
}
pub fn red_soft() -> Rgba {
    rgb(0xf7c9bd)
}
pub fn blue() -> Rgba {
    rgb(0x3d39ec)
}
pub fn blue_2() -> Rgba {
    rgb(0x2622b5)
}
pub fn blue_soft() -> Rgba {
    rgb(0xcdd0fb)
}
pub fn yellow() -> Rgba {
    rgb(0xf0b33c)
}
pub fn yellow_soft() -> Rgba {
    rgb(0xf9e2a8)
}
pub fn green() -> Rgba {
    rgb(0x1d7a58)
}
pub fn green_soft() -> Rgba {
    rgb(0xc4e4d2)
}
pub fn overlay() -> Rgba {
    rgb(0x19140f).opacity(0.62)
}
pub fn white() -> Rgba {
    rgb(0xffffff)
}

pub const BOLD: FontWeight = FontWeight::BOLD;
pub const SEMIBOLD: FontWeight = FontWeight::SEMIBOLD;
pub const MEDIUM: FontWeight = FontWeight::MEDIUM;
