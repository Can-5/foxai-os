//! What is worth telling the person at the screen, and only once.

use crate::report::Report;
use crate::state::Status;

#[derive(Debug, PartialEq, Eq)]
pub struct News {
    /// The same key means the same news.
    pub key: String,
    pub title: &'static str,
    pub text: String,
}

/// The most important news there is, or none.
pub fn news(r: &Report) -> Option<News> {
    // Newest first: only the latest try counts, not an old failure.
    let latest = r.deployments.first();
    if let Some(d) = latest {
        match d.status {
            Status::Staged => {
                return Some(News {
                    key: format!("staged {}", d.id),
                    title: "Güncelleme hazır",
                    text: "Bilgisayarı yeniden başlattığınızda denenecek. Sağlıklı açılmazsa bu sisteme dönülür.".into(),
                });
            }
            Status::Failed => {
                return Some(News {
                    key: format!("failed {}", d.id),
                    title: "Güncelleme geri alındı",
                    text: format!(
                        "Yeni sistem sağlıklı açılmadı, önceki sisteme dönüldü. Neden: {}",
                        d.reason.as_deref().unwrap_or("bilinmiyor")
                    ),
                });
            }
            _ => {}
        }
    }
    if r.available.is_empty() || r.policy.paused() {
        return None;
    }
    let security = r.available.security() > 0;
    Some(News {
        // A changed number of packages alone is no reason to disturb again.
        key: format!("available {} {}", r.available.kernel_new.as_deref().unwrap_or("-"), security),
        title: if security { "Güvenlik güncellemeleri var" } else { "Yeni güncellemeler var" },
        text: format!("{}. FoxAI Hello ile hazırlayabilirsiniz.", r.available.summary()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::approval::Approvals;
    use crate::check::{Available, Package};
    use crate::policy::Policy;
    use crate::state::Deployment;

    fn report(status: &[Status]) -> Report {
        let deployments = status
            .iter()
            .enumerate()
            .map(|(i, s)| Deployment {
                armed: false,
                id: i.to_string(),
                subvol: String::new(),
                kernel: String::new(),
                created: 0,
                status: *s,
                built_from: String::new(),
                contents: String::new(),
                reason: Some("ağ yok".into()),
                wish: None,
                devices: vec![],
                notes: vec![],
                seen: Default::default(),
                changes: Default::default(),
            })
            .collect();
        Report {
            key: Default::default(),
            upstream: Default::default(),
            kernel: String::new(),
            channel: String::new(),
            policy: Policy::default(),
            available: Available::default(),
            deployments,
            running: None,
            restart_needed: false,
            unsupported: None,
            history: vec![],
            approvals: Approvals::default(),
        }
    }

    #[test]
    fn the_latest_try_decides() {
        use Status::*;
        assert_eq!(news(&report(&[Staged, Failed])).unwrap().key, "staged 0");
        assert!(news(&report(&[Failed, Good])).unwrap().text.ends_with("ağ yok"));
        assert_eq!(news(&report(&[Good, Failed])), None);
        assert_eq!(news(&report(&[])), None);
    }

    #[test]
    fn a_pause_is_quiet_and_more_packages_are_no_news() {
        let mut r = report(&[]);
        let p = Package { name: "a".into(), version: "1".into(), security: true };
        r.available.fedora = vec![p.clone()];
        let one = news(&r).unwrap();
        r.available.fedora.push(p);
        assert_eq!(news(&r).unwrap().key, one.key);
        r.policy.pause(1).unwrap();
        assert_eq!(news(&r), None);
    }
}
