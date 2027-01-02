# FoxAI OS 45

Fedora 45 KDE with atomic updates. An update is built next to the running
system, tried once at the next start, and kept only if that start is healthy.
Otherwise the computer returns to the system you had, by itself.

Packages, kernels and signatures come from Fedora. FoxAI OS adds:

| Package | What it does |
|---|---|
| `foxai-update` | Prepares, tries, confirms and undoes updates; D-Bus service that runs only when called; recovery menu |
| `foxai-hello` | Window for updates, history, return points, memory use and settings |
| `foxai-driver` | Window for devices and their drivers; NVIDIA's driver as an update that can be undone; signing key for Secure Boot |
| `foxai-security` | Window for firewall, Secure Boot, SELinux, SSH and programs the network can reach |
| `foxai-backup` | Hourly history of the home folders, files that were deleted, encrypted backups on a USB disk |
| `foxai-storage` | What fills the disk, and what can go without loss |
| `foxai-style` | Theme, accent colour, wallpapers drawn in that colour, dock, windows; whole looks kept under a name |
| `foxai-privacy` | Who uses camera and microphone, traces, encrypted DNS, rights of Flatpak programs, photos without their place |
| `foxai-time` | Time per program, off until switched on, never leaves the computer |
| `foxai-welcome` | First sign-in: modes, look, dock, island, panel, sets of programs, privacy |
| `foxai-shell` | Dock on every screen and a launcher that also finds files, settings and signs, does sums, converts units, locks and switches off; Plasma keeps wallpaper, notifications and tray in a slim panel |
| `foxai-store` | [FoxCenter](https://github.com/Can-5/foxcenter) under the name FoxAI Store |
| `foxai-apps` | Our own programs, see [below](#our-own-programs) |
| `foxai-release` | Names the system FoxAI OS, without replacing Fedora's release packages; brings the FoxAI package source and its key |
| `foxai-branding` | Global themes "FoxAI" light and dark, wallpaper, start picture, splash and lock screen |

Everything of FoxAI that runs on the computer is written in Rust; Python only
draws pictures when the packages are made, and asks one question in the installer,
which is a Python program itself. One service (`foxai-updated`) serves
all windows, starts when it is called and ends after a minute. The dock is the
only FoxAI program that stays in memory: about 4 MB of its own.

## Memory

A new installation uses about 800 MB at the login screen and about 900 MB on
the empty desktop (`free`, virtual machine with 3 GB and a graphics card that
draws). Where windows are drawn by the processor it is about 200 MB more. To get
there the installer leaves out or replaces parts of Fedora KDE:

| Part | Instead |
|---|---|
| Mail suite with its MySQL server | Can be installed from the store |
| `tuned` | `power-profiles-daemon`, with the same three profiles |
| `abrt`, `rsyslog`, `mcelog` | The journal |
| `xwaylandvideobridge` | Needed only when an old X11 program records the screen: `dnf install xwaylandvideobridge` |
| On-screen keyboard at the login screen | Starts only with a touch screen or without a keyboard |

Installations made before 45-0.2.1 get the last one as an update. The others
stay as they are.

## How an update works

1. A Btrfs snapshot of the root is made and DNF5 updates the snapshot. The
   running system is not written to.
2. Every device is looked up in the new kernel. If graphics, network or disks
   would lose their driver, the update stops. Other losses are written down and
   shown in FoxAI Hello.
3. Drivers built on this computer, such as NVIDIA's, are compiled for the new
   kernel. If one fails, or Secure Boot would refuse the kernel, the update
   stops here.
4. At shutdown what you changed meanwhile is carried over: everything on the
   root except `/usr`, of which only `/usr/local` is yours. GRUB is told to try
   the new system **once**.
5. The new system becomes the default only after its health check. A kernel that
   does not load, a panic, a missing root, a vital device without its driver or
   a failed check leads back to the old one.

`/home` and `/var` are shared by all systems and never rolled back. User
accounts, passwords and group memberships follow you when you go back; other
settings in `/etc` and packages are those of the system you go back to. They
are written to the other systems at every shutdown.

Automatic work does not begin on battery, on a metered connection, under load
or while a game launcher (Steam, Wine, gamescope, GameMode) runs. Games started
in another way are not recognised; the work then only gets processor time that
nothing else wants.

## Modes and parts

After the first sign-in FoxAI Welcome asks what the computer is for. It can be
opened again at any time, and the launcher understands "oyun modu" as well.

| Mode | While it lasts |
|---|---|
| Game | Performance power profile, no notifications, the screen stays on |
| Programming | The computer does not fall asleep by itself |
| Laptop | Power saving profile, the battery always shown in the island |

A mode changes no setting. The shell borrows these things from the services of
the desktop, which take them back when the mode or the shell ends.

The installer asks whether Dynamic Island should be on and has no answer
beforehand; the dock and the start board can be left out on the same page. The
answer lies in `/etc/foxai/masaustu` and holds for everyone who has not chosen
for themselves. The start board shows our own programs on the desktop, behind all
windows.

The dock, the island (time, music, running jobs, battery), the board and Plasma's
panel can each be switched off in FoxAI Style. Without the dock the panel gets a start menu and a task bar.

To save room the installer leaves out LibreOffice, Java, digiKam, containers,
Plasma's wallpapers and tables for old national maps: 5.4 instead of 8.2 GB of
packages. `foxai-update parca ekle ofis` or FoxAI Welcome brings a set:

| Set | Programs |
|---|---|
| `ofis` | LibreOffice Writer, Calc, Impress |
| `kodlama` | git, gcc, make, cmake, gdb, podman, toolbox |
| `oyun` | GameMode, MangoHud, gamescope |
| `klavye` | MechKeys |
| `uygulamalar` | Evrak, Tutanak, Kroki, Tezgâh, Buyur, SoundNest, TextForge |

## Your files

Updates never roll `/home` back, so it has a history of its own. Every hour a
timer takes a read-only Btrfs snapshot of it into `/home/.foxai-gecmis`. One is
kept for each of the last 24 hours, seven days and six weeks with a snapshot.
FoxAI Backup shows a folder as it was, lists what was deleted, and copies back
what you choose without replacing anything.

- **Deleted files stay on the disk** until the last snapshot with them is gone,
  which can take six weeks. To get rid of one for good, delete the history too.
  Switched off, no new snapshots come and the old ones go as they age.
- When less than a tenth of the disk is free (at least 5 GB, at most 30 GB), the
  hourly run deletes the oldest snapshots, down to the newest one. So whoever
  fills the disk shortens the history of everybody.
- Everybody sees in a snapshot what the rights of the files allowed **then**. A
  file that you made private later is still open in older snapshots, unless the
  home folder itself is closed to others, as Fedora makes it.
- Folders that are Btrfs subvolumes of their own are not in it.
- It is no backup: it is on the same disk.

For a backup, plug in a USB disk. FoxAI Backup uses
[restic](https://restic.net), so it can also be read without FoxAI OS:

```
restic -r /run/media/NAME/DISK/FoxAI-Yedek/NAME snapshots
```

Nobody can open it without the password. The password is not stored, so a
backup is made when you start it, never by itself.

## What the desktop knows about you

- Usage reports to KDE are off. No FoxAI program sends anything about its use.
- Day and night go by the clock, 06:00 and 18:00. Plasma's default asks a
  service on the internet where the computer is; System Settings can turn that
  on again.
- FoxAI Privacy deletes the list of opened files and the clipboard history,
  also from the journals of Plasma's databases, where deleted entries otherwise
  stay readable. Lists that programs keep for themselves stay, and so do older
  copies in the history of the home folder. The window says so before it deletes.
- A new Wi-Fi address for every connection also means a new IPv6 address, a new
  DHCP identity and no name. Avahi (printers) and KDE Connect still tell the
  computer's name to devices in the same network.
- FoxAI Privacy shows which Flatpak programs can leave their box altogether, and
  can close that way.
- Encrypted DNS and a new Wi-Fi address for every connection are offered, not
  forced: both can get in the way of hotel and office networks.

## Our own programs

A new installation has them all. An older one gets them with
`sudo dnf install foxai-apps`. None starts by itself, and each can be removed
alone, for example with `sudo dnf remove foxai-tezgah`.

| Package | Program |
| --- | --- |
| `foxai-evrak` | [Evrak](https://github.com/Can-5/evrak): finds any paper and reminds you of its last day |
| `foxai-tutanak` | [Tutanak](https://github.com/Can-5/tutanak): turns recordings into text on your computer; downloads a speech model first |
| `foxai-kroki` | [Kroki](https://github.com/Can-5/kroki): draws, furnishes and walks through a home |
| `foxai-tezgah` | [Tezgâh](https://github.com/Can-5/tezgah): projects that exist only on this disk, and build leftovers |
| `foxai-mechkeys` | [MechKeys](https://github.com/Can-5/mechkeys-desktop): mechanical keyboard sounds. On Wayland it hears only its own window until you allow more; the program explains the cost |
| `foxai-buyur` | [Buyur](https://github.com/Can-5/buyur): uses the computer by voice. Needs Claude Code with an account, and sends the text of the window in front to Anthropic |
| `foxai-soundnest` | [SoundNest](https://github.com/Can-5/SoundNest): mixes rain, waves, wind and a fireplace; English only |
| `foxai-textforge` | [TextForge](https://github.com/Can-5/TextForge): JSON, regular expressions, comparing texts and more; English only |

They are the released programs, unchanged, under package names that the source
accepts. Only some menu entries have another file name, so that Plasma finds the
icon of the window. `packaging/foxai-apps/apps.txt` holds their checksums.

## Kernel channels

| Channel | Source |
|---|---|
| Stable (default) | Fedora's current kernel |
| Testing | Fedora `updates-testing` |
| Mainline | Fedora Rawhide, development versions |
| LTS | COPR `kwizart`, a third party; not signed by Fedora. Under Secure Boot it is refused until this computer has its own key |

Every check also reads kernel.org's public list. FoxAI Hello says which version
is the newest stable one there and whether the series you run still gets fixes.
It only informs: kernels come from the repositories above. When kernel.org is
ahead of Fedora, Stable waits for Fedora's tested build.

Fedora decides what Stable is. FoxAI adds a signed list (`kernels.json`) of
kernels that were tried in a virtual machine and of kernels that are held back.
A held kernel is not offered in Stable and LTS. If the list cannot be fetched
or its signature is wrong, updates go on without it.

## Two sources

Fedora's packages come from Fedora only. FoxAI's packages come from
`https://can-5.github.io/foxai-os/`, a source that can deliver nothing but
`foxai-*`. Packages, metadata and the kernel list are signed with
`A18D EFF3 38CD AE48 406D 11AB D721 9AAB 9DC9 0FCD`.

## NVIDIA and Secure Boot

`foxai-update surucu nvidia` (or FoxAI Driver) prepares a system with NVIDIA's
driver from RPM Fusion, for cards from the RTX 20 / GTX 16 series on. It is tried
once like every update, and `geri-al` undoes it.

With Secure Boot on, run `foxai-update anahtar` first. It makes a key that stays
on this computer and shows a code; type it on the blue screen at the next start.

## Commands

```
foxai-update durum | denetle | hazirla | geri-al | kanallar | kanal <ad> | gecmis
foxai-update aygitlar | surucu <nvidia|nouveau> | anahtar | guvenlik [düzeltme]
foxai-update dosyalar [al | ac | kapat | sil <kayıt>]   # history of /home
foxai-update yer-ac [paketler | gunluk | cokme]         # what the system can do without
foxai-update fark [kurulum]             # packages that an update changes
foxai-update parca [ekle|cikar <set>]   # sets of programs
foxai-update acilis                     # how long the last start took, and why
foxai-update rapor                      # a report for whoever helps, without names and addresses
foxai-shell ac                    # opens the launcher; the Meta key does the same
```

`foxai-update kip` decides what happens unasked: `bildir` (tell only, default),
`guvenlik` (prepare when a security update is among them), `hazirla` (prepare
every update) or `kapali`. Nothing restarts the computer by itself, and games,
battery, metered connections and heavy work come first.

After a healthy trial FoxAI Hello also lists what worked before and does not
now: sound, Bluetooth, cameras, USB, the way of sleeping and connected screens.

If the desktop does not start, choose **FoxAI OS kurtarma** in the boot menu.

## Build

```
packaging/foxai-update/build.sh   # update and all windows
packaging/foxai-apps/build.sh     # our own programs, from their releases
packaging/foxai-store/build.sh    # foxai-store, from FoxCenter beside this folder
packaging/build-noarch.sh         # foxai-release, foxai-branding
packaging/repo/make.sh FOLDER     # signed package source; needs the secret key
iso/system.sh SYSTEM.img          # the finished system, installed once in a VM
iso/build.sh SYSTEM.img           # the installer that fetches it, no root needed
```

The installer is Fedora's own network installer, checked against Fedora's
signature, with FoxAI's packages and disk layout added. It does not install 1800
packages one by one: it fetches one image of the finished system from the
release, in two parts at the same time, and unpacks it. The image is made with
every package signature checked, and its checksum is part of the installer.
Another entry of the start menu, under Troubleshooting, still installs package by
package. Both need a network connection. `/var` has to be a Btrfs subvolume of its own and `/home` has to be
separate from the root; on a disk without that, `foxai-update` explains why it cannot work and changes nothing.

## Tests

```
(cd rust && cargo test)
tests/vm/all.sh                   # updates, failures, rights, recovery, Secure Boot, drivers
tests/vm/nvidia.sh                # driver build for a new kernel
tests/vm/privacy.sh               # DNS, names, Wi-Fi address, rights
node tests/site.mjs                 # the site: sums, releases, files
tests/iso/image.py                # the download against a server that behaves badly
tests/iso/packages.sh             # can the installer's package list be installed
FOXAI_IMAGE=SYSTEM.img tests/iso/install.sh install   # unattended installation in a VM
tests/iso/install.sh check
tests/iso/upgrade.sh DISK FIRMWARE  # an old installation, from the published source
```

All of them use throwaway virtual machines and leave this computer alone.
`FOXAI_VM_GPU=/dev/dri/renderD128` lets the machine draw with a graphics card,
as a real computer does; without it memory figures come out too high.
The VM tests run one at a time and wait until 3.5 GB of memory is free.

## Limits

- Tested in virtual machines. The picture of a real NVIDIA card, sleep and
  wake, Bluetooth and printers were not tested on hardware.
- The launcher looks for file names only, in folders that are not hidden, and for
  at most a second and a half. A sum is copied to the clipboard by Plasma.
- A program that the store installs changes the running system at once; only
  updates and drivers go through a second system.
- `iso/foxai-os-rolling-kde.ks` and `iso/vm-build.sh` are the earlier live image
  and are not maintained.
