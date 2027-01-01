#!/usr/bin/env python3
"""Draws the pictures of the installer: the trail of the fox, as on the wallpaper.

Usage: draw.py OUTPUT_FOLDER   (writes SVG; draw.sh turns them into PNG)
"""
import sys
from pathlib import Path

LINES, FOX = 23, 8
OUT = Path(sys.argv[1])


def trail(w, h, start, end, spread, line, fox, opacity, thin=1.2, thick=3.5):
    """A bundle of lines from the left edge up to the right one."""
    parts = []
    for i in range(LINES):
        a = h * start + i * h * 0.010
        b = h * end + (i ** 1.25) * h * spread
        x1, x2 = w * (0.30 + i * 0.006), w * (0.61 - i * 0.003)
        color, width, alpha = (fox, thick, 1) if i == FOX else (line, thin, opacity)
        parts.append(
            f'<path d="M-4 {a:.1f} C{x1:.1f} {a:.1f} {x2:.1f} {b:.1f} {w + 4} {b:.1f}" fill="none" '
            f'stroke="{color}" stroke-width="{width}" stroke-opacity="{alpha}"/>'
        )
    return "".join(parts)


def svg(name, w, h, body):
    (OUT / f"{name}.svg").write_text(
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}">{body}</svg>\n'
    )


def sidebar(w, h):
    """The same trail climbing the side of the window."""
    parts = []
    for i in range(LINES):
        foot, head = -60 + i * 9.5, 26 + (i ** 1.25) * 7.0
        color, width, alpha = ("#FF9A5C", 3.5, 1) if i == FOX else ("#4F82B3", 1.2, 0.55)
        parts.append(
            f'<path d="M{foot:.1f} {h} C{foot:.1f} {h * .62:.1f} {head:.1f} {h * .52:.1f} {head:.1f} 150" '
            f'fill="none" stroke="{color}" stroke-width="{width}" stroke-opacity="{alpha}"/>'
        )
    fade = (
        '<defs><linearGradient id="g" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#101820"/>'
        '<stop offset="1" stop-color="#1C2A38"/></linearGradient><linearGradient id="f" x1="0" y1="0" x2="0" y2="1">'
        '<stop offset="0" stop-color="#101820"/><stop offset=".55" stop-color="#101820" stop-opacity="0"/></linearGradient></defs>'
    )
    return f'{fade}<rect width="{w}" height="{h}" fill="url(#g)"/>{"".join(parts)}<rect width="{w}" height="{h * .5:.0f}" fill="url(#f)"/>'


# Tall enough for a 4K screen; the style sheet shows the lower end.
svg("sidebar-bg", 400, 2160, sidebar(400, 2160))
svg("page-bg", 3840, 900, trail(3840, 900, 0.66, 0.06, 0.016, "#8FB3D6", "#F08A4B", 0.42, 1.6, 5))
