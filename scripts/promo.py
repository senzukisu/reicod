"""Renders the ReiCod promo clip: assets/promo/reicod-promo.mp4 and .gif.

The frames are drawn here with Pillow in ReiCod's own colors and fonts, so
the clip can be rebuilt without screen recording. Needs Pillow and ffmpeg.

    python scripts/promo.py
"""

import math
import os
import subprocess
import sys
from pathlib import Path

from PIL import Image, ImageDraw, ImageFilter, ImageFont

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "assets" / "promo"
W, H, FPS = 1280, 720, 60
WIN_FONTS = Path(os.environ.get("WINDIR", "C:/Windows")) / "Fonts"

# ReiCod Dark
BG = (0x1B, 0x1D, 0x23)
PANEL = (0x1F, 0x21, 0x28)
TITLE = (0x17, 0x19, 0x1E)
BORDER = (0x2C, 0x2F, 0x38)
TEXT = (0xDC, 0xDF, 0xE4)
MUTED = (0x8B, 0x91, 0x9E)
ACCENT = (0x74, 0xAD, 0xE8)
HOVER = (0x2A, 0x2D, 0x36)
SELECTED = (0x32, 0x37, 0x45)
ACTIVE_LINE = (0x22, 0x25, 0x2D)
LINE_NO = (0x4E, 0x54, 0x63)
SYNTAX = {
    "kw": (0xB4, 0x77, 0xCF),
    "fn": (0x73, 0xAD, 0xE9),
    "ty": (0x6E, 0xB4, 0xBF),
    "str": (0xA1, 0xC1, 0x81),
    "num": (0xD1, 0x9A, 0x66),
    "com": (0x6B, 0x72, 0x7F),
    "mac": (0x6E, 0xB4, 0xBF),
    "p": (0xAC, 0xB2, 0xBE),
    "t": TEXT,
}


def font(name, size):
    return ImageFont.truetype(str(name), size)


MONO = font(ROOT / "assets/fonts/JetBrainsMono-Regular.ttf", 15)
MONO_B = font(ROOT / "assets/fonts/JetBrainsMono-Bold.ttf", 15)
UI = font(WIN_FONTS / "segoeui.ttf", 14)
UI_S = font(WIN_FONTS / "segoeui.ttf", 12)
UI_SB = font(WIN_FONTS / "seguisb.ttf", 14)
BIG = font(WIN_FONTS / "seguisb.ttf", 64)
MID = font(WIN_FONTS / "segoeuil.ttf", 26)
HEAD = font(WIN_FONTS / "seguisb.ttf", 30)
ICON = Image.open(ROOT / "assets/icon.png").convert("RGBA")

# --- the code that gets typed: (kind, text) tokens per line ---
CODE = [
    [("com", "// notes.rs — a backlink index in a dozen lines")],
    [("kw", "use "), ("ty", "std"), ("p", "::"), ("ty", "collections"), ("p", "::"), ("ty", "HashMap"), ("p", ";")],
    [],
    [("kw", "pub struct "), ("ty", "Backlinks"), ("p", " {")],
    [("t", "    by_note"), ("p", ": "), ("ty", "HashMap"), ("p", "<"), ("ty", "String"), ("p", ", "), ("ty", "Vec"), ("p", "<"), ("ty", "String"), ("p", ">>,")],
    [("p", "}")],
    [],
    [("kw", "impl "), ("ty", "Backlinks"), ("p", " {")],
    [("kw", "    pub fn "), ("fn", "add"), ("p", "(&"), ("kw", "mut "), ("t", "self"), ("p", ", "), ("t", "from"), ("p", ": &"), ("ty", "str"), ("p", ", "), ("t", "to"), ("p", ": &"), ("ty", "str"), ("p", ") {")],
    [("t", "        self"), ("p", "."), ("t", "by_note"), ("p", "."), ("fn", "entry"), ("p", "("), ("t", "to"), ("p", "."), ("fn", "into"), ("p", "())")],
    [("p", "            ."), ("fn", "or_default"), ("p", "()")],
    [("p", "            ."), ("fn", "push"), ("p", "("), ("t", "from"), ("p", "."), ("fn", "into"), ("p", "());")],
    [("p", "    }")],
    [],
    [("kw", "    pub fn "), ("fn", "count"), ("p", "(&"), ("t", "self"), ("p", ", "), ("t", "note"), ("p", ": &"), ("ty", "str"), ("p", ") -> "), ("ty", "usize"), ("p", " {")],
    [("t", "        self"), ("p", "."), ("t", "by_note"), ("p", "."), ("fn", "get"), ("p", "("), ("t", "note"), ("p", ")."), ("fn", "map_or"), ("p", "("), ("num", "0"), ("p", ", "), ("ty", "Vec"), ("p", "::"), ("fn", "len"), ("p", ")")],
    [("p", "    }")],
    [("p", "}")],
]
# typed text includes the line breaks
TOTAL_CHARS = sum(len(t) for line in CODE for _, t in line) + len(CODE) - 1

TREE = [
    ("▾ reicod", 0, False),
    ("▾ crates", 1, False),
    ("▸ reicod-app", 2, False),
    ("▸ reicod-editor", 2, False),
    ("▾ reicod-notes", 2, False),
    ("lib.rs", 3, False),
    ("notes.rs", 3, True),
    ("▸ docs", 1, False),
    ("Cargo.toml", 1, False),
    ("README.md", 1, False),
]


def ease(x):
    x = max(0.0, min(1.0, x))
    return 1 - (1 - x) ** 3


def phase(t, start, length):
    return ease((t - start) / length)


def back(x):
    """Ease-out with a small overshoot, for things that pop in."""
    x = max(0.0, min(1.0, x))
    c = 1.4
    return 1 + (c + 1) * (x - 1) ** 3 + c * (x - 1) ** 2


