#!/usr/bin/env python3
"""Draws the wallpaper "Tan": ridges before sunrise, by day and by night.

    wallpaper.py FOLDER     writes tan-light.svg and tan-dark.svg
"""
import math
import sys

W, H = 3840, 2160
LOOKS = {
    "light": dict(sky=("#BFD7EC", "#E6EDF3", "#FBDcc2"), sun="#FFF6EA", glow="#FFC89A", edge="#E8743B",
                  ridges=("#B4CADD", "#93B2CC", "#6F95B6", "#4C779C", "#315B80", "#1D4161", "#122C44")),
    "dark": dict(sky=("#0A121B", "#16273A", "#5B3B36"), sun="#F2A06E", glow="#C4603A", edge="#FF9A5C",
                 ridges=("#2C3B4D", "#243345", "#1C2A3B", "#15212F", "#0F1924", "#0A121B", "#060B11")),
}


def ridge(n, x):
    """Height of ridge n at x. Near ones are wider and calmer."""
    base = 1130 + n * 142
    high = 150 - n * 9
    u = x / W
    y = math.sin(u * (7.1 - n * 0.55) + n * 1.9) * 0.55
    y += math.sin(u * (15.3 - n * 1.1) + n * 4.1) * 0.27
    y += math.sin(u * (33.0 - n * 2.0) + n * 2.7) * 0.10 * (1 - n / 9)
    # The land rises to the right, like the trail in the other pictures.
    return base - high * y - (u - 0.35) * (170 - n * 14)


def draw(look):
    xs = range(-40, W + 41, 40)
    out = [
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{W}" height="{H}" viewBox="0 0 {W} {H}">',
        '<defs><linearGradient id="s" x1="0" y1="0" x2="0" y2="1">'
        f'<stop offset="0" stop-color="{look["sky"][0]}"/><stop offset="0.33" stop-color="{look["sky"][1]}"/>'
        f'<stop offset="0.62" stop-color="{look["sky"][2]}"/></linearGradient>'
        '<radialGradient id="g" cx="2890" cy="1000" r="1250" gradientUnits="userSpaceOnUse">'
        f'<stop offset="0" stop-color="{look["glow"]}" stop-opacity="0.85"/>'
        f'<stop offset="0.35" stop-color="{look["glow"]}" stop-opacity="0.32"/>'
        f'<stop offset="1" stop-color="{look["glow"]}" stop-opacity="0"/></radialGradient></defs>',
        f'<rect width="{W}" height="{H}" fill="url(#s)"/><rect width="{W}" height="{H}" fill="url(#g)"/>',
        f'<circle cx="2890" cy="985" r="150" fill="{look["sun"]}"/>',
    ]
    for n, fill in enumerate(look["ridges"]):
        line = " ".join(f"{x},{ridge(n, x):.1f}" for x in xs)
        out.append(f'<path d="M-40,{H} L{line} L{W + 40},{H} Z" fill="{fill}"/>')
        if n == 2:
            out.append(f'<polyline points="{line}" fill="none" stroke="{look["edge"]}" stroke-width="9" stroke-linejoin="round"/>')
    return "\n".join(out + ["</svg>", ""])


for name, look in LOOKS.items():
    with open(f"{sys.argv[1]}/tan-{name}.svg", "w", encoding="utf-8") as f:
        f.write(draw(look))
