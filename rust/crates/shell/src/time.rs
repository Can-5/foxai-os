//! Counts which program is in front, for FoxAI Time. Only when the user has
//! switched it on, and not while nobody is there.

use std::time::{Duration, Instant};

use foxai_update_core::usage::{self, Day};
use smithay_client_toolkit::dispatch2::Dispatch2;
use smithay_client_toolkit::reexports::client::protocol::wl_seat::WlSeat;
use smithay_client_toolkit::reexports::client::{Connection, QueueHandle, globals::GlobalList};
use wayland_protocols::ext::idle_notify::v1::client::ext_idle_notification_v1::{Event as IdleEvent, ExtIdleNotificationV1};
use wayland_protocols::ext::idle_notify::v1::client::ext_idle_notifier_v1::{Event as NotifierEvent, ExtIdleNotifierV1};

use crate::Shell;

/// Without a key, the pointer or a film for so long, nobody is there.
const AWAY: Duration = Duration::from_secs(180);

#[derive(Default)]
pub struct Clock {
    front: Option<(String, Instant)>,
    /// Counted, but not in the file yet.
    fresh: Day,
    idle: bool,
    locked: bool,
}

impl Clock {
    /// Another program may be in front.
    pub fn front(&mut self, app: Option<&str>, now: Instant) {
        let app = app.filter(|_| !self.idle && !self.locked);
        if self.front.as_ref().map(|(a, _)| a.as_str()) == app {
            return;
        }
        self.settle(now);
        self.front = app.map(|a| (a.into(), now));
    }

    fn settle(&mut self, now: Instant) {
        if let Some((app, since)) = &mut self.front {
            let seconds = now.duration_since(*since).as_secs();
            if seconds > 0 {
                *self.fresh.entry(app.clone()).or_default() += seconds;
                // What is left of a second counts next time.
                *since += Duration::from_secs(seconds);
            }
        }
    }

    /// The time until this was noticed does not count either.
    pub fn idle(&mut self, idle: bool, now: Instant) {
        self.idle = idle;
        if idle {
            let then = now.checked_sub(AWAY).unwrap_or(now);
            match &self.front {
                Some((_, since)) if *since < then => self.settle(then),
                _ => {}
            }
            self.front = None;
        }
    }

    pub fn lock(&mut self, locked: bool, now: Instant) {
        self.locked = locked;
        if locked {
            self.settle(now);
            self.front = None;
        }
    }

    fn forget(&mut self, now: Instant) {
        self.settle(now);
        self.fresh.clear();
    }

    pub fn save(&mut self, now: Instant) {
        self.settle(now);
        if self.fresh.is_empty() {
            return;
        }
        let fresh = std::mem::take(&mut self.fresh);
        if let Err(e) = usage::today().and_then(|day| usage::add(&usage::folder(), &day, &fresh)) {
            eprintln!("Kullanım süresi kaydedilemedi: {e:#}");
        }
    }
}

/// Everything, also what is not in a file yet.
pub fn forget(clock: &mut Clock, now: Instant) {
    clock.forget(now);
    if let Err(e) = usage::forget(&usage::folder()) {
        eprintln!("Kullanım süreleri silinemedi: {e:#}");
    }
}

pub fn forget_old() {
    let folder = usage::folder();
    if folder.exists() && let Err(e) = usage::today().and_then(|day| usage::forget_old(&folder, &day)) {
        eprintln!("Eski kullanım süreleri silinemedi: {e:#}");
    }
}

pub struct Notifier;
pub struct Idle;

pub fn bind(globals: &GlobalList, qh: &QueueHandle<Shell>) -> Option<ExtIdleNotifierV1> {
    globals.bind(qh, 1..=1, Notifier).ok()
}

pub fn watch(notifier: &ExtIdleNotifierV1, seat: &WlSeat, qh: &QueueHandle<Shell>) -> ExtIdleNotificationV1 {
    notifier.get_idle_notification(AWAY.as_millis() as u32, seat, qh, Idle)
}

impl Dispatch2<ExtIdleNotifierV1, Shell> for Notifier {
    fn event(&self, _: &mut Shell, _: &ExtIdleNotifierV1, _: NotifierEvent, _: &Connection, _: &QueueHandle<Shell>) {}
}

impl Dispatch2<ExtIdleNotificationV1, Shell> for Idle {
    fn event(&self, shell: &mut Shell, _: &ExtIdleNotificationV1, event: IdleEvent, _: &Connection, _: &QueueHandle<Shell>) {
        match event {
            IdleEvent::Idled => shell.clock.idle(true, Instant::now()),
            IdleEvent::Resumed => {
                shell.clock.idle(false, Instant::now());
                shell.count_front();
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn after(start: Instant, seconds: u64) -> Instant {
        start + Duration::from_secs(seconds)
    }

    #[test]
    fn only_the_front_counts() {
        let (mut c, t) = (Clock::default(), Instant::now());
        c.front(Some("a"), t);
        c.front(Some("a"), after(t, 5));
        c.front(Some("b"), after(t, 10));
        c.front(None, after(t, 13));
        c.settle(after(t, 99));
        assert_eq!(c.fresh, Day::from([("a".into(), 10), ("b".into(), 3)]));
        // Nothing from before comes back after deleting.
        c.front(Some("a"), after(t, 100));
        c.forget(after(t, 150));
        assert!(c.fresh.is_empty());
        c.settle(after(t, 152));
        assert_eq!(c.fresh, Day::from([("a".into(), 2)]));
    }

    #[test]
    fn nobody_there_does_not_count() {
        let (mut c, t) = (Clock::default(), Instant::now() + Duration::from_secs(10_000));
        c.front(Some("a"), t);
        c.idle(true, after(t, 600));
        c.front(Some("a"), after(t, 700));
        c.idle(false, after(t, 800));
        c.front(Some("a"), after(t, 800));
        c.lock(true, after(t, 810));
        c.front(Some("a"), after(t, 820));
        assert_eq!(c.fresh, Day::from([("a".into(), 430)]));
        // Shorter than the wait: nothing at all.
        let mut c = Clock::default();
        c.front(Some("a"), t);
        c.idle(true, after(t, 100));
        assert!(c.fresh.is_empty() && c.front.is_none());
    }
}