def rise(img, t, start, draw, dur=0.55, dy=22):
    """Draws onto a transparent layer, then slides it up and fades it in."""
    k = ease((t - start) / dur)
    if k <= 0:
        return
    layer = Image.new("RGBA", img.size, (0, 0, 0, 0))
    draw(layer, ImageDraw.Draw(layer))
    if k < 1:
        layer = layer.transform(img.size, Image.AFFINE, (1, 0, 0, 0, 1, -dy * (1 - k)), Image.BICUBIC)
        layer.putalpha(layer.getchannel("A").point(lambda v: int(v * k)))
    img.alpha_composite(layer)


def pop(img, k, origin, draw):
    """Opens a window or menu from `origin`: scale 0.94 → 1 with overshoot, plus fade."""
    if k <= 0:
        return
    layer = Image.new("RGBA", img.size, (0, 0, 0, 0))
    draw(layer)
    if k < 1:
        scale = 0.94 + 0.06 * back(k)
        ox, oy = origin
        # inverse map: source = (dest - origin) / scale + origin
        a = 1 / scale
        layer = layer.transform(img.size, Image.AFFINE, (a, 0, ox - ox * a, 0, a, oy - oy * a), Image.BICUBIC)
        fade = ease(k * 1.6)
        layer.putalpha(layer.getchannel("A").point(lambda v: int(v * fade)))
    img.alpha_composite(layer)


SYM = font(WIN_FONTS / "seguisym.ttf", 13)
SYMBOLS = set("☰▣⎇▾▸⌕⌄✓✕☐—")


def text(d, xy, s, fill=TEXT, f=UI, anchor="la"):
    """Text with a leading UI symbol drawn in Segoe UI Symbol (Segoe UI lacks them)."""
    if s and s[0] in SYMBOLS and f is not MONO and f is not MONO_B:
        head, rest = s.split(" ", 1) if " " in s else (s, "")
        if anchor[0] == "l" and rest:
            d.text(xy, head, fill=fill, font=SYM, anchor=anchor)
            x = xy[0] + d.textlength(head + " ", font=SYM)
            d.text((x, xy[1]), rest, fill=fill, font=f, anchor=anchor)
            return
        if not rest:
            d.text(xy, s, fill=fill, font=SYM, anchor=anchor)
            return
    d.text(xy, s, fill=fill, font=f, anchor=anchor)


def blend(a, b, k):
    return tuple(int(a[i] + (b[i] - a[i]) * k) for i in range(3))


# --- the main window ---

def draw_window(img, t, typed_chars, terminal=0.0, branch="main", avatar=True, title_extra=None, update=None):
    d = ImageDraw.Draw(img)
    d.rectangle([0, 0, W, H], fill=BG)

    # title bar
    d.rectangle([0, 0, W, 34], fill=TITLE)
    d.line([0, 34, W, 34], fill=BORDER)
    text(d, (14, 17), "☰", MUTED, UI, "lm")
    text(d, (40, 17), "reicod", TEXT, UI, "lm")
    text(d, (100, 17), "▣ main", MUTED, UI, "lm")
    text(d, (160, 17), "/", BORDER, UI, "lm")
    text(d, (174, 17), f"⎇ {branch}", MUTED if title_extra != "branch" else TEXT, UI, "lm")
    if title_extra == "branch":
        d.rounded_rectangle([168, 6, 250, 28], 5, fill=SELECTED)
        text(d, (174, 17), f"⎇ {branch}", TEXT, UI, "lm")
    # update pill: ("available" | "downloading" | "ready", fraction)
    if update:
        kind, fraction = update
        if kind == "downloading":
            label = f"Downloading {int(fraction * 100)}%"
            wdt = d.textlength(label, font=UI_S) + 130
            box = (W - 186 - wdt, 6, W - 186, 28)
            d.rounded_rectangle(box, 11, fill=SELECTED)
            text(d, (box[0] + 12, 17), label, TEXT, UI_S, "lm")
            bar = (box[2] - 102, 15, box[2] - 12, 19)
            d.rounded_rectangle(bar, 2, fill=BORDER)
            d.rounded_rectangle((bar[0], bar[1], bar[0] + max(4, int((bar[2] - bar[0]) * fraction)), bar[3]), 2, fill=ACCENT)
        else:
            label = "⬆ Update to 0.3" if kind == "available" else "⟳ Restart to update"
            wdt = d.textlength(label, font=UI_S) + 28
            box = (W - 186 - wdt, 6, W - 186, 28)
            d.rounded_rectangle(box, 11, fill=ACCENT)
            d.text(((box[0] + box[2]) / 2, 17), label, fill=BG, font=UI_S, anchor="mm")
    # avatar
    if avatar:
        d.ellipse([W - 175, 6, W - 153, 28], fill=(0x3C, 0x6E, 0xA8))
        text(d, (W - 164, 17), "S", TEXT, UI_SB, "mm")
    for i, glyph in enumerate(["—", "☐", "✕"]):
        text(d, (W - 115 + i * 46, 17), glyph, MUTED, UI, "mm")

    # file tree
    d.rectangle([0, 35, 230, H - 24], fill=PANEL)
    d.line([230, 35, 230, H - 24], fill=BORDER)
    for i, (name, depth, active) in enumerate(TREE):
        y = 50 + i * 26
        if active:
            d.rectangle([4, y - 10, 226, y + 12], fill=SELECTED)
        text(d, (14 + depth * 14, y), name, TEXT if active else MUTED, UI, "lm")

    # tabs
    d.rectangle([231, 35, W, 67], fill=PANEL)
    d.line([231, 67, W, 67], fill=BORDER)
    d.rectangle([231, 35, 361, 67], fill=BG)
    text(d, (248, 51), "notes.rs", TEXT, UI, "lm")
    text(d, (340, 51), "●" if typed_chars < TOTAL_CHARS else "×", MUTED, UI_S, "mm")
    text(d, (378, 51), "lib.rs", MUTED, UI, "lm")

    # code
    term_h = int(260 * terminal)
    bottom = H - 24 - term_h
    left = 300
    line_h = 24
    remaining = typed_chars
    cursor = None
    for row, line in enumerate(CODE):
        y = 82 + row * line_h
        if y > bottom - 10:
            break
        line_len = sum(len(s) for _, s in line)
        on_line = remaining > 0 or row == 0
        if cursor is None and remaining <= line_len:
            d.rectangle([231, y - 2, W, y + line_h - 4], fill=ACTIVE_LINE)
        text(d, (left - 22, y + 9), str(row + 1), LINE_NO, MONO, "rm")
        x = left
        for kind, s in line:
            if remaining <= 0:
                break
            part = s[: max(0, remaining)]
            remaining -= len(part)
            text(d, (x, y + 9), part, SYNTAX[kind], MONO_B if kind == "kw" else MONO, "lm")
            x += d.textlength(part, font=MONO)
        if cursor is None and remaining <= 0 and on_line:
            cursor = (x, y)
        if remaining > 0:
            remaining -= 1  # newline
    if cursor and int(t * 2) % 2 == 0:
        d.rectangle([cursor[0], cursor[1] - 1, cursor[0] + 2, cursor[1] + 19], fill=ACCENT)

    # terminal panel
    if terminal > 0:
        top = H - 24 - term_h
        d.rectangle([231, top, W, H - 24], fill=PANEL)
        d.line([231, top, W, top], fill=BORDER)
        text(d, (248, top + 16), "pwsh", TEXT, UI, "lm")
        text(d, (300, top + 16), "+", MUTED, UI, "lm")
        lines = [
            (MUTED, "PS C:\\dev\\reicod> ", TEXT, "cargo test -p reicod-notes"),
            (MUTED, "   Compiling ", TEXT, "reicod-notes v0.2.2"),
            (MUTED, "    Finished ", TEXT, "`test` profile in 1.84s"),
            (TEXT, "running 3 tests", None, ""),
            (TEXT, "test backlinks::counts ... ", SYNTAX["str"], "ok"),
            (TEXT, "test backlinks::adds ... ", SYNTAX["str"], "ok"),
            (TEXT, "test result: ", SYNTAX["str"], "ok. 3 passed; 0 failed"),
        ]
        shown = int((t - 9.6) * 9) if t > 9.6 else 0
        for i, (c1, s1, c2, s2) in enumerate(lines[: max(0, shown)]):
            y = top + 44 + i * 22
            text(d, (248, y), s1, c1, MONO, "lm")
            if c2:
                text(d, (248 + d.textlength(s1, font=MONO), y), s2, c2, MONO, "lm")

    # status bar
    d.rectangle([0, H - 24, W, H], fill=PANEL)
    d.line([0, H - 24, W, H - 24], fill=BORDER)
    text(d, (12, H - 12), "crates/reicod-notes/src/notes.rs", MUTED, UI_S, "lm")
    text(d, (W - 12, H - 12), "Rust   UTF-8   LF   Ln 18, Col 2", MUTED, UI_S, "rm")
    return d


