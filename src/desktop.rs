//! Native desktop entry. There is no HTTP listener in this mode.
use crate::{
    app::{App, Command, Snapshot},
    instance::Instance,
    preview::{Exchange, Invite, Mode, Peer},
    router::{Device, Follow, LOCAL, SIDES},
};
use anyhow::{Context as _, Result};
use eframe::egui::*;
use serde::{Deserialize, Serialize};
use std::{
    cell::{Cell, OnceCell},
    path::{Path, PathBuf},
    rc::Rc,
    sync::{Arc, mpsc},
    time::Duration,
};

mod board;
mod chrome;
mod controls;
mod dialogs;
mod paint;
#[cfg(target_os = "macos")]
mod permissions;
#[cfg(feature = "ui-preview")]
mod preview;
mod settings;
#[cfg(windows)]
pub mod setup;
mod sharing;
mod shell;
#[cfg(test)]
mod tests;
mod updates;
mod views;
mod welcome;
#[cfg(windows)]
mod windows_loop;
use paint::*;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum CloseChoice {
    #[default]
    Ask,
    Background,
    Quit,
}
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(default)]
struct Preferences {
    close: CloseChoice,
    dark: bool,
    guide_done: bool,
    auto_check: bool,
    last_check: u64,
}

// Serde uses this only for missing fields. Older profiles explicitly storing
// false stay off, including profiles written before the default changed.
impl Default for Preferences {
    fn default() -> Self {
        Self {
            close: CloseChoice::default(),
            dark: false,
            guide_done: false,
            auto_check: true,
            last_check: 0,
        }
    }
}

