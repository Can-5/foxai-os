#!/usr/bin/env python3
"""Draws the start picture: the sign, and the fox running along its trail.

Usage: plymouth.py OUTPUT_FOLDER LOGO.svg   (writes SVG)
"""
import sys
from pathlib import Path

OUT, LOGO = Path(sys.argv[1]), Path(sys.argv[2]).read_text()
FRAMES, W, H = 48, 360, 72


def svg(name, w, h, body):
    (OUT / f"{name}.svg").write_text(
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}">{body}</svg>\n')


def curve(i):
    a, b = 56 + i * 2.2, 10 + i * 6.5
    return f"M6 {a:.1f} C{W * .36:.1f} {a:.1f} {W * .62:.1f} {b:.1f} {W - 6} {b:.1f}"


def point(i, t):
    a, b = 56 + i * 2.2, 10 + i * 6.5
    xs, ys = (6, W * .36, W * .62, W - 6), (a, a, b, b)
    k = ((1 - t) ** 3, 3 * t * (1 - t) ** 2, 3 * t * t * (1 - t), t ** 3)
    return sum(p * q for p, q in zip(k, xs)), sum(p * q for p, q in zip(k, ys))


for n in range(FRAMES):
    lines = "".join(f'<path d="{curve(i)}" fill="none" stroke="#4F82B3" stroke-width="1.2" stroke-opacity=".55"/>'
                    for i in range(7) if i != 2)
    # The tail is long in the middle and short at both ends: 1.3 rounds of road,
    # so that the head has left before it enters again.
    head = n / FRAMES * 1.35
    steps = [head - k * 0.012 for k in range(29)]
    trail = ""
    for k, t in enumerate(steps[:-1]):
        t2 = steps[k + 1]
        if 0 <= t2 and t <= 1:
            (x1, y1), (x2, y2) = point(2, t), point(2, t2)
            trail += (f'<path d="M{x1:.2f} {y1:.2f}L{x2:.2f} {y2:.2f}" stroke="#FF9A5C" stroke-width="3.5" '
                      f'stroke-opacity="{(1 - k / 28) ** 1.3:.3f}"/>')
    rail = f'<path d="{curve(2)}" fill="none" stroke="#FF9A5C" stroke-width="1.2" stroke-opacity=".28"/>'
    svg(f"throbber-{n + 1:04}", W, H, lines + rail + trail)

inner = LOGO[LOGO.index(">", LOGO.index("<svg")) + 1:LOGO.rindex("</svg>")]
svg("watermark", 360, 190,
    f'<svg x="122" y="0" width="116" height="116" viewBox="0 0 512 512">{inner}</svg>'
    '<text x="180" y="172" text-anchor="middle" font-family="Noto Sans" font-weight="600" font-size="34" fill="#FFFFFF">FoxAI OS</text>')
svg("entry", 320, 44, '<rect x="1" y="1" width="318" height="42" rx="8" fill="#242D38" stroke="#6BB4F5" stroke-width="2"/>')
svg("bullet", 12, 12, '<circle cx="6" cy="6" r="4.5" fill="#E8EDF2"/>')
svg("lock", 30, 36, '<path d="M8 16v-5a7 7 0 0 1 14 0v5" fill="none" stroke="#A3B1BF" stroke-width="3"/>'
    '<rect x="3" y="15" width="24" height="18" rx="4" fill="#A3B1BF"/>')
