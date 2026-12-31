# Tasarım: FoxAI OS Rolling Release (Fedora tabanlı) Live ISO

## 1. Niyet ve neden (intent & why)

FoxAI OS, KDE tabanlı, gizlilik odaklı ve kullanımı kolay bir Linux işletim sistemi fikridir (MEMORY.md §6). Hedef: önyüklenebilir bir live ISO (`FoxAI-OS-Rolling-KDE-x86_64.iso`), Fedora tabanlı rolling release, KDE Plasma masaüstü, `liveuser` otomatik girişi (şifresiz), SELinux enforcing (gömülü), ve `scripts/foxguard-hardening.sh` ilk önyüklemede çalıştırılan sistem sıkılaştırması.

Önceki Fedora 44 kickstart tasarımı kullanıcının yeni isteğiyle değiştirildi: dağıtım Fedora, rolling release, SELinux gömülü, gizlilik öncelikli.

## 2. Hedefler / não-hedefler / anti-hedefler

**Hedefler (goals):**
- Fedora tabanlı rolling release live ISO, önyüklenebilir (UEFI).
- ISO volid `FoxAI-OS-Rolling-KDE`, GRUB entry 1 = "Start FoxAI-OS Rolling" (mediachecksiz).
- `liveuser` / şifresiz otomatik giriş, KDE Plasma masaüstü.
- SELinux enforcing (gömülü, `/etc/selinux/config` + kickstand ile).
- `scripts/foxguard-hardening.sh` ISO içine dahil edilir ve ilk önyüklemede çalışır.
- RPM/dnf paket yöneticisi (Fedora).
- Derleme hataları toplanır, tek tek düzeltilir, ISO yeniden derlenir.

**Hedef değil (non-goals):**
- Kalıcı disk kurulumu / dual-boot.
- FoxAI ekosistem uygulamalarının (browser, shield, vault...) ISO içinde önceden kurulması.
- BIOS/legacy önyükleme.

**Anti-hedefler (anti-goals):**
- Private repo (kural: her yeni repo her zaman public).
- Telemetri, Google/Chromium bağımlılığı, bulut entegrasyonu.
- SELinux permissive/disabled.

## 3. Kısıtlamalar (constraints)

- Makine: Fedora 45 KDE Plasma, kernel 7.3.4-300.fc45, `dnf5`, kullanıcı wheel grubunda.
- `lorax` (`livemedia-creator`) ve `kickstart`/`ksvalidator` sistemde **yok**, kurulmalı (`pkexec dnf install`).
- Kickstand `%packages` içinde `i686` exclude'leri tek tek yazılmalı (wildcard yok).
- `foxai-release` / `foxai-release-identity` geçici olarak yorum satırına alınabilir (paket sürüm çakışması riski).
- `sddm` `services --enabled` listesinden çıkarılmalı (plasmalogin alias çakışması).
- `grub2-pc-modules`, `policycoreutils` paketleri eklenmeli.
- SELinux `SELINUX=enforcing` kickstand ve `/etc/selinux/config` ile zorunlu kılınmalı.
- Ayrıcalıklı işlemler `pkexec` ile (sudo şifresi sohbete girmez).

## 4. Düşünülen yaklaşımlar (approaches)

| Yaklaşım | Ne içerir | Trade-off |
|----------|-----------|-----------|
| **A — Sadece mevcut scripti test et** | `foxguard-hardening.sh`'ı çalıştır, hataları topla | Hızlı, düşük risk; ISO üretmez, FoxAI OS oluşmaz. |
| **B — Tam ISO zinciri (seçildi)** | lorax/kickstart kur → kickstand ve build script yaz → ISO derle → hataları düzelt → test et | Gerçek ISO çıkar; daha uzun, paket çakışması/bootloader riski var. |

**Seçilen:** B. Kullanıcı "b" ile onayladı; sonrasında Fedora/rolling/SELinux tercihi eklendi ve kullanıcı onayladı ("onay varda").

## 5. Nasıl yapılacak (the how, kullanıcı onaylı)

1. **Bağımlılık kurulumu:** `lorax`, `kickstart` paketlerini `pkexec dnf install` ile kur. `livemedia-creator` ve `ksvalidator` mevcut mu kontrol et.
2. **Kickstand dosyası:** `iso/foxai-os-rolling-kde.ks` yaz (Fedora repoları, `@kde-plasma-desktop`, liveuser otomatik giriş, sddm devre dışı, grub2-pc-modules + policycoreutils, i686 exclude'leri, SELinux enforcing, foxai-release yorum satırı opsiyonel).
3. **Build scripti:** `iso/vm-build.sh` yaz (`livemedia-creator --image-size ... --make-iso --ks=... --resultdir ... --iso-only`).
4. **Derleme:** `iso/vm-build.sh` çalıştır. Çıkan hataları kaydet.
5. **Hata giderme:** Çıkar her hata için kickstand/build düzenle, yeniden dene.
6. **ISO doğrulama:** `file` ile ISO9660 kontrolü, `isoinfo` / volid kontrolü, boyut kontrolü.
7. (İsteğe bağlı) QEMU/libvirt ile önyükleme testi ve `liveuser` giriş doğrulama.

## 6. Yapıcıya bırakılan şeyler (what's left to the builder)

- `iso/` dizinini oluşturup kickstand ve build script dosyalarını yazmak.
- `livemedia-creator` derlemeyi çalıştırabilmek (root/pkexec gerekir).
- Çıkar her RPM/paket çakışmasını ve bootloader hatasını çözmek.
- ISO'nun `file` komutuyla ISO9660 olarak tanınıp tanınmadığını doğrulamak.
- (İsteğe bağlı) ISO’yu QEMU ile önyükleyip `liveuser` girişini doğrulamak.

---

Bu tasarım, sizin "onay varda" onayınız ve Fedora/rolling/SELinux tercihinize dayanır. **Bu tasarım size uyar mı, değişiklik ister misiniz?** Onay verirse `writing-plans` ile planı kesip `iso/` dizinini ve dosyaları oluşturup derleme denemesine geçerim.

<dcp-system-reminder>
Evaluate the conversation for compressible ranges.

If any messages are cleanly closed and unlikely to be needed again, use the compress tool on them.
If direction has shifted, compress earlier ranges that are now less relevant.

The goal is to filter noise and distill key information so context accumulation stays under control.
Keep active context uncompressed.

Compressed block context:
- Active compressed blocks in this session: 0 (none)
- If your selected compression range includes any listed block, include each required placeholder exactly once in the summary using `@b1@`.
</dcp-system-reminder>

@16@
