//! FoxAI Shell: a dock and an application launcher beside KDE Plasma. One
//! process, drawn without the graphics card, and asleep until something
//! happens.

mod answers;
mod board;
mod bus;
mod countdown;
mod island;
mod launch;
mod mode;
mod paint;
mod time;
mod view;
mod windows;

use std::collections::{HashMap, VecDeque};
use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime};

use anyhow::{Context, Result};
use foxai_update_core::usage;
use foxai_update_core::dock::{self, Dock as Settings, Mode};
use foxai_update_core::state::{State, Status};
use smithay_client_toolkit::activation::{ActivationHandler, ActivationState, RequestData};
use smithay_client_toolkit::compositor::{CompositorHandler, CompositorState, Region};
use smithay_client_toolkit::output::{OutputHandler, OutputState};
use smithay_client_toolkit::reexports::calloop::timer::{TimeoutAction, Timer};
use smithay_client_toolkit::reexports::calloop::{EventLoop, LoopHandle, channel};
use smithay_client_toolkit::reexports::calloop_wayland_source::WaylandSource;
use smithay_client_toolkit::reexports::client::globals::registry_queue_init;
use smithay_client_toolkit::reexports::client::protocol::{wl_keyboard, wl_output, wl_pointer, wl_seat, wl_shm, wl_surface};
use smithay_client_toolkit::reexports::client::{Connection, QueueHandle};
use smithay_client_toolkit::reexports::protocols::wp::cursor_shape::v1::client::wp_cursor_shape_device_v1::{Shape, WpCursorShapeDeviceV1};
use smithay_client_toolkit::registry::{ProvidesRegistryState, RegistryState};
use smithay_client_toolkit::seat::keyboard::{KeyEvent, KeyboardHandler, Keysym, Modifiers, RawModifiers};
use smithay_client_toolkit::seat::pointer::cursor_shape::CursorShapeManager;
use smithay_client_toolkit::seat::pointer::{PointerEvent, PointerEventKind, PointerHandler};
use smithay_client_toolkit::seat::{Capability, SeatHandler, SeatState};
use smithay_client_toolkit::shell::WaylandSurface;
use smithay_client_toolkit::shell::wlr_layer::{
    Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface, LayerSurfaceConfigure,
};
use smithay_client_toolkit::shm::{Shm, ShmHandler, slot::SlotPool};
use smithay_client_toolkit::{delegate_dispatch2, delegate_registry, registry_handlers};

use foxai_update_core::apps::{self, App};
use island::{Island, Touch};
use paint::{Canvas, Fonts, Icons};
use view::{Badge, Choice, Dock, Grid, Item, Menu};
use wayland_protocols::ext::idle_notify::v1::client::ext_idle_notification_v1::ExtIdleNotificationV1;
use wayland_protocols::ext::idle_notify::v1::client::ext_idle_notifier_v1::ExtIdleNotifierV1;

const UPDATE_STATE: &str = "/var/lib/foxai-update/state.json";
/// Shown until the user changes the dock.
const FIRST_PINS: [&str; 9] = [
    "org.mozilla.firefox", "org.kde.dolphin", "org.kde.konsole", "io.github.can5.foxcenter", "org.foxai.Hello",
    "org.foxai.Backup", "org.foxai.Storage", "org.foxai.Driver", "org.foxai.Security",
];

/// The same for those whose installer asked about the desktop. Their tools of
/// the system stand on the board, so that the dock has room for programs.
const NEW_PINS: [&str; 11] = [
    "org.mozilla.firefox", "org.kde.dolphin", "org.kde.konsole", "io.github.can5.foxcenter", "evrak", "tutanak",
    "kroki", "io.github.can5.buyur", "soundnest", "org.foxai.Hello", "org.foxai.Style",
];
const PROGRAMS: &str = "/usr/share/applications";

/// One surface on the screen and its picture memory.
struct Panel {
    layer: LayerSurface,
    pool: SlotPool,
    size: (u32, u32),
    scale: u32,
    /// The compositor has said that it may be drawn.
    ready: bool,
    stale: bool,
}

/// The dock of one screen.
struct DockPanel {
    output: wl_output::WlOutput,
    panel: Panel,
    dock: Dock,
    /// Shown. Always true unless the dock hides.
    out: bool,
    /// The pointer is on it.
    used: bool,
}

pub struct Shell {
    registry: RegistryState,
    seats: SeatState,
    outputs: OutputState,
    compositor: CompositorState,
    layers: LayerShell,
    shm: Shm,
    activation: Option<ActivationState>,
    cursors: Option<CursorShapeManager>,
    qh: QueueHandle<Shell>,
    loop_handle: LoopHandle<'static, Shell>,
    exit: bool,

    docks: Vec<DockPanel>,
    set: Settings,
    badges: HashMap<String, Badge>,
    /// Who reported them.
    reporters: Vec<(String, String)>,
    island: Island,
    island_panel: Option<Panel>,
    /// An invisible line from panel to dock. Its height tells when Plasma's panel
    /// came, which then lies on the island.
    feeler: Option<Panel>,
    board: board::Board,
    board_panel: Option<Panel>,
    /// The timer of each minute runs.
    ticking: bool,
    programs_seen: Option<SystemTime>,
    /// Music and battery are followed from the first island on.
    island_followed: bool,
    count: Option<countdown::Countdown>,
    keeper: std::sync::mpsc::Sender<(Mode, bool)>,
    clock: time::Clock,
    notifier: Option<ExtIdleNotifierV1>,
    idle: Option<ExtIdleNotificationV1>,
    minutes: u32,
    launcher_panel: Option<Panel>,
    menu_panel: Option<Panel>,
    grid: Grid,
    menu: Menu,

    windows: Vec<windows::Window>,
    apps: Vec<App>,
    /// Pages of the system settings.
    settings: Vec<App>,
    /// Grows with every change of the search, so that old searches end.
    search: Arc<AtomicU64>,
    tell: channel::Sender<bus::Call>,
    folders: Vec<PathBuf>,
    pins: Vec<String>,
    icons: Icons,
    fonts: Fonts,
    dark: bool,
    accent: Option<paint::Rgb>,
    update_waiting: bool,
    update_seen: Option<std::time::SystemTime>,

