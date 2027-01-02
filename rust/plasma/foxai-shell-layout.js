// Plasma runs this once for each user. FoxAI Shell takes the place of Plasma's
// start menu and task bar; a slim panel keeps the clock and the system tray.
// A panel that the user has changed stays as it is.
const usual = ["kickoff", "pager", "icontasks", "marginsseparator", "systemtray", "digitalclock", "showdesktop"];
// What was answered in the installer. Empty where nobody was asked.
const asked = new ConfigFile("/etc/foxai/masaustu");
// The island has the time already. Taken away later, while the panel is still
// being built, the clock would keep the whole panel from being shown.
const island = asked.readEntry("ada") === "true";
const dock = asked.readEntry("gorunsun") !== "false";
for (const old of panels()) {
    const types = old.widgets().map((w) => w.type.replace("org.kde.plasma.", ""));
    if (types.length !== usual.length || !usual.every((name) => types.includes(name))) {
        continue;
    }
    const screen = old.screen;
    old.remove();
    const panel = new Panel;
    panel.screen = screen;
    panel.location = "top";
    panel.height = 2 * Math.ceil(gridUnit * 1.75 / 2);
    // The island lies on it and could not follow it.
    panel.floating = false;
    const tasks = dock ? [] : ["kickoff", "icontasks"];
    for (const name of [...tasks, "panelspacer", ...(island ? [] : ["digitalclock"]), "panelspacer", "systemtray"]) {
        const widget = panel.addWidget("org.kde.plasma." + name);
        if (tasks.includes(name)) {
            // FoxAI Shell takes them away again when the dock comes back.
            widget.currentConfigGroup = ["FoxAI"];
            widget.writeConfig("ours", "yes");
        }
        if (name === "digitalclock") {
            widget.currentConfigGroup = ["Appearance"];
            widget.writeConfig("dateDisplayFormat", "BesideTime");
        }
    }
}
