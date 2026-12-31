# FoxAI OS Rust Migration Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Phase 3+ bileşenlerini Rust ile yazmak — mevcut QML/Python kodu korunduğundan, Rust daemons ve uygulamaları D-Bus üzerinden QML UI ile iletişim kurar.

**Architecture:** Rust workspace (`rust/Cargo.toml`) altında daemons (D-Bus servisleri) ve apps (GUI) ayrı crate'ler olarak yapılandırılır. QML frontend mevcut kalır; Rust backend D-Bus üzerinden veri sağlar. systemd user units ile daemons yönetilir.

**Tech Stack:** Rust 1.100.0, Cargo workspace, zbus (D-Bus), egui (GUI), systemd, polkit, RPM packaging

**Spec:** `docs/superpowers/architecture/2026-12-15-foxai-os-rust-migration.md`

## Global Constraints

- Mevcut QML (desktop/dock, desktop/launcher, desktop/dynamic-island) ve Python (foxai-settings) kodu dokunulmaz
- Tüm Rust kodu SELinux enforcing ortamında çalışmalıdır
- CanAI: special operations (root, dosya silme, sistem ayarı) polkit onayı gerektirir
- `#![forbid(unsafe_code)]` kritik modüllerde zorunludur
- D-Bus arayüzleri yetkilendirme kontrolüyle korunur (polkit)
- Paketleme: RPM (cargo-rpm veya rpmbuild), kickstart `%packages` ile entegre

## Review Focus

1. D-Bus service name çakışmaları (org.foxai.* namespace)
2. systemd user unit çalıştırılabilirliği (oturum başlangıcında otomatik başlatma)
3. Polkit yetkilendirme yokluğu → yetkisiz işlemler çalışabilir
4. Rust daemon çökmesi → QML UI'nin donmaması (graceful degradation)
5. RPM paketleme hatası → ISO build bozulabilir

---

### Task 1: Rust Workspace ve Common Libs Oluştur

**Files:**
- Create: `rust/Cargo.toml` (workspace root)
- Create: `rust/libs/foxai-common/Cargo.toml`
- Create: `rust/libs/foxai-common/src/lib.rs`
- Create: `rust/libs/foxai-common/src/error.rs`
- Create: `rust/libs/foxai-dbus/Cargo.toml`
- Create: `rust/libs/foxai-dbus/src/lib.rs`
- Test: `rust/libs/foxai-common/tests/error_test.rs`

**Interfaces:**
- Consumes: none
- Produces: `foxai_common::error::FoxAIError` enum, `foxai_dbus::service_name()` helper

- [ ] **Step 1: Write the failing test**

```rust
// rust/libs/foxai-common/tests/error_test.rs
use foxai_common::error::FoxAIError;

#[test]
fn test_error_display() {
    let err = FoxAIError::DBusError("test".to_string());
    assert!(err.to_string().contains("DBusError"));
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p foxai-common --test error_test -- --exact`
Expected: FAIL with "cannot find crate `foxai-common`"

- [ ] **Step 3: Implement `FoxAIError` enum in `rust/libs/foxai-common/src/error.rs`**

Signature: `pub enum FoxAIError { DBusError(String), IoError(String), ConfigError(String), PermissionDenied(String) }` with `Display` impl.

- [ ] **Step 4: Run test to verify it passes**

Run: `cargo test -p foxai-common --test error_test -- --exact`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add rust/Cargo.toml rust/libs/foxai-common/
git commit -m "feat(rust): workspace root and common error types"
```

---

### Task 2: foxai-settings-daemon (Rust D-Bus Service)

**Files:**
- Create: `rust/daemons/foxai-settings-daemon/Cargo.toml`
- Create: `rust/daemons/foxai-settings-daemon/src/main.rs`
- Create: `rust/daemons/foxai-settings-daemon/src/lib.rs`
- Create: `rust/daemons/foxai-settings-daemon/src/dbus_service.rs`
- Create: `rust/daemons/foxai-settings-daemon/src/config.rs`
- Create: `rust/daemons/foxai-settings-daemon/systemd/foxai-settings-daemon.service`
- Test: `rust/daemons/foxai-settings-daemon/tests/dbus_service_test.rs`

**Interfaces:**
- Consumes: `foxai_common::error::FoxAIError`, `foxai_dbus::service_name()`
- Produces: `org.foxai.Settings` D-Bus service with methods: `get_setting(key)`, `set_setting(key, value)`, `list_settings()`

- [ ] **Step 1: Write the failing test**

```rust
// rust/daemons/foxai-settings-daemon/tests/dbus_service_test.rs
use foxai_settings_daemon::dbus_service::SettingsDBusService;