    keyboard: Option<wl_keyboard::WlKeyboard>,
    pointer: Option<(wl_pointer::WlPointer, Option<WpCursorShapeDeviceV1>)>,
    seat: Option<wl_seat::WlSeat>,
    serial: u32,
    control: bool,
    /// Programs that wait for leave to come to the front.
    starting: VecDeque<App>,
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect();
    let result = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => run(),
        ["ac" | "aç"] => bus::toggle().context("FoxAI Shell çalışmıyor"),
        ["--version"] => {
            println!("foxai-shell {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        _ => {
            println!("Kullanım: foxai-shell [ac]\n\nac  Uygulama başlatıcıyı açar ya da kapatır");
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("Hata: {e:#}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<()> {
    let conn = Connection::connect_to_env().context("Wayland oturumu bulunamadı")?;
    let (globals, queue) = registry_queue_init::<Shell>(&conn)?;
    let qh = queue.handle();
    let mut events: EventLoop<'static, Shell> = EventLoop::try_new()?;
    let handle = events.handle();
    WaylandSource::new(conn, queue).insert(handle.clone()).map_err(|e| anyhow::anyhow!("{e}"))?;

    let (tell, told) = channel::channel();
    let _name = bus::serve(tell.clone()).context("FoxAI Shell zaten çalışıyor olabilir")?;
    bus::follow_desktop(tell.clone());
    bus::follow_programs(tell.clone());
    handle
        .insert_source(told, |event, (), shell| {
            if let channel::Event::Msg(call) = event {
                match call {
                    bus::Call::Toggle => shell.toggle_launcher(None),
                    bus::Call::Dark(dark) => shell.set_dark(dark),
                    bus::Call::Accent(accent) => {
                        shell.accent = accent;
                        shell.everything_stale();
                    }
                    bus::Call::Reload => shell.reload(),
                    bus::Call::ForgetTimes => time::forget(&mut shell.clock, Instant::now()),
                    bus::Call::Locked(locked) => {
                        shell.clock.lock(locked, Instant::now());
                        shell.count_front();
                    }
                    bus::Call::Badge(from, app, badge) => shell.set_badge(from, app, badge),
                    bus::Call::Gone(name) => shell.forget_badges(&name),
                    bus::Call::Track(t) => shell.island_change(|i| i.track = t),
                    bus::Call::Power(p) => shell.island_change(|i| i.power = p),
                    bus::Call::Files(search, paths) => shell.files_found(search, &paths),
                }
            }
        })
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    handle
        .insert_source(Timer::immediate(), |_, (), shell| {
            shell.look_for_update();
            shell.minutes += 1;
            if shell.minutes.is_multiple_of(5) && shell.set.count {
                shell.clock.save(Instant::now());
            }
            // Soon after the start and then daily, also when nothing is counted.
            if shell.minutes % (24 * 60) == 2 {
                time::forget_old();
            }
            TimeoutAction::ToDuration(Duration::from_secs(60))
        })
        .map_err(|e| anyhow::anyhow!("{e}"))?;

    let compositor = CompositorState::bind(&globals, &qh)?;
    let layers = LayerShell::bind(&globals, &qh).context("Bu masaüstü panel yerleştirmeyi desteklemiyor")?;
    let shm = Shm::bind(&globals, &qh)?;
    let folders = apps::data_folders();
    let (apps, settings) = apps::read_all(&folders);
    let mut shell = Shell {
        registry: RegistryState::new(&globals),
        seats: SeatState::new(&globals, &qh),
        outputs: OutputState::new(&globals, &qh),
        compositor,
        layers,
        shm,
        activation: ActivationState::bind(&globals, &qh).ok(),
        cursors: CursorShapeManager::bind(&globals, &qh).ok(),
        loop_handle: handle,
        exit: false,
        docks: vec![],
        set: Settings::load(),
        badges: HashMap::new(),
        reporters: vec![],
        island: Island::default(),
        island_panel: None,
        feeler: None,
        board: board::Board::default(),
        board_panel: None,
        ticking: false,
        programs_seen: fs::metadata(PROGRAMS).and_then(|m| m.modified()).ok(),
        island_followed: false,
        count: None,
        keeper: mode::keeper(),
        clock: time::Clock::default(),
        notifier: time::bind(&globals, &qh),
        idle: None,
        minutes: 0,
        launcher_panel: None,
        menu_panel: None,
        grid: Grid::default(),
        menu: Menu::default(),
        windows: Vec::new(),
        apps,
        settings,
        search: Arc::default(),
        tell,
        pins: read_pins(),
        icons: Icons::new(&folders, true),
        folders,
        fonts: Fonts::load()?,
        dark: true,
        accent: None,
        update_waiting: false,
        update_seen: None,
        keyboard: None,
        pointer: None,
        seat: None,
        serial: 0,
        control: false,
        starting: VecDeque::new(),
        qh: qh.clone(),
    };
    if windows::bind(&globals, &qh).is_none() {
        eprintln!("KWin pencere listesini vermedi, dock yalnızca başlatıcı olarak çalışıyor");
    }
    shell.windows_changed();
    if shell.set.mode != Mode::Normal {
        let _ = shell.keeper.send((shell.set.mode, false));
    }
    shell.place_island();
    shell.place_board();
    while !shell.exit {
        events.dispatch(None, &mut shell)?;
        shell.draw_all()?;
    }
    anyhow::bail!("Masaüstü bağlantıyı kapattı")
}

impl Panel {
    // The first four are parts of the shell, borrowed one by one.
    #[allow(clippy::too_many_arguments)]
    fn new(
        compositor: &CompositorState,
        layers: &LayerShell,
        shm: &Shm,
        qh: &QueueHandle<Shell>,
        layer: Layer,
        name: &str,
        size: (u32, u32),
        output: Option<&wl_output::WlOutput>,
    ) -> Result<Panel> {
        let surface = compositor.create_surface(qh);
        let layer = layers.create_layer_surface(qh, surface, layer, Some(format!("foxai-{name}")), output);
        layer.set_size(size.0, size.1);
        let pool = SlotPool::new((size.0 * size.1 * 4) as usize, shm)?;
        Ok(Panel { layer, pool, size, scale: 1, ready: false, stale: true })
    }

    fn resize(&mut self, size: (u32, u32)) {
        if self.size != size {
            self.size = size;
            self.layer.set_size(size.0, size.1);
        }
        self.stale = true;
    }

    fn present(&mut self, canvas: &Canvas) -> Result<()> {
        let (w, h) = (canvas.map.width() as i32, canvas.map.height() as i32);
        let (buffer, target) = self.pool.create_buffer(w, h, w * 4, wl_shm::Format::Argb8888)?;
        canvas.copy_to(target);
        let surface = self.layer.wl_surface();
        surface.set_buffer_scale(self.scale as i32);
        surface.damage_buffer(0, 0, w, h);
        buffer.attach_to(surface)?;
        self.layer.commit();
        self.stale = false;
        Ok(())
    }
}

fn pins_file() -> PathBuf {
    dock::folder().join("dock")
}

fn read_pins() -> Vec<String> {
    match fs::read_to_string(pins_file()) {
        Ok(text) => text.lines().map(str::trim).filter(|l| !l.is_empty()).map(String::from).collect(),
        Err(_) if dock::asked_by_installer() => NEW_PINS.map(String::from).into(),
        Err(_) => FIRST_PINS.map(String::from).into(),
    }
}

impl Shell {
    fn colors(&self) -> paint::Palette {
        paint::palette(self.dark, self.accent)
    }

    fn set_dark(&mut self, dark: bool) {
        if dark != self.dark {
            self.dark = dark;
            self.icons = Icons::new(&self.folders, dark);
        }
        self.everything_stale();
    }

    fn everything_stale(&mut self) {
        for d in &mut self.docks {
            d.panel.stale = true;
        }
        for p in [&mut self.launcher_panel, &mut self.menu_panel, &mut self.island_panel, &mut self.board_panel].into_iter().flatten() {
            p.stale = true;
        }
    }

    fn look_for_update(&mut self) {
        let changed = fs::metadata(UPDATE_STATE).and_then(|m| m.modified()).ok();
        if changed == self.update_seen {
            return;
        }
        self.update_seen = changed;
        // A file that is being replaced or damaged only means: nothing to show.
        let waiting = State::load(UPDATE_STATE.as_ref()).is_ok_and(|s| s.with_status(Status::Staged).is_some());
        if waiting != self.update_waiting {
            self.update_waiting = waiting;
            self.windows_changed();
            self.place_board();
        }
    }

    /// Builds the dock anew from pins and windows.
    pub fn windows_changed(&mut self) {
        for d in &mut self.docks {
            let room = size_of(&self.outputs, &d.output).map_or(1280, |s| s.0);
            d.dock.icon = self.set.icon;
            d.dock.build(&self.apps, &self.pins, &self.windows, &self.badges, self.update_waiting, room);
            d.panel.resize((d.dock.width, view::dock_height(self.set.icon)));
        }
        self.count_front();
        let furthest = self.badges.values().filter_map(|b| b.progress).reduce(f32::max);
        if furthest != self.island.progress {
            self.island_change(|i| i.progress = furthest);
        }
    }

    /// Tells the clock which program is in front now.
    fn count_front(&mut self) {
        if !self.set.count {
            return;
        }
        let front = self.windows.iter().find(|w| w.shown() && w.active());
        let id = front.map(|w| apps::of_window(&self.apps, &w.app_id).map_or(usage::OTHER, |a| a.id.as_str()));
        self.clock.front(id, Instant::now());
    }

    /// Counting needs to know when nobody is there; without it nothing is asked.
    fn watch_idle(&mut self) {
        match (&self.idle, &self.notifier, &self.seat) {
            (None, Some(n), Some(seat)) if self.set.count => self.idle = Some(time::watch(n, seat, &self.qh)),
            (Some(i), ..) if !self.set.count => {
                i.destroy();
                self.idle = None;
            }
            _ => {}
        }
    }

    fn reload(&mut self) {
        let (counted, mode) = (self.set.count, self.set.mode);
        self.set = Settings::load();
        if self.set.mode != mode {
            let _ = self.keeper.send((self.set.mode, true));
        }
        // Deleting and then switching off must not leave a new file.
        if counted && (self.set.count || !usage::days(&usage::folder()).is_empty()) {
            self.clock.save(Instant::now());
        }
        if !self.set.count {
            self.clock = time::Clock::default();
        }
        self.watch_idle();
        self.settings_changed();
    }

    fn settings_changed(&mut self) {
        let zone = self.zone();
        for d in &mut self.docks {
            d.panel.layer.set_exclusive_zone(zone);
            // The next picture carries it to KWin.
            d.out = true;
        }
        self.place_docks();
        self.place_island();
        self.place_board();
        self.hide_later();
    }

    /// What windows leave free for the dock.
    fn zone(&self) -> i32 {
        if self.set.hide { 0 } else { view::dock_zone(self.set.icon) }
    }

    /// Distance to the lower edge for what opens above a dock that takes no room.
    fn above(&self) -> i32 {
        if self.set.hide { view::dock_zone(self.set.icon) } else { 0 }
    }

    fn save_settings(&self) {
        if let Err(e) = self.set.save() {
            eprintln!("Dock ayarı kaydedilemedi: {e:#}");
        }
    }

    /// Lets unused docks go in a moment.
    fn hide_later(&mut self) {
        if !self.set.hide {
            return;
        }
        let timer = Timer::from_duration(Duration::from_millis(700));
        let done = self.loop_handle.insert_source(timer, |_, (), shell| {
            let busy = shell.menu_panel.is_some() || !shell.set.hide;
            for d in shell.docks.iter_mut().filter(|d| d.out && !d.used && !busy) {
                d.out = false;
                d.panel.stale = true;
            }
            TimeoutAction::Drop
        });
        if let Err(e) = done {
            eprintln!("Dock gizlenemedi: {e}");
        }
    }

    fn set_badge(&mut self, from: String, app: String, badge: Badge) {
        // Any program of the session can say this, as often as it likes.
        const MOST: usize = 64;
        let app = apps::of_window(&self.apps, &app).map_or(app, |a| a.id.clone());
        self.reporters.retain(|(_, a)| *a != app);
        if badge == Badge::default() {
            if self.badges.remove(&app).is_none() {
                return;
            }
        } else if self.badges.get(&app) == Some(&badge) {
            self.reporters.push((from, app));
            return;
        } else if self.badges.len() < MOST || self.badges.contains_key(&app) {
            self.badges.insert(app.clone(), badge);
            self.reporters.push((from, app));
        }
        self.windows_changed();
    }

    /// A program that ends has nothing to report any more.
    fn forget_badges(&mut self, from: &str) {
        let before = self.badges.len();
        for (_, app) in self.reporters.extract_if(.., |(f, _)| f == from) {
            self.badges.remove(&app);
        }
        if self.badges.len() != before {
            self.windows_changed();
        }
    }

    /// Opens or closes the island as the settings say.
    fn place_island(&mut self) {
        let screen = self.outputs.outputs().find(|o| size_of(&self.outputs, o).is_some());
        let (true, Some(screen)) = (self.set.island, screen) else {
            self.island_panel = None;
            self.feeler = None;
            return;
        };
        self.island.mode = self.set.mode;
        self.tell_time();
        if let Some(p) = &mut self.island_panel {
            p.stale = true;
            return;
        }
        match Panel::new(&self.compositor, &self.layers, &self.shm, &self.qh, Layer::Top, "island", island::SIZE, Some(&screen)) {
            Ok(p) => {
                p.layer.set_anchor(Anchor::TOP);
                // It lies on Plasma's panel instead of below it.
                p.layer.set_exclusive_zone(-1);
                p.layer.commit();
                self.island_panel = Some(p);
            }
            Err(e) => eprintln!("Ada açılamadı: {e:#}"),
        }
        if self.feeler.is_none()
            && let Ok(p) = Panel::new(&self.compositor, &self.layers, &self.shm, &self.qh, Layer::Background, "feeler", (1, 1), Some(&screen))
        {
            p.layer.set_anchor(Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT);
            p.layer.set_size(1, 0);
            p.layer.commit();
            self.feeler = Some(p);
        }
        if !std::mem::replace(&mut self.island_followed, true) {
            bus::follow_island(self.tell.clone());
        }
        self.tick();
    }

    /// Opens or closes the start board as the settings say, as large as the
    /// screen allows.
    fn place_board(&mut self) {
        let screen = self.outputs.outputs().find_map(|o| size_of(&self.outputs, &o).map(|s| (o, s)));
        let (true, Some((screen, size))) = (self.set.home, screen) else {
            self.board_panel = None;
            return;
        };
        self.board.new = !toured().exists();
        self.board.update = self.update_waiting;
        // Plasma's panel, and the dock also where it hides.
        let taken = 40 + if self.set.shown { view::dock_zone(self.set.icon) as u32 } else { 0 };
        let Some(size) = self.board.build(&self.apps, (size.0, size.1.saturating_sub(taken))) else {
            self.board_panel = None;
            return;
        };
        self.tell_time();
        if let Some(p) = &mut self.board_panel {
            p.resize(size);
            p.layer.commit();
            return;
        }
        // Behind every window, before the wallpaper, and in the middle of what
        // panel and dock leave.
        match Panel::new(&self.compositor, &self.layers, &self.shm, &self.qh, Layer::Bottom, "board", size, Some(&screen)) {
            Ok(p) => {
                p.layer.commit();
                self.board_panel = Some(p);
            }
            Err(e) => eprintln!("Pano açılamadı: {e:#}"),
        }
        self.tick();
    }

    fn press_board(&mut self, at: (f64, f64)) {
        match self.board.hit(at) {
            Some(board::Hit::Start(id)) => self.start_id(id),
            Some(board::Hit::Search) => self.toggle_launcher(None),
            Some(board::Hit::Tour) => {
                self.start_id("org.foxai.Welcome");
                self.tour_done();
            }
            Some(board::Hit::NoTour) => self.tour_done(),
            Some(board::Hit::Hide) => {
                self.set.home = false;
                self.save_settings();
                self.place_board();
                std::thread::spawn(|| {
                    if let Err(e) = mode::say("org.foxai.Style", "Pano gizlendi. FoxAI Style'dan geri açılır.") {
                        eprintln!("Bildirim gösterilemedi: {e}");
                    }
                });
            }
            None => {}
        }
    }

    fn tour_done(&mut self) {
        if let Err(e) = foxai_update_core::state::write_atomic(&toured(), b"1\n") {
            eprintln!("{}: {e:#}", toured().display());
        }
        self.board.new = false;
        self.place_board();
    }

    /// Once a minute, as long as the shell runs.
    fn tick(&mut self) {
        if std::mem::replace(&mut self.ticking, true) {
            return;
        }
        let timer = Timer::from_duration(next_minute());
        let _ = self.loop_handle.insert_source(timer, |_, (), shell| {
            shell.tell_time();
            // Programs come and go, also without the launcher being opened.
            let changed = fs::metadata(PROGRAMS).and_then(|m| m.modified()).ok();
            if shell.board_panel.is_some() && std::mem::replace(&mut shell.programs_seen, changed) != changed {
                (shell.apps, shell.settings) = apps::read_all(&shell.folders);
                shell.windows_changed();
                shell.place_board();
            }
            TimeoutAction::ToDuration(next_minute())
        });
    }

    /// KWin puts what comes last above the others of its layer, so the island
    /// comes again.
    fn raise_island(&mut self) {
        let timer = Timer::from_duration(Duration::from_millis(800));
        let _ = self.loop_handle.insert_source(timer, |_, (), shell| {
            if shell.island_panel.take().is_some() {
                shell.place_island();
            }
            TimeoutAction::Drop
        });
    }

    fn tell_time(&mut self) {
        const DAYS: [&str; 7] = ["Pazartesi", "Salı", "Çarşamba", "Perşembe", "Cuma", "Cumartesi", "Pazar"];
        const MONTHS: [&str; 12] =
            ["Ocak", "Şubat", "Mart", "Nisan", "Mayıs", "Haziran", "Temmuz", "Ağustos", "Eylül", "Ekim", "Kasım", "Aralık"];
        let now = jiff::Zoned::now();
        let day = DAYS[now.weekday().to_monday_zero_offset() as usize];
        let month = MONTHS[now.month() as usize - 1];
        let (clock, date) = (format!("{:02}:{:02}", now.hour(), now.minute()), format!("{} {month} {day}", now.day()));
        let greeting = board::greeting(now.hour());
        if self.board.greeting != greeting || self.board.date != date {
            (self.board.greeting, self.board.date) = (greeting.into(), date.clone());
            if let Some(p) = &mut self.board_panel {
                p.stale = true;
            }
        }
        self.island_change(|i| (i.clock, i.date) = (clock, date));
    }

    fn island_change(&mut self, change: impl FnOnce(&mut Island)) {
        change(&mut self.island);
        if let Some(p) = &mut self.island_panel {
            p.stale = true;
        }
    }

    fn turn_island(&mut self, open: bool) {
        let still = foxai_update_core::kconfig::read("kdeglobals", "KDE", "AnimationDurationFactor").is_some_and(|f| f.trim() == "0");
        if !self.island.turn(open, still, Instant::now()) {
            return;
        }
        self.island_change(|_| {});
        let timer = Timer::from_duration(Duration::from_millis(16));
        let _ = self.loop_handle.insert_source(timer, |_, (), shell| {
            shell.island_change(|_| {});
            if shell.island.moving(Instant::now()) { TimeoutAction::ToDuration(Duration::from_millis(16)) } else { TimeoutAction::Drop }
        });
    }

    fn press_island(&mut self, at: (f64, f64)) {
        let button = match self.island.touch(at) {
            Touch::Open => return self.turn_island(true),
            Touch::Close => return self.turn_island(false),
            Touch::Previous => "Previous",
            Touch::Play => "PlayPause",
            Touch::Next => "Next",
        };
        if let Some(t) = &self.island.track {
            bus::control(t.player.clone(), button);
        }
    }

    fn start_count(&mut self, time: Duration, about: String) {
        if !self.set.island {
            let text = format!("{} sonra haber verilecek", countdown::spoken(time));
            std::thread::spawn(move || {
                if let Err(e) = mode::say("chronometer", &text) {
                    eprintln!("Sayaç gösterilemedi: {e}");
                }
            });
        }
        let count = countdown::Countdown::new(time, about);
        self.count = Some(count.clone());
        // Ends by itself when another countdown took its place.
        let timer = Timer::immediate();
        let done = self.loop_handle.insert_source(timer, move |_, (), shell| {
            if shell.count.as_ref() != Some(&count) {
                return TimeoutAction::Drop;
            }
            let left = count.left(SystemTime::now());
            if left.is_zero() {
                shell.count = None;
                shell.island_change(|i| i.count = None);
                countdown::ring(&count.about);
                return TimeoutAction::Drop;
            }
            let shown = shell.island_panel.is_some();
            shell.island_change(|i| i.count = Some((countdown::clock(left), count.about.clone())));
            // Each second where somebody sees it, and seldom elsewhere. A
            // computer that slept finds out within half a minute.
            let second = Duration::from_millis(u64::from(left.subsec_millis()) + 1);
            TimeoutAction::ToDuration(if shown { second } else { left.min(Duration::from_secs(30)) })
        });
        if let Err(e) = done {
            eprintln!("Sayaç başlatılamadı: {e}");
        }
    }

    fn set_mode(&mut self, mode: Mode) {
        self.set.mode = mode;
        self.save_settings();
        let _ = self.keeper.send((mode, true));
        self.island_change(|i| i.mode = mode);
    }

    /// One dock for each screen that should have one, and none for others.
    fn place_docks(&mut self) {
        let all: Vec<_> = self.outputs.outputs().filter(|o| size_of(&self.outputs, o).is_some()).collect();
        let wanted = if !self.set.shown {
            &[][..]
        } else if self.set.everywhere { &all[..] } else { &all[..all.len().min(1)] };
        self.docks.retain(|d| wanted.contains(&d.output));
        for output in wanted {
            if self.docks.iter().any(|d| d.output == *output) {
                continue;
            }
            match Panel::new(&self.compositor, &self.layers, &self.shm, &self.qh, Layer::Top, "dock", (360, view::dock_height(self.set.icon)), Some(output)) {
                Ok(panel) => {
                    panel.layer.set_anchor(Anchor::BOTTOM);
                    panel.layer.set_exclusive_zone(self.zone());
                    panel.layer.commit();
                    self.docks.push(DockPanel { output: output.clone(), panel, dock: Dock::default(), out: true, used: false });
                    self.hide_later();
                }
                Err(e) => eprintln!("Dock açılamadı: {e:#}"),
            }
        }
        self.windows_changed();
    }
}

/// Written when the short tour was opened or refused.
fn toured() -> PathBuf {
    dock::folder().with_file_name("foxai-welcome")
}

/// Until the clock shows something new.
fn next_minute() -> Duration {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    Duration::from_millis(60_050 - (now.as_millis() % 60_000) as u64)
}

/// None until the screen has told its size.
fn size_of(outputs: &OutputState, output: &wl_output::WlOutput) -> Option<(u32, u32)> {
    let (w, h) = outputs.info(output)?.logical_size?;
    Some((w.try_into().ok()?, h.try_into().ok()?))
}

impl Shell {
    fn save_pins(&self) {
        let text = self.pins.join("\n") + "\n";
        if let Err(e) = foxai_update_core::state::write_atomic(&pins_file(), text.as_bytes()) {
            eprintln!("Dock ayarı kaydedilemedi: {e:#}");
        }
    }

    /// Without a screen KWin takes the one that is being used.
    fn toggle_launcher(&mut self, on: Option<wl_output::WlOutput>) {
        self.search.fetch_add(1, Ordering::Relaxed);
        self.menu_panel = None;
        if self.launcher_panel.take().is_some() {
            return;
        }
        (self.apps, self.settings) = apps::read_all(&self.folders);
        self.windows_changed();
        self.grid = Grid::open(&self.apps);
        // It has to fit on any of them when KWin chooses.
        let sizes = self.outputs.outputs().filter(|o| on.as_ref().is_none_or(|w| w == o)).filter_map(|o| size_of(&self.outputs, &o));
        let size = view::launcher_size(sizes.reduce(|a, b| (a.0.min(b.0), a.1.min(b.1))));
        match Panel::new(&self.compositor, &self.layers, &self.shm, &self.qh, Layer::Overlay, "launcher", size, on.as_ref()) {
            Ok(p) => {
                p.layer.set_anchor(Anchor::BOTTOM);
                p.layer.set_margin(0, 0, 12 + self.above(), 0);
                p.layer.set_keyboard_interactivity(KeyboardInteractivity::OnDemand);
                p.layer.commit();
                self.launcher_panel = Some(p);
            }
            Err(e) => eprintln!("Başlatıcı açılamadı: {e:#}"),
        }
    }

    fn open_menu(&mut self, on: usize, item: usize) {
        self.launcher_panel = None;
        self.menu_panel = None;
        let Some(d) = self.docks.get(on) else { return };
        let Some(menu) = Menu::of(&d.dock, item, &self.windows, &self.apps, &self.fonts, &self.set) else { return };
        let size = menu.size();
        let screen = size_of(&self.outputs, &d.output).map_or(1280, |s| s.0) as f32;
        let middle = (screen - d.dock.width as f32) / 2.0 + d.dock.middle(item);
        let x = (middle - size.0 as f32 / 2.0).clamp(8.0, (screen - size.0 as f32 - 8.0).max(8.0));
        self.menu = menu;
        match Panel::new(&self.compositor, &self.layers, &self.shm, &self.qh, Layer::Overlay, "menu", size, Some(&d.output)) {
            Ok(p) => {
                p.layer.set_anchor(Anchor::BOTTOM | Anchor::LEFT);
                p.layer.set_margin(0, 0, 4 + self.above(), x as i32);
                p.layer.set_keyboard_interactivity(KeyboardInteractivity::OnDemand);
                p.layer.commit();
                self.menu_panel = Some(p);
            }
            Err(e) => eprintln!("Menü açılamadı: {e:#}"),
        }
    }

    /// Starts a program and asks KWin to let its window come to the front.
    fn start(&mut self, app: App) {
        let asks = self.launcher_panel.take().map(|p| p.layer).or_else(|| self.docks.first().map(|d| d.panel.layer.clone()));
        let (Some(activation), Some(seat)) = (&self.activation, &self.seat) else {
            launch::start(&app, None);
            return;
        };
        activation.request_token(
            &self.qh,
            RequestData {
                app_id: Some(app.id.clone()),
                seat_and_serial: Some((seat.clone(), self.serial)),
                surface: asks.map(|l| l.wl_surface().clone()),
                udata: (),
            },
        );
        self.starting.push_back(app);
    }

    fn start_id(&mut self, id: &str) {
        if let Some(app) = self.apps.iter().find(|a| a.id == id).cloned() {
            self.start(app);
        }
    }

    fn press_dock(&mut self, on: usize, item: usize, button: u32) {
        const RIGHT: u32 = 0x111;
        const MIDDLE: u32 = 0x112;
        let had_menu = self.menu_panel.take().is_some();
        let Some(d) = self.docks.get(on) else { return };
        match (d.dock.items.get(item).cloned(), button) {
            (Some(Item::Launcher), RIGHT) if !had_menu => self.open_menu(on, item),
            (Some(Item::Launcher), _) => {
                let output = d.output.clone();
                self.toggle_launcher(Some(output));
            }
            (Some(Item::Update), _) => self.start_id("org.foxai.Hello"),
            (Some(Item::App { .. }), RIGHT) if !had_menu => self.open_menu(on, item),
            (Some(Item::App { id, .. }), MIDDLE) => self.start_id(&id),
            (Some(Item::App { id, windows, .. }), button) if button != RIGHT => {
                self.launcher_panel = None;
                let mine: Vec<&windows::Window> = windows.iter().filter_map(|w| self.windows.get(*w)).collect();
                match (mine.iter().position(|w| w.active()), mine.len()) {
                    (_, 0) => self.start_id(&id),
                    (Some(_), 1) => mine[0].minimize(),
                    // Goes round through the windows of one program.
                    (Some(at), n) => mine[(at + 1) % n].activate(),
                    (None, n) => mine[n - 1].activate(),
                }
            }
            _ => {}
        }
    }

    fn choose(&mut self, choice: Choice) {
        self.menu_panel = None;
        self.hide_later();
        match choice {
            Choice::Window(i) => {
                if let Some(w) = self.menu.windows.get(i).and_then(|id| self.windows.iter().find(|w| &w.handle == id)) {
                    w.activate();
                }
            }
            Choice::New => self.start_id(&self.menu.app.clone()),
            Choice::Pin => {
                let id = self.menu.app.clone();
                if self.pins.contains(&id) {
                    self.pins.retain(|p| *p != id);
                } else {
                    self.pins.push(id);
                }
                self.save_pins();
                self.windows_changed();
            }
            Choice::Screens => {
                self.set.everywhere = !self.set.everywhere;
                self.save_settings();
                self.place_docks();
            }
            Choice::Hide => {
                self.set.hide = !self.set.hide;
                self.save_settings();
                self.settings_changed();
            }
            Choice::Style => self.start_id(view::STYLE),
            Choice::Action(i) => {
                let app = self.apps.iter().find(|a| a.id == self.menu.app);
                if let Some(mut app) = app.cloned()
                    && let Some((_, command)) = app.actions.get(i)
                {
                    app.command = command.clone();
                    self.start(app);
                }
            }
            Choice::Close => {
                for w in self.windows.iter().filter(|w| self.menu.windows.contains(&w.handle)) {
                    w.handle.close();
                }
            }
        }
    }

    fn press_launcher(&mut self, at: (f64, f64)) {
        let size = self.launcher_panel.as_ref().map_or((0, 0), |p| p.size);
        if let Some(hit) = self.grid.hit(at, size) {
            self.follow(hit);
        }
    }

    fn follow(&mut self, hit: view::Hit) {
        match hit {
            view::Hit::App(i) => {
                if let Some(app) = self.apps.get(i).cloned() {
                    self.start(app);
                }
            }
            view::Hit::Answer(i) => match self.grid.answer(i).map(|a| a.act.clone()) {
                Some(answers::Act::Copy(text)) => {
                    self.launcher_panel = None;
                    bus::copy(text);
                }
                Some(answers::Act::Start(app)) => self.start(app),
                Some(answers::Act::Mode(mode)) => {
                    self.launcher_panel = None;
                    self.set_mode(mode);
                }
                Some(answers::Act::Count(time, about)) => {
                    self.launcher_panel = None;
                    self.start_count(time, about);
                }
                Some(answers::Act::StopCount) => {
                    self.launcher_panel = None;
                    self.count = None;
                    self.island_change(|i| i.count = None);
                }
                None => {}
            },
            view::Hit::Leave(how) => {
                self.launcher_panel = None;
                bus::leave(how);
            }
        }
    }

    /// The text of the search changed.
    fn search(&mut self) {
        let Some(size) = self.launcher_panel.as_ref().map(|p| p.size) else { return };
        let left = self.count.as_ref().map(|c| c.left(SystemTime::now()));
        self.grid.filter(&self.apps, answers::at_once(&self.grid.text, &self.settings, left), size);
        let mine = self.search.fetch_add(1, Ordering::Relaxed) + 1;
        let (current, text, tell) = (self.search.clone(), self.grid.text.clone(), self.tell.clone());
        let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else { return };
        if text.trim().chars().count() >= 3 {
            std::thread::spawn(move || {
                let _ = tell.send(bus::Call::Files(mine, answers::files(&home, &text, 4, &current, mine)));
            });
        }
    }

    fn files_found(&mut self, search: u64, paths: &[PathBuf]) {
        let Some(p) = self.launcher_panel.as_mut().filter(|_| search == self.search.load(Ordering::Relaxed)) else { return };
        let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
        self.grid.add_files(paths.iter().map(|f| answers::of_file(f, &home)).collect(), p.size);
        p.stale = true;
    }

    fn key(&mut self, event: &KeyEvent) {
        if event.keysym == Keysym::Escape {
            self.launcher_panel = None;
            self.menu_panel = None;
            self.hide_later();
            return;
        }
        if let Some(panel) = &mut self.menu_panel {
            panel.stale = true;
            match event.keysym {
                Keysym::Up => self.menu.step(-1),
                Keysym::Down | Keysym::Tab => self.menu.step(1),
                Keysym::Return | Keysym::KP_Enter | Keysym::space => {
                    if let Some(c) = self.menu.chosen() {
                        self.choose(c);
                    }
                }
                _ => {}
            }
            return;
        }
        let Some(panel) = &mut self.launcher_panel else { return };
        panel.stale = true;
        let size = panel.size;
        let rows = self.grid.rows(size) as i32;
        match event.keysym {
            Keysym::Left => self.grid.step(-1, 0, size),
            Keysym::Right | Keysym::Tab => self.grid.step(1, 0, size),
            Keysym::Up => self.grid.step(0, -1, size),
            Keysym::Down => self.grid.step(0, 1, size),
            Keysym::Page_Up => self.grid.step(0, -rows, size),
            Keysym::Page_Down => self.grid.step(0, rows, size),
            Keysym::Return | Keysym::KP_Enter => {
                if let Some(hit) = self.grid.chosen() {
                    self.follow(hit);
                }
            }
            Keysym::BackSpace => {
                if self.control {
                    self.grid.text.clear();
                } else {
                    self.grid.text.pop();
                }
                self.search();
            }
            _ if self.control => {}
            _ => {
                let typed = event.utf8.iter().flat_map(|t| t.chars()).filter(|c| !c.is_control());
                let before = self.grid.text.len();
                self.grid.text.extend(typed.take(64_usize.saturating_sub(before)));
                if self.grid.text.len() != before {
                    self.search();
                }
            }
        }
    }

    fn draw_all(&mut self) -> Result<()> {
        let colors = self.colors();
        for d in &mut self.docks {
            let p = &mut d.panel;
            if !p.ready || !p.stale {
                continue;
            }
            let Some(mut c) = Canvas::new(p.size.0, p.size.1, p.scale) else { continue };
            // Clicks beside the bar belong to the window behind it. A hidden
            // dock keeps a strip at the edge, which brings it back.
            let free = if d.out { view::BAR_TOP } else { p.size.1.saturating_sub(3) };
            if d.out {
                d.dock.draw(&mut c, &self.fonts, &mut self.icons, colors);
            }
            let region = Region::new(&self.compositor)?;
            region.add(0, free as i32, p.size.0 as i32, (p.size.1 - free) as i32);
            p.layer.wl_surface().set_input_region(Some(region.wl_region()));
            p.present(&c)?;
        }
        if let Some(p) = &mut self.island_panel
            && p.ready && p.stale
            && let Some(mut c) = Canvas::new(p.size.0, p.size.1, p.scale)
        {
            let now = Instant::now();
            self.island.draw(&mut c, &self.fonts, colors, now);
            let pill = self.island.pill(&self.fonts, now);
            let region = Region::new(&self.compositor)?;
            region.add(pill.x as i32, pill.y as i32, pill.w.ceil() as i32, pill.h.ceil() as i32);
            p.layer.wl_surface().set_input_region(Some(region.wl_region()));
            p.present(&c)?;
        }
        if let Some(p) = &mut self.feeler
            && p.ready && p.stale
            && let Some(c) = Canvas::new(p.size.0, p.size.1, p.scale)
        {
            p.layer.wl_surface().set_input_region(Some(Region::new(&self.compositor)?.wl_region()));
            p.present(&c)?;
        }
        if let Some(p) = &mut self.board_panel
            && p.ready && p.stale
            && let Some(mut c) = Canvas::new(p.size.0, p.size.1, p.scale)
        {
            self.board.draw(&mut c, &self.fonts, &mut self.icons, colors);
            p.present(&c)?;
        }
        if let Some(p) = &mut self.launcher_panel
            && p.ready && p.stale
            && let Some(mut c) = Canvas::new(p.size.0, p.size.1, p.scale)
        {
            self.grid.draw(&mut c, p.size, &self.apps, &self.fonts, &mut self.icons, colors);
            p.present(&c)?;
        }
        if let Some(p) = &mut self.menu_panel
            && p.ready && p.stale
            && let Some(mut c) = Canvas::new(p.size.0, p.size.1, p.scale)
        {
            self.menu.draw(&mut c, &self.fonts, colors);
            p.present(&c)?;
        }
        Ok(())
    }

    fn panel_of(&mut self, surface: &wl_surface::WlSurface) -> Option<&mut Panel> {
        self.docks
            .iter_mut()
            .map(|d| &mut d.panel)
            .chain(self.launcher_panel.as_mut())
            .chain(self.menu_panel.as_mut())
            .chain(self.island_panel.as_mut())
            .chain(self.board_panel.as_mut())
            .chain(self.feeler.as_mut())
            .find(|p| p.layer.wl_surface() == surface)
    }
}

impl LayerShellHandler for Shell {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, layer: &LayerSurface) {
        let is = |p: &Option<Panel>| p.as_ref().is_some_and(|p| p.layer.wl_surface() == layer.wl_surface());
        if is(&self.launcher_panel) {
            self.launcher_panel = None;
        } else if is(&self.menu_panel) {
            self.menu_panel = None;
        } else if is(&self.island_panel) {
            self.island_panel = None;
        } else if is(&self.feeler) {
            self.feeler = None;
        } else if is(&self.board_panel) {
            self.board_panel = None;
        } else {
            // Its screen is gone, or comes back in a moment with another size.
            self.docks.retain(|d| d.panel.layer.wl_surface() != layer.wl_surface());
        }
    }

    fn configure(&mut self, _: &Connection, _: &QueueHandle<Self>, layer: &LayerSurface, new: LayerSurfaceConfigure, _: u32) {
        if self.feeler.as_ref().is_some_and(|p| p.layer.wl_surface() == layer.wl_surface() && p.ready && p.size.1 != new.new_size.1) {
            self.raise_island();
        }
        if let Some(p) = self.panel_of(layer.wl_surface()) {
            let pick = |given: u32, own: u32| if given == 0 { own } else { given };
            p.size = (pick(new.new_size.0, p.size.0), pick(new.new_size.1, p.size.1));
            p.ready = true;
            p.stale = true;
        }
    }
}

impl CompositorHandler for Shell {
    fn scale_factor_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, surface: &wl_surface::WlSurface, factor: i32) {
        if let Some(p) = self.panel_of(surface) {
            p.scale = factor.clamp(1, 4) as u32;
            p.stale = true;
        }
    }
    fn transform_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: wl_output::Transform) {}
    fn frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: u32) {}
    fn surface_enter(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: &wl_output::WlOutput) {}
    fn surface_leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: &wl_output::WlOutput) {}
}

