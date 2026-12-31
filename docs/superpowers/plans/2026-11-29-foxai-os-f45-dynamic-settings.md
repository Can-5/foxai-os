# FoxAI OS Fedora 45 + Dynamic Island + Game Mode Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Fedora 45 tabanlı, KDE Plasma live ISO derleme + **Dynamic Island** (üst bar pill-shaped notification/media/system overlay) + **Game Mode** (oyun optimizasyonu: background servisler durdur, CPU/GPU governor performance, bildirimler kapat) + **Dynamic Settings** (modül toggle) — hepsi FoxAI Settings entegrasyonu ile

**Architecture:** 
- Kickstart (lorax/livemedia-creator) ile Fedora 45 Everything repo'dan ISO derleme
- FoxAI Settings uygulamasını (Python/PyQt6) ISO içine gömme — systemd user service olarak liveuser oturumunda auto-start
- **Dynamic Island:** KWin script + D-Bus daemon (org.foxai.DynamicIsland) — ekran üstünde pill-shaped overlay, bildirimler/medya/sistem durumu
- **Game Mode:** systemd user service + D-Bus (org.foxai.GameMode) — cpupower/amdgpu/nvidia governor, servis durdurma, bildirim engelleme, KWin effects kapatma
- **Dynamic Settings:** D-Bus (org.foxai.Settings.Dynamic) — modül enable/disable toggle, polkit ile ayrıcalıklı işlemler

**Tech Stack:** Fedora 45 (dnf5), lorax/livemedia-creator, KDE Plasma 6, KWin scripting (JavaScript/QML), Python 3.13+ PyQt6, systemd, polkit, D-Bus, cpupower, libnotify

**Spec:** Bu plan kendi kendini belgelemekte; tasarım kararları plan içinde yer alıyor.

## Global Constraints

- Sıfır telemetri, maksimum gizlilik, varsayılan "güvenli seçenek"
- `fox-*` isim kuralı + İngilizce isim (FoxAI OS uygun)
- Public repo (GitHub) — private olmaz
- pkexec ile ayrıcalıklı işlemler (sudo şifre sormaz)
- UEFI boot, volid: `FoxAI-OS-Rolling-KDE`
- SELinux enforcing
- Liveuser: şifresiz autologin, sddm devre dışı
- ISO boyutu 4-5GB limiti

## Review Focus

1. **Kickstart package selection** — Fedora 45 repo değişimi paket çakışması yaratmamalı
2. **Dynamic Island KWin script** — Wayland/X11 uyumlu, performans etkilememeli, ekran köşelerine çarpmamalı
3. **Game Mode D-Bus API** — yetkisiz erişim engellenmeli, polkit kuralları doğru, oyun bittiğinde rollback garantili
4. **Dynamic settings D-Bus API** — modül toggle güvenli, servis durumları tutarlı
5. **FoxAI Settings auto-start** — liveuser oturumunda 3 servis (dynamic-island, game-mode, dynamic-settings) düzgün başlamalı
6. **SELinux policy** — custom scriptler (foxguard-hardening, game-mode scripts) enforcing modunda çalışmalı
7. **Memory/CPU overhead** — 3 daemon + KWin script idle'de <50MB RAM, <1% CPU

---

### Task 1: Fedora 45 Kickstart Güncellemesi

**Files:**
- Modify: `iso/foxai-os-rolling-kde.ks` (Fedora 44 → 45, repo URL, paket listesi)

**Interfaces:**
- Produces: Güncellenmiş kickstart dosyası (Task 2, 3, 8 tarafından kullanılır)

- [ ] **Step 1: Kickstart dosyasını oku ve Fedora 45'e uyarlama notları çıkar**

```bash
cat iso/foxai-os-rolling-kde.ks
```