impl Preferences {
    fn read(path: &Path) -> Self {
        match std::fs::read(path) {
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Self::default(),
            Ok(bytes) => {
                if let Ok(prefs) = serde_json::from_slice(&bytes) {
                    return prefs;
                }
            }
            Err(_) => {}
        }
        // An unreadable file may contain an opt-out. Do not initiate a
        // request or overwrite it with an automatic check timestamp.
        Self {
            auto_check: false,
            ..Self::default()
        }
    }
    fn write(&self, path: &Path) -> Result<()> {
        let mut tmp =
            tempfile::NamedTempFile::new_in(path.parent().context(tr!(missing_settings))?)?;
        serde_json::to_writer(tmp.as_file_mut(), self)?;
        tmp.as_file().sync_all()?;
        tmp.persist(path)?;
        Ok(())
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
enum SettingsPage {
    General,
    Devices,
    Network,
    Updates,
}
#[derive(Clone, Debug, PartialEq)]
enum Panel {
    Main,
    Welcome,
    Views,
    Sharing,
    Peer(u64),
    Grant(u64, Mode),
    Reply(u64, Invite),
    #[cfg(target_os = "macos")]
    Permission(u64, Mode),
    Settings,
    Guide,
    Close,
    Add,
    Join,
    Host,
    Waiting,
    Pair(String),
    Device(String),
    Target(&'static str),
    Forget(String),
    ForgetHost(String),
}
impl Panel {
    fn confirmation(&self) -> bool {
        #[cfg(target_os = "macos")]
        if matches!(self, Self::Permission(..)) {
            return true;
        }
        matches!(self, Self::Grant(..) | Self::Reply(..))
    }
}
struct Window {
    app: Arc<App>,
    prefs: Preferences,
    path: PathBuf,
    panel: Panel,
    previous: Panel,
    remember: bool,
    name: String,
    address: String,
    network_options: bool,
    settings_page: SettingsPage,
    updater: crate::update::Updater,
    auto_attempted: bool,
    guided: bool,
    guiding_connection: bool,
    receive_only: bool,
    remember_view: bool,
    #[cfg(target_os = "macos")]
    cover: permissions::CoverDialog,
    #[cfg(windows)]
    launch_at_login: Option<bool>,
    requested_views: std::collections::BTreeMap<u64, (Invite, bool)>,
    join_address: String,
    side: String,
    error: String,
    drag: Option<(String, Vec2)>,
    workspace: board::Workspace,
    notice: Option<(String, f64)>,
    ending: bool,
    background: Rc<Cell<bool>>,
    tray_available: bool,
    events: mpsc::Receiver<shell::Event>,
    _shell: Option<shell::Shell>,
    busy: Option<mpsc::Receiver<Result<()>>>,
    wallpaper: [OnceCell<TextureHandle>; 4],
    pictures: std::collections::BTreeMap<String, (Arc<crate::preview::Frame>, TextureHandle, Mode)>,
}

pub fn run(app: Arc<App>, owner: Instance, path: PathBuf, login: bool) -> Result<()> {
    let icon =
        eframe::icon_data::from_png_bytes(include_bytes!("../web/dist-native/omniarrow.png"))
            .map_err(|e| anyhow::anyhow!(e.to_string()))?;
    let size = [1100., 722.];
    #[cfg(feature = "ui-preview")]
    let size = if preview::scene().contains("small") {
        [840., 568.]
    } else if preview::scene().contains("ultrawide") {
        [2752., 1104.]
    } else {
        size
    };
    let viewport = ViewportBuilder::default()
        .with_title("Omni Arrow")
        .with_inner_size(size)
        .with_min_inner_size([840., 568.])
        .with_icon(icon)
        .with_app_id("org.omniarrow.desktop");
    #[cfg(target_os = "macos")]
    let viewport = viewport
        .with_fullsize_content_view(true)
        .with_title_shown(false)
        .with_titlebar_shown(false)
        .with_titlebar_buttons_shown(true);
    #[cfg(not(target_os = "macos"))]
    let viewport = viewport.with_decorations(false);
    let options = eframe::NativeOptions {
        viewport,
        centered: true,
        ..Default::default()
    };
    let handle = app.clone();
    let background = Rc::new(Cell::new(false));
    let hidden = background.clone();
    let create: eframe::AppCreator<'_> = Box::new(move |cc| {
        let mut win = Window::new(handle, path, &cc.egui_ctx);
        if let Err(e) = win.app.resume_desktop() {
            win.error = e.to_string();
        }
        win.offer_quick_start();
        win.background = hidden;
        let (tx, rx) = mpsc::channel();
        let shell = shell::Shell::start(cc, owner, tx, win.app.clone());
        win.events = rx;
        win.tray_available = shell.has_tray();
        win._shell = Some(shell);
        if let Some(dir) = win.path.parent() {
            crate::update::desktop_ready(dir);
        }
        if login && win.tray_available && win.panel != Panel::Welcome && win.error.is_empty() {
            win.apply_close(CloseChoice::Background, &cc.egui_ctx);
        }
        Ok(Box::new(win))
    });
    #[cfg(windows)]
    let result = windows_loop::run(options, create, background);
    #[cfg(not(windows))]
    let result = eframe::run_native("Omni Arrow", options, create);
    app.stop();
    result.map_err(|e| anyhow::anyhow!(tr!(window_failed, e)))
}

#[cfg(any(windows, target_os = "macos"))]
pub use shell::alert;

impl Window {
    fn new(app: Arc<App>, path: PathBuf, ctx: &Context) -> Self {
        app.enable_previews();
        let prefs = Preferences::read(&path);
        fonts(ctx);
        skin(ctx, prefs.dark);
        Self {
            app,
            prefs,
            path,
            panel: Panel::Main,
            previous: Panel::Main,
            remember: false,
            name: String::new(),
            address: String::new(),
            network_options: false,
            settings_page: SettingsPage::General,
            updater: Default::default(),
            auto_attempted: false,
            guided: false,
            guiding_connection: false,
            receive_only: false,
            remember_view: false,
            #[cfg(target_os = "macos")]
            cover: Default::default(),
            #[cfg(windows)]
            launch_at_login: setup::login_enabled(),
            requested_views: Default::default(),
            join_address: String::new(),
            side: String::new(),
            error: String::new(),
            drag: None,
            workspace: Default::default(),
            notice: None,
            ending: false,
            background: Rc::default(),
            tray_available: false,
            events: mpsc::channel().1,
            _shell: None,
            busy: None,
            wallpaper: Default::default(),
            pictures: Default::default(),
        }
    }

