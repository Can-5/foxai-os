// The desktop of a new user, and of anyone who resets the layout.
loadTemplate("org.kde.plasma.desktop.defaultPanel");
for (const desktop of desktopsForActivity(currentActivity())) {
    desktop.wallpaperPlugin = "org.kde.image";
    desktop.currentConfigGroup = ["Wallpaper", "org.kde.image", "General"];
    desktop.writeConfig("Image", "file:///usr/share/wallpapers/FoxAI-Tan/");
}