- [ ] **Step 2: Değişiklikleri uygula**
  - `releasever 44` → `45`
  - Repo URL: `releases/44/` → `releases/45/`
  - `@^kde-desktop-environment` koru (F45'te geçerli)
  - `dracut-live`, `grub2-pc-modules`, `policycoreutils` koru
  - **YENİ paketler:** `kwin` (zaten @kde-desktop-environment içinde), `cpupower`, `libnotify`, `python3-dbus`, `python3-gobject`, `qt6-qtdeclarative` (KWin script QML için)

- [ ] **Step 3: Dosyayı yaz ve doğrula**
```bash
ksvalidator iso/foxai-os-rolling-kde.ks 2>&1 || echo "ksvalidator yok, manuel kontrol"
```

- [ ] **Step 4: Commit**
```bash
git add iso/foxai-os-rolling-kde.ks
git commit -m "chore(kickstart): Fedora 45 + dynamic island + game mode packages"
```

---

### Task 2: FoxAI Settings Bundle Hazırlama (3 Daemon + KWin Script)

**Files:**
- Create: `iso/foxai-settings-bundle/` (PyQt6 uygulama + 3 systemd user unit + 3 D-Bus policy + 3 polkit rule + KWin script)

**Interfaces:**
- Consumes: foxai-settings repo (ayrı klonlanmış, `foxai-settings/` dizini)
- Produces: ISO içine kopyalanacak bundle dizini (Task 3 kickstart %post'ta kullanır)

- [ ] **Step 1: foxai-settings reposunu klonla/kopya al**
```bash
cd "$PROJE" && cp -r foxai-settings iso/foxai-settings-bundle
```

- [ ] **Step 2: Bundle yapısını oluştur**
```
iso/foxai-settings-bundle/
├── foxai_settings/
│   ├── __init__.py
│   ├── dynamic_daemon.py          # Task 4: Dynamic Settings D-Bus
│   ├── dynamic_island_daemon.py   # Task 5: Dynamic Island D-Bus
│   ├── game_mode_daemon.py        # Task 6: Game Mode D-Bus
│   └── common/
│       ├── dbus_base.py           # Ortak D-Bus base class
│       └── polkit_helper.py       # Polkit auth helper
├── kwin/
│   └── dynamic-island/            # KWin script (Dynamic Island UI)
│       ├── metadata.json
│       ├── main.js
│       ├── DynamicIsland.qml
│       └── contents/
│           └── ui/
│               ├── Pill.qml
│               ├── NotificationItem.qml
│               ├── MediaControls.qml
│               └── SystemStatus.qml
├── foxai-settings-dynamic.service       # systemd user unit
├── foxai-dynamic-island.service         # systemd user unit
├── foxai-game-mode.service              # systemd user unit
├── org.foxai.Settings.Dynamic.conf      # D-Bus policy
├── org.foxai.DynamicIsland.conf         # D-Bus policy
├── org.foxai.GameMode.conf              # D-Bus policy
├── foxai-settings-dynamic.policy        # polkit rule
├── foxai-dynamic-island.policy          # polkit rule
├── foxai-game-mode.policy               # polkit rule
└── foxai-settings.desktop               # autostart
```

- [ ] **Step 3: 3 systemd user unit yaz**
```ini
# foxai-settings-dynamic.service
[Unit]
Description=FoxAI Settings Dynamic Module Manager
After=graphical-session.target
Wants=dbus.socket

[Service]
Type=dbus
BusName=org.foxai.Settings.Dynamic
ExecStart=/usr/bin/python3 -m foxai_settings.dynamic_daemon
Restart=on-failure
Environment=DISPLAY=:0

[Install]
WantedBy=default.target
```

```ini
# foxai-dynamic-island.service
[Unit]
Description=FoxAI Dynamic Island Overlay
After=graphical-session.target
Wants=dbus.socket plasmashell.service

[Service]
Type=dbus
BusName=org.foxai.DynamicIsland
ExecStart=/usr/bin/python3 -m foxai_settings.dynamic_island_daemon
Restart=on-failure
Environment=DISPLAY=:0
Environment=QT_QPA_PLATFORM=wayland

[Install]
WantedBy=default.target
```

```ini
# foxai-game-mode.service
[Unit]
Description=FoxAI Game Mode Optimizer
After=graphical-session.target
Wants=dbus.socket

[Service]
Type=dbus
BusName=org.foxai.GameMode
ExecStart=/usr/bin/python3 -m foxai_settings.game_mode_daemon
Restart=on-failure
Environment=DISPLAY=:0

[Install]
WantedBy=default.target
```

- [ ] **Step 4: 3 D-Bus policy yaz** (her biri sadece liveuser erişebilir)
```xml
<!-- org.foxai.DynamicIsland.conf -->
<!DOCTYPE busconfig PUBLIC "-//freedesktop//DTD D-Bus Bus Configuration 1.0//EN"
 "http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd">
<busconfig>
  <policy user="liveuser">
    <allow own="org.foxai.DynamicIsland"/>
    <allow send_destination="org.foxai.DynamicIsland"/>
  </policy>
  <policy context="default">
    <deny own="org.foxai.DynamicIsland"/>
    <deny send_destination="org.foxai.DynamicIsland"/>
  </policy>
</busconfig>
```

```xml
<!-- org.foxai.GameMode.conf -->
<!DOCTYPE busconfig PUBLIC "-//freedesktop//DTD D-Bus Bus Configuration 1.0//EN"
 "http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd">
<busconfig>
  <policy user="liveuser">
    <allow own="org.foxai.GameMode"/>
    <allow send_destination="org.foxai.GameMode"/>
  </policy>
  <policy context="default">
    <deny own="org.foxai.GameMode"/>
    <deny send_destination="org.foxai.GameMode"/>
  </policy>
</busconfig>
```
(org.foxai.Settings.Dynamic.conf zaten Task 1'de var)

- [ ] **Step 5: 3 Polkit rule yaz**
```javascript
// foxai-dynamic-island.policy
polkit.addRule(function(action, subject) {
  if (action.id == "org.foxai.dynamicisland.toggle" &&
      subject.user == "liveuser" && subject.active == true) {
    return polkit.Result.YES;
  }
});
```

```javascript
// foxai-game-mode.policy
polkit.addRule(function(action, subject) {
  if ((action.id == "org.foxai.gamemode.enable" || action.id == "org.foxai.gamemode.disable") &&
      subject.user == "liveuser" && subject.active == true) {
    return polkit.Result.YES;
  }
});
```
(foxai-settings-dynamic.policy zaten var)

- [ ] **Step 6: Commit**
```bash
git add iso/foxai-settings-bundle/
git commit -m "feat(bundle): foxai-settings 3-daemon bundle (dynamic, island, gamemode)"
```

---

### Task 3: Kickstart %post Bölümüne Bundle Kurulumu Ekleme

**Files:**
- Modify: `iso/foxai-os-rolling-kde.ks` (%post section genişletme)

**Interfaces:**
- Consumes: Task 1 (güncellenmiş kickstart), Task 2 (bundle dosyaları)
- Produces: ISO build sırasında 3 daemon + KWin script kurulu olacak

- [ ] **Step 1: %post bölümüne ekleme yap**
```bash
# foxai-settings bundle kurulumu
mkdir -p /usr/share/foxai-settings
cp -r /run/install/repo/foxai-settings-bundle/* /usr/share/foxai-settings/

# Python dependencies (Fedora 45 repo'dan)
dnf install -y python3-qt6 python3-dbus python3-gobject python3-pip qt6-qtdeclarative cpupower libnotify

# Systemd user units kur
mkdir -p /usr/lib/systemd/user/
cp /usr/share/foxai-settings/foxai-settings-dynamic.service /usr/lib/systemd/user/
cp /usr/share/foxai-settings/foxai-dynamic-island.service /usr/lib/systemd/user/
cp /usr/share/foxai-settings/foxai-game-mode.service /usr/lib/systemd/user/

# D-Bus policies kur
mkdir -p /etc/dbus-1/system.d/
cp /usr/share/foxai-settings/org.foxai.Settings.Dynamic.conf /etc/dbus-1/system.d/
cp /usr/share/foxai-settings/org.foxai.DynamicIsland.conf /etc/dbus-1/system.d/
cp /usr/share/foxai-settings/org.foxai.GameMode.conf /etc/dbus-1/system.d/

# Polkit rules kur
mkdir -p /etc/polkit-1/rules.d/
cp /usr/share/foxai-settings/foxai-settings-dynamic.policy /etc/polkit-1/rules.d/49-foxai-settings-dynamic.rules
cp /usr/share/foxai-settings/foxai-dynamic-island.policy /etc/polkit-1/rules.d/49-foxai-dynamic-island.rules
cp /usr/share/foxai-settings/foxai-game-mode.policy /etc/polkit-1/rules.d/49-foxai-game-mode.rules

# KWin script kur (Dynamic Island)
mkdir -p /usr/share/kwin/scripts/dynamic-island/
cp -r /usr/share/foxai-settings/kwin/dynamic-island/* /usr/share/kwin/scripts/dynamic-island/

# Liveuser için 3 servis enable et
runuser -l liveuser -c 'systemctl --user enable foxai-settings-dynamic.service'
runuser -l liveuser -c 'systemctl --user enable foxai-dynamic-island.service'
runuser -l liveuser -c 'systemctl --user enable foxai-game-mode.service'

# KWin script enable et (kwin --replace sonrası otomatik yüklenir)
runuser -l liveuser -c 'kwriteconfig6 --file kwinrc --group Scripts --key dynamic-island Enabled true'

# Autostart .desktop files
mkdir -p /etc/xdg/autostart/
cat > /etc/xdg/autostart/foxai-settings-dynamic.desktop <<'EOF'
[Desktop Entry]
Type=Application
Name=FoxAI Settings Dynamic
Exec=dbus-send --session --dest=org.foxai.Settings.Dynamic /org/foxai/Settings/Dynamic org.foxai.Settings.Dynamic.Start
Hidden=false
X-GNOME-Autostart-enabled=true
EOF

cat > /etc/xdg/autostart/foxai-dynamic-island.desktop <<'EOF'
[Desktop Entry]
Type=Application
Name=FoxAI Dynamic Island
Exec=dbus-send --session --dest=org.foxai.DynamicIsland /org/foxai/DynamicIsland org.foxai.DynamicIsland.Start
Hidden=false
X-GNOME-Autostart-enabled=true
EOF

cat > /etc/xdg/autostart/foxai-game-mode.desktop <<'EOF'
[Desktop Entry]
Type=Application
Name=FoxAI Game Mode
Exec=dbus-send --session --dest=org.foxai.GameMode /org/foxai/GameMode org.foxai.GameMode.Start
Hidden=false
X-GNOME-Autostart-enabled=true
EOF
```

- [ ] **Step 2: Kickstart dosyasına yaz ve commit**
```bash
git add iso/foxai-os-rolling-kde.ks
git commit -m "feat(kickstart): 3-daemon bundle + KWin script install in %post"
```

---

### Task 4: Dynamic Settings Daemon (Python D-Bus Service)

**Files:**
- Create: `iso/foxai-settings-bundle/foxai_settings/dynamic_daemon.py`
- Create: `iso/foxai-settings-bundle/foxai_settings/common/dbus_base.py`
- Create: `iso/foxai-settings-bundle/foxai_settings/common/polkit_helper.py`

**Interfaces:**
- Consumes: D-Bus (session bus), polkit, systemctl
- Produces: `org.foxai.Settings.Dynamic` D-Bus servisi, modül toggle API

- [ ] **Step 1: Ortak base class yaz (dbus_base.py)**
```python
# dbus_base.py
import dbus
import dbus.service
import dbus.mainloop.glib
from gi.repository import GLib

class DBusServiceBase(dbus.service.Object):
    def __init__(self, bus_name, object_path, interface_name, bus=None):
        if bus is None:
            dbus.mainloop.glib.DBusGMainLoop(set_as_default=True)
            bus = dbus.SessionBus()
        self._bus = bus
        self._bus_name = dbus.service.BusName(bus_name, bus)
        super().__init__(bus, object_path)
        self._interface = interface_name
    
    def run(self):
        loop = GLib.MainLoop()
        loop.run()
    
    def emit_signal(self, signal_name, *args):
        self.PropertiesChanged(self._interface, {signal_name: args[0] if args else None}, [], dbus_interface='org.freedesktop.DBus.Properties')
```

- [ ] **Step 2: Polkit helper yaz (polkit_helper.py)**
```python
# polkit_helper.py
import dbus

def check_polkit(caller_uid, action_id):
    """Polkit authority check via D-Bus"""
    try:
        bus = dbus.SystemBus()
        authority = bus.get_object('org.freedesktop.PolicyKit1', '/org/freedesktop/PolicyKit1/Authority')
        iface = dbus.Interface(authority, 'org.freedesktop.PolicyKit1.Authority')
        subject = ('unix-user', {'uid': dbus.UInt32(caller_uid)})
        result = iface.CheckAuthorization(subject, action_id, {}, dbus.UInt32(1), '', dbus.Interface(bus.get_object('org.freedesktop.DBus', '/org/freedesktop/DBus'), 'org.freedesktop.DBus'))
        return result[0] == 1  # YES
    except Exception:
        return False

def get_caller_uid_from_message():
    """D-Bus message context'ten caller_uid al"""
    # systemd D-Bus activation context'ten gelir
    # Bu basit implementation, production'da message.get_sender() kullan
    return 1000  # liveuser uid
```

- [ ] **Step 3: Dynamic Settings Daemon yaz (dynamic_daemon.py)**
```python
# dynamic_daemon.py
#!/usr/bin/env python3
from .common.dbus_base import DBusServiceBase
from .common.polkit_helper import check_polkit, get_caller_uid_from_message
import subprocess
import json

BUS_NAME = "org.foxai.Settings.Dynamic"
OBJECT_PATH = "/org/foxai/Settings/Dynamic"
INTERFACE = "org.foxai.Settings.Dynamic"

MODULES = {
    "network": {"name": "Network & Internet", "service": "NetworkManager", "icon": "network-wired"},
    "bluetooth": {"name": "Bluetooth", "service": "bluetooth", "icon": "bluetooth"},
    "firewall": {"name": "Firewall", "service": "firewalld", "icon": "security-high"},
    "privacy": {"name": "Privacy & Security", "service": None, "icon": "preferences-system-privacy"},
    "power": {"name": "Power & Battery", "service": "upower", "icon": "battery"},
}

class DynamicSettings(DBusServiceBase):
    def __init__(self, bus=None):
        super().__init__(BUS_NAME, OBJECT_PATH, INTERFACE, bus)
        self.modules_state = {k: True for k in MODULES}
    
    @dbus.service.method(INTERFACE, in_signature='s', out_signature='b')
    def ToggleModule(self, module_id):
        if module_id not in MODULES:
            raise dbus.exceptions.DBusException("Invalid module", name="org.foxai.Settings.Error.InvalidModule")
        
        # Polkit check
        caller_uid = get_caller_uid_from_message()
        if not check_polkit(caller_uid, "org.foxai.settings.dynamic.toggle"):
            raise dbus.exceptions.DBusException("Permission denied", name="org.foxai.Settings.Error.PermissionDenied")
        
        self.modules_state[module_id] = not self.modules_state[module_id]
        self._apply_module(module_id)
        self.emit_signal("ModuleToggled", module_id, self.modules_state[module_id])
        return self.modules_state[module_id]
    
    @dbus.service.method(INTERFACE, out_signature='a{sv}')
    def GetModules(self):
        return {k: {"enabled": v, "name": MODULES[k]["name"], "icon": MODULES[k]["icon"]} for k, v in self.modules_state.items()}
    
    @dbus.service.method(INTERFACE, in_signature='s', out_signature='b')
    def IsEnabled(self, module_id):
        return self.modules_state.get(module_id, False)
    
    def _apply_module(self, module_id):
        svc = MODULES[module_id].get("service")
        if svc:
            action = "enable --now" if self.modules_state[module_id] else "disable --now"
            subprocess.run(["systemctl", *action.split(), svc], capture_output=True)
        if module_id == "privacy":
            subprocess.run(["/usr/local/bin/foxguard-hardening.sh"], capture_output=True)

if __name__ == "__main__":
    DynamicSettings().run()
```

- [ ] **Step 4: __init__.py dosyaları oluştur**
- [ ] **Step 5: Syntax test et**
```bash
python3 -m py_compile iso/foxai-settings-bundle/foxai_settings/dynamic_daemon.py
python3 -m py_compile iso/foxai-settings-bundle/foxai_settings/common/dbus_base.py
python3 -m py_compile iso/foxai-settings-bundle/foxai_settings/common/polkit_helper.py
```
- [ ] **Step 6: Commit**
```bash
git add iso/foxai-settings-bundle/foxai_settings/
git commit -m "feat(dynamic): D-Bus daemon for dynamic settings toggle"
```

---

### Task 5: Dynamic Island Daemon + KWin Script (JavaScript/QML)

**Files:**
- Create: `iso/foxai-settings-bundle/foxai_settings/dynamic_island_daemon.py`
- Create: `iso/foxai-settings-bundle/kwin/dynamic-island/` (KWin script)

**Interfaces:**
- Consumes: D-Bus (session bus), KWin scripting API, libnotify
- Produces: `org.foxai.DynamicIsland` D-Bus servisi, KWin overlay UI

- [ ] **Step 1: Dynamic Island Daemon yaz (dynamic_island_daemon.py)**
```python
# dynamic_island_daemon.py
#!/usr/bin/env python3
from .common.dbus_base import DBusServiceBase
from .common.polkit_helper import check_polkit, get_caller_uid_from_message
import dbus
import json
import subprocess

BUS_NAME = "org.foxai.DynamicIsland"
OBJECT_PATH = "/org/foxai/DynamicIsland"
INTERFACE = "org.foxai.DynamicIsland"

class DynamicIsland(DBusServiceBase):
    def __init__(self, bus=None):
        super().__init__(BUS_NAME, OBJECT_PATH, INTERFACE, bus)
        self.visible = False
        self.current_data = {"type": "none", "payload": {}}
        self._kwin_script_loaded = False
    
    @dbus.service.method(INTERFACE, in_signature='sv', out_signature='b')
    def Show(self, data_type, payload_json):
        """Dynamic Island'ı göster: type=notification|media|system|call, payload=JSON"""
        import json
        payload = json.loads(payload_json)
        self.current_data = {"type": data_type, "payload": payload}
        self.visible = True
        self._send_to_kwin("show", self.current_data)
        self.emit_signal("VisibilityChanged", True, data_type)
        return True
    
    @dbus.service.method(INTERFACE, out_signature='b')
    def Hide(self):
        self.visible = False
        self._send_to_kwin("hide", {})
        self.emit_signal("VisibilityChanged", False, "none")
        return True
    
    @dbus.service.method(INTERFACE, out_signature='sv')
    def GetState(self):
        import json
        return (self.current_data["type"], json.dumps(self.current_data["payload"]))
    
    @dbus.service.method(INTERFACE, in_signature='b', out_signature='b')
    def SetEnabled(self, enabled):
        """Dynamic Island özelliğini tamamen aç/kapa"""
        if not enabled and self.visible:
            self.Hide()
        self._send_to_kwin("set_enabled", {"enabled": enabled})
        return enabled
    
    def _send_to_kwin(self, action, data):
        """KWin script'e D-Bus üzerinden mesaj gönder"""
        try:
            bus = dbus.SessionBus()
            kwin = bus.get_object("org.kde.KWin", "/Scripting")
            iface = dbus.Interface(kwin, "org.kde.kwin.Scripting")
            # KWin script'in register ettiği D-Bus interface'ine gönder
            # Alternatif: QDBusMessage ile broadcast
        except Exception:
            pass  # KWin script henüz yüklenmemiş olabilir

if __name__ == "__main__":
    DynamicIsland().run()
```

- [ ] **Step 2: KWin Script yaz (metadata.json)**
```json
{
  "KPlugin": {
    "Name": "FoxAI Dynamic Island",
    "Description": "iOS-style Dynamic Island overlay for notifications, media, system status",
    "Version": "1.0",
    "Authors": [{"name": "FoxAI Team", "email": "team@foxai.dev"}],
    "License": "MIT",
    "Website": "https://github.com/Can-5/foxai-os",
    "EnabledByDefault": true
  },
  "X-KWin-Effect": {
    "Name": "dynamic-island"
  }
}
```

- [ ] **Step 3: KWin Script ana dosya (main.js)**
```javascript
// main.js - KWin effect script
import QtQuick 2.15
import QtQuick.Window 2.15
import org.kde.kwin 2.0 as KWin

KWin.Effect.register("dynamic-island", class DynamicIslandEffect extends KWin.Effect {
    constructor() {
        super();
        this.island = null;
        this.enabled = true;
        this.registerDBusInterface();
    }
    
    registerDBusInterface() {
        // D-Bus interface register et
        const bus = QDBusConnection.sessionBus();
        bus.registerObject("/org/foxai/DynamicIsland/KWin", this, QDBusConnection.ExportAllSlots);
        bus.registerService("org.foxai.DynamicIsland.KWin");
    }
    
    @QDBusSlot("QVariantMap")
    show(data) {
        if (!this.enabled) return;
        if (!this.island) this.createIsland();
        this.island.updateData(data);
        this.island.show();
    }
    
    @QDBusSlot()
    hide() {
        if (this.island) this.island.hide();
    }
    
    @QDBusSlot("bool")
    setEnabled(enabled) {
        this.enabled = enabled;
        if (!enabled && this.island) this.island.hide();
    }
    
    createIsland() {
        const component = Qt.createComponent("qrc:/DynamicIsland.qml");
        this.island = component.createObject(KWin.Effects.overlayWindow);
        this.island.x = (KWin.Effects.overlayWindow.width - this.island.width) / 2;
        this.island.y = 8; // Top margin
    }
});
```

- [ ] **Step 4: Dynamic Island QML UI (DynamicIsland.qml + Pill.qml + sub-components)**
```qml
// DynamicIsland.qml
import QtQuick 2.15
import QtQuick.Controls 2.15
import QtGraphicalEffects 1.15

Item {
    id: root
    width: 400
    height: 48
    property string currentType: "none"
    property var currentPayload: {}
    property bool visible: false
    
    // Pill container with rounded corners
    Rectangle {
        id: pill
        anchors.centerIn: parent
        width: root.width
        height: root.height
        radius: 24
        color: "#1e1e2e"
        border.color: "#313244"
        border.width: 1
        
        // Blur effect behind
        Layer {
            effect: FastBlur { radius: 20; transparentBorder: true }
            anchors.fill: pill
            source: pill
        }
        
        // Content based on type
        Loader {
            id: contentLoader
            anchors.fill: parent
            sourceComponent: pillContent
        }
    }
    
    // Animation
    PropertyAnimation {
        id: showAnim
        target: root
        property: "opacity"
        from: 0; to: 1; duration: 200; easing.type: Easing.OutCubic
    }
    PropertyAnimation {
        id: hideAnim
        target: root
        property: "opacity"
        from: 1; to: 0; duration: 200; easing.type: Easing.InCubic
        onStopped: root.visible = false
    }
    
    function show() {
        root.visible = true
        root.opacity = 0
        showAnim.start()
    }
    function hide() {
        hideAnim.start()
    }
    function updateData(data) {
        root.currentType = data.type
        root.currentPayload = data.payload
        contentLoader.sourceComponent = getComponentForType(data.type)
    }
    
    Component {
        id: pillContent
        // Default empty
    }
    Component {
        id: notificationContent
        NotificationItem { anchors.fill: parent; payload: root.currentPayload }
    }
    Component {
        id: mediaContent
        MediaControls { anchors.fill: parent; payload: root.currentPayload }
    }
    Component {
        id: systemContent
        SystemStatus { anchors.fill: parent; payload: root.currentPayload }
    }
    Component {
        id: callContent
        // Call UI
    }
    
    function getComponentForType(type) {
        switch(type) {
            case "notification": return notificationContent
            case "media": return mediaContent
            case "system": return systemContent
            case "call": return callContent
            default: return pillContent
        }
    }
}
```

```qml
// contents/ui/Pill.qml - Base pill component
import QtQuick 2.15

Rectangle {
    radius: 24
    color: "transparent"
}
```

```qml
// contents/ui/NotificationItem.qml
import QtQuick 2.15
import QtQuick.Controls 2.15

Item {
    property var payload: {}
    RowLayout { anchors.fill: parent; anchors.margins: 12
        Image { source: payload.icon || "dialog-information"; Layout.preferredWidth: 24; Layout.preferredHeight: 24 }
        ColumnLayout {
            Text { text: payload.title || "Notification"; font.bold: true; color: "#cdd6f4"; Layout.fillWidth: true }
            Text { text: payload.body || ""; color: "#9399b2"; font.pixelSize: 12; Layout.fillWidth: true; elide: Text.ElideRight }
        }
    }
}
```

```qml
// contents/ui/MediaControls.qml
import QtQuick 2.15
import QtQuick.Controls 2.15

Item {
    property var payload: {}
    RowLayout { anchors.fill: parent; anchors.margins: 12; spacing: 8
        Image { source: payload.artUrl || ""; Layout.preferredWidth: 40; Layout.preferredHeight: 40; fillMode: Image.PreserveAspectCrop; radius: 4 }
        ColumnLayout {
            Text { text: payload.title || "Unknown"; font.bold: true; color: "#cdd6f4"; elide: Text.ElideRight }
            Text { text: payload.artist || ""; color: "#9399b2"; font.pixelSize: 12; elide: Text.ElideRight }
        }
        RowLayout {
            ToolButton { iconSource: "media-playback-start"; onClicked: MPRIS2.play() }
            ToolButton { iconSource: "media-skip-forward"; onClicked: MPRIS2.next() }
        }
    }
}
```

```qml
// contents/ui/SystemStatus.qml
import QtQuick 2.15

Item {
    property var payload: {}
    RowLayout { anchors.fill: parent; anchors.margins: 12; spacing: 16
        // CPU
        Row { spacing: 4
            Image { source: "utilities-system-monitor"; width: 16; height: 16 }
            Text { text: payload.cpu + "%"; color: "#cdd6f4"; font.pixelSize: 12 }
        }
        // RAM
        Row { spacing: 4
            Image { source: "drive-harddisk"; width: 16; height: 16 }
            Text { text: payload.ram + "%"; color: "#cdd6f4"; font.pixelSize: 12 }
        }
        // GPU
        Row { spacing: 4
            Image { source: "video-display"; width: 16; height: 16 }
            Text { text: payload.gpu + "%"; color: "#cdd6f4"; font.pixelSize: 12 }
        }
    }
}
```

- [ ] **Step 5: KWin script dosyalarını bundle'a kopyala ve syntax test et**
```bash
# QML syntax check (qt6-qmllint varsa)
qt6-qmllint iso/foxai-settings-bundle/kwin/dynamic-island/DynamicIsland.qml 2>&1 || echo "qmllint yok"
```

- [ ] **Step 6: Commit**
```bash
git add iso/foxai-settings-bundle/kwin/ iso/foxai-settings-bundle/foxai_settings/dynamic_island_daemon.py
git commit -m "feat(dynamic-island): KWin script + D-Bus daemon for iOS-style Dynamic Island"
```

---

### Task 6: Game Mode Daemon (Python D-Bus Service)

**Files:**
- Create: `iso/foxai-settings-bundle/foxai_settings/game_mode_daemon.py`

**Interfaces:**
- Consumes: D-Bus (session bus), cpupower, systemctl, libnotify, KWin D-Bus
- Produces: `org.foxai.GameMode` D-Bus servisi, game mode enable/disable + auto-restore

- [ ] **Step 1: Game Mode Daemon yaz (game_mode_daemon.py)**
```python
# game_mode_daemon.py
#!/usr/bin/env python3
from .common.dbus_base import DBusServiceBase
from .common.polkit_helper import check_polkit, get_caller_uid_from_message
import subprocess
import json
import os
import dbus

BUS_NAME = "org.foxai.GameMode"
OBJECT_PATH = "/org/foxai/GameMode"
INTERFACE = "org.foxai.GameMode"

class GameMode(DBusServiceBase):
    def __init__(self, bus=None):
        super().__init__(BUS_NAME, OBJECT_PATH, INTERFACE, bus)
        self.enabled = False
        self.saved_state = {}  # Rollback için
        self._game_processes = set()  # PID tracking
    
    @dbus.service.method(INTERFACE, out_signature='b')
    def Enable(self):
        """Game Mode aktif et"""
        caller_uid = get_caller_uid_from_message()
        if not check_polkit(caller_uid, "org.foxai.gamemode.enable"):
            raise dbus.exceptions.DBusException("Permission denied", name="org.foxai.GameMode.Error.PermissionDenied")
        
        if self.enabled:
            return True
        
        self._save_state()
        self._apply_optimizations()
        self.enabled = True
        self.emit_signal("StateChanged", True)
        self._notify("Game Mode Enabled", "System optimized for gaming")
        return True
    
    @dbus.service.method(INTERFACE, out_signature='b')
    def Disable(self):
        """Game Mode devre dışı bırak + rollback"""
        caller_uid = get_caller_uid_from_message()
        if not check_polkit(caller_uid, "org.foxai.gamemode.disable"):
            raise dbus.exceptions.DBusException("Permission denied", name="org.foxai.GameMode.Error.PermissionDenied")
        
        if not self.enabled:
            return True
        
        self._restore_state()
        self.enabled = False
        self.emit_signal("StateChanged", False)
        self._notify("Game Mode Disabled", "System restored to normal")
        return True
    
    @dbus.service.method(INTERFACE, out_signature='b')
    def IsEnabled(self):
        return self.enabled
    
    @dbus.service.method(INTERFACE, in_signature='i', out_signature='b')
    def RegisterGame(self, pid):
        """Oyun sürecini kaydet (auto-disable için)"""
        self._game_processes.add(pid)
        if not self.enabled:
            self.Enable()
        return True
    
    @dbus.service.method(INTERFACE, in_signature='i', out_signature='b')
    def UnregisterGame(self, pid):
        """Oyun süreci bitti"""
        self._game_processes.discard(pid)
        if not self._game_processes and self.enabled:
            self.Disable()
        return True
    
    @dbus.service.method(INTERFACE, out_signature='a{sv}')
    def GetStatus(self):
        return {
            "enabled": self.enabled,
            "tracked_games": list(self._game_processes),
            "cpu_governor": self._get_cpu_governor(),
            "kwin_effects_disabled": self.saved_state.get("kwin_effects", False)
        }
    
    def _save_state(self):
        """Mevcut sistem durumunu kaydet"""
        # CPU governor
        try:
            result = subprocess.run(["cpupower", "frequency-info", "-p"], capture_output=True, text=True)
            self.saved_state["cpu_governor"] = result.stdout.strip()
        except:
            self.saved_state["cpu_governor"] = "powersave"
        
        # KWin effects
        try:
            bus = dbus.SessionBus()
            kwin = bus.get_object("org.kde.KWin", "/KWin")
            iface = dbus.Interface(kwin, "org.kde.KWin")
            self.saved_state["kwin_effects"] = True  # Basit: efektler açıksa
        except:
            self.saved_state["kwin_effects"] = False
        
        # Bildirimler (libnotify daemon durdurma)
        self.saved_state["notifications"] = True
    
    def _apply_optimizations(self):
        """Performans optimizasyonları uygula"""
        # 1. CPU governor -> performance
        subprocess.run(["pkexec", "cpupower", "frequency-set", "-g", "performance"], capture_output=True)
        
        # 2. KWin effects kapat (D-Bus)
        try:
            bus = dbus.SessionBus()
            kwin = bus.get_object("org.kde.KWin", "/KWin")
            iface = dbus.Interface(kwin, "org.kde.KWin")
            iface.toggleCompositing()  # Compositing kapat
            # Veya spesifik efektleri kapat
        except:
            pass
        
        # 3. Bildirimleri durdur (notify-send engelle)
        subprocess.run(["pkill", "-f", "dunst"], capture_output=True)  # Eğer dunst varsa
        # Plasma notification daemon
        subprocess.run(["qdbus", "org.kde.plasmashell", "/org/kde/osdService", "org.kde.osdService.setEnabled", "false"], capture_output=True)
        
        # 4. Gereksiz servisleri durdur
        for svc in ["bluetooth", "cups", "avahi-daemon"]:
            subprocess.run(["systemctl", "stop", svc], capture_output=True)
        
        # 5. I/O scheduler -> none/mq-deadline (NVMe için)
        for block in ["/sys/block/nvme0n1/queue/scheduler", "/sys/block/sda/queue/scheduler"]:
            if os.path.exists(block):
                with open(block, "w") as f:
                    f.write("none\n")
    
    def _restore_state(self):
        """Kaydedilen durumu geri yükle"""
        # CPU governor
        gov = self.saved_state.get("cpu_governor", "powersave")
        subprocess.run(["pkexec", "cpupower", "frequency-set", "-g", gov], capture_output=True)
        
        # KWin effects aç
        try:
            bus = dbus.SessionBus()
            kwin = bus.get_object("org.kde.KWin", "/KWin")
            iface = dbus.Interface(kwin, "org.kde.KWin")
            iface.toggleCompositing()
        except:
            pass
        
        # Bildirimleri aç
        subprocess.run(["qdbus", "org.kde.plasmashell", "/org/kde/osdService", "org.kde.osdService.setEnabled", "true"], capture_output=True)
        
        # Servisleri başlat
        for svc in ["bluetooth", "cups", "avahi-daemon"]:
            subprocess.run(["systemctl", "start", svc], capture_output=True)
        
        # I/O scheduler restore
        for block in ["/sys/block/nvme0n1/queue/scheduler", "/sys/block/sda/queue/scheduler"]:
            if os.path.exists(block):
                with open(block, "w") as f:
                    f.write("[mq-deadline] none\n")
    
    def _get_cpu_governor(self):
        try:
            result = subprocess.run(["cpupower", "frequency-info", "-p"], capture_output=True, text=True)
            return result.stdout.strip()
        except:
            return "unknown"
    
    def _notify(self, title, body):
        subprocess.run(["notify-send", "-u", "normal", "-a", "FoxAI GameMode", title, body], capture_output=True)

if __name__ == "__main__":
    GameMode().run()
```

- [ ] **Step 2: Syntax test et**
```bash
python3 -m py_compile iso/foxai-settings-bundle/foxai_settings/game_mode_daemon.py
```

- [ ] **Step 3: Commit**
```bash
git add iso/foxai-settings-bundle/foxai_settings/game_mode_daemon.py
git commit -m "feat(game-mode): D-Bus daemon for gaming optimization (CPU governor, KWin, services)"
```

---

### Task 7: ISO Build Script Güncellemesi ve Derleme

**Files:**
- Modify: `iso/vm-build.sh` (Fedora 45 ISO indirme URL, --releasever 45)

**Interfaces:**
- Consumes: Task 1, 2, 3, 4, 5, 6
- Produces: `iso/out/FoxAI-OS-Rolling-KDE-x86_64.iso`

- [ ] **Step 1: vm-build.sh kontrol et ve Fedora 45 ISO URL'sini güncelle**
```bash
# Fedora 45 Server netinst ISO
ISO_URL="https://dl.fedoraproject.org/pub/fedora/linux/releases/45/Server/x86_64/iso/Fedora-Server-netinst-x86_64-45-1.4.iso"
```

- [ ] **Step 2: Kickstart %pre'e bundle indirme ekle (GitHub raw)**
```bash
%pre
cd /tmp
curl -sL https://github.com/Can-5/foxai-settings/archive/refs/heads/main.tar.gz | tar xz
mv foxai-settings-main /foxai-settings-bundle
%end
```

- [ ] **Step 3: Derlemeyi başlat**
```bash
cd "$PROJE"/foxai-os
pkexec ./iso/vm-build.sh 14336 2>&1 | tee build.log
```

- [ ] **Step 4: ISO doğrula**
```bash
ls -lh iso/out/FoxAI-OS-Rolling-KDE-x86_64.iso
file iso/out/FoxAI-OS-Rolling-KDE-x86_64.iso
# QEMU test boot
qemu-system-x86_64 -m 4096 -cpu host -enable-kvm -cdrom iso/out/FoxAI-OS-Rolling-KDE-x86_64.iso -boot d -display gtk
```

- [ ] **Step 5: Commit**
```bash
git add iso/vm-build.sh iso/foxai-os-rolling-kde.ks
git commit -m "build: Fedora 45 ISO with Dynamic Island + Game Mode + Dynamic Settings"
```

---

### Task 8: FoxAI Settings UI Entegrasyonu (3 Sayfa: Dynamic Settings + Dynamic Island + Game Mode)

**Files:**
- Modify: `iso/foxai-settings-bundle/` (mevcut foxai-settings koduna 3 yeni sayfa ekle)

**Interfaces:**
- Consumes: Task 4, 5, 6 (3 D-Bus daemon)
- Produces: UI'de modül toggle, Dynamic Island ayarları, Game Mode kontrolü

- [ ] **Step 1: Dynamic Settings sayfası (zaten Task 4'te planlı)**
  - `foxai-settings/pages/dynamic.py` — modül toggle switch'leri

- [ ] **Step 2: Dynamic Island sayfası (yeni)**
  - `foxai-settings/pages/dynamic_island.py`
  - Aç/kapa master switch
  - Pozisyon (top-center, top-left, top-right)
  - Boyut (compact, expanded)
  - Gösterilecek içerikler: notifications, media, system, calls (checkbox'lar)
  - Renk/tema ayarları (Catppuccin Mocha/Frappe/Latte/Macchiato)
  - Test butonu: "Show Test Notification/Media/System"

- [ ] **Step 3: Game Mode sayfası (yeni)**
  - `foxai-settings/pages/game_mode.py`
  - Master enable/disable switch
  - Otomatik algılama: "Steam/Lutris/Heroic oyun başladığında auto-enable"
  - Manuel oyun PID ekleme
  - Optimizasyon seçenekleri (checkbox'lar):
    - [x] CPU Governor: Performance
    - [x] KWin Compositing/Effects: Disable
    - [x] Bildirimler: Do Not Disturb
    - [x] Arka plan servisleri: Stop (bluetooth, cups, avahi)
    - [x] I/O Scheduler: none (NVMe)
  - Mevcut durum göstergesi: CPU governor, KWin durumu, takip edilen oyunlar
  - "Rollback Test" butonu

- [ ] **Step 4: Ana navigasyona 3 entry ekle**
  - Sidebar: "Dynamic Settings", "Dynamic Island", "Game Mode"

- [ ] **Step 5: D-Bus client helper sınıfı ekle**
  - `foxai-settings/utils/dbus_client.py` — 3 servis için unified client

- [ ] **Step 6: Test et (ISO içinde veya live sistemde)**

- [ ] **Step 7: Commit**
```bash
git add iso/foxai-settings-bundle/
git commit -m "feat(ui): 3-page integration (Dynamic Settings, Dynamic Island, Game Mode)"
```

---

### Task 9: Final ISO Test ve Release Hazırlığı

**Files:**
- ISO dosyası, README güncelleme

**Interfaces:**
- Consumes: Task 7 (build edilmiş ISO)
- Produces: Test edilmiş, release hazır ISO

- [ ] **Step 1: QEMU'de full test**
  - Boot → liveuser autologin → KDE Plasma masaüstü
  - FoxAI Settings aç → 3 sayfa görünmeli
  - **Dynamic Settings:** Modül toggle test et (network, bluetooth, firewall, privacy, power) — polkit prompt gelmemeli
  - **Dynamic Island:** Master switch aç → test notification/media/system gönder → pill overlay çıkmalı, animasyonlu açılmalı, 3 sn sonra kapanmalı
  - **Game Mode:** Enable → CPU governor performance olmalı, KWin effects kapanmalı, bildirimler durmalı, servisler durmalı → Disable → hepsi rollback olmalı
  - Oyun simülasyonu: `RegisterGame(pid)` → auto-enable → `UnregisterGame(pid)` → auto-disable

- [ ] **Step 2: Performans test**
  - Idle RAM: 3 daemon + KWin script < 50MB
  - Idle CPU: < 1%
  - Game Mode enable/disable latency < 2s

- [ ] **Step 3: SHA256 üret**
```bash
sha256sum iso/out/FoxAI-OS-Rolling-KDE-x86_64.iso > iso/out/SHA256SUMS
```

- [ ] **Step 4: README.md güncelle** (yeni ISO adı, volid, 3 özellik: Dynamic Settings, Dynamic Island, Game Mode)

- [ ] **Step 5: GitHub Release oluştur** (kullanıcı onayıyla)
```bash
gh release create v2.0 iso/out/FoxAI-OS-Rolling-KDE-x86_64.iso --title "FoxAI OS Rolling KDE (Fedora 45)" --notes "Dynamic Settings module toggle + Dynamic Island (iOS-style overlay) + Game Mode (gaming optimization)"
```

- [ ] **Step 6: Final commit**
```bash
git add README.md
git commit -m "docs: Fedora 45 release notes + Dynamic Island + Game Mode"
```

---

## Execution Notes

- **Task 1-6** birbiriyle bağımsız geliştirilebilir (paralel yapılabilir: 1, 2, 4, 5, 6)
- **Task 3** Task 1 ve 2'yi bekler
- **Task 7** Task 1-6 tamamlanmasını bekler
- **Task 8** UI geliştireme — ISO build sonrası live test ile yapılabilir (paralel Task 7 ile)
- **Task 9** release süreci — kullanıcı onayı gerektirir

**Öneri execution:** Native (bu oturumda ben uygularım, task'lar sıralı ama bağımsız kısımlar paralel)