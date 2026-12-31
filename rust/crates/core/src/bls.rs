//! Boot entries (Boot Loader Specification) as GRUB on Fedora reads them.

/// Only in a trial boot: anything that stops the boot restarts the machine,
/// and GRUB then starts the old system.
const TRIAL_ARGS: [&str; 4] = ["foxai.trial=1", "panic=30", "rd.shell=0", "rd.emergency=reboot"];

pub fn entry_id(id: &str) -> String {
    format!("foxai-{id}")
}

pub fn subvol_of(cmdline: &str) -> Option<String> {
    let flags = cmdline.split_whitespace().rev().find_map(|a| a.strip_prefix("rootflags="))?;
    let subvol = flags.split(',').find_map(|f| f.strip_prefix("subvol="))?;
    Some(subvol.trim_start_matches('/').to_string())
}

/// The running system's kernel arguments, changed to start `subvol`.
pub fn options(cmdline: &str, subvol: &str, trial: bool) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut has_flags = false;
    for arg in cmdline.split_whitespace() {
        if arg.starts_with("BOOT_IMAGE=") || arg.starts_with("initrd=") || TRIAL_ARGS.contains(&arg) {
            continue;
        }
        if let Some(flags) = arg.strip_prefix("rootflags=") {
            let mut kept: Vec<&str> = flags
                .split(',')
                .filter(|f| !f.starts_with("subvol=") && !f.starts_with("subvolid="))
                .collect();
            let new = format!("subvol={subvol}");
            kept.push(&new);
            out.push(format!("rootflags={}", kept.join(",")));
            has_flags = true;
        } else {
            out.push(arg.to_string());
        }
    }
    if !has_flags {
        out.push(format!("rootflags=subvol={subvol}"));
    }
    if trial {
        out.extend(TRIAL_ARGS.iter().map(|a| a.to_string()));
    }
    out.join(" ")
}

/// `path` is the folder with the kernel, as GRUB sees it.
pub fn entry(path: &str, title: &str, kernel: &str, options: &str) -> String {
    format!(
        "title {title}\nversion {kernel}\nlinux {path}/vmlinuz\ninitrd {path}/initramfs.img\n\
         options {options}\ngrub_users $grub_users\ngrub_arg --unrestricted\ngrub_class fedora\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const CMD: &str = "BOOT_IMAGE=(hd0,gpt2)/vmlinuz-1 root=UUID=ab ro rootflags=compress=zstd,subvol=root quiet";

    #[test]
    fn reads_the_running_subvolume() {
        assert_eq!(subvol_of(CMD).as_deref(), Some("root"));
        assert_eq!(subvol_of("rootflags=subvol=/foxai/7").as_deref(), Some("foxai/7"));
        assert_eq!(subvol_of("root=UUID=ab quiet"), None);
    }

    #[test]
    fn trial_arguments_come_once_and_leave_again() {
        let trial = options(CMD, "foxai/7", true);
        assert_eq!(
            trial,
            "root=UUID=ab ro rootflags=compress=zstd,subvol=foxai/7 quiet \
             foxai.trial=1 panic=30 rd.shell=0 rd.emergency=reboot"
        );
        assert_eq!(options(&trial, "foxai/7", true), trial);
        assert_eq!(
            options(&trial, "foxai/7", false),
            "root=UUID=ab ro rootflags=compress=zstd,subvol=foxai/7 quiet"
        );
    }

    #[test]
    fn adds_rootflags_when_there_are_none() {
        assert_eq!(options("root=/dev/vda3", "foxai/1", false), "root=/dev/vda3 rootflags=subvol=foxai/1");
    }
}
