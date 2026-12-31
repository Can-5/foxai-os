# Atomic Update Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `foxai-update` stages a DNF5 update in a Btrfs copy of the root, tries it for one boot, and keeps it only if healthy.

**Architecture:** `foxai-update-core` holds pure logic (state, BLS text, fstab, /etc merge) and the steps, all commands go through a `Runner` trait. `foxai-update` is the CLI that systemd units call.

**Tech Stack:** Rust 2024, serde, anyhow, DNF5, btrfs-progs, GRUB BLS, systemd, QEMU/OVMF.

**Spec:** `docs/superpowers/specs/2026-12-30-atomic-update-design.md`

## Global Constraints

- No Python in FoxAI code. `#![forbid(unsafe_code)]`. User-facing text is Turkish.
- Never write to the running root; never set `saved_entry` to an unconfirmed deployment.
- Real tests run only in a VM, never on the host.
- No kernel version in code.

## Review Focus

1. Packages changed after staging: the staged deployment is discarded, not booted.
2. A file edited in /etc after staging survives the update.
3. Power loss at any point of `stage`: old system boots, next `stage` cleans up.
4. Broken initramfs or panic in the trial boot: old system returns unattended.
5. /boot too full: refused before anything is created.

### Task 1: State, BLS and fstab
Files: `rust/crates/core/src/{state,bls,fstab}.rs`. Unit tests: state survives a JSON round trip and is written by rename; trial arguments appear once and vanish on confirm; only the `/` line of fstab changes.

### Task 2: Merge of user changes
File: `rust/crates/core/src/merge.rs`. `changes(base, live) -> Vec<Change>` compares inode and ctime, which Btrfs snapshots keep. Tests: edited, added, deleted, untouched.

### Task 3: Steps
Files: `rust/crates/core/src/{runner,system,stage,boot}.rs`: `init`, `stage`, `finalize`, `boot_check`, `rollback`, `prune`.

### Task 4: CLI, systemd units, RPM
Files: `rust/crates/cli/`, `rust/systemd/`, `packaging/foxai-update/foxai-update.spec`.

### Task 5: VM scenarios
File: `tests/vm/`. Good update, failed health check, broken initramfs, power cut while staging, stale stage, rollback, /etc merge.

### Task 6: Kernel channels
File: `rust/crates/core/src/channel.rs`. Versions read from the repositories; testing and mainline tried in the VM.
