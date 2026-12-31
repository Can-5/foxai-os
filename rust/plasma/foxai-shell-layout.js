// Plasma runs this once for each user. FoxAI Shell takes the place of Plasma's
// start menu and task bar; a slim panel keeps the clock and the system tray.
// A panel that the user has changed stays as it is.
const usual = ["kickoff", "pager", "icontasks", "marginsseparator", "systemtray", "digitalclock", "showdesktop"];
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
    for (const name of ["panelspacer", "digitalclock", "panelspacer", "systemtray"]) {
        const widget = panel.addWidget("org.kde.plasma." + name);
        if (name === "digitalclock") {
            widget.currentConfigGroup = ["Appearance"];
            widget.writeConfig("dateDisplayFormat", "BesideTime");
        }
    }
}
