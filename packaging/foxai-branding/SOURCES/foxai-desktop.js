// Plasma runs this once for each user, on the first start of the desktop.
// Later choices of the user are left alone.
for (const desktop of desktops()) {
    desktop.wallpaperPlugin = "org.kde.image";
    desktop.currentConfigGroup = ["Wallpaper", "org.kde.image", "General"];
    desktop.writeConfig("Image", "file:///usr/share/wallpapers/FoxAI-Tan/");
}
for (const panel of panels()) {
    for (const launcher of panel.widgets("org.kde.plasma.kickoff")) {
        launcher.currentConfigGroup = ["General"];
        launcher.writeConfig("icon", "foxai-logo");
    }
}