    fn save(&mut self, prefs: Preferences) -> bool {
        if let Err(e) = prefs.write(&self.path) {
            self.error = tr!(save_window_error, e);
            return false;
        }
        self.prefs = prefs;
        true
    }
    fn command(&mut self, c: Command) -> bool {
        self.error.clear();
        if self.busy.is_some() {
            return false;
        }
        if c.action == "stop" {
            let (tx, rx) = mpsc::channel();
            self.busy = Some(rx);
            let app = self.app.clone();
            std::thread::spawn(move || {
                let _ = tx.send(app.command(c));
            });
        } else if let Err(e) = self.app.command(c) {
            self.error = e.to_string();
            return false;
        }
        true
    }
    fn simple(&mut self, name: &str) -> bool {
        self.command(Command {
            action: name.into(),
            ..Default::default()
        })
    }
    fn toast(&mut self, ctx: &Context, msg: impl Into<String>) {
        self.notice = Some((msg.into(), ctx.input(|i| i.time) + 2.4));
        ctx.request_repaint_after(Duration::from_millis(2450));
    }
    fn navigate(&mut self, panel: Panel, s: &Snapshot) {
        self.network_options = false;
        self.receive_only = matches!(panel, Panel::Peer(session) if
            self.app.previews.all().iter().any(|peer| {
                if peer.session != session { return false; }
                let info = peer.info();
                matches!(info.exchange, Exchange::Active(v) if !v.mutual && info.selected == v.mode)
            })
        );
        self.error.clear();
        self.cancel_canvas_gesture();
        if s.role == "idle" && matches!(panel, Panel::Add | Panel::Host | Panel::Join) {
            self.simple("refresh");
            let updated = self.app.snapshot();
            if !updated.addresses.contains(&self.address) {
                self.address = updated.addresses.first().cloned().unwrap_or_default();
            }
        }
        match &panel {
            Panel::Settings => {
                self.name = s.local.name.clone();
                self.settings_page = SettingsPage::General;
            }
            Panel::Join => self.join_address.clear(),

            Panel::Add if self.side.is_empty() => {
                self.side = preferred_side(s).to_string();
            }
            _ => {}
        }
        self.panel = panel;
    }
    fn background_name(&self) -> &'static str {
        if self.tray_available {
            tr!(background)
        } else {
            tr!(to_taskbar)
        }
    }
    fn close_request(&mut self, ctx: &Context) {
        if self.ending {
            return;
        }
        if self.prefs.close == CloseChoice::Quit {
            #[cfg(target_os = "macos")]
            self.quit(ctx);
            #[cfg(not(target_os = "macos"))]
            {
                self.ending = true;
            }
            return;
        }
        ctx.send_viewport_cmd(ViewportCommand::CancelClose);
        if self.panel != Panel::Close {
            if self.panel.confirmation() {
                self.dismiss()
            }
            self.previous = self.panel.clone();
            self.remember = false;
            self.error.clear();
            self.apply_close(self.prefs.close, ctx);
        }
    }
    fn apply_close(&mut self, choice: CloseChoice, ctx: &Context) {
        if choice != CloseChoice::Ask
            && self.remember
            && !self.save(Preferences {
                close: choice,
                ..self.prefs
            })
        {
            return;
        }
        self.remember = false;
        match choice {
            CloseChoice::Ask => self.panel = Panel::Close,
            CloseChoice::Quit => self.quit(ctx),
            CloseChoice::Background => {
                self.pause_views();
                self.panel = self.previous.clone();
                #[cfg(all(target_os = "macos", not(test)))]
                if self.tray_available
                    && !self
                        ._shell
                        .as_ref()
                        .is_some_and(shell::Shell::enter_background)
                {
                    // Keep a reachable Dock window when the status item is
                    // unavailable or AppKit declines the policy change.
                    ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
                    return;
                }
                self.background.set(self.tray_available);
                ctx.send_viewport_cmd(if self.tray_available {
                    ViewportCommand::Visible(false)
                } else {
                    ViewportCommand::Minimized(true)
                });
            }
        }
    }
    fn quit(&mut self, ctx: &Context) {
        if self.ending {
            return;
        }
        self.ending = true;
        // Keep the WinitView alive through applicationWillTerminate. Destroying
        // the last view first can race AppKit's Touch Bar observer teardown.
        #[cfg(target_os = "macos")]
        {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            #[cfg(not(test))]
            {
                shell::terminate(self.app.clone());
            }
        }
        #[cfg(not(target_os = "macos"))]
        ctx.send_viewport_cmd(ViewportCommand::Close);
    }
    fn tick(&mut self, ctx: &Context) {
        self.update_tick(ctx);
        if matches!(self.updater.state, crate::update::State::Installing) && !self.ending {
            if ctx.input(|i| i.viewport().close_requested()) {
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            }
            return;
        }
        while let Ok(event) = self.events.try_recv() {
            match event {
                shell::Event::Show => {
                    self.background.set(false);
                    ctx.send_viewport_cmd(ViewportCommand::Visible(true));
                    ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
                    ctx.send_viewport_cmd(ViewportCommand::Focus);
                }
                shell::Event::Quit => self.quit(ctx),
            }
        }
        if let Some(rx) = &self.busy {
            match rx.try_recv() {
                Err(mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(Duration::from_millis(70))
                }
                result => {
                    self.busy = None;
                    match result {
                        Ok(Err(e)) => self.error = e.to_string(),
                        Err(_) => self.error = tr!(try_again).into(),
                        _ => {}
                    }
                }
            }
        }
        if ctx.input(|i| i.viewport().close_requested()) && !self.ending {
            self.close_request(ctx);
        }
    }
    fn sync_panel(&mut self, s: &Snapshot) {
        if self.panel == Panel::Close {
            return;
        }
        if let Some(pair) = &s.pair {
            if !matches!(&self.panel,Panel::Pair(code) if code==&pair.code) {
                self.error.clear();
                self.panel = Panel::Pair(pair.code.clone());
            }
        } else if self.panel == Panel::Waiting && s.remaining == 0 {
            if s.role == "host" && s.problem.is_empty() {
                self.error = tr!(invitation_over).into();
            }
            self.panel = Panel::Main;
        } else if matches!(self.panel, Panel::Pair(_)) {
            self.panel = Panel::Main;
        }
    }
    fn draw(&mut self, ctx: &Context, s: &Snapshot) {
        if matches!(self.updater.state, crate::update::State::Installing) {
            let p = Palette::new(self.prefs.dark);
            CentralPanel::default()
                .frame(Frame::NONE.fill(p.surface))
                .show(ctx, |ui| {
                    let at = ui.max_rect().center();
                    self.activity_mark(ui, at - vec2(0., 25.), 14., p);
                    text(
                        ui.painter(),
                        at + vec2(0., 21.),
                        Align2::CENTER_CENTER,
                        tr!(update_progress),
                        16.,
                        true,
                        p.ink,
                    );
                });
            return;
        }
        self.sync_panel(s);
        self.first_connection_hint(ctx, s);
        // Dialogs overlay the board. Only the window's visibility controls
        // preview demand, including when a dialog has keyboard focus.
        let visible = !self.background.get() && ctx.input(|i| i.viewport().minimized != Some(true));
        self.refresh_views(ctx, visible);
        if !visible {
            self.cancel_canvas_gesture();
            return;
        }
        #[cfg(feature = "ui-preview")]
        if preview::scene().contains("covers") {
            self.sample_covers(ctx, s);
        }
        let palette = Palette::new(self.prefs.dark);
        CentralPanel::default()
            .frame(Frame::NONE.fill(palette.bg))
            .show(ctx, |ui| {
                self.main_view(ui, s, palette);
            });
        if self.panel != Panel::Main {
            self.dialog(ctx, s, palette);
        }
        if !self.panel.confirmation() {
            self.end_confirmation()
        }
    }
}
impl eframe::App for Window {
    #[cfg(feature = "ui-preview")]
    fn raw_input_hook(&mut self, ctx: &Context, input: &mut RawInput) {
        let scene = preview::scene();
        if !scene.is_empty() {
            self.auto_attempted = true;
            self.prefs.auto_check = false;
            if scene.contains("movie") {
                input.time = Some(ctx.cumulative_frame_nr() as f64 / 24.);
            }
        }
    }
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        // macOS can finish its main loop without returning to run().
        self.app.stop();
    }
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        self.tick(ctx);
        if self.ending || self.background.get() {
            return;
        }
        #[cfg(target_os = "macos")]
        chrome::macos::align_buttons(ctx, _frame);
        let state = self.app.snapshot();
        #[cfg(feature = "ui-preview")]
        let state = self.preview(ctx, state);
        if state.role != "idle" {
            ctx.request_repaint_after(Duration::from_millis(if state.reconnecting {
                500
            } else if state.ready {
                300
            } else {
                120
            }));
        }
        self.draw(ctx, &state);
        #[cfg(windows)]
        {
            let area = self.workspace.cursor_area.take();
            let active = self.panel == Panel::Main
                && area.is_some_and(|r| {
                    ctx.input(|i| i.pointer.hover_pos().is_some_and(|p| r.contains(p)))
                });
            chrome::canvas_cursor(active.then(|| ctx.output(|o| o.cursor_icon)));
        }
        if self
            .app
            .measure_link
            .load(std::sync::atomic::Ordering::Relaxed)
        {
            let visible =
                self.panel == Panel::Main && ctx.input(|i| i.viewport().minimized != Some(true));
            self.app.record_frame(
                ctx.cumulative_frame_nr(),
                visible.then_some(state.link_effect),
                ctx.style().animation_time > 0.,
                state
                    .traffic
                    .values()
                    .filter(|v| v.sent && v.received)
                    .count(),
            );
        }
        if ctx.input(|i| {
            i.pointer.any_released() || i.events.iter().any(|e| matches!(e, Event::Key { .. }))
        }) {
            ctx.request_repaint();
        }
    }
}
fn preferred_side(s: &Snapshot) -> &'static str {
    ["right", "left", "up", "down"]
        .into_iter()
        .find(|side| {
            !s.positions
                .values()
                .any(|p| p.overlaps(s.positions[LOCAL].step(side)))
        })
        .unwrap_or("right")
}
fn direction(s: &str) -> &'static str {
    match s {
        "left" => tr!(left),
        "right" => tr!(right),
        "up" => tr!(up),
        "down" => tr!(down),
        _ => tr!(local),
    }
}
fn device<'a>(s: &'a Snapshot, id: &str) -> Option<&'a Device> {
    if id == LOCAL {
        Some(&s.local)
    } else {
        s.devices.iter().find(|d| d.id == id)
    }
}
