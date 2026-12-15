//! The windows of Qell: one app, several windows (Window: New Window…).
//!
//! Each window is a [`QellApp`] of its own — its folders, tabs, terminals,
//! language servers — drawn in an egui viewport of the same process, so
//! there is one Dock icon, one menu bar, and one session file that all of
//! them write. The first window is eframe's root viewport; the others are
//! immediate viewports drawn with it.
//!
//! Closing the first window while others are open doesn't quit: the next
//! window moves into it (its place and size), and its own window closes.
//! Quit closes them all, each asking about its unsaved files.

use std::path::PathBuf;

use egui::{Context, ViewportBuilder, ViewportCommand, ViewportId};

use crate::app::{QellApp, Shared};
use crate::config::Config;

/// What a window asks of the app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    /// A new window on this folder.
    Open(PathBuf),
    /// Close every window (Quit).
    Quit,
    /// A window answered Cancel to "save before quitting?": Qell stays.
    KeepOpen,
}

struct Window {
    viewport: ViewportId,
    app: QellApp,
    /// The title last sent to the window.
    title: String,
}

pub struct Windows {
    shared: Shared,
    /// `windows[0]` is drawn in the root viewport.
    windows: Vec<Window>,
    next: u64,
    /// Quit was chosen: windows close one by one, the first one last.
    quitting: bool,
    /// The config as last seen: a change made in one window reaches the others.
    config: Config,
    #[cfg(target_os = "macos")]
    menu: Option<crate::native_menu::NativeMenu>,
    /// Windows to open once the first frame has run (the ones open last time).
    reopen: Vec<PathBuf>,
}

/// "shop — Qell", "shop + 2 — Qell".
fn title_of(app: &QellApp) -> String {
    let name = app.root.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| app.root.display().to_string());
    match app.roots.folders().len() {
        1 => format!("{name} — Qell"),
        n => format!("{name} + {} — Qell", n - 1),
    }
}

impl Windows {
    pub fn new(cc: &eframe::CreationContext<'_>, root: PathBuf, file: Option<PathBuf>, restore: bool) -> Self {
        let shared = Shared::load();
        let app = QellApp::new(&cc.egui_ctx, &shared, 0, root, file);
        let reopen = if restore && app.config.restore_session {
            shared.session.borrow().windows().into_iter().skip(1).filter(|p| *p != app.root).collect()
        } else {
            Vec::new()
        };
        let config = app.config.clone();
        Self {
            shared,
            windows: vec![Window { viewport: ViewportId::ROOT, app, title: String::new() }],
            next: 1,
            quitting: false,
            config,
            #[cfg(target_os = "macos")]
            menu: None,
            reopen,
        }
    }

    /// Open a window on `root`, or bring forward the one already on it.
    fn open(&mut self, ctx: &Context, root: PathBuf) {
        let root = std::fs::canonicalize(&root).unwrap_or(root);
        if let Some(w) = self.windows.iter().find(|w| w.app.roots.folders().contains(&root)) {
            ctx.send_viewport_cmd_to(w.viewport, ViewportCommand::Focus);
            return;
        }
        let number = self.next;
        self.next += 1;
        let mut app = QellApp::new(ctx, &self.shared, number, root, None);
        app.native_menu = self.windows[0].app.native_menu;
        let viewport = ViewportId::from_hash_of(("qell-window", number));
        self.windows.push(Window { viewport, app, title: String::new() });
        self.remember();
    }

    /// The session's list of open windows, for the next launch.
    fn remember(&self) {
        if self.quitting {
            return;
        }
        let roots: Vec<PathBuf> = self.windows.iter().map(|w| w.app.root.clone()).collect();
        self.shared.session.borrow_mut().set_windows(roots);
    }

    /// The window that has the keyboard: the menu's actions go there.
    #[cfg(target_os = "macos")]
    fn focused(&self, ctx: &Context) -> usize {
        self.windows.iter().position(|w| ctx.input_for(w.viewport, |i| i.focused)).unwrap_or(0)
    }

