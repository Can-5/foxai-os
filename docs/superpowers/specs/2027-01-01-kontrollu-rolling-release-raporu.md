# Kontrollü rolling release: rapor ve durum

**Tarih:** 2027-01-01. Mimari 2026-12-30'da onaylandı; gerekçeler `2026-12-30-atomic-update-design.md` içinde. Bu belge istenen her maddenin karşılığını ve sınırını gösterir.

## Mimari

Fedora'nın DNF5'i, kökün Btrfs kopyasında çalışır. Kopya bir sonraki açılışta bir kez denenir, sağlıklıysa varsayılan olur, değilse eski sistem açılır. Yeni paket yöneticisi ve kernel derlemesi yoktur.

| Seçenek | Karar |
|---|---|
| DNF5 + Btrfs kopyası | Seçildi: dört kernel kanalı, NVIDIA ve ayrı FoxAI deposu aynı araçla |
| bootc | Seçilmedi: kanal x sürücü sayısı kadar imaj ve imaj altyapısı ister |
| rpm-ostree | Seçilmedi: DNF5 yerine paket katmanlama ister |

**Bağımlılıklar:** dnf5, btrfs-progs, GRUB (BLS), dracut, systemd, D-Bus, polkit, curl, gpgv. NVIDIA için RPM Fusion'ın akmods'u, LTS için üçüncü taraf COPR `kwizart`.

## Maddeler

| # | İstenen | Karşılığı | Sınırı |
|---|---|---|---|
| 2 | Stable, Testing, Mainline, LTS | Fedora `updates`, `updates-testing`, Rawhide, COPR. Sürüm koda yazılmaz. Stable, Testing ve LTS'e RC giremez | Stable, Fedora'nın yayımladığı en yeni sürümdür; kernel.org'dan günler ya da haftalar sonra gelebilir |
| 2 | kernel.org'a bakma | Her denetimde okunur; en yeni kararlı sürüm ve serinin desteği Hello'da yazar (0.4.0) | Yalnızca bilgi verir |
| 2 | Testing'den Stable'a geçiş | Fedora'nın testi, üstüne FoxAI'nın imzalı listesi: denenen ve durdurulan kerneller | Listeyi bir insan sanal makine testinden sonra günceller |
| 3 | İki ayrı kaynak | `foxai` deposu yalnızca `foxai-*` verebilir, Fedora depoları `foxai-*` veremez | |
| 4 | İzinle otomatik | Haber ver, güvenlik güncellemesi çıkınca hazırla (0.4.0), hepsini hazırla, kapalı. Duraklatma en çok 35 gün | Yeniden başlatmaya kullanıcı karar verir |
| 4 | Oyunda ve yoğunken bekleme | Oyun, pil, kotalı bağlantı, yük. Başlamış iş en düşük öncelikte sürer | Oyun, bilinen yardımcı programlarından tanınır; doğrudan açılan yerel bir oyun yalnızca yükünden anlaşılır |
| 5 | Rollback ve kurtarma | Eski kernel ve kök birlikte durur, başarısız açılış kendiliğinden döner, açılış menüsünde metin kurtarma ekranı | `/var` ve `/home` geri alınmaz |
| 5 | NVIDIA ve Secure Boot | Modül yeni kernel için derlenemezse güncelleme hazırlanmaz; açılışta yüklenmezse geri dönülür; modüller bilgisayarın kendi anahtarıyla imzalanır | Derleme, imza ve geri dönüş sanal makinede denendi, gerçek RTX 3060 görüntüsü denenmedi |
| 6 | Donanım | Ekran kartı, ağ ve disk: sürücü kaybolacaksa güncelleme durur, açılışta kaybolursa geri dönülür. Ses, Bluetooth, USB, kamera, uyku kipi, ekranlar: önce ve sonra karşılaştırılır, eksilen Hello'da yazar (0.4.0) | Yazıcılar kernel sürücüsü kullanmaz, listelenir. Uyku kendiliğinden denenmez. AMD ve Intel işlemciler ayrıca karşılaştırılmaz |
| 7 | Düşük RAM | Servis çağrılınca başlar, bir dakika sonra kapanır; sınırları systemd'dedir. Sızıntı testi `tests/vm/service.sh` içinde | |
| 7 | Boşta 600-900 MB | Ölçülen: giriş ekranında yaklaşık 800 MB, boş masaüstünde yaklaşık 900 MB | 600 MB Plasma ile gerçekçi değil, rakam zorlanmadı |
| 8 | Rust, Python yok | Bilgisayarda çalışan bütün FoxAI bileşenleri Rust. 0.4.0'a girmiş tek Python çağrısı çıkarıldı | Simge ve duvar kâğıdı çizen üç geliştirme betiği Python'dur, pakete girmez |
| 9 | FoxAI Hello | Kernel, kanal, iki kaynak, son denetim ve son güncelleme, geçmiş, dönüş noktaları, yeniden başlatma, servis başına RAM ve işlemci | |

## Riskler

| Risk | Karşılığı |
|---|---|
| Yeni sürüm `/var` içindeki bir veritabanını yükseltir, eski sürüm okuyamaz | Bilinen sınır, README'de |
| Üçüncü taraf LTS deposu | Ayrı etiket, varsayılan değil, Secure Boot'ta kendi anahtarı olmadan kabul edilmez |
| FoxAI deposunun imza anahtarı çalınırsa | Anahtar yayında değildir; depo yalnızca `foxai-*` verebilir |
| Sanal makinede görünmeyen donanım hatası | Deneme açılışı ve kendiliğinden geri dönüş |

## Aşamalar

1. Atomik çekirdek, kanallar, geri dönüş, kurtarma: 0.1 ve 0.2, yayında.
2. Sürücüler, Secure Boot, güvenlik, mağaza, depo: 0.2, yayında.
3. Ev geçmişi, yedek, disk, kendi uygulamalarımız: 0.3.0, yayında.
4. Görünüm, gizlilik, kernel.org, güvenlik kipi, önce ve sonra karşılaştırması: 0.4.0, denemede.
5. Gerçek donanımda NVIDIA, uyku, Bluetooth, yazıcı: **yapılmadı**, gerçek bir bilgisayar ister.
