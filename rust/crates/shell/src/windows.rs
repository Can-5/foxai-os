//! KWin's list of open windows. KWin offers it only to programs whose desktop
//! file asks for it.

use smithay_client_toolkit::dispatch2::Dispatch2;
use smithay_client_toolkit::reexports::client::{Connection, Proxy, QueueHandle, globals::GlobalList};
use wayland_protocols_plasma::plasma_window_management::client::org_kde_plasma_window::{Event as WindowEvent, OrgKdePlasmaWindow};
use wayland_protocols_plasma::plasma_window_management::client::org_kde_plasma_window_management::{
    Event as ListEvent, OrgKdePlasmaWindowManagement, State as Flag,
};

use crate::Shell;

pub struct Window {
    pub handle: OrgKdePlasmaWindow,
    pub app_id: String,
    pub title: String,
    pub icon: String,
    state: u32,
    /// All of its first properties have arrived.
    pub complete: bool,
}

impl Window {
    fn is(&self, flag: Flag) -> bool {
        self.state & u32::from(flag) != 0
    }

    pub fn active(&self) -> bool {
        self.is(Flag::Active)
    }

    pub fn wants_attention(&self) -> bool {
        self.is(Flag::DemandsAttention)
    }

    pub fn shown(&self) -> bool {
        self.complete && !self.is(Flag::Skiptaskbar)
    }

    pub fn activate(&self) {
        self.set(Flag::Active, true);
    }

    pub fn minimize(&self) {
        self.set(Flag::Minimized, true);
    }

    fn set(&self, flag: Flag, on: bool) {
        let bit = u32::from(flag);
        self.handle.set_state(bit, if on { bit } else { 0 });
    }
}

pub struct List;
pub struct One;

pub fn bind(globals: &GlobalList, qh: &QueueHandle<Shell>) -> Option<OrgKdePlasmaWindowManagement> {
    // 13 brought names that cannot be mixed up.
    globals.bind(qh, 13..=16, List).ok()
}

impl Dispatch2<OrgKdePlasmaWindowManagement, Shell> for List {
    fn event(&self, shell: &mut Shell, list: &OrgKdePlasmaWindowManagement, event: ListEvent, _: &Connection, qh: &QueueHandle<Shell>) {
        if let ListEvent::WindowWithUuid { uuid, .. } = event {
            let handle = list.get_window_by_uuid(uuid, qh, One);
            shell.windows.push(Window {
                handle,
                app_id: String::new(),
                title: String::new(),
                icon: String::new(),
                state: 0,
                complete: false,
            });
        }
    }
}

impl Dispatch2<OrgKdePlasmaWindow, Shell> for One {
    fn event(&self, shell: &mut Shell, handle: &OrgKdePlasmaWindow, event: WindowEvent, _: &Connection, _: &QueueHandle<Shell>) {
        let Some(at) = shell.windows.iter().position(|w| w.handle.id() == handle.id()) else { return };
        let w = &mut shell.windows[at];
        match event {
            WindowEvent::TitleChanged { title } => w.title = title.chars().filter(|c| !c.is_control()).take(200).collect(),
            WindowEvent::AppIdChanged { app_id } => w.app_id = app_id,
            WindowEvent::ThemedIconNameChanged { name } => w.icon = name,
            WindowEvent::StateChanged { flags } => w.state = flags,
            WindowEvent::InitialState => w.complete = true,
            WindowEvent::Unmapped => {
                shell.windows.remove(at).handle.destroy();
            }
            _ => return,
        }
        shell.windows_changed();
    }
}
