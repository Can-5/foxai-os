//! Plasma's own panel: with a task bar where there is no dock, and out of the
//! way where nobody wants it.

use anyhow::{Context, Result};

use crate::dock::Dock;

/// Start menu and task bar that were added here carry a mark, so that those
/// the user has added stay when the dock comes back.
fn script(tasks: bool) -> String {
    format!(
        r#"for (const p of panels().filter((p) => p.location === "top")) {{
    const ours = (w) => {{ w.currentConfigGroup = ["FoxAI"]; return w.readConfig("ours") === "yes"; }};
    const added = p.widgets().filter(ours);
    if ({tasks}) {{
        if (added.length === 0) {{
            ["kickoff", "icontasks"].forEach((name, place) => {{
                if (p.widgets("org.kde.plasma." + name).length > 0) {{ return; }}
                const w = p.addWidget("org.kde.plasma." + name);
                w.currentConfigGroup = ["FoxAI"];
                w.writeConfig("ours", "yes");
                w.index = place;
            }});
        }}
    }} else {{
        added.forEach((w) => w.remove());
    }}
}}"#
    )
}

fn hiding(hidden: bool) -> String {
    let how = if hidden { "autohide" } else { "none" };
    format!(r#"panels().filter((p) => p.location === "top").forEach((p) => {{ p.hiding = "{how}"; }});"#)
}

/// The island has the time already. Only the clock of our own layout goes, the
/// one between two spacers, and it comes back to the same place.
fn clock(shown: bool) -> String {
    format!(
        r#"for (const p of panels().filter((p) => p.location === "top")) {{
    const clocks = p.widgets("org.kde.plasma.digitalclock");
    const spacers = p.widgets("org.kde.plasma.panelspacer");
    if (spacers.length !== 2) {{ continue; }}
    if ({shown}) {{
        if (clocks.length === 0) {{
            const w = p.addWidget("org.kde.plasma.digitalclock");
            w.currentConfigGroup = ["Appearance"];
            // BesideTime. A running Plasma takes the number only; the name
            // would count from the next start on.
            w.writeConfig("dateDisplayFormat", 1);
            w.reloadConfig();
            w.index = Math.min(spacers[0].index, spacers[1].index) + 1;
        }}
    }} else if (clocks.length === 1) {{
        clocks[0].remove();
    }}
}}"#
    )
}

pub fn with_clock(shown: bool) -> Result<()> {
    ask(&clock(shown)).map(drop)
}

/// Whether the panel hides itself until the pointer comes to the edge.
pub fn hides() -> Result<bool> {
    let said = ask(r#"print(panels().filter((p) => p.location === "top").some((p) => p.hiding === "autohide"));"#)?;
    Ok(said.trim() == "true")
}

pub fn hide(hidden: bool) -> Result<()> {
    ask(&hiding(hidden)).map(drop)
}

pub fn with_tasks(tasks: bool) -> Result<()> {
    ask(&script(tasks)).map(drop)
}

/// Saves the settings of the dock, tells the shell, and lets Plasma's panel
/// follow. What is still to come happens although the shell does not answer.
pub fn change(dock: Dock, old: Dock) -> Result<()> {
    dock.change(old)?;
    let told = crate::system::run("busctl", &["--user", "call", "org.foxai.Shell", "/org/foxai/Shell", "org.foxai.Shell1", "Reload"]);
    if dock.shown != old.shown {
        with_tasks(!dock.shown)?;
    }
    if dock.island != old.island {
        with_clock(!dock.island)?;
    }
    told.map(drop).map_err(|_| anyhow::anyhow!("Kaydedildi, FoxAI Shell yeniden başlayınca geçerli olur"))
}

fn ask(script: &str) -> Result<String> {
    let bus = zbus::blocking::Connection::session()?;
    let reply = bus
        .call_method(Some("org.kde.plasmashell"), "/PlasmaShell", Some("org.kde.PlasmaShell"), "evaluateScript", &(script,))
        .context("Plasma paneli değiştirilemedi")?;
    Ok(reply.body().deserialize::<String>().unwrap_or_default())
}
