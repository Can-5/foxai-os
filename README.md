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
| `foxai-shell` | Dock and application launcher; Plasma keeps wallpaper, notifications and tray in a slim panel |
| `foxai-store` | [FoxCenter](https://github.com/Can-5/foxcenter) under the name FoxAI Store |
| `foxai-release` | Names the system FoxAI OS, without replacing Fedora's release packages; brings the FoxAI package source and its key |
| `foxai-branding` | Wallpaper for light and dark themes |

Everything of FoxAI is written in Rust. One service (`foxai-updated`) serves
all windows, starts when it is called and ends after a minute. The dock is the
only FoxAI program that stays in memory: about 6 MB of its own.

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

## Kernel channels

| Channel | Source |
|---|---|
| Stable (default) | Fedora's current kernel |
| Testing | Fedora `updates-testing` |
| Mainline | Fedora Rawhide, development versions |
| LTS | COPR `kwizart`, a third party; not signed by Fedora. Under Secure Boot it is refused until this computer has its own key |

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
foxai-shell ac                    # opens the launcher; the Meta key does the same
```

If the desktop does not start, choose **FoxAI OS kurtarma** in the boot menu.

## Build

```
packaging/foxai-update/build.sh   # update, hello, driver, security, shell
packaging/foxai-store/build.sh    # foxai-store, from FoxCenter beside this folder
packaging/build-noarch.sh         # foxai-release, foxai-branding
iso/build.sh                      # network installer, no root needed
packaging/repo/make.sh FOLDER     # signed package source; needs the secret key
```

The installer is Fedora's own network installer, checked against Fedora's
signature, with FoxAI's packages and disk layout added. It needs a network
connection. `/var` has to be a Btrfs subvolume of its own and `/home` has to be
separate from the root; on a disk without that, `foxai-update` explains why it cannot work and changes nothing.

## Tests

```
(cd rust && cargo test)
tests/vm/all.sh                   # updates, failures, rights, recovery, Secure Boot, drivers
tests/vm/nvidia.sh                # driver build for a new kernel
tests/iso/packages.sh             # can the installer's package list be installed
tests/iso/install.sh install      # unattended installation in a VM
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
- The dock appears on one screen.
- A program that the store installs changes the running system at once; only
  updates and drivers go through a second system.
- `iso/foxai-os-rolling-kde.ks` and `iso/vm-build.sh` are the earlier live image
  and are not maintained.
