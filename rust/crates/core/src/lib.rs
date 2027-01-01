//! Atomic updates for FoxAI OS: DNF5 works in a copy of the root, the copy is
//! tried for one boot, and it becomes the default only when it is healthy.

pub mod accounts;
pub mod approval;
pub mod apps;
pub mod bls;
pub mod boot;
pub mod channel;
pub mod check;
pub mod color;
pub mod deploy;
pub mod dock;
pub mod driver;
pub mod esp;
pub mod fstab;
pub mod grub;
pub mod hardware;
pub mod history;
pub mod habits;
pub mod kconfig;
pub mod look;
pub mod merge;
pub mod news;
pub mod policy;
pub mod privacy;
pub mod recovery;
pub mod report;
pub mod secureboot;
pub mod security;
pub mod signing;
pub mod state;
pub mod system;
pub mod tidy;
pub mod upstream;
pub mod usage;
