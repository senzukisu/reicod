"""Draws the ReiCod icon: assets/icon.png (1024 px) and assets/icon.ico.

A black glass tile with a chrome "R" made of nested outlines.

    python scripts/icon.py
"""

from pathlib import Path

from PIL import Image, ImageChops, ImageDraw, ImageFilter

ROOT = Path(__file__).resolve().parent.parent
S = 1024  # final size
K = 2  # supersampling
N = S * K


def lerp(a, b, k):
    return tuple(int(a[i] + (b[i] - a[i]) * k) for i in range(len(a)))


def vertical(size, stops):
    """Vertical gradient through (position, color) stops."""
    col = Image.new("RGB", (1, 256))
    px = col.load()
    for y in range(256):
        f = y / 255
        for (p0, c0), (p1, c1) in zip(stops, stops[1:]):
            if p0 <= f <= p1:
                px[0, y] = lerp(c0, c1, (f - p0) / (p1 - p0 or 1))
                break
    return col.resize((size, size), Image.BICUBIC)


def rounded(size, box, radius):
    mask = Image.new("L", (size, size), 0)
    ImageDraw.Draw(mask).rounded_rectangle(box, radius, fill=255)
    return mask


def offset(poly, dist):
    """Moves every edge of a polygon `dist` to its left (inward for a
    counter-clockwise outline in screen coordinates) and joins the new edges."""
    n = len(poly)
    lines = []
    for i in range(n):
        (x0, y0), (x1, y1) = poly[i], poly[(i + 1) % n]
        dx, dy = x1 - x0, y1 - y0
        length = (dx * dx + dy * dy) ** 0.5
        nx, ny = dy / length, -dx / length
        lines.append(((x0 + nx * dist, y0 + ny * dist), (dx, dy)))
    out = []
    for i in range(n):
        (p, r), (q, s_) = lines[i - 1], lines[i]
        cross = r[0] * s_[1] - r[1] * s_[0]
        if abs(cross) < 1e-9:
            out.append(q)
            continue
        t = ((q[0] - p[0]) * s_[1] - (q[1] - p[1]) * s_[0]) / cross
        out.append((p[0] + t * r[0], p[1] + t * r[1]))
    return out


def area(poly):
    return sum(x0 * y1 - x1 * y0 for (x0, y0), (x1, y1) in zip(poly, poly[1:] + poly[:1])) / 2


def glyph_polys(box):
    """A geometric R: square bowl with cut corners and a straight leg."""
    x0, y0, x1, y1 = box
    w, h = x1 - x0, y1 - y0

    def pts(seq):
        return [(x0 + u * w, y0 + v * h) for u, v in seq]

    outer = pts([
        (0, 0), (0.70, 0), (0.94, 0.20), (0.94, 0.42), (0.76, 0.58),
        (1.0, 1.0), (0.70, 1.0), (0.48, 0.62), (0.27, 0.62), (0.27, 1.0), (0, 1.0),
    ])
    hole = pts([(0.27, 0.20), (0.60, 0.20), (0.68, 0.27), (0.68, 0.36), (0.60, 0.43), (0.27, 0.43)])
    return outer, hole


def shrink(poly, dist):
    """Into the letter's body: inward for the outline, outward for the hole."""
    sign = 1 if area(poly) < 0 else -1
    return offset(poly, sign * dist)


def main():
    inset = int(N * 0.07)
    radius = int(N * 0.21)
    tile_box = [inset, inset, N - inset, N - inset]
    tile = rounded(N, tile_box, radius)

    img = Image.new("RGBA", (N, N), (0, 0, 0, 0))

    # drop shadow
    shadow = Image.new("RGBA", (N, N), (0, 0, 0, 0))
    shadow.putalpha(tile.point(lambda v: int(v * 0.55)))
    shadow = shadow.transform(shadow.size, Image.AFFINE, (1, 0, 0, 0, 1, -N * 0.015))
    img.alpha_composite(shadow.filter(ImageFilter.GaussianBlur(N * 0.022)))

    # black glass tile
    body = vertical(N, [(0, (0x30, 0x31, 0x35)), (0.45, (0x16, 0x17, 0x1A)), (1, (0x07, 0x07, 0x09))]).convert("RGBA")
    body.putalpha(tile)
    img.alpha_composite(body)
    # gloss on the upper half
    gloss = rounded(N, [inset, inset, N - inset, int(N * 0.5)], radius)
    gloss = ImageChops.multiply(gloss, vertical(N, [(0, (42, 42, 42)), (0.5, (0, 0, 0)), (1, (0, 0, 0))]).convert("L"))
    sheen = Image.new("RGBA", (N, N), (255, 255, 255, 0))
    sheen.putalpha(gloss)
    img.alpha_composite(sheen)
    # rim
    rim_mask = ImageChops.subtract(tile, rounded(N, [inset + 5, inset + 5, N - inset - 5, N - inset - 5], radius - 5))
    rim = vertical(N, [(0, (0x8A, 0x8C, 0x92)), (0.5, (0x2A, 0x2B, 0x30)), (1, (0x45, 0x46, 0x4C))]).convert("RGBA")
    rim.putalpha(rim_mask)
    img.alpha_composite(rim)

    # chrome R: two nested outlines
    gx0, gy0 = int(N * 0.27), int(N * 0.24)
    outer, hole = glyph_polys((gx0, gy0, N - gx0 + int(N * 0.02), N - gy0))
    glyph = Image.new("L", (N, N), 0)
    gd = ImageDraw.Draw(glyph)
    gd.polygon(outer, fill=255)
    gd.polygon(hole, fill=0)
    band, gap = int(N * 0.026), int(N * 0.05)
    lines = Image.new("L", (N, N), 0)
    ld = ImageDraw.Draw(lines)
    for k in range(2):
        d = band / 2 + k * gap
        for poly in (outer, hole):
            ring = shrink(poly, d)
            ld.line(ring + ring[:2], fill=255, width=band, joint="curve")
    # the inner outline only where the letter is wide enough
    lines = ImageChops.multiply(lines, glyph)
    # a faint fill inside, so the letter reads at 16 px
    fill = Image.new("RGBA", (N, N), (0xC8, 0xCC, 0xD6, 0))
    fill.putalpha(glyph.point(lambda v: int(v * 0.10)))
    img.alpha_composite(fill)

    # bevel: dark below, light above
    for dy, color, alpha in [(N * 0.007, (0, 0, 0), 0.9), (-N * 0.004, (255, 255, 255), 0.35)]:
        edge = Image.new("RGBA", (N, N), color + (0,))
        edge.putalpha(lines.point(lambda v: int(v * alpha)))
        edge = edge.transform(edge.size, Image.AFFINE, (1, 0, 0, 0, 1, -dy))
        img.alpha_composite(edge.filter(ImageFilter.GaussianBlur(N * 0.003)))

    chrome = vertical(N, [
        (0.0, (0xFF, 0xFF, 0xFF)), (0.30, (0xD7, 0xDA, 0xE0)), (0.50, (0x7C, 0x80, 0x8A)),
        (0.56, (0xE8, 0xEA, 0xEE)), (0.80, (0x9A, 0x9E, 0xA8)), (1.0, (0xCF, 0xD2, 0xD8)),
    ]).convert("RGBA")
    chrome.putalpha(lines)
    img.alpha_composite(chrome)

    out = img.resize((S, S), Image.LANCZOS)
    out.save(ROOT / "assets/icon.png", optimize=True)
    sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256]
    out.save(ROOT / "assets/icon.ico", sizes=[(s, s) for s in sizes])
    print("assets/icon.png, assets/icon.ico")


if __name__ == "__main__":
    main()
