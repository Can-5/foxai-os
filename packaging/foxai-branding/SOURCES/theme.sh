#!/bin/bash
# Writes one global theme. Usage: theme.sh FOLDER light|dark
set -euo pipefail
case $2 in
    light) name="FoxAI Light" scheme=FoxAILight icons=breeze text="FoxAI OS teması, açık" ;;
    dark) name="FoxAI Dark" scheme=FoxAIDark icons=breeze-dark text="FoxAI OS teması, koyu" ;;
esac
mkdir -p "$1/contents"
cat > "$1/metadata.json" <<END
{
    "KPackageStructure": "Plasma/LookAndFeel",
    "KPlugin": {
        "Authors": [{ "Name": "FoxAI OS" }],
        "Description": "$text",
        "Id": "org.foxai.$2.desktop",
        "License": "MIT",
        "Name": "$name",
        "Website": "https://github.com/Can-5/foxai-os"
    }
}
END
cat > "$1/contents/defaults" <<END
[kdeglobals][KDE]
widgetStyle=Breeze

[kdeglobals][General]
ColorScheme=$scheme

[kdeglobals][Icons]
Theme=$icons

[plasmarc][Theme]
name=default

[Wallpaper]
Image=FoxAI-Tan

[kcminputrc][Mouse]
cursorTheme=breeze_cursors

[kwinrc][org.kde.kdecoration2]
library=org.kde.breeze
theme=Breeze

[ksplashrc][KSplash]
Theme=org.foxai.dark.desktop
END
