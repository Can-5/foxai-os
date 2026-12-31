# FoxAI OS Rust Migration Architecture

**Tarih:** 2026-12-15  
**Durum:** Taslak (onay bekleniyor)  
**Yazar:** Lead System Architect

## 1. Özet

FoxAI OS'nin Phase 3+'den itibaren yeni kod **Rust** ile yazılacaktır. Mevcut QML (KWin masaüstü bileşenleri) ve Python (foxai-settings) kodu **dokunulmaz kalır** — working code'un silinmemesi kuralı geçerlidir.

Rust, şu nedenlerle seçilmiştir:
- Bellek güvenliği (SELinux enforcing ortamında kritik)
- Performans (düşük idle RAM, hızlı önyükleme)
- D-Bus / systemd entegrasyonu (Fedora native)
- RPM paketleme ile uyumluluk (cargo-rpm veya rpmbuild)

## 2. Mimari Prensipleri

| Prensip | Açıklama |
|---------|----------|
| **Working code korunur** | Mevcut QML (dock, launcher, dynamic-island) ve Python (foxai-settings) silinmez |
| **Rust = yeni kod** | Phase 3+ (Settings, Store, Monitor, Security Center, Update Center, CanAI, Installer) Rust ile |
| **D-Bus köprüsü** | QML UI frontend, Rust daemon backend ile D-Bus üzerinden iletişim kurar |
| **Modüler** | Her bileşen bağımsız Cargo crate'i olarak yapılandırılır |
| **SELinux uyumlu** | Tüm Rust daemons SELinux enforcing modunda çalışmalıdır |
| **Yerel-first** | CanAI ve diğer bileşenler ağ olmadan işlevseldir |

## 3. Proje Yapısı (Rust)

```
foxai-os/
├── rust/
│   ├── Cargo.toml                      # Workspace root
│   ├── daemons/                        # Arka plan servisleri (D-Bus)
│   │   ├── foxai-settings-daemon/      # Ayar yönetimi D-Bus servisi
│   │   ├── foxai-store-daemon/         # Yazılım merkezi D-Bus servisi
│   │   ├── foxai-monitor-daemon/       # Sistem izleme D-Bus servisi
│   │   ├── foxai-security-daemon/      # Güvenlik merkezi D-Bus servisi
│   │   ├── foxai-update-daemon/        # Güncelleme yönetimi D-Bus servisi
│   │   └── canai-backend/              # CanAI asistan backend'i
│   ├── apps/                           # Ön uç uygulamalar
│   │   ├── foxai-store/                # Yazılım merkezi GUI (egui/iced)
│   │   ├── foxai-monitor/              # Sistem monitörü GUI
│   │   ├── foxai-security-center/      # Güvenlik merkezi GUI
│   │   ├── foxai-update-center/        # Güncelleme merkezi GUI
│   │   ├── foxai-files/                # Dosya yöneticisi GUI
│   │   ├── foxai-terminal/             # Terminal emulator GUI
│   │   └── canai-cli/                  # CanAI komut satırı arayüzü
│   ├── libs/                           # Paylaşılan kitaplıklar
│   │   ├── foxai-dbus/                 # D-Bus bağlayıcıları (zbus veya dbus)
│   │   ├── foxai-config/               # Yapılandırma dosyası yönetimi
│   │   ├── foxai-security/             # Güvenlik yardımcıları (şifreleme, doğrulama)
│   │   └── foxai-common/               # Ortak tipler, hata tanımları
│   └── packaging/                      # RPM spec dosyaları
│       ├── foxai-settings-daemon.spec
│       ├── foxai-store-daemon.spec
│       └── ...
├── desktop/                            # Mevcut QML (dokunulmaz)
│   ├── dock/
│   ├── launcher/
│   └── dynamic-island/
└── foxai-settings/                     # Mevcut Python (dokunulmaz)
```

## 4. İletişim Modeli

```
QML UI (KWin/Plasma) ←→ D-Bus ←→ Rust Daemon (systemd user service)
                               ↕
                         system D-Bus (system services)
                               ↕
                          Fedora sistem (dnf, firewalld, SELinux, etc.)
```

Her Rust daemon:
- systemd user unit olarak çalışır (veya system service)
- D-Bus üzerinden arayüz sunar
- QML'de `QtDBus` veya `DBus` bağlayıcılarıyla tüketilir

## 5. GUI Seçimi (Rust Uygulamaları için)

| Seçenek | Avantaj | Dezavantaj | Karar |
|---------|---------|------------|-------|
| **egui** | Hızlı, bağımsız, minimal dependency | KDE uyumluluğu düşük | ✅ Yeni standalone araçlar için |
| **iced** | Elm tabanlı, reactive | Daha Genç ekosistem | Alternatif |
| **QML (mevcut)** | KDE entegrasyonu, var olan kod | QML/JS sınırları | ✅ Mevcut UI için korunuyor |
| **qt-rs** | Qt native | Karmaşık, build zor | Gelecek için |

**Karar:** Mevcut QML UI korundu. Yeni Rust uygulamaları egui ile geliştirilir. D-Bus üzerinden QML ile entegre olur.

## 6. Build ve Paketleme

- **Build:** `cargo build --release`
- **Paketleme:** RPM spec dosyaları, `cargo-rpm` veya doğrudan `rpmbuild`
- **Depo:** Yerel RPM deposu (`packaging/foxai-release/rpms/`)
- **Kickstart entegrasyonu:** `%packages` bölümüne Rust RPM'leri eklenecek

## 7. Güvenlik

- Tüm Rust kodu `#![forbid(unsafe_code)]` ile derlenecek (isteğe bağlı, kritik modüllerde)
- D-Bus arayüzleri yetkilendirme kontrolüyle korunacak (polkit)
- SELinux policy modülleri Rust daemons için yazılacak
- CanAI: special operations (root, dosya silme, sistem ayarı) polkit onayı gerektirecek

## 8. Test Stratejisi

- Her Rust crate için unit testler (`cargo test`)
- D-Bus arayüzü entegrasyon testleri
- QML ↔ Rust D-Bus iletişim testleri
- ISO build ile birlikte doğrulama