def shadow_box(img, box, radius=10):
    layer = Image.new("RGBA", img.size, (0, 0, 0, 0))
    ld = ImageDraw.Draw(layer)
    x0, y0, x1, y1 = box
    ld.rounded_rectangle([x0 - 4, y0 + 6, x1 + 4, y1 + 14], radius + 4, fill=(0, 0, 0, 120))
    layer = layer.filter(ImageFilter.GaussianBlur(14))
    img.alpha_composite(layer)
    d = ImageDraw.Draw(img)
    d.rounded_rectangle(box, radius, fill=PANEL, outline=BORDER)
    return d


def palette(img, t, appear):
    if appear <= 0:
        return
    y = 60
    box = (W // 2 - 300, y, W // 2 + 300, y + 230)
    d = shadow_box(img, box)
    query = "terminal"[: max(0, int((t - 8.3) * 14))]
    text(d, (box[0] + 18, y + 24), query or "Type a command…", TEXT if query else MUTED, UI, "lm")
    d.line([box[0], y + 46, box[2], y + 46], fill=BORDER)
    items = [("Toggle terminal", "Ctrl+`"), ("New terminal", "Ctrl+Shift+`"), ("Switch branch", ""), ("Sign in with GitHub", "")]
    if not query:
        items = [("Open file…", "Ctrl+P"), ("Toggle terminal", "Ctrl+`"), ("Switch branch", ""), ("Settings", "Ctrl+,"), ("Toggle theme", "Ctrl+K Ctrl+T")]
    for i, (name, keys) in enumerate(items[:5]):
        iy = y + 64 + i * 32
        if i == 0:
            d.rounded_rectangle([box[0] + 6, iy - 13, box[2] - 6, iy + 15], 5, fill=SELECTED)
        text(d, (box[0] + 18, iy), name, TEXT, UI, "lm")
        if keys:
            text(d, (box[2] - 18, iy), keys, MUTED, UI_S, "rm")


def branch_picker(img, t, appear):
    if appear <= 0:
        return
    box = (90, 40, 640, 370)
    d = shadow_box(img, box)
    tabs = [("Branches", True), ("Stashes", False), ("Worktrees", False)]
    x = box[0] + 12
    for name, on in tabs:
        wdt = d.textlength(name, font=UI) + 22
        if on:
            d.rounded_rectangle([x, 50, x + wdt, 74], 5, fill=SELECTED)
        text(d, (x + 11, 62), name, TEXT if on else MUTED, UI, "lm")
        x += wdt + 4
    query = "notes-index"[: max(0, int((t - 12.4) * 12))]
    text(d, (box[0] + 16, 100), query or "Switch or type to create a branch…", TEXT if query else MUTED, UI, "lm")
    d.line([box[0], 118, box[2], 118], fill=BORDER)
    text(d, (box[0] + 16, 134), "Local branches", MUTED, UI_S, "lm")
    rows = [
        ("+", f"Create branch \"{query}\"", None) if query else None,
        ("✓", "main", "Senzuki • 2 h ago • Installer"),
        ("", "terminal", "Senzuki • 3 d ago • Terminal"),
        ("", "find-replace", "Senzuki • 5 d ago • Find and replace"),
    ]
    rows = [r for r in rows if r]
    for i, (mark, name, detail) in enumerate(rows):
        iy = 160 + i * 46
        if i == 0:
            d.rounded_rectangle([box[0] + 6, iy - 6, box[2] - 6, iy + (36 if detail else 26)], 6, fill=SELECTED)
        text(d, (box[0] + 18, iy + 4), mark, ACCENT, UI, "lt")
        text(d, (box[0] + 40, iy + 2), name, TEXT, UI, "lt")
        if detail:
            text(d, (box[0] + 40, iy + 21), detail, MUTED, UI_S, "lt")


def settings_window(img, t, appear):
    if appear <= 0:
        return
    box = (170, 70, 1110, 660)
    d = shadow_box(img, box, 12)
    x0, y0, x1, y1 = box
    d.rounded_rectangle([x0, y0, x0 + 230, y1], 12, fill=TITLE)
    d.rectangle([x0 + 220, y0, x0 + 230, y1], fill=TITLE)
    d.line([x0 + 230, y0, x0 + 230, y1], fill=BORDER)
    text(d, (x0 + 18, y0 + 26), "⌕ Search settings…", MUTED, UI, "lm")
    pages = ["Appearance", "Editor", "Languages", "Terminal", "Shortcuts", "Extensions", "AI agents", "About ReiCod"]
    for i, p in enumerate(pages):
        py = y0 + 70 + i * 32
        if p == "Shortcuts":
            d.rounded_rectangle([x0 + 8, py - 13, x0 + 222, py + 15], 5, fill=SELECTED)
        text(d, (x0 + 22, py), p, TEXT if p == "Shortcuts" else MUTED, UI, "lm")

    cx = x0 + 262
    text(d, (cx, y0 + 34), "Keyboard shortcuts", TEXT, HEAD, "lm")
    text(d, (cx, y0 + 82), "PRESET", MUTED, UI_S, "lm")
    preset = "VS Code" if t < 16.2 else "JetBrains (IntelliJ, PyCharm, RustRover…)"
    text(d, (cx, y0 + 112), "Base keymap", TEXT, UI, "lm")
    text(d, (cx, y0 + 132), "Familiar shortcuts from VS Code, JetBrains or Sublime Text.", MUTED, UI_S, "lm")
    dd = (x1 - 330, y0 + 106, x1 - 30, y0 + 138)
    d.rounded_rectangle(dd, 6, fill=BG, outline=ACCENT if 15.4 < t < 16.4 else BORDER)
    text(d, (dd[0] + 12, y0 + 122), preset, TEXT, UI, "lm")
    text(d, (dd[2] - 14, y0 + 122), "⌄", MUTED, UI, "rm")

    jb = t >= 16.2
    rows = [
        ("Command palette", "Ctrl+Shift+A" if jb else "Ctrl+Shift+P"),
        ("Open file", "Ctrl+Shift+N" if jb else "Ctrl+P"),
        ("Toggle terminal", "Alt+F12" if jb else "Ctrl+`"),
        ("Delete line", "Ctrl+Y" if jb else "Ctrl+Shift+K"),
        ("Duplicate line", "Ctrl+D" if jb else "Shift+Alt+↓"),
        ("Move line up", "Ctrl+Shift+↑" if jb else "Alt+↑"),
        ("Settings", "Ctrl+Alt+S" if jb else "Ctrl+,"),
    ]
    text(d, (cx, y0 + 176), "COMMANDS", MUTED, UI_S, "lm")
    flash = max(0.0, 1 - abs(t - 16.5) * 2) if jb else 0
    for i, (name, keys) in enumerate(rows):
        ry = y0 + 210 + i * 46
        d.line([cx, ry - 18, x1 - 30, ry - 18], fill=BORDER)
        text(d, (cx, ry + 4), name, TEXT, UI, "lm")
        kw = d.textlength(keys, font=MONO) + 18
        kb = (x1 - 30 - kw, ry - 9, x1 - 30, ry + 17)
        d.rounded_rectangle(kb, 4, fill=blend(SELECTED, ACCENT, flash * 0.5), outline=BORDER)
        text(d, ((kb[0] + kb[2]) / 2, ry + 4), keys, TEXT, MONO, "mm")


def backdrop(img):
    d = ImageDraw.Draw(img)
    for y in range(0, H, 4):
        d.rectangle([0, y, W, y + 4], fill=blend((0x15, 0x17, 0x1C), (0x1E, 0x24, 0x33), y / H))


def icon_pop(img, t, start, size, center):
    k = (t - start) / 0.6
    if k <= 0:
        return
    s_ = max(1, int(size * (0.6 + 0.4 * back(k))))
    icon = ICON.resize((s_, s_), Image.LANCZOS)
    a = ease(k * 1.5)
    icon.putalpha(icon.getchannel("A").point(lambda v: int(v * a)))
    # soft glow behind the icon
    glow = Image.new("RGBA", img.size, (0, 0, 0, 0))
    gd = ImageDraw.Draw(glow)
    r = int(size * 0.9)
    gd.ellipse([center[0] - r, center[1] - r, center[0] + r, center[1] + r], fill=(0x74, 0x6A, 0xE8, int(70 * a)))
    img.alpha_composite(glow.filter(ImageFilter.GaussianBlur(50)))
    img.alpha_composite(icon, (center[0] - s_ // 2, center[1] - s_ // 2))


def intro(img, t):
    backdrop(img)
    icon_pop(img, t, 0.1, 160, (W // 2, 245))
    rise(img, t, 0.55, lambda L, d: d.text((W // 2, 420), "ReiCod", fill=TEXT, font=BIG, anchor="mm"))
    rise(img, t, 0.9, lambda L, d: d.text((W // 2, 490), "Your code and the notes about it, in one fast window",
                                           fill=MUTED, font=MID, anchor="mm"))


def outro(img, t):
    backdrop(img)
    icon_pop(img, t, 0.0, 110, (W // 2, 205))
    rise(img, t, 0.2, lambda L, d: d.text((W // 2, 320), "ReiCod 0.2.2", fill=TEXT, font=HEAD, anchor="mm"))
    feats = "Rust + GPU UI  ·  29 languages  ·  terminal  ·  git branches  ·  RU / EN"
    rise(img, t, 0.35, lambda L, d: d.text((W // 2, 370), feats, fill=MUTED, font=UI_SB, anchor="mm"))

    def button(layer):
        d = ImageDraw.Draw(layer)
        d.rounded_rectangle((W // 2 - 190, 420, W // 2 + 190, 474), 10, fill=ACCENT)
        d.text((W // 2, 447), "Download for Windows", fill=BG, font=UI_SB, anchor="mm")

    pop(img, (t - 0.55) / 0.5, (W // 2, 447), button)
    rise(img, t, 0.8, lambda L, d: d.text((W // 2, 510), "github.com/senzukisu/reicod", fill=MUTED, font=UI, anchor="mm"))


def caption(img, s, t, start, end):
    """Lower-third caption that slides in for a scene."""
    if not (start <= t <= end):
        return
    k = min(phase(t, start, 0.4), 1 - phase(t, end - 0.4, 0.4))
    if k <= 0:
        return
    layer = Image.new("RGBA", img.size, (0, 0, 0, 0))
    ld = ImageDraw.Draw(layer)
    wdt = ld.textlength(s, font=UI_SB) + 44
    x0 = W - 40 - wdt
    y0 = H - 92 + int(14 * (1 - k))
    ld.rounded_rectangle([x0, y0, x0 + wdt, y0 + 40], 20, fill=(0x74, 0xAD, 0xE8, int(235 * k)))
    ld.text((x0 + wdt / 2, y0 + 20), s, fill=(0x15, 0x17, 0x1C, int(255 * k)), font=UI_SB, anchor="mm")
    img.alpha_composite(layer)


def account_menu(img, appear):
    if appear <= 0:
        return
    box = (W - 330, 40, W - 30, 298)
    d = shadow_box(img, box)
    x0 = box[0]
    d.ellipse([x0 + 16, 54, x0 + 52, 90], fill=(0x3C, 0x6E, 0xA8))
    text(d, (x0 + 34, 72), "S", TEXT, UI_SB, "mm")
    text(d, (x0 + 64, 62), "senzukisu", TEXT, UI, "lm")
    text(d, (x0 + 64, 81), "GitHub profile", MUTED, UI_S, "lm")
    d.line([x0, 102, box[2], 102], fill=BORDER)
    items = [("Settings", "Ctrl+,"), ("Keymap", ""), ("Toggle theme", "Ctrl+K Ctrl+T"), ("Extensions", "")]
    for k, (name, keys) in enumerate(items):
        y = 122 + k * 32
        if k == 1:
            d.rounded_rectangle([x0 + 6, y - 13, box[2] - 6, y + 15], 5, fill=HOVER)
        text(d, (x0 + 18, y), name, TEXT, UI, "lm")
        text(d, (box[2] - 18, y), keys, MUTED, UI_S, "rm")
    d.line([x0, 250, box[2], 250], fill=BORDER)
    text(d, (x0 + 18, 272), "Sign out", TEXT, UI, "lm")


def desktop(img):
    d = ImageDraw.Draw(img)
    for y in range(0, H, 4):
        d.rectangle([0, y, W, y + 4], fill=blend((0x22, 0x1E, 0x3A), (0x12, 0x2A, 0x3A), y / H))


def installer(img, t):
    """The setup window (drawn over `desktop`)."""
    box = (W // 2 - 300, 150, W // 2 + 300, 570)
    d = shadow_box(img, box, 12)
    x0, y0, x1, y1 = box
    d.rounded_rectangle(box, 12, fill=BG, outline=BORDER)
    text(d, (x0 + 16, y0 + 18), "ReiCod Setup", MUTED, UI_S, "lm")
    text(d, (x1 - 22, y0 + 18), "✕", MUTED, UI, "mm")
    icon = ICON.resize((64, 64), Image.LANCZOS)
    img.alpha_composite(icon, (x0 + 32, y0 + 48))
    d = ImageDraw.Draw(img)
    done = t > 2.0
    text(d, (x0 + 116, y0 + 66), "Install ReiCod", TEXT, HEAD, "lm")
    text(d, (x0 + 116, y0 + 100), "Version 0.2.2 · a fast code and notes editor", MUTED, UI, "lm")
    if not done:
        text(d, (x0 + 32, y0 + 150), "Install folder. The program and its settings live here.", MUTED, UI_S, "lm")
        d.rounded_rectangle([x0 + 32, y0 + 166, x1 - 130, y0 + 198], 6, fill=PANEL, outline=BORDER)
        text(d, (x0 + 44, y0 + 182), "C:\\Users\\you\\AppData\\Local\\Programs\\ReiCod", TEXT, UI, "lm")
        d.rounded_rectangle([x1 - 120, y0 + 166, x1 - 32, y0 + 198], 6, outline=BORDER)
        text(d, (x1 - 76, y0 + 182), "Browse…", TEXT, UI, "mm")
        for k, label in enumerate(["Start menu shortcut", "Desktop shortcut"]):
            y = y0 + 226 + k * 30
            d.rounded_rectangle([x0 + 32, y - 8, x0 + 48, y + 8], 3, fill=ACCENT)
            text(d, (x0 + 40, y), "✓", BG, SYM, "mm")
            text(d, (x0 + 58, y), label, TEXT, UI, "lm")
        if t > 1.0:
            k = phase(t, 1.0, 0.9)
            d.rounded_rectangle([x0 + 32, y0 + 300, x1 - 32, y0 + 306], 3, fill=SELECTED)
            d.rounded_rectangle([x0 + 32, y0 + 300, x0 + 32 + int((x1 - x0 - 64) * k), y0 + 306], 3, fill=ACCENT)
    else:
        text(d, (x0 + 32, y0 + 160), "All set!", TEXT, HEAD, "lm")
        text(d, (x0 + 32, y0 + 200), "reicod.exe, uninstall.exe and data\\ — all in one folder.", MUTED, UI, "lm")
    d.rectangle([x0 + 1, y1 - 64, x1 - 1, y1 - 12], fill=PANEL)
    d.line([x0, y1 - 64, x1, y1 - 64], fill=BORDER)
    label = "Finish" if done else "Install"
    d.rounded_rectangle([x1 - 140, y1 - 52, x1 - 32, y1 - 22], 6, fill=ACCENT)
    text(d, (x1 - 86, y1 - 37), label, BG, UI_SB, "mm")


def about(img, appear):
    if appear <= 0:
        return
    box = (220, 90, 1060, 620)
    d = shadow_box(img, box, 12)
    x0, y0, x1, y1 = box
    text(d, (x0 + 36, y0 + 42), "About ReiCod", TEXT, HEAD, "lm")
    card = (x0 + 36, y0 + 80, x1 - 36, y0 + 230)
    d.rounded_rectangle(card, 10, fill=BG, outline=BORDER)
    img.alpha_composite(ICON.resize((96, 96), Image.LANCZOS), (card[0] + 24, card[1] + 27))
    d = ImageDraw.Draw(img)
    text(d, (card[0] + 144, card[1] + 40), "ReiCod", TEXT, HEAD, "lm")
    text(d, (card[0] + 144, card[1] + 74), "Version 0.2.2", MUTED, UI, "lm")
    text(d, (card[0] + 144, card[1] + 98), "Your code and the notes about it, in one window.", MUTED, UI_S, "lm")
    bx = card[0] + 144
    for label in ["GitHub", "What's new", "Report a bug"]:
        wdt = d.textlength(label, font=UI) + 24
        d.rounded_rectangle([bx, card[1] + 114, bx + wdt, card[1] + 140], 6, outline=BORDER)
        text(d, (bx + wdt / 2, card[1] + 127), label, TEXT, UI, "mm")
        bx += wdt + 8
    rows = [("Updates", "Check"), ("Program", "Open"), ("Settings and data", "Open"), ("License", "MIT")]
    for k, (name, val) in enumerate(rows):
        y = y0 + 270 + k * 52
        d.line([x0 + 36, y - 20, x1 - 36, y - 20], fill=BORDER)
        text(d, (x0 + 36, y + 4), name, TEXT, UI, "lm")
        text(d, (x1 - 36, y + 4), val, ACCENT if val != "MIT" else MUTED, UI, "rm")


def zoom(img, t, start, end, amount=0.035, focus=(0.5, 0.33)):
    """Slow push-in over a scene, toward `focus` (fractions of the frame)."""
    k = phase(t, start, end - start) * amount
    if k <= 0:
        return img
    cw, ch = int(W / (1 + k)), int(H / (1 + k))
    x, y = int((W - cw) * focus[0]), int((H - ch) * focus[1])
    return img.crop((x, y, x + cw, y + ch)).resize((W, H), Image.BICUBIC)


def veil(img, k):
    if k > 0:
        img.alpha_composite(Image.new("RGBA", img.size, (0x15, 0x17, 0x1C, int(255 * min(1, k)))))


# scene starts
S_EDIT, S_ACCOUNT, S_SETTINGS, S_ABOUT, S_SETUP, S_UPDATE, S_OUTRO, END = 2.6, 14.6, 16.8, 20.4, 23.0, 26.6, 30.4, 34.0


def frame(t):
    img = Image.new("RGBA", (W, H), BG + (255,))
    if t < S_EDIT:
        intro(img, t)
        veil(img, phase(t, S_EDIT - 0.35, 0.35))
    elif t >= S_OUTRO:
        outro(img, t - S_OUTRO)
        veil(img, 1 - phase(t, S_OUTRO, 0.3))
    elif t >= S_UPDATE:
        # the app finds a new release: pill → progress → restart
        u = t - S_UPDATE
        if u < 0.9:
            update = None if u < 0.4 else ("available", 0)
        elif u < 2.9:
            update = ("downloading", ease((u - 0.9) / 2.0) * 0.98 + 0.02 * (u > 2.85))
        else:
            update = ("ready", 1)
        draw_window(img, t, TOTAL_CHARS, update=update)
        img = zoom(img, t, S_UPDATE + 0.3, S_OUTRO, 0.22, focus=(0.92, 0.0)).convert("RGBA")
        caption(img, "Updates download themselves, with a progress bar", t, S_UPDATE + 0.3, S_OUTRO - 0.2)
        veil(img, max(1 - phase(t, S_UPDATE, 0.3), phase(t, S_OUTRO - 0.3, 0.3)))
    elif t >= S_SETUP:
        desktop(img)
        pop(img, (t - S_SETUP - 0.15) / 0.5, (W // 2, 360), lambda L: installer(L, t - S_SETUP))
        caption(img, "One installer. Everything in one folder.", t, S_SETUP + 0.3, S_UPDATE - 0.2)
        veil(img, max(1 - phase(t, S_SETUP, 0.3), phase(t, S_UPDATE - 0.3, 0.3)))
    else:
        typed = int(min(1.0, (t - 2.8) / 4.6) * TOTAL_CHARS) if t > 2.8 else 0
        terminal = phase(t, 9.3, 0.5) if t < 11.4 else 1 - phase(t, 11.4, 0.4)
        draw_window(img, t, typed, terminal=terminal, title_extra="branch" if 11.6 < t < 14.6 else None)
        if 7.8 < t < 9.4:
            k = (t - 7.8) / 0.35 if t < 9.15 else 1 - (t - 9.15) / 0.25
            pop(img, k, (W // 2, 60), lambda L: palette(L, t, 1))
        if 11.6 < t < 14.6:
            k = (t - 11.7) / 0.4 if t < 14.3 else 1 - (t - 14.3) / 0.3
            pop(img, k, (200, 30), lambda L: branch_picker(L, t, 1))
        if S_ACCOUNT < t < S_SETTINGS:
            k = (t - S_ACCOUNT - 0.1) / 0.4 if t < S_SETTINGS - 0.3 else 1 - (t - S_SETTINGS + 0.3) / 0.3
            pop(img, k, (W - 164, 30), lambda L: account_menu(L, 1))
        if t > S_SETTINGS:
            img.alpha_composite(Image.new("RGBA", img.size, (0, 0, 0, int(110 * phase(t, S_SETTINGS, 0.3)))))
            if t < S_ABOUT:
                k = (t - S_SETTINGS - 0.1) / 0.45 if t < S_ABOUT - 0.35 else 1 - (t - S_ABOUT + 0.35) / 0.35
                pop(img, k, (W // 2, H // 2), lambda L: settings_window(L, t - 2.2, 1))
            else:
                k = (t - S_ABOUT) / 0.45 if t < S_SETUP - 0.35 else 1 - (t - S_SETUP + 0.35) / 0.35
                pop(img, k, (W // 2, H // 2), lambda L: about(L, 1))
        caption(img, "Native, GPU-drawn, starts instantly", t, 3.0, 7.6)
        caption(img, "Command palette + built-in terminal", t, 8.0, 11.4)
        caption(img, "Branches, stashes and worktrees", t, 11.8, 14.5)
        caption(img, "Sign in with GitHub", t, S_ACCOUNT + 0.2, S_SETTINGS - 0.1)
        caption(img, "Shortcuts from VS Code, JetBrains or Sublime", t, S_SETTINGS + 0.4, S_ABOUT - 0.2)
        caption(img, "Open source · English and Russian UI", t, S_ABOUT + 0.3, S_SETUP - 0.2)
        veil(img, 1 - phase(t, S_EDIT, 0.4))
        veil(img, phase(t, S_SETUP - 0.3, 0.3))
        img = zoom(img, t, S_EDIT, 7.8) if t < 7.8 else img
    return img.convert("RGB")


# --- sound: synthesized, so there are no samples to license ---

RATE = 44100


def sound_track(duration):
    import numpy as np

    rng = np.random.default_rng(7)
    out = np.zeros((int(duration * RATE) + RATE, 2))

    def place(start, mono, gain=1.0, pan=0.0):
        i = int(start * RATE)
        mono = mono[: len(out) - i] * gain
        out[i : i + len(mono), 0] += mono * (1 - pan) * 0.5 ** 0.5 * 1.2
        out[i : i + len(mono), 1] += mono * (1 + pan) * 0.5 ** 0.5 * 1.2

    def env(n, attack, decay):
        t = np.arange(n) / RATE
        return np.minimum(1, t / attack) * np.exp(-t / decay)

    def lowpass(x, taps):
        return np.convolve(x, np.ones(taps) / taps, mode="same")

    def key(heavy=False):
        """A soft, muted keyboard 'tock': low-passed noise plus a low thump."""
        n = int(0.07 * RATE)
        t = np.arange(n) / RATE
        tap = lowpass(rng.standard_normal(n), 14) * env(n, 0.002, 0.008)
        f = rng.uniform(95, 130) * (0.85 if heavy else 1.0)
        thump = np.sin(2 * np.pi * f * t) * env(n, 0.003, 0.03 if heavy else 0.02)
        return 0.55 * tap + (0.45 if heavy else 0.3) * thump

    def mouse():
        down, up = key() * 0.8, key() * 0.5
        sound = np.zeros(int(0.12 * RATE))
        sound[: len(down)] += down
        sound[int(0.07 * RATE) : int(0.07 * RATE) + len(up)] += up[: len(sound) - int(0.07 * RATE)]
        return sound

    def whoosh(length=0.35, gain=0.18):
        n = int(length * RATE)
        noise = rng.standard_normal(n)
        # smooth it: a moving average makes it airy
        smooth = np.convolve(noise, np.ones(24) / 24, mode="same")
        shape = np.sin(np.linspace(0, np.pi, n)) ** 2
        return smooth * shape * gain * 3

    def chime(freqs, length=1.2, gain=0.12):
        n = int(length * RATE)
        t = np.arange(n) / RATE
        tone = sum(np.sin(2 * np.pi * f * t) * (0.6 ** i) for i, f in enumerate(freqs))
        return tone * env(n, 0.004, length / 3.5) * gain

    # ambient pad: A minor 9, slow swell
    n = len(out)
    t = np.arange(n) / RATE
    pad = sum(np.sin(2 * np.pi * f * t + i) for i, f in enumerate([110, 164.81, 220, 261.63, 329.63, 493.88]))
    lfo = 0.75 + 0.25 * np.sin(2 * np.pi * 0.11 * t)
    fade = np.minimum(1, t / 2.0) * np.clip((duration - t) / 2.5, 0, 1)
    out[:, 0] += pad * lfo * fade * 0.018
    out[:, 1] += pad * (1.5 - lfo) * fade * 0.018

    # intro and outro
    place(0.08, whoosh(0.6, 0.22))
    place(0.55, chime([523.25, 783.99, 1046.5], 1.6, 0.07))
    # typing the code: the text appears fast, so the keys are thinned out to
    # a human pace (about 11 a second) instead of one per character
    last = -1.0
    pos = 0
    for row, line in enumerate(CODE):
        for ch in "".join(s_ for _, s_ in line) + ("\n" if row < len(CODE) - 1 else ""):
            at = 2.8 + pos * 4.6 / TOTAL_CHARS
            if at - last >= 0.09:
                heavy = ch == "\n"
                place(at + rng.uniform(-0.01, 0.01), key(heavy), rng.uniform(0.3, 0.45) * (1.2 if heavy else 1), rng.uniform(-0.25, 0.25))
                last = at
            pos += 1
    # palette: Ctrl+Shift+P, typing, Enter
    for k, at in enumerate([7.62, 7.68, 7.74]):
        place(at, key(), 0.4)
    place(7.8, whoosh(0.3, 0.12))
    for k in range(8):
        place(8.3 + k / 14, key(), rng.uniform(0.3, 0.45), rng.uniform(-0.2, 0.2))
    place(9.18, key(heavy=True), 0.9)
    place(9.3, whoosh(0.5, 0.16))
    # branch switcher
    place(11.55, mouse(), 0.9, -0.4)
    place(11.7, whoosh(0.3, 0.12))
    for k in range(11):
        place(12.4 + k / 12, key(), rng.uniform(0.3, 0.45), rng.uniform(-0.2, 0.2))
    place(14.3, whoosh(0.25, 0.08))
    # account menu, settings, dropdown, about
    place(14.55, mouse(), 0.9, 0.5)
    place(14.7, whoosh(0.3, 0.12))
    place(S_SETTINGS + 0.05, whoosh(0.45, 0.16))
    place(17.55, mouse(), 0.9, 0.3)
    place(18.35, mouse(), 0.9, 0.3)
    place(18.45, chime([880, 1318.5], 0.6, 0.05))
    place(S_ABOUT, whoosh(0.45, 0.14))
    # installer
    place(S_SETUP + 0.15, whoosh(0.5, 0.16))
    place(S_SETUP + 0.95, mouse(), 1.0, 0.3)
    place(S_SETUP + 2.0, chime([659.25, 987.77, 1318.5], 1.2, 0.08))
    # update
    place(S_UPDATE + 0.4, chime([987.77, 1318.5], 0.6, 0.045))
    place(S_UPDATE + 0.85, mouse(), 0.8, 0.5)
    place(S_UPDATE + 2.9, chime([783.99, 1174.66], 0.8, 0.05))
    # outro
    place(S_OUTRO, whoosh(0.7, 0.22))
    place(S_OUTRO + 0.55, chime([440, 659.25, 880, 1318.5], 2.4, 0.09))

    # gentle master level: peaks around -9 dBFS, a soft limiter on top
    out = np.tanh(out * 1.4) / 1.4
    out *= 0.35 / max(1e-6, np.abs(out).max())
    return (out[: int(duration * RATE)] * 32767).astype(np.int16)


def write_wav(path, samples):
    import wave

    with wave.open(str(path), "wb") as f:
        f.setnchannels(2)
        f.setsampwidth(2)
        f.setframerate(RATE)
        f.writeframes(samples.tobytes())



def main():
    OUT.mkdir(parents=True, exist_ok=True)
    duration = END
    frames = int(duration * FPS)
    mp4 = OUT / "reicod-promo.mp4"
    ffmpeg = subprocess.Popen(
        [
            "ffmpeg", "-y", "-loglevel", "error",
            "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", f"{W}x{H}", "-r", str(FPS), "-i", "-",
            "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "14", "-preset", "slow", "-tune", "animation",
            "-movflags", "+faststart", str(mp4),
        ],
        stdin=subprocess.PIPE,
    )
    for i in range(frames):
        ffmpeg.stdin.write(frame(i / FPS).tobytes())
        if i % 60 == 0:
            print(f"frame {i}/{frames}", file=sys.stderr)
    ffmpeg.stdin.close()
    if ffmpeg.wait():
        sys.exit("ffmpeg failed")

    # sound: synthesized clicks, keys and a soft pad, muxed into the mp4
    wav = OUT / "sound.wav"
    write_wav(wav, sound_track(duration))
    silent = OUT / "silent.mp4"
    mp4.replace(silent)
    subprocess.run(
        [
            "ffmpeg", "-y", "-loglevel", "error", "-i", str(silent), "-i", str(wav),
            "-c:v", "copy", "-c:a", "aac", "-b:a", "160k", "-shortest",
            "-movflags", "+faststart", str(mp4),
        ],
        check=True,
    )
    silent.unlink()
    wav.unlink()

    gif = OUT / "reicod-promo.gif"
    subprocess.run(
        [
            "ffmpeg", "-y", "-loglevel", "error", "-i", str(mp4),
            "-vf", "fps=15,scale=840:-1:flags=lanczos,split[a][b];[a]palettegen=max_colors=192:stats_mode=diff[p];[b][p]paletteuse=dither=sierra2_4a:diff_mode=rectangle",
            str(gif),
        ],
        check=True,
    )
    # stills for the README
    for name, t in [("editor", 7.7), ("palette", 8.9), ("terminal", 11.0), ("branches", 13.6),
                    ("account", 16.2), ("shortcuts", 19.6), ("about", 22.0), ("installer", 24.0), ("installed", 25.6), ("update", 28.4)]:
        frame(t).save(OUT / f"{name}.png", optimize=True)
    for f in sorted(OUT.iterdir()):
        print(f"{f.name}: {f.stat().st_size / 1e6:.1f} MB")


if __name__ == "__main__":
    main()
