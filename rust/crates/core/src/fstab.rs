//! Points lines of an fstab at other subvolumes.

use anyhow::{Context, Result};

/// Sets the subvolume of the line for `target`. A missing line is added with
/// the device of the root line, right after the line for `/var`.
pub fn with_subvol(fstab: &str, target: &str, subvol: &str) -> Result<String> {
    let lines: Vec<&str> = fstab.lines().collect();
    let find = |t: &str| lines.iter().position(|l| target_of(l) == Some(t));
    let root = find("/").context("fstab içinde kök (/) satırı yok")?;
    let mut out: Vec<String> = lines.iter().map(|l| l.to_string()).collect();
    match find(target) {
        Some(i) => out[i] = edit(lines[i], target, subvol),
        None => {
            let after = find("/var").unwrap_or(root);
            out.insert(after + 1, edit(lines[root], target, subvol));
        }
    }
    Ok(out.join("\n") + "\n")
}

/// Adds a line that shows the subvolume `subvol` at `target`, unless the table
/// already says what belongs there. Not essential: a start never waits for it.
pub fn with_shared(fstab: &str, target: &str, subvol: &str) -> Result<String> {
    // The table separates fields with spaces.
    let (target, subvol) = (target.replace(' ', "\\040"), subvol.replace(' ', "\\040"));
    if fstab.lines().any(|l| target_of(l) == Some(target.as_str())) {
        return Ok(fstab.to_string());
    }
    let table = with_subvol(fstab, &target, &subvol)?;
    let end = format!("subvol={subvol}");
    Ok(table
        .lines()
        .map(|l| if target_of(l) == Some(&target) { l.replacen(&end, &format!("{end},nofail"), 1) } else { l.into() })
        .map(|l| l + "\n")
        .collect())
}

fn target_of(line: &str) -> Option<&str> {
    let fields: Vec<&str> = line.split_whitespace().collect();
    (fields.len() >= 4 && !fields[0].starts_with('#')).then(|| fields[1])
}

fn edit(line: &str, target: &str, subvol: &str) -> String {
    let mut fields: Vec<&str> = line.split_whitespace().collect();
    let mut opts: Vec<&str> = fields[3]
        .split(',')
        .filter(|o| !o.starts_with("subvol=") && !o.starts_with("subvolid="))
        .collect();
    let new = format!("subvol={subvol}");
    opts.push(&new);
    let opts = opts.join(",");
    fields[1] = target;
    fields[3] = &opts;
    fields.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "# UUID=x / btrfs subvol=no 0 0\nUUID=a / btrfs compress=zstd:1,subvol=root 0 0\n\
                        UUID=a /var btrfs subvol=var 0 0\nUUID=b /boot ext4 defaults 1 2\n";

    #[test]
    fn only_the_root_line_changes() {
        assert_eq!(
            with_subvol(TEXT, "/", "foxai/9").unwrap(),
            TEXT.replace("subvol=root", "subvol=foxai/9")
        );
    }

    #[test]
    fn a_missing_line_is_added_once_and_then_changed() {
        let one = with_subvol(TEXT, "/var/lib/selinux", "foxai/1.selinux").unwrap();
        assert!(one.contains(
            "subvol=var 0 0\nUUID=a /var/lib/selinux btrfs compress=zstd:1,subvol=foxai/1.selinux 0 0\n"
        ));
        let two = with_subvol(&one, "/var/lib/selinux", "foxai/2.selinux").unwrap();
        assert_eq!(two, one.replace("1.selinux", "2.selinux"));
    }

    #[test]
    fn a_shared_subvolume_is_added_once() {
        let one = with_shared(TEXT, "/my data", "root/my data").unwrap();
        assert!(one.contains("\nUUID=a /my\\040data btrfs compress=zstd:1,subvol=root/my\\040data,nofail 0 0\n"), "{one}");
        assert_eq!(with_shared(&one, "/my data", "other").unwrap(), one);
        assert_eq!(with_shared(TEXT, "/var", "x").unwrap(), TEXT);
    }

    #[test]
    fn a_missing_root_line_is_an_error() {
        assert!(with_subvol("UUID=a /var btrfs defaults 0 0\n", "/", "x").is_err());
    }
}
