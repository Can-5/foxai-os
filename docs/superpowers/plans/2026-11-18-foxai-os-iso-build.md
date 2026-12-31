# FoxAI OS Rolling Release (Fedora RPM) Live ISO — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Fedora tabanlı, rolling release, RPM/dnf paket yöneticili, KDE Plasma masaüstü, SELinux enforcing, şifresiz `liveuser` otomatik girişli önyüklenebilir live ISO üretmek.

**Architecture:** `lorax`/`livemedia-creator` + kickstand ile ISO derleme. Tek bir kickstand dosyası (paket listesi, liveuser, SELinux, bootloader) ve bir build scripti (`livemedia-creator --make-iso`).

**Tech Stack:** Fedora 45 host, `dnf5`, `lorax` (`livemedia-creator`), `kickstart` (`ksvalidator`), bash, KDE Plasma, SELinux, GRUB2, nftables/foxguard-hardening.

**Spec:** `docs/superpowers/specs/2026-11-18-foxai-os-iso-build-design.md`

## Global Constraints

- Fedora tabanlı, rolling release, RPM/dnf (spec: "fedora yap ama rolling realese olsun").
- SELinux enforcing, gömülü (spec: "gömülü SELinux olacak").
- KDE Plasma masaüstü, `liveuser` / şifresiz otomatik giriş.
- ISO volid `FoxAI-OS-Rolling-KDE`, GRUB entry 1 = "Start FoxAI-OS Rolling" (mediachecksiz).
- `scripts/foxguard-hardening.sh` ISO içine dahil, ilk önyüklemede çalışır.
- `sddm` `services --enabled` listesinden çıkarılır (plasmalogin alias çakışması).
- `grub2-pc-modules`, `policycoreutils` eklenir; `i686` exclude'leri tek tek.
- `foxai-release` / `foxai-release-identity` geçici olarak yorum satırına alınabilir.
- Ayrıcalıklı işlemler `pkexec` ile (sudo şifresi sohbete girmez).
- ISO dosya adı: `FoxAI-OS-Rolling-KDE-x86_64.iso`.

## Review Focus

| Risk / input | Expected behavior | Owning task |
|--------------|-------------------|-------------|
| `lorax`/`kickstart` yok | `pkexec dnf install` ile kurulur, `livemedia-creator` ve `ksvalidator` çalışır | Task 1 |
| Paket çakışması (foxai-release 44-0.1 vs fedora-release 44-17) | Kickstand'da yorum satırı, build devam eder | Task 2 |
| `sddm` enabled kalırsa | plasmalogin alias çakışması, display-manager hatası | Task 2 |
| SELinux enforcing değil | `/etc/selinux/config` + kickstand `selinux=enforcing` | Task 2 |
| ISO üretilmez | `livemedia-creator` hata çıktısı, kickstand/build düzeltip yeniden dene | Task 4 |
| ISO ISO9660 değil | `file` komutu "ISO 9660" derseniz geçer, aksi halde düzelt | Task 6 |

---

### Task 1: Build bağımlılıklarını kur

**Files:**
- Modify: (none) — sistem paketi kurulumu
- Test: none

**Interfaces:**
- Consumes: none
- Produces: `livemedia-creator` ve `ksvalidator` komutları mevcut

- [ ] **Step 1: `lorax` ve `kickstart` paketlerini kur**

Run: `pkexec dnf install -y lorax kickstart`

Expected: Kurulum tamamlanır, `which livemedia-creator` ve `which ksvalidator` boş dönmez.

- [ ] **Step 2: Komutların varlığını doğrula**

Run: `livemedia-creator --version` ve `ksvalidator --version`

Expected: Her ikisi de versiyon bilgisi döner, hata yok.

- [ ] **Step 3: Commit**

```bash
git commit -m "feat(foxai-os): lorax ve kickstart kurulumu yapıldı"
```

---

### Task 2: Kickstand dosyasını yaz (iso/foxai-os-rolling-kde.ks)

**Files:**
- Create: `iso/foxai-os-rolling-kde.ks`

**Interfaces:**
- Consumes: Task 1 (`lorax`/`kickstart` mevcut)
- Produces: kickstand dosyası, `livemedia-creator` tarafından okunur

- [ ] **Step 1: Kickstand dosyasını yaz**

İçerik: Fedora rolling repoları, `@kde-plasma-desktop` paket grubu, `liveuser` otomatik giriş (şifresiz), `sddm` devre dışı, `grub2-pc-modules` + `policycoreutils`, `i686` exclude'leri tek tek, `SELINUX=enforcing`, `foxguard-hardening.sh` dahil, `foxai-release` yorum satırı.

Run: `ksvalidator iso/foxai-os-rolling-kde.ks`

Expected: `ksvalidator` hata çıkarmadan çıkar (exit 0).

- [ ] **Step 2: Kickstand dosyasını incele ve düzenle**

`ksvalidator` çıktısındaki uyarıları düzelt, kickstand'ı finalize et.

- [ ] **Step 3: Commit**

