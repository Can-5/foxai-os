# FoxAI OS atomik güncelleme tasarımı

**Tarih:** 2026-12-30
**Durum:** Yön onaylandı ("a yı atomic yaparsan onay var başla"). Ayrıntılar geliştiricinin kararıdır, aşağıda işaretlidir.

## Amaç

Fedora tabanlı, kontrollü rolling release. Güncelleme ya bütünüyle yürürlüğe girer ya hiç. Bozuk bir güncelleme kullanıcıya iş çıkarmadan geri döner.

**Hedef değil:** yeni paket yöneticisi, kendi kernel derlememiz, `/home` yedeklemesi.
**Başarısızlık sayılır:** çalışan kökün güncelleme sırasında değişmesi; sağlığı doğrulanmamış bir sistemin varsayılan olması.

## Yaklaşımlar

| | Sonuç |
|---|---|
| A. DNF5 + Btrfs, atomik kopya üzerinde | **Seçildi.** DNF5, dört kernel kanalı ve ayrı FoxAI deposu korunur |
| B. bootc | Kanal x NVIDIA kadar imaj ve imaj altyapısı ister |
| C. rpm-ostree | DNF5 yerine paket katmanlama ister |

## Kavramlar

- **Kurulum (deployment):** bir kök alt birimi, `/boot/foxai/<id>/` içindeki kendi kerneli ve initramfs'i, bir BLS girdisi (`foxai-<id>`).
- **Taban (base):** hazırlık anındaki kökün salt okunur görüntüsü. Sonradan yapılan değişiklikleri bulmak için kullanılır.
- **Durumlar:** `staged` -> `trial` -> `good` ya da `failed`; bayatlarsa `discarded`.

## Akış

1. **stage:** kökün `base` (ro) ve `<id>` (rw) görüntüsü alınır. DNF5 `<id>` içinde chroot ile çalışır; `/boot` boş bir klasör, `/var` atılacak bir görüntüdür. Çalışan sistem değişmez.
2. NVIDIA varsa modülün yeni kernel için var olduğu doğrulanır. Yoksa hazırlık başarısız sayılır.
3. Kernel ve initramfs `/boot/foxai/<id>/` içine yazılır, BLS girdisi oluşturulur. Varsayılan değişmez.
4. **finalize (kapanışta):** RPM listesi hazırlıktan beri değiştiyse kurulum `discarded` olur. Değişmediyse `/etc /root /opt /srv /usr/local` içinde kullanıcının değiştirdikleri taşınır, `next_entry=foxai-<id>` yazılır.
5. **trial:** GRUB `next_entry`'yi siler ve yeni sistemi bir kez açar. `saved_entry` hâlâ eskidir.
6. **boot-check:** sağlıklıysa `saved_entry` yeni sistem olur (`good`). Süre dolarsa ya da denetim düşerse yeniden başlatılır ve eski sistem açılır (`failed`).

| Arıza | Eskiye dönüşü sağlayan |
|---|---|
| Hazırlıkta elektrik kesintisi | Varsayılan hiç değişmedi |
| Kernel panic | `panic=30` |
| initramfs kökü bulamadı | `rd.shell=0 rd.emergency=reboot` |
| Emergency kipi | Deneme açılışına özel yeniden başlatma birimi |
| Masaüstü ya da ağ açılmadı | boot-check |
| Tam donma | Kullanıcı kapatıp açar, varsayılan eskidir |

## Gerekli disk düzeni

Kök Btrfs, `/boot` ayrı ve Btrfs değil (GRUB `grubenv` yazabilsin), `/var` ayrı bağlama. Uymayan sistemde araç hiçbir şey yapmadan nedenini söyler. FoxAI ISO bu düzeni kurmalıdır; bugünkü Fedora KDE kurulumunda `/var` ayrı değildir.

## Kernel kanalları

Sürüm numarası koda yazılmaz, depodan okunur.

| Kanal | Kaynak |
|---|---|
| stable (varsayılan) | Fedora `updates` |
| testing | Fedora `updates-testing` |
| mainline | Fedora Rawhide |
| lts | `kwizart/kernel-longterm-*` COPR, üçüncü taraf diye etiketli, isteğe bağlı |

## Bilinen sınırlar

- `/var` ortaktır. Yeni sürüm bir veritabanını yükseltirse eski sürüm onu okuyamayabilir. Geri dönüş `/var` verisini geri almaz.
- GRUB ve shim'in EFI dosyaları, yeni sistem sağlıklı sayıldıktan sonra `/usr/lib/efi` içinden kopyalanır. EFI bölümü tek olduğu için geri dönüşte eskiye çevrilmez.
- Terminalden `dnf upgrade` hâlâ mümkündür ve atomik değildir. Hazırlanmış güncellemeyi bayatlatır, bozmaz.

## Aygıt denetimi (0.2)

Hazırlıkta her aygıtın `modalias` değeri eski ve yeni kernelin `modules.alias` ile `modules.builtin.modinfo` listelerinde aranır. Ekran kartı, ağ ya da disk sürücüsü kaybolacaksa güncelleme durur (`--zorla` geçer), ötekiler not edilir. Deneme açılışında hâlâ takılı olan yaşamsal bir PCI aygıtı sürücüsünü yitirmişse sistem sağlıksız sayılır.

## Sürücü değişikliği (0.2)

`Wish` (nvidia, nouveau) hazırlanacak sistemin bir özelliğidir: aynı görüntü, aynı deneme, aynı geri dönüş. Yeniden hazırlanan güncelleme bekleyen isteği devralır. NVIDIA deposunu Fedora'nın kendi paketi (`fedora-workstation-repositories`) tanımlar.

## İmza anahtarı (0.2)

Bilgisayara özel MOK anahtarı akmods'un klasöründe durur ve oradan çıkmaz. `mokutil` isteği sekiz haneli rastgele bir kodla yapılır, onay shim'in mavi ekranındadır. Anahtar tanındıktan sonra akmods modülleri ve LTS kernel onunla imzalanır.

## Depo ve kernel listesi (0.2)

`https://can-5.github.io/foxai-os/` (GitHub Pages, `gh-pages` dalı): `repo/45/x86_64` ve `kernels.json`. Paketler, `repomd.xml` ve liste tek anahtarla imzalanır. `includepkgs=foxai-*` deponun Fedora paketlerine dokunmasını engeller. Listenin `serial` değeri küçülemez. Liste alınamazsa güncellemeler sürer.

## Bileşenler

Rust, `rust/crates` altında: `core` (mantık), `cli`, `daemon` (D-Bus/Polkit, çağrılınca çalışır), `ui` (pencerelerin ortak parçası), `hello`, `driver`, `security`, `shell` (KWin'in layer-shell ve pencere listesi arayüzleriyle dock ve başlatıcı; ekran kartı kullanmadan çizer). FoxAI Store, FoxCenter projesinin başka adla derlenmiş penceresidir.
