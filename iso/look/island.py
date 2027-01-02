#!/usr/bin/env python3
"""Draws the two small screens on the Dynamic Island page of the installer.

    island.py FOLDER     writes on.svg and off.svg
"""
import sys

W, H = 380, 176
FONT = 'font-family="Noto Sans" font-weight="600"'


def picture(island):
    out = [
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{W}" height="{H}" viewBox="0 0 {W} {H}">',
        '<defs><linearGradient id="s" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#BFD7EC"/>'
        '<stop offset="1" stop-color="#FBDCC2"/></linearGradient>'
        f'<clipPath id="c"><rect width="{W}" height="{H}" rx="10"/></clipPath></defs><g clip-path="url(#c)">',
        f'<rect width="{W}" height="{H}" fill="url(#s)"/>',
        f'<path d="M0 112 C80 84 150 124 230 104 S340 84 {W} 92 V{H} H0Z" fill="#6F95B6"/>',
        f'<path d="M0 112 C80 84 150 124 230 104 S340 84 {W} 92" fill="none" stroke="#E8743B" stroke-width="2"/>',
        f'<path d="M0 140 C90 118 200 150 {W} 122 V{H} H0Z" fill="#315B80"/>',
        f'<rect width="{W}" height="34" fill="#E9EFF5"/>',
    ]
    out += [f'<circle cx="{W - 18 - i * 17}" cy="17" r="4" fill="#546373"/>' for i in range(3)]
    if island:
        out.append('<rect x="98" y="4" width="184" height="27" rx="13.5" fill="#0B0F14"/>')
        out += [f'<rect x="{114 + i * 5}" y="{17.5 - h / 2}" width="3" height="{h}" rx="1.5" fill="#6BB4F5"/>' for i, h in enumerate((8, 14, 10))]
        out.append(f'<text x="190" y="22.5" {FONT} font-size="14" fill="#F2F5F8" text-anchor="middle">14:05</text>')
        out.append('<rect x="228" y="15.5" width="40" height="4" rx="2" fill="#2A3542"/><rect x="228" y="15.5" width="25" height="4" rx="2" fill="#6BB4F5"/>')
    else:
        out.append(f'<text x="190" y="22" {FONT} font-size="13" fill="#1B2733" text-anchor="middle">14:05</text>')
    return "\n".join(out + ["</g></svg>", ""])


for name in ("on", "off"):
    with open(f"{sys.argv[1]}/{name}.svg", "w", encoding="utf-8") as f:
        f.write(picture(name == "on"))
