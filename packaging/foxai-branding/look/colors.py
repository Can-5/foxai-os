#!/usr/bin/env python3
"""Writes the two colour schemes of FoxAI OS. Usage: colors.py OUTPUT_FOLDER"""
import sys
from pathlib import Path

# Parts of a window: (ground, alternate ground). Everything else is shared.
LIGHT = dict(
    name="FoxAI Light", id="FoxAILight",
    text="1B2733", quiet="546373", link="1262B3", visited="6A4BA8", focus="146BC0",
    bad="B3261E", neutral="9A4A00", good="1B6E3C", active="0F5BA5",
    button=("FFFFFF", "D3E4F5"), view=("FFFFFF", "F3F7FA"), window=("EEF2F6", "E3EAF1"),
    header=("E3EAF1", "EEF2F6"), tooltip=("FFFFFF", "F3F7FA"),
    selection=("146BC0", "0F5BA5"), title=("E3EAF1", "EEF2F6"),
)
DARK = dict(
    name="FoxAI Dark", id="FoxAIDark",
    text="E8EDF2", quiet="A3B1BF", link="6BB4F5", visited="B79CF0", focus="6BB4F5",
    bad="FF8A80", neutral="FFB26B", good="7FD6A0", active="8CC6FA",
    button=("2A3542", "1F4C74"), view=("151B22", "1A212A"), window=("1B222B", "212A34"),
    header=("232C37", "1B222B"), tooltip=("2A3542", "1B222B"),
    selection=("2A75BE", "1F5F9E"), title=("232C37", "1B222B"),
)


def rgb(code):
    return ",".join(str(int(code[i:i + 2], 16)) for i in (0, 2, 4))


def part(p, name, ground, light_text=False):
    w = "FFFFFF"
    keys = dict(
        BackgroundNormal=ground[0], BackgroundAlternate=ground[1],
        DecorationFocus=p["focus"], DecorationHover=p["focus"],
        ForegroundNormal=w if light_text else p["text"],
        ForegroundInactive="DCE8F4" if light_text else p["quiet"],
        ForegroundActive=w if light_text else p["active"],
        ForegroundLink="FFE0C7" if light_text else p["link"],
        ForegroundVisited="E6DBFF" if light_text else p["visited"],
        ForegroundNegative="FFD5D1" if light_text else p["bad"],
        ForegroundNeutral="FFE0C7" if light_text else p["neutral"],
        ForegroundPositive="CDF3DB" if light_text else p["good"],
    )
    return f"[{name}]\n" + "".join(f"{k}={rgb(v)}\n" for k, v in sorted(keys.items())) + "\n"


def scheme(p):
    # Panels and the lock screen stay dark in both.
    out = (
        "[ColorEffects:Disabled]\nColor=56,56,56\nColorAmount=0\nColorEffect=0\nContrastAmount=0.65\n"
        "ContrastEffect=1\nIntensityAmount=0.1\nIntensityEffect=2\n\n"
        "[ColorEffects:Inactive]\nChangeSelectionColor=true\nColor=112,111,110\nColorAmount=0.025\nColorEffect=2\n"
        "ContrastAmount=0.1\nContrastEffect=2\nEnable=false\nIntensityAmount=0\nIntensityEffect=0\n\n"
    )
    out += part(p, "Colors:Button", p["button"]) + part(DARK, "Colors:Complementary", DARK["window"])
    out += part(p, "Colors:Header", p["header"]) + part(p, "Colors:Header][Inactive", p["header"][::-1])
    out += part(p, "Colors:Selection", p["selection"], light_text=True)
    out += part(p, "Colors:Tooltip", p["tooltip"]) + part(p, "Colors:View", p["view"]) + part(p, "Colors:Window", p["window"])
    out += f"[General]\nColorScheme={p['id']}\nName={p['name']}\nshadeSortColumn=true\n\n[KDE]\ncontrast=4\n\n"
    a, i = p["title"]
    out += (
        f"[WM]\nactiveBackground={rgb(a)}\nactiveBlend={rgb(p['text'])}\nactiveForeground={rgb(p['text'])}\n"
        f"inactiveBackground={rgb(i)}\ninactiveBlend={rgb(p['quiet'])}\ninactiveForeground={rgb(p['quiet'])}\n"
    )
    return out


def contrast(a, b):
    def lum(c):
        v = [int(c[i:i + 2], 16) / 255 for i in (0, 2, 4)]
        v = [x / 12.92 if x <= 0.04045 else ((x + 0.055) / 1.055) ** 2.4 for x in v]
        return 0.2126 * v[0] + 0.7152 * v[1] + 0.0722 * v[2]
    hi, lo = sorted((lum(a), lum(b)), reverse=True)
    return (hi + 0.05) / (lo + 0.05)


for p in (LIGHT, DARK):
    for key in ("text", "quiet", "link", "visited", "bad", "neutral", "good", "active"):
        for ground in ("button", "view", "window", "header", "tooltip"):
            c = contrast(p[key], p[ground][0])
            if c < 4.5:
                sys.exit(f"{p['id']}: {key} on {ground} is hard to read ({c:.2f})")
    if contrast("FFFFFF", p["selection"][0]) < 4.5:
        sys.exit(f"{p['id']}: white on selection is hard to read")
    (Path(sys.argv[1]) / f"{p['id']}.colors").write_text(scheme(p))