```bash
git add iso/foxai-os-rolling-kde.ks
git commit -m "feat(foxai-os): rolling KDE kickstand dosyası eklendi"
```

---

### Task 3: Build scriptini yaz (iso/vm-build.sh)

**Files:**
- Create: `iso/vm-build.sh`

**Interfaces:**
- Consumes: `iso/foxai-os-rolling-kde.ks` (Task 2)
- Produces: `FoxAI-OS-Rolling-KDE-x86_64.iso` (Task 4'de)

- [ ] **Step 1: Build scriptini yaz**

`livemedia-creator --image-size 14336 --make-iso --ks=iso/foxai-os-rolling-kde.ks --resultdir=out --iso-only --volid FoxAI-OS-Rolling-KDE` komutunu içeren script.

Run: `bash -n iso/vm-build.sh`

Expected: Sözdizimi hatası yok (syntax check başarılı).

- [ ] **Step 2: Script çalıştırılabilir yap**

Run: `chmod +x iso/vm-build.sh`

Expected: `./iso/vm-build.sh` çalıştırılabilir.

- [ ] **Step 3: Commit**

```bash
git add iso/vm-build.sh
git commit -m "feat(foxai-os): ISO build scripti eklendi"
```

---

### Task 4: ISO derleme denemesi ve hata düzeltme

**Files:**
- Create: `out/FoxAI-OS-Rolling-KDE-x86_64.iso` (build artifact)
- Modify: `iso/foxai-os-rolling-kde.ks` ve/veya `iso/vm-build.sh` (hata düzeltmesiyle)

**Interfaces:**
- Consumes: Task 2 (kickstand), Task 3 (build script)
- Produces: ISO dosyası veya hata listesi

- [ ] **Step 1: Derlemeyi çalıştır**

Run: `pkexec ./iso/vm-build.sh --image-size 14336`

Expected: ISO üretilir veya hata çıktısı verir.

- [ ] **Step 2: Hataları topla ve düzelt**

Çıkan her hata için kickstand/build düzenle, yeniden dene. Tekrarla até ISO üretilebilir hale gelene kadar.

- [ ] **Step 3: Commit**

```bash
git add iso/foxai-os-rolling-kde.ks iso/vm-build.sh
git commit -m "fix(foxai-os): ISO derleme hataları düzeltildi"
```

---

### Task 5: ISO doğrulama

**Files:**
- Test: none (doğrulama komutları)

**Interfaces:**
- Consumes: `out/FoxAI-OS-Rolling-KDE-x86_64.iso` (Task 4)
- Produces: doğrulama raporu (ekrana)

- [ ] **Step 1: ISO dosya türünü kontrol et**

Run: `file out/FoxAI-OS-Rolling-KDE-x86_64.iso`

Expected: "ISO 9660" içeren çıktı.

- [ ] **Step 2: Volid ve boyutu kontrol et**

Run: `isoinfo -d -i out/FoxAI-OS-Rolling-KDE-x86_64.iso | grep -i "volume"` ve `ls -lh out/FoxAI-OS-Rolling-KDE-x86_64.iso`

Expected: Volid `FoxAI-OS-Rolling-KDE`, boyut ~3.5GB civarında.

- [ ] **Step 3: Commit**

```bash
git commit -m "feat(foxai-os): ISO doğrulama tamamlandı"
```

---

## Self-review

1. **Spec coverage:** Rolling release Fedora RPM ✓, SELinux enforcing ✓, KDE Plasma ✓, liveuser şifresiz ✓, `foxguard-hardening.sh` dahil ✓, `sddm` devre dışı ✓, `grub2-pc-modules`+`policycoreutils` ✓, `i686` exclude'leri tek tek ✓, `foxai-release` yorum satırı opsiyonel ✓, `pkexec` ile ayrıcalıklı işlem ✓. Tüm spec gereksinimleri bir task'ın altındadır.

2. **Step scan:** Her step tek bir eylem, checkable sonuç. "TBD", "handle edge cases" yok.

3. **Type consistency:** Kickstand dosyası (Task 2) → build script (Task 3) → derleme (Task 4) → doğrulama (Task 5) zinciri tutarlı.

4. **Review Focus:** Beş risk (lorax yok, paket çakışması, sddm, SELinux, ISO üretilemez, ISO9660 değil) her biri bir task'ın altında test/doğrulama adımıyla karşılanıyor.

5. **Proportion:** Plan spec'le orantılı, kod transkripti değil.

---

Plan tamam ve kaydedildi: `docs/superpowers/plans/2026-11-18-foxai-os-iso-build.md`.

**Plan gözden geçirme:** Planı incelediniz mi, capture ettiğiniz şeyler var mı? Çalışma şekli olarak **Native** (benim bu session'da tüm task'ları sırasıyla uygulamam) öneriyorum, çünkü task'lar birbirinin arayüzlerine bağımlı (kickstand → script → derleme → doğrulama) ve toplam 5 task — hızlı ve tek bir context'te yönetilebilir.

Onay verirsen Task 1'den başlıyorum.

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

@26@
