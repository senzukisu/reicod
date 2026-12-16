//! Fonts shipped inside the binary: JetBrains Mono (SIL OFL 1.1, see
//! assets/fonts/OFL.txt) is the default editor and terminal font.

use std::borrow::Cow;

use gpui::App;

const FONTS: &[&[u8]] = &[
    include_bytes!("../../../assets/fonts/JetBrainsMono-Regular.ttf"),
    include_bytes!("../../../assets/fonts/JetBrainsMono-Bold.ttf"),
    include_bytes!("../../../assets/fonts/JetBrainsMono-Italic.ttf"),
    include_bytes!("../../../assets/fonts/JetBrainsMono-BoldItalic.ttf"),
];

pub fn load(cx: &mut App) {
    let fonts = FONTS.iter().map(|bytes| Cow::Borrowed(*bytes)).collect();
    if let Err(err) = cx.text_system().add_fonts(fonts) {
        log::error!("couldn't load bundled fonts: {err}");
    }
}