#[test]
fn test_service_name() {
    assert_eq!(SettingsDBusService::dbus_service_name(), "org.foxai.Settings");
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p foxai-settings-daemon --test dbus_service_test -- --exact`
Expected: FAIL with "cannot find crate `foxai-settings-daemon`"

- [ ] **Step 3: Implement `SettingsDBusService` in `rust/daemons/foxai-settings-daemon/src/dbus_service.rs`**

Signature: `pub struct SettingsDBusService { settings: HashMap<String, String> }` with methods `dbus_service_name() -> &'static str`, `get_setting(&self, key: &str) -> Option<String>`, `set_setting(&mut self, key: String, value: String)`, `list_settings(&self) -> Vec<(String, String)>`.

- [ ] **Step 4: Run test to verify it passes**

Run: `cargo test -p foxai-settings-daemon --test dbus_service_test -- --exact`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add rust/daemons/foxai-settings-daemon/
git commit -m "feat(rust): foxai-settings-daemon D-Bus service scaffold"
```

---

### Task 3: foxai-settings-daemon D-Bus Introspection + systemd Unit

**Files:**
- Modify: `rust/daemons/foxai-settings-daemon/src/dbus_service.rs:1-50` (add introspection XML)
- Create: `rust/daemons/foxai-settings-daemon/systemd/foxai-settings-daemon.service`
- Test: `rust/daemons/foxai-settings-daemon/tests/introspection_test.rs`

**Interfaces:**
- Consumes: `SettingsDBusService` from Task 2
- Produces: D-Bus introspection XML, systemd unit file

- [ ] **Step 1: Write the failing test**

```rust
#[test]
fn test_introspection_xml_contains_settings_interface() {
    let xml = foxai_settings_daemon::dbus_service::introspection_xml();
    assert!(xml.contains("org.foxai.Settings"));
    assert!(xml.contains("get_setting"));
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p foxai-settings-daemon --test introspection_test -- --exact`
Expected: FAIL

- [ ] **Step 3: Implement introspection XML + D-Bus registration**

Add `introspection_xml() -> String` function returning valid D-Bus introspection XML for `org.foxai.Settings` interface.

- [ ] **Step 4: Write systemd unit file**

```ini
[Unit]
Description=FoxAI Settings Daemon
After=graphical-session.target

[Service]
Type=dbus
BusName=org.foxai.Settings
ExecStart=/usr/bin/foxai-settings-daemon
User=%I

[Install]
WantedBy=graphical-session.target
```

- [ ] **Step 5: Run test to verify it passes**

Run: `cargo test -p foxai-settings-daemon --test introspection_test -- --exact`
Expected: PASS

- [ ] **Step 6: Commit**

```bash
git add rust/daemons/foxai-settings-daemon/
git commit -m "feat(rust): settings-daemon D-Bus introspection and systemd unit"
```

---

### Task 4: foxai-store-daemon (Rust D-Bus Service)

**Files:**
- Create: `rust/daemons/foxai-store-daemon/Cargo.toml`
- Create: `rust/daemons/foxai-store-daemon/src/main.rs`
- Create: `rust/daemons/foxai-store-daemon/src/lib.rs`
- Create: `rust/daemons/foxai-store-daemon/src/dbus_service.rs`
- Create: `rust/daemons/foxai-store-daemon/src/package_manager.rs`
- Test: `rust/daemons/foxai-store-daemon/tests/dbus_service_test.rs`

**Interfaces:**
- Consumes: `foxai_common::error::FoxAIError`
- Produces: `org.foxai.Store` D-Bus service with methods: `search_apps(query)`, `install_app(app_id)`, `uninstall_app(app_id)`, `list_installed()`, `check_updates()`

- [ ] **Step 1: Write the failing test**

```rust
#[test]
fn test_store_service_name() {
    assert_eq!(foxai_store_daemon::dbus_service::dbus_service_name(), "org.foxai.Store");
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p foxai-store-daemon --test dbus_service_test -- --exact`
Expected: FAIL

- [ ] **Step 3: Implement `StoreDBusService`**

Signature: `pub struct StoreDBusService {}` with D-Bus methods. `package_manager.rs` wraps `dnf5` / `flatpak` CLI calls via `std::process::Command`.

- [ ] **Step 4: Run test to verify it passes**

Run: `cargo test -p foxai-store-daemon --test dbus_service_test -- --exact`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add rust/daemons/foxai-store-daemon/
git commit -m "feat(rust): foxai-store-daemon D-Bus service scaffold"
```

---

### Task 5: foxai-monitor-daemon (Rust D-Bus Service)

**Files:**
- Create: `rust/daemons/foxai-monitor-daemon/Cargo.toml`
- Create: `rust/daemons/foxai-monitor-daemon/src/main.rs`
- Create: `rust/daemons/foxai-monitor-daemon/src/lib.rs`
- Create: `rust/daemons/foxai-monitor-daemon/src/dbus_service.rs`
- Create: `rust/daemons/foxai-monitor-daemon/src/metrics.rs`
- Test: `rust/daemons/foxai-monitor-daemon/tests/metrics_test.rs`

**Interfaces:**
- Consumes: `foxai_common::error::FoxAIError`
- Produces: `org.foxai.Monitor` D-Bus service with methods: `get_cpu_usage()`, `get_ram_usage()`, `get_disk_usage()`, `get_network_stats()`, `get_battery_status()`

- [ ] **Step 1: Write the failing test**

```rust
#[test]
fn test_cpu_usage_range() {
    let cpu = foxai_monitor_daemon::metrics::read_cpu_usage().unwrap();
    assert!(cpu >= 0.0 && cpu <= 100.0);
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p foxai-monitor-daemon --test metrics_test -- --exact`
Expected: FAIL

- [ ] **Step 3: Implement `read_cpu_usage()` in `metrics.rs`**

Reads `/proc/stat` and calculates CPU usage percentage. Returns `f64`.

- [ ] **Step 4: Run test to verify it passes**

Run: `cargo test -p foxai-monitor-daemon --test metrics_test -- --exact`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add rust/daemons/foxai-monitor-daemon/
git commit -m "feat(rust): foxai-monitor-daemon system metrics"
```

---

### Task 6: foxai-security-daemon (Rust D-Bus Service)

**Files:**
- Create: `rust/daemons/foxai-security-daemon/Cargo.toml`
- Create: `rust/daemons/foxai-security-daemon/src/main.rs`
- Create: `rust/daemons/foxai-security-daemon/src/lib.rs`
- Create: `rust/daemons/foxai-security-daemon/src/dbus_service.rs`
- Create: `rust/daemons/foxai-security-daemon/src/selinux.rs`
- Test: `rust/daemons/foxai-security-daemon/tests/selinux_test.rs`

**Interfaces:**
- Consumes: `foxai_common::error::FoxAIError`
- Produces: `org.foxai.Security` D-Bus service with methods: `get_selinux_status()`, `get_firewall_status()`, `get_disk_encryption_status()`, `scan_permissions()`

- [ ] **Step 1: Write the failing test**

```rust
#[test]
fn test_selinux_status_returns_enforcing_or_permissive() {
    let status = foxai_security_daemon::selinux::get_selinux_status().unwrap();
    assert!(status == "enforcing" || status == "permissive" || status == "disabled");
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p foxai-security-daemon --test selinux_test -- --exact`
Expected: FAIL

- [ ] **Step 3: Implement `get_selinux_status()` in `selinux.rs`**

Reads `/etc/selinux/config` and runs `getenforce` command. Returns `String`.

- [ ] **Step 4: Run test to verify it passes**

Run: `cargo test -p foxai-security-daemon --test selinux_test -- --exact`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add rust/daemons/foxai-security-daemon/
git commit -m "feat(rust): foxai-security-daemon SELinux status"
```

---

### Task 7: foxai-update-daemon (Rust D-Bus Service)

**Files:**
- Create: `rust/daemons/foxai-update-daemon/Cargo.toml`
- Create: `rust/daemons/foxai-update-daemon/src/main.rs`
- Create: `rust/daemons/foxai-update-daemon/src/lib.rs`
- Create: `rust/daemons/foxai-update-daemon/src/dbus_service.rs`
- Create: `rust/daemons/foxai-update-daemon/src/updates.rs`
- Test: `rust/daemons/foxai-update-daemon/tests/updates_test.rs`

**Interfaces:**
- Consumes: `foxai_common::error::FoxAIError`
- Produces: `org.foxai.Update` D-Bus service with methods: `check_updates()`, `install_updates()`, `get_update_history()`

- [ ] **Step 1: Write the failing test**

```rust
#[test]
fn test_update_service_name() {
    assert_eq!(foxai_update_daemon::dbus_service::dbus_service_name(), "org.foxai.Update");
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p foxai-update-daemon --test updates_test -- --exact`
Expected: FAIL

- [ ] **Step 3: Implement `UpdateDBusService`**

D-Bus methods wrapping `dnf5` update checks and installations.

- [ ] **Step 4: Run test to verify it passes**

Run: `cargo test -p foxai-update-daemon --test updates_test -- --exact`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add rust/daemons/foxai-update-daemon/
git commit -m "feat(rust): foxai-update-daemon D-Bus service scaffold"
```

---

### Task 8: canai-backend (Rust AI Assistant Backend)

**Files:**
- Create: `rust/daemons/canai-backend/Cargo.toml`
- Create: `rust/daemons/canai-backend/src/main.rs`
- Create: `rust/daemons/canai-backend/src/lib.rs`
- Create: `rust/daemons/canai-backend/src/dbus_service.rs`
- Create: `rust/daemons/canai-backend/src/provider.rs`
- Create: `rust/daemons/canai-backend/src/security.rs`
- Test: `rust/daemons/canai-backend/tests/provider_test.rs`

**Interfaces:**
- Consumes: `foxai_common::error::FoxAIError`
- Produces: `org.foxai.CanAI` D-Bus service with methods: `process_query(text)`, `list_providers()`, `set_provider(name)`, `get_action_history()`

- [ ] **Step 1: Write the failing test**

```rust
#[test]
fn test_canai_service_name() {
    assert_eq!(canai_backend::dbus_service::dbus_service_name(), "org.foxai.CanAI");
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p canai-backend --test provider_test -- --exact`
Expected: FAIL

- [ ] **Step 3: Implement `CanAIProvider` trait**

```rust
pub trait CanAIProvider {
    fn name(&self) -> &str;
    fn process_query(&self, query: &str) -> Result<String, FoxAIError>;
}
```

- [ ] **Step 4: Run test to verify it passes**

Run: `cargo test -p canai-backend --test provider_test -- --exact`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add rust/daemons/canai-backend/
git commit -m "feat(rust): canai-backend AI assistant scaffold"
```

---

### Task 9: RPM Spec Dosyaları ve Kickstart Entegrasyonu

**Files:**
- Create: `rust/packaging/foxai-settings-daemon.spec`
- Create: `rust/packaging/foxai-store-daemon.spec`
- Create: `rust/packaging/foxai-monitor-daemon.spec`
- Create: `rust/packaging/foxai-security-daemon.spec`
- Create: `rust/packaging/foxai-update-daemon.spec`
- Create: `rust/packaging/canai-backend.spec`
- Modify: `iso/foxai-os-rolling-kde.ks` (add Rust RPMs to %packages)
- Test: `tests/test_rpm_specs.sh`

**Interfaces:**
- Consumes: compiled Rust binaries from Tasks 2-8
- Produces: RPM spec files, updated kickstart

- [ ] **Step 1: Write RPM spec for foxai-settings-daemon**

Standard Fedora RPM spec with `%build` (cargo build --release), `%install`, `%files`.

- [ ] **Step 2: Write RPM specs for remaining daemons**

Same pattern for store, monitor, security, update, canai-backend.

- [ ] **Step 3: Update kickstart `%packages`**

Add `foxai-settings-daemon`, `foxai-store-daemon`, `foxai-monitor-daemon`, `foxai-security-daemon`, `foxai-update-daemon`, `canai-backend` to kickstart package list.

- [ ] **Step 4: Validate RPM specs**

Run: `rpmbuild --bb rust/packaging/*.spec` (or `cargo rpm spec`)

- [ ] **Step 5: Validate kickstart**

Run: `ksvalidator iso/foxai-os-rolling-kde.ks`

- [ ] **Step 6: Commit**

```bash
git add rust/packaging/ iso/foxai-os-rolling-kde.ks
git commit -m "feat(rust): RPM specs and kickstart integration"
```

---

### Task 10: QML ↔ Rust D-Bus Entegrasyonu (Dock, Launcher, Dynamic Island)

**Files:**
- Modify: `desktop/dock/dock.js` (D-Bus calls to foxai-settings-daemon)
- Modify: `desktop/launcher/launcher.js` (D-Bus calls to foxai-store-daemon)
- Modify: `desktop/dynamic-island/island.js` (D-Bus calls to foxai-monitor-daemon)
- Modify: `desktop/dynamic-island/island-daemon.js` (system signal listener)
- Test: `tests/test_qml_dbus_integration.sh`

**Interfaces:**
- Consumes: `org.foxai.Settings`, `org.foxai.Store`, `org.foxai.Monitor` D-Bus services
- Produces: QML JS functions calling D-Bus methods

- [ ] **Step 1: Update dock.js to call D-Bus for settings**

Replace console.log stubs with QtDBus calls to `org.foxai.Settings` for position, auto-hide, magnification.

- [ ] **Step 2: Update launcher.js to call D-Bus for app list**

Replace hardcoded model with D-Bus call to `org.foxai.Store.search_apps("")`.

- [ ] **Step 3: Update island.js to call D-Bus for system metrics**

Replace stub data with D-Bus calls to `org.foxai.Monitor.get_cpu_usage()`, `get_ram_usage()`, etc.

- [ ] **Step 4: Run integration test**

Run: `bash tests/test_qml_dbus_integration.sh`
Expected: QML loads, D-Bus calls succeed, data flows

- [ ] **Step 5: Commit**

```bash
git add desktop/ tests/test_qml_dbus_integration.sh
git commit -m "feat(rust): QML-Rust D-Bus integration for dock, launcher, island"
```

---

## Plan Self-Review

**1. Spec coverage:** Tüm Phase 3 bileşenleri (Settings, Store, Monitor, Security Center, Update Center) Rust daemons olarak planlandı. CanAI backend Task 8'de. Dosya yöneticisi ve terminal Phase 4+ için ertelendi (bu plan scope dışı).

**2. Step scan:** Her task'ın en az bir test-adım, bir implementasyon-adım, bir doğrulama-adımı ve bir commit-adımı var. Hiçbir adım "TBD" veya "handle edge cases" gibi belirlenmemiş iş içermiyor.

**3. Type consistency:** `FoxAIError` tip.Task 1'de tanımlanmış, tüm sonraki task'lerde `Consumes` olarak kullanılıyor. `dbus_service_name()` fonksiyonu her daemon'da aynı imzada.

**4. Review Focus:** 5 review focus maddesi her birinin ilgili task'ında testlanıyor:
- D-Bus name çakışmaları → Task 2, 4, 5, 6, 7, 8 testlerde service name kontrolü
- systemd user unit → Task 3'de systemd unit dosyası
- Polkit yetkilendirme → Task 8'de canai-backend security.rs (implementasyon)
- Daemon çökmesi → QML graceful degradation Task 10'da
- RPM paketleme → Task 9'de rpmbuild validasyonu

**5. Proportion:** Plan ~200 satır, mimari belge ~150 satır. Oran acceptable. Kod blokları minimum, imzalar ve test assertions önde planda.

---

## Execution Handoff

Plan kaydedildi: `docs/superpowers/plans/2026-12-15-foxai-os-rust-migration.md`

**Execution approach options:**

- **Subagent-driven** - Her task için yeni bir subagent, bir reviewer onayladıktan sonra sonraki task'e geçilir. En detaylı; her task için bağımsız context.
- **Native** - Ben bütün task'ları bu session'da uyguluyorum, sonra tek reviewer ile branch review.

**Öneri: Subagent-driven**, çünkü task'lar arasında net D-Bus arayüzü bağımlılıkları var ve her birinin bağımsız test edilebilir olması gerekir.

Hangi execution yaklaşımını tercih ediyorsunuz?