impl OutputHandler for Shell {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.outputs
    }
    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {
        self.place_docks();
        self.place_island();
        self.place_board();
    }
    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {
        self.place_docks();
        self.place_island();
        self.place_board();
    }
    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, gone: wl_output::WlOutput) {
        self.docks.retain(|d| d.output != gone);
        self.place_docks();
    }
}

impl SeatHandler for Shell {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.seats
    }
    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
    fn new_capability(&mut self, _: &Connection, qh: &QueueHandle<Self>, seat: wl_seat::WlSeat, what: Capability) {
        if what == Capability::Keyboard && self.keyboard.is_none() {
            let again = Box::new(|shell: &mut Shell, _: &wl_keyboard::WlKeyboard, event| shell.key(&event));
            match self.seats.get_keyboard_with_repeat(qh, &seat, None, self.loop_handle.clone(), again) {
                Ok(k) => self.keyboard = Some(k),
                Err(e) => eprintln!("Klavye kullanılamıyor: {e}"),
            }
        }
        if what == Capability::Pointer && self.pointer.is_none() {
            match self.seats.get_pointer(qh, &seat) {
                Ok(p) => {
                    let shape = self.cursors.as_ref().map(|c| c.get_shape_device(&p, qh));
                    self.pointer = Some((p, shape));
                }
                Err(e) => eprintln!("Fare kullanılamıyor: {e}"),
            }
        }
        self.seat = Some(seat);
        self.watch_idle();
    }
    fn remove_capability(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat, what: Capability) {
        if what == Capability::Keyboard
            && let Some(k) = self.keyboard.take()
        {
            k.release();
        }
        if what == Capability::Pointer
            && let Some((p, shape)) = self.pointer.take()
        {
            if let Some(s) = shape {
                s.destroy();
            }
            p.release();
        }
    }
    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
}

