#!/usr/bin/env python3
"""Writes the start menu of the installer into a grub.cfg that mkksiso made.

    menu.py GRUB.CFG KICKSTART

Every entry uses the kickstart given; one more installs package by package from
Fedora's servers, for the day when our image cannot be reached.
"""
import re
import sys

path, kickstart = sys.argv[1:]
with open(path, encoding="utf-8") as f:
    text = f.read()
entries = re.findall(r"^menuentry '.*?^}\n", text, re.M | re.S)
if len(entries) != 2 or "foxai-os.ks" not in entries[0]:
    sys.exit("menu.py: the menu looks different from before")
plain = entries[0].replace("'Install FoxAI OS 45'", "'Install FoxAI OS 45 package by package (slow)'")
if plain == entries[0]:
    sys.exit("menu.py: no entry to copy")
text = text.replace("/foxai-os.ks", "/" + kickstart).replace("set default=\"1\"", "set default=\"0\"")
end = "submenu 'Troubleshooting -->' {\n"
if text.count(end) != 1:
    sys.exit("menu.py: no place for the entry")
text = text.replace(end, end + "\t" + plain.replace("\n", "\n\t").rstrip("\t"))
with open(path, "w", encoding="utf-8") as f:
    f.write(text)