    #[cfg(target_os = "macos")]
    fn native_menu(&mut self, ctx: &Context) {
        if self.menu.is_none() {
            match crate::native_menu::NativeMenu::install(ctx) {
                Ok(m) => {
                    self.menu = Some(m);
                    for w in &mut self.windows {
                        w.app.native_menu = true;
                    }
                }
                Err(e) => log::error!("native menu unavailable: {e}"),
            }
        }
        let Some(menu) = &self.menu else { return };
        let actions = menu.poll();
        if !actions.is_empty() {
            let i = self.focused(ctx);
            self.windows[i].app.menu_inbox.extend(actions);
        }
    }

    /// Settings changed in one window: the others take them too.
    fn share_config(&mut self) {
        let Some(changed) = self.windows.iter().map(|w| &w.app.config).find(|c| **c != self.config).cloned() else {
            return;
        };
        for w in &mut self.windows {
            if w.app.config != changed {
                w.app.config = changed.clone();
            }
        }
        self.config = changed;
    }

    fn draw(w: &mut Window, ctx: &Context) {
        w.app.update(ctx);
        let title = title_of(&w.app);
        if title != w.title {
            ctx.send_viewport_cmd(ViewportCommand::Title(title.clone()));
            w.title = title;
        }
    }

    /// The first window closes while others are open: the next one takes
    /// its place (and the place of its window on screen).
    fn promote(&mut self, ctx: &Context) {
        log::info!("window 0 closed: window {} takes its place", self.windows[1].app.window);
        let next = self.windows.remove(1);
        let (outer, inner) = ctx.input_for(next.viewport, |i| (i.viewport().outer_rect, i.viewport().inner_rect));
        let mut old =
            std::mem::replace(&mut self.windows[0], Window { viewport: ViewportId::ROOT, title: String::new(), ..next });
        old.app.exit();
        if let Some(r) = outer {
            ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::OuterPosition(r.min));
        }
        if let Some(r) = inner {
            ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::InnerSize(r.size()));
        }
        self.remember();
    }
}

impl eframe::App for Windows {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        #[cfg(target_os = "macos")]
        self.native_menu(ctx);
        for path in std::mem::take(&mut self.reopen) {
            self.open(ctx, path);
        }

        // The first window, in the root viewport.
        Self::draw(&mut self.windows[0], ctx);
        let root_closing = ctx.input(|i| i.viewport().close_requested());

        // The others, each in its own viewport.
        let mut closed = Vec::new();
        for (i, w) in self.windows.iter_mut().enumerate().skip(1) {
            let builder = ViewportBuilder::default()
                .with_title(if w.title.is_empty() { title_of(&w.app) } else { w.title.clone() })
                .with_app_id("qell")
                .with_inner_size([1100.0, 720.0])
                .with_min_inner_size([640.0, 400.0])
                .with_icon(crate::appicon::data(w.app.config.app_icon));
            let mut closing = false;
            ctx.show_viewport_immediate(w.viewport, builder, |ctx, _| {
                Self::draw(w, ctx);
                // Unsaved files: the window asks first (it cancelled the close).
                closing = ctx.input(|i| i.viewport().close_requested()) && w.app.may_close();
            });
            if closing {
                closed.push(i);
            }
        }
        for i in closed.into_iter().rev() {
            let mut w = self.windows.remove(i);
            w.app.exit();
            self.remember();
        }

        if root_closing && self.windows[0].app.may_close() {
            if self.quitting && self.windows.len() > 1 {
                // The others first: wait for them (they may be asking).
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            } else if self.windows.len() > 1 {
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                self.promote(ctx);
            }
            // Otherwise the last window closes, and Qell with it.
        }

        // What the windows asked for.
        let requests: Vec<Request> = self.windows.iter_mut().flat_map(|w| std::mem::take(&mut w.app.window_requests)).collect();
        for r in requests {
            match r {
                Request::Open(p) => self.open(ctx, p),
                Request::KeepOpen => self.quitting = false,
                Request::Quit => {
                    self.quitting = true;
                    for w in &self.windows {
                        ctx.send_viewport_cmd_to(w.viewport, ViewportCommand::Close);
                    }
                }
            }
        }
        // The others have all closed: the first one may go too.
        if self.quitting && self.windows.len() == 1 && !root_closing {
            ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Close);
        }
        self.share_config();
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.remember();
        for w in &mut self.windows {
            w.app.exit();
        }
    }
}