impl KeyboardHandler for Shell {
    fn enter(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: &wl_surface::WlSurface, serial: u32, _: &[u32], _: &[Keysym]) {
        self.serial = serial;
    }
    fn leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, surface: &wl_surface::WlSurface, _: u32) {
        // The person went on to something else.
        let is = |p: &Option<Panel>| p.as_ref().is_some_and(|p| p.layer.wl_surface() == surface);
        if is(&self.launcher_panel) {
            self.launcher_panel = None;
        }
        if is(&self.menu_panel) {
            self.menu_panel = None;
            self.hide_later();
        }
    }
    fn press_key(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, serial: u32, event: KeyEvent) {
        self.serial = serial;
        self.key(&event);
    }
    fn repeat_key(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: u32, event: KeyEvent) {
        self.key(&event);
    }
    fn release_key(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: u32, _: KeyEvent) {}
    fn update_modifiers(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: u32, m: Modifiers, _: RawModifiers, _: u32) {
        self.control = m.ctrl;
    }
}

impl PointerHandler for Shell {
    fn pointer_frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_pointer::WlPointer, events: &[PointerEvent]) {
        for e in events {
            let on_dock = self.docks.iter().position(|d| &e.surface == d.panel.layer.wl_surface());
            let on_launcher = self.launcher_panel.as_ref().is_some_and(|p| p.layer.wl_surface() == &e.surface);
            let on_menu = self.menu_panel.as_ref().is_some_and(|p| p.layer.wl_surface() == &e.surface);
            let on_island = self.island_panel.as_ref().is_some_and(|p| p.layer.wl_surface() == &e.surface);
            let on_board = self.board_panel.as_ref().is_some_and(|p| p.layer.wl_surface() == &e.surface);
            match e.kind {
                PointerEventKind::Enter { serial } => {
                    if let Some((_, Some(shape))) = &self.pointer {
                        shape.set_shape(serial, Shape::Default);
                    }
                    if let Some(d) = on_dock.and_then(|i| self.docks.get_mut(i)) {
                        d.used = true;
                        d.panel.stale |= !std::mem::replace(&mut d.out, true);
                    }
                }
                PointerEventKind::Leave { .. } => {
                    if on_board && let Some(p) = &mut self.board_panel {
                        p.stale |= self.board.point(None);
                    }
                    if on_island {
                        self.turn_island(false);
                    }
                    if let Some(d) = on_dock.and_then(|i| self.docks.get_mut(i)) {
                        d.panel.stale |= d.dock.point(None);
                        d.used = false;
                        self.hide_later();
                    }
                }
                PointerEventKind::Press { button, serial, .. } => {
                    self.serial = serial;
                    if let Some(on) = on_dock {
                        if let Some(i) = self.docks[on].dock.at(e.position) {
                            self.press_dock(on, i, button);
                        } else {
                            self.menu_panel = None;
                        }
                    } else if on_island {
                        self.press_island(e.position);
                    } else if on_board {
                        const LEFT: u32 = 0x110;
                        if button == LEFT {
                            self.press_board(e.position);
                        }
                    } else if on_launcher {
                        self.press_launcher(e.position);
                    } else if on_menu
                        && let Some(c) = self.menu.hit(e.position)
                    {
                        self.choose(c);
                    }
                    continue;
                }
                PointerEventKind::Axis { vertical, .. } if on_launcher => {
                    if let Some(p) = &mut self.launcher_panel {
                        let steps = if vertical.discrete != 0 { vertical.discrete } else { (vertical.absolute / 15.0).round() as i32 };
                        p.stale |= self.grid.scroll(steps.signum(), p.size);
                    }
                }
                _ => {}
            }
            // A launcher that opens under a resting pointer keeps its first choice.
            let entered = matches!(e.kind, PointerEventKind::Enter { .. });
            if matches!(e.kind, PointerEventKind::Motion { .. }) || (entered && !on_launcher) {
                if let Some(d) = on_dock.and_then(|i| self.docks.get_mut(i)) {
                    d.panel.stale |= d.dock.point(Some(e.position));
                } else if on_board && let Some(p) = &mut self.board_panel {
                    p.stale |= self.board.point(Some(e.position));
                } else if on_launcher && let Some(p) = &mut self.launcher_panel {
                    p.stale |= self.grid.point(e.position, p.size);
                } else if on_menu && let Some(p) = &mut self.menu_panel {
                    p.stale |= self.menu.point(e.position);
                }
            }
        }
    }
}

impl ActivationHandler for Shell {
    type RequestUdata = ();
    fn new_token(&mut self, token: String, _: &RequestData<()>) {
        if let Some(app) = self.starting.pop_front() {
            launch::start(&app, Some(&token));
        }
    }
}

impl ShmHandler for Shell {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
}

impl ProvidesRegistryState for Shell {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry
    }
    registry_handlers![OutputState, SeatState];
}

delegate_registry!(Shell);
delegate_dispatch2!(Shell);
