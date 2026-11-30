//! The Source Control view (Ctrl+Shift+G): per repository, a commit box,
//! staged changes and changes, with stage / unstage buttons.
//!
//! Git commands run on a background thread: commit hooks (pre-commit,
//! linters, signing) can take seconds and must not freeze the editor.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};

use egui::{Color32, CursorIcon, Key, Modifiers, RichText};
use qell_git::{FileStatus, RepoStatus};

use crate::app::QellApp;
use crate::icons;

/// A finished background git command.
pub struct JobResult {
    pub repo: PathBuf,
    pub kind: JobKind,
    pub result: Result<String, String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobKind {
    Stage,
    Unstage,
    Commit,
    Switch,
    CreateBranch,
    DeleteBranch,
    Stash,
    /// Apply, pop or drop a stash.
    Unstash,
}

pub struct ScmState {
    /// Commit message being written, per repository (workspace-relative).
    pub messages: HashMap<PathBuf, String>,
    /// Repositories with a git command running.
    pub busy: HashSet<PathBuf>,
    /// A commit message box has the keyboard: the editor must not type.
    pub typing: bool,
    /// Stashes per repository, read when shown and forgotten when git
    /// status or a stash command changes them.
    pub stashes: HashMap<PathBuf, Result<Vec<qell_git::refs::Stash>, String>>,
    /// Repositories whose stash list is open.
    pub stashes_open: HashSet<PathBuf>,
    tx: Sender<JobResult>,
    rx: Receiver<JobResult>,
    /// Repository whose history the Graph shows (picked by the user).
    pub graph_repo: Option<PathBuf>,
    /// The Graph folded down to its header.
    pub graph_folded: bool,
    /// The Graph's height, once its divider has been dragged.
    pub graph_height: Option<f32>,
    /// Repositories folded down to their header.
    pub folded: HashSet<PathBuf>,
    /// Change lists shown whole: (repository, staged).
    pub show_all: HashSet<(PathBuf, bool)>,
    /// Commits expanded in the graph to list their files.
    expanded: HashSet<String>,
    /// Files changed by each expanded commit, by hash.
    commit_files: HashMap<String, Result<Vec<qell_git::graph::ChangedFile>, String>>,
    graphs: HashMap<PathBuf, GraphState>,
    #[allow(clippy::type_complexity)]
    graph_tx: Sender<(PathBuf, String, Result<Vec<qell_git::graph::Commit>, String>)>,
    #[allow(clippy::type_complexity)]
    graph_rx: Receiver<(PathBuf, String, Result<Vec<qell_git::graph::Commit>, String>)>,
}

impl Default for ScmState {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        let (graph_tx, graph_rx) = mpsc::channel();
        Self {
            messages: HashMap::new(),
            busy: HashSet::new(),
            typing: false,
            stashes: HashMap::new(),
            stashes_open: HashSet::new(),
            tx,
            rx,
            graph_repo: None,
            graph_folded: false,
            graph_height: None,
            folded: HashSet::new(),
            show_all: HashSet::new(),
            expanded: HashSet::new(),
            commit_files: HashMap::new(),
            graphs: HashMap::new(),
            graph_tx,
            graph_rx,
        }
    }
}

impl ScmState {
    pub fn spawn(
        &mut self,
        root: &Path,
        repo: &Path,
        kind: JobKind,
        job: impl FnOnce(&Path) -> Result<String, String> + Send + 'static,
    ) {
        self.busy.insert(repo.to_path_buf());
        let tx = self.tx.clone();
        let (dir, repo) = (root.join(repo), repo.to_path_buf());
        std::thread::spawn(move || {
            let result = job(&dir);
            let _ = tx.send(JobResult { repo, kind, result });
        });
    }

    pub fn poll(&mut self) -> Vec<JobResult> {
        let done: Vec<JobResult> = self.rx.try_iter().collect();
        for r in &done {
            self.busy.remove(&r.repo);
        }
        done
    }
}

thread_local! {
    /// The editor's font size over the default, set each frame: the view's
    /// text and rows follow the editor's size (and its zoom).
    static SCALE: std::cell::Cell<f32> = const { std::cell::Cell::new(1.0) };
}

const DEFAULT_FONT_SIZE: f32 = 14.0;

/// A size of this view, as it would be with the default font size.
fn px(size: f32) -> f32 {
    size * SCALE.get()
}

fn stage(app: &mut QellApp, repo: &Path, paths: Vec<PathBuf>) {
    let root = app.root.clone();
    app.scm.spawn(&root, repo, JobKind::Stage, move |dir| {
        let refs: Vec<&Path> = paths.iter().map(PathBuf::as_path).collect();
        qell_git::stage(dir, &refs).map(|_| String::new())
    });
}

fn unstage(app: &mut QellApp, repo: &Path, paths: Vec<PathBuf>) {
    let root = app.root.clone();
    app.scm.spawn(&root, repo, JobKind::Unstage, move |dir| {
        let refs: Vec<&Path> = paths.iter().map(PathBuf::as_path).collect();
        qell_git::unstage(dir, &refs).map(|_| String::new())
    });
}

fn commit(app: &mut QellApp, repo: &Path) {
    let message = app.scm.messages.get(repo).cloned().unwrap_or_default();
    if message.trim().is_empty() {
        return;
    }
    let root = app.root.clone();
    app.scm.spawn(&root, repo, JobKind::Commit, move |dir| qell_git::commit(dir, &message));
}

/// Display name of a repository: its folder, or the workspace's.
fn repo_name(app: &QellApp, rel: &Path) -> String {
    let path = if rel.as_os_str().is_empty() { app.root.as_path() } else { rel };
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.display().to_string())
}

/// Section header ("STAGED CHANGES 2") with one action button on the right.
fn section_header(ui: &mut egui::Ui, title: &str, count: usize, action: (char, &str), dim: Color32, enabled: bool) -> bool {
    let mut clicked = false;
    ui.horizontal(|ui| {
        ui.label(RichText::new(title).size(px(11.0)).strong().color(dim));
        ui.label(RichText::new(count.to_string()).size(px(11.0)).color(dim));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let b = egui::Button::new(RichText::new(action.0.to_string()).font(icons::font(px(13.0))).color(dim)).frame(false);
            clicked = ui.add_enabled(enabled, b).on_hover_text(action.1).on_hover_cursor(CursorIcon::PointingHand).clicked();
        });
    });
    clicked
}

enum RowAction {
    Open,
    Toggle,
}

/// One changed file: icon, name, folder, then the (un)stage button and the
/// status letter on the right.
fn file_row(
    ui: &mut egui::Ui,
    app: &QellApp,
    path: &Path,
    status: FileStatus,
    action: (char, &str),
    enabled: bool,
) -> Option<RowAction> {
    let color = app.palette.git_color(status);
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let dir = path.parent().map(|p| p.display().to_string()).unwrap_or_default();
    let mut out = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let icon = app.config.file_icons.then(|| icons::for_file(path));
        let name_color = if status == FileStatus::Deleted { app.palette.text_dim } else { color };
        let mut job = super::sidebar::icon_label(icon, &name, name_color, app.font_size);
        if status == FileStatus::Deleted {
            // Struck through, like VS Code.
            if let Some(s) = job.sections.last_mut() {
                s.format.strikethrough = egui::Stroke::new(1.0_f32, app.palette.text_dim);
            }
        }
        if !dir.is_empty() {
            job.append(
                &dir,
                6.0,
                egui::TextFormat {
                    font_id: egui::FontId::proportional(px(11.0)),
                    color: app.palette.text_dim,
                    ..Default::default()
                },
            );
        }
        let row = ui.add(egui::Label::new(job).sense(egui::Sense::click()).truncate());
        let row = row.on_hover_text(path.display().to_string()).on_hover_cursor(CursorIcon::PointingHand);
        if row.clicked() {
            out = Some(RowAction::Open);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add_space(4.0);
            ui.label(RichText::new(status.badge()).size(px(12.0)).color(color));
            let b =
                egui::Button::new(RichText::new(action.0.to_string()).font(icons::font(px(13.0))).color(app.palette.text_dim))
                    .frame(false);
            if ui.add_enabled(enabled, b).on_hover_text(action.1).on_hover_cursor(CursorIcon::PointingHand).clicked() {
                out = Some(RowAction::Toggle);
            }
        });
    });
    out
}

pub fn show_contents(app: &mut QellApp, ui: &mut egui::Ui) {
    SCALE.set(app.font_size / DEFAULT_FONT_SIZE);
    let dim = app.palette.text_dim;
    app.scm.typing = false;
    app.scm.poll_graphs();

    ui.horizontal(|ui| {
        ui.label(RichText::new("SOURCE CONTROL").size(px(11.0)).color(dim));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let b =
                egui::Button::new(RichText::new(icons::REFRESH.to_string()).font(icons::font(px(13.0))).color(dim)).frame(false);
            if ui.add(b).on_hover_text("Refresh").on_hover_cursor(CursorIcon::PointingHand).clicked() {
                app.git.refresh();
                app.scm.graphs.clear();
            }
        });
    });
    ui.add_space(4.0);

    let Some(ws) = app.git_status.clone() else {
        ui.add_space(8.0);
        ui.label(RichText::new("No git repository in this folder.").color(dim));
        return;
    };
    // With many repositories, list those with changes, plus the one of the
    // file being edited.
    let active = app.active_repo().map(|(root, _)| root.to_path_buf());
    let repos: Vec<&(PathBuf, RepoStatus)> = ws
        .repos
        .iter()
        .filter(|(root, st)| ws.repos.len() == 1 || !st.changes.is_empty() || Some(root) == active.as_ref())
        .collect();

    // Changes above, the Graph below in a pane of its own, with a divider
    // to drag between them; folded, the Graph is just its header.
    let total = ui.available_height();
    let header = px(24.0);
    let graph_h = if app.scm.graph_folded {
        header
    } else {
        let max = (total - px(140.0)).max(header + px(60.0));
        app.scm.graph_height.unwrap_or(total * 0.45).clamp((header + px(60.0)).min(max), max)
    };
    let changes_h = (total - graph_h - DIVIDER).max(0.0);
    let width = ui.available_width();
    ui.allocate_ui(egui::vec2(width, changes_h), |ui| {
        ui.set_min_height(changes_h);
        egui::ScrollArea::vertical().id_salt("scm-changes").auto_shrink([false, false]).max_height(changes_h).show(ui, |ui| {
            if repos.is_empty() {
                ui.label(RichText::new(format!("No changes in {} repositories.", ws.repos.len())).color(dim));
            }
            for (rel, st) in repos {
                show_repo(app, ui, rel, st);
                ui.add_space(10.0);
            }
        });
    });
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, DIVIDER), egui::Sense::drag());
    let line = if resp.hovered() || resp.dragged() { app.palette.accent } else { app.palette.border };
    ui.painter().hline(rect.x_range(), rect.center().y, egui::Stroke::new(1.0_f32, line));
    if !app.scm.graph_folded {
        let resp = resp.on_hover_cursor(CursorIcon::ResizeVertical);
        if resp.dragged() {
            app.scm.graph_height = Some(graph_h - resp.drag_delta().y);
        }
    }
    ui.allocate_ui(egui::vec2(width, graph_h), |ui| show_graph(app, ui, &ws.repos));
}

/// The divider between the changes and the Graph.
const DIVIDER: f32 = 7.0;

/// Longer change lists show this many files, and a line for the rest.
const SHORT_LIST: usize = 8;

fn show_repo(app: &mut QellApp, ui: &mut egui::Ui, rel: &Path, st: &RepoStatus) {
    let dim = app.palette.text_dim;
    let busy = app.scm.busy.contains(rel);
    let branch = st.branch.clone().unwrap_or_else(|| "detached".into());

    let folded = app.scm.folded.contains(rel);
    let mut fold = false;
    ui.horizontal(|ui| {
        let chevron = if folded { "▸" } else { "▾" };
        let t = ui
            .add(egui::Label::new(RichText::new(chevron).size(px(12.0)).color(dim)).sense(egui::Sense::click()))
            .on_hover_text(if folded { "Show the changes" } else { "Fold this repository" })
            .on_hover_cursor(CursorIcon::PointingHand);
        fold |= t.clicked();
        ui.label(RichText::new(icons::SOURCE_CONTROL.to_string()).font(icons::font(px(13.0))).color(dim));
        let name = ui
            .add(egui::Label::new(RichText::new(repo_name(app, rel)).size(px(13.0)).strong()).sense(egui::Sense::click()))
            .on_hover_cursor(CursorIcon::PointingHand);
        fold |= name.clicked();
        let b = ui
            .add(egui::Label::new(RichText::new(format!("{branch} ▾")).size(px(12.0)).color(dim)).sense(egui::Sense::click()))
            .on_hover_text("Switch branch")
            .on_hover_cursor(CursorIcon::PointingHand);
        if b.clicked() {
            app.pick_git_in(rel.to_path_buf(), crate::app::PaletteMode::Branches);
        }
        if busy {
            ui.add(egui::Spinner::new().size(px(12.0)));
        }
        if folded && !st.changes.is_empty() {
            let n = st.changes.len();
            ui.label(RichText::new(format!("{n} change{}", if n == 1 { "" } else { "s" })).size(px(11.0)).color(dim));
        }
    });
    if fold && !app.scm.folded.remove(rel) {
        app.scm.folded.insert(rel.to_path_buf());
    }
    if folded {
        return;
    }

    // Commit box.
    let staged: Vec<(PathBuf, FileStatus)> = st.staged().map(|(p, s)| (p.to_path_buf(), s)).collect();
    let unstaged: Vec<(PathBuf, FileStatus)> = st.unstaged().map(|(p, s)| (p.to_path_buf(), s)).collect();
    let id = egui::Id::new(("qell-commit-message", rel));
    let message = app.scm.messages.entry(rel.to_path_buf()).or_default();
    let resp = egui::TextEdit::multiline(message)
        .id(id)
        .hint_text(format!("Message (Ctrl+Enter to commit on \"{branch}\")"))
        .font(egui::FontId::proportional(px(13.0)))
        .desired_rows(2)
        .desired_width(f32::INFINITY)
        .show(ui)
        .response;
    let mut do_commit = false;
    if resp.has_focus() {
        app.scm.typing = true;
        let ctrl_enter =
            ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Enter) || i.consume_key(Modifiers::CTRL, Key::Enter));
        do_commit |= ctrl_enter;
    }
    let has_message = !app.scm.messages.get(rel).is_none_or(|m| m.trim().is_empty());
    let can_commit = !busy && !staged.is_empty() && has_message;
    let mut label = egui::text::LayoutJob::default();
    // The one filled button: white, with the text cut out of it.
    let white = if can_commit { app.palette.editor_bg } else { dim };
    label.append(
        &icons::CHECK.to_string(),
        0.0,
        egui::TextFormat { font_id: icons::font(px(13.0)), color: white, ..Default::default() },
    );
    label.append(
        "Commit",
        6.0,
        egui::TextFormat { font_id: egui::FontId::proportional(px(13.0)), color: white, ..Default::default() },
    );
    let button = egui::Button::new(label)
        .fill(if can_commit { app.palette.accent } else { app.palette.hover })
        .min_size(egui::vec2(ui.available_width(), px(26.0)));
    let why = if staged.is_empty() {
        "Stage changes first (+)"
    } else if !has_message {
        "Write a commit message"
    } else {
        "Commit staged changes"
    };
    if ui.add_enabled(can_commit, button).on_hover_text(why).on_disabled_hover_text(why).clicked() {
        do_commit = true;
    }
    if do_commit && can_commit {
        commit(app, rel);
    }
    ui.add_space(6.0);

    let mut to_stage = Vec::new();
    let mut to_unstage = Vec::new();
    let mut to_open = None;
    if !staged.is_empty() {
        if section_header(ui, "STAGED CHANGES", staged.len(), (icons::REMOVE, "Unstage all"), dim, !busy) {
            to_unstage.extend(staged.iter().map(|(p, _)| p.clone()));
        }
        for (p, s) in shown(app, rel, true, &staged) {
            match file_row(ui, app, p, *s, (icons::REMOVE, "Unstage"), !busy) {
                Some(RowAction::Toggle) => to_unstage.push(p.clone()),
                Some(RowAction::Open) => to_open = Some((p.clone(), *s)),
                None => {}
            }
        }
        more_line(app, ui, rel, true, staged.len());
        ui.add_space(4.0);
    }
    // An empty "Changes" section only says something when nothing is staged.
    if (!unstaged.is_empty() || staged.is_empty())
        && section_header(ui, "CHANGES", unstaged.len(), (icons::ADD, "Stage all"), dim, !busy && !unstaged.is_empty())
    {
        to_stage.extend(unstaged.iter().map(|(p, _)| p.clone()));
    }
    for (p, s) in shown(app, rel, false, &unstaged) {
        match file_row(ui, app, p, *s, (icons::ADD, "Stage"), !busy) {
            Some(RowAction::Toggle) => to_stage.push(p.clone()),
            Some(RowAction::Open) => to_open = Some((p.clone(), *s)),
            None => {}
        }
    }
    more_line(app, ui, rel, false, unstaged.len());
    if unstaged.is_empty() && staged.is_empty() {
        ui.label(RichText::new("No changes.").size(px(12.0)).color(dim));
    }
    show_stashes(app, ui, rel, busy, !(staged.is_empty() && unstaged.is_empty()));

    if !to_stage.is_empty() {
        stage(app, rel, to_stage);
    }
    if !to_unstage.is_empty() {
        unstage(app, rel, to_unstage);
    }
    if let Some((p, s)) = to_open {
        if s == FileStatus::Deleted {
            app.notify(format!("{} was deleted", p.display()));
        } else {
            app.open_file(app.root.join(rel).join(p));
        }
    }
}

/// The files of a change list to show: all of them, or the first few of
/// a long one until "more" is clicked.
fn shown<'a>(app: &QellApp, rel: &Path, staged: bool, list: &'a [(PathBuf, FileStatus)]) -> &'a [(PathBuf, FileStatus)] {
    if list.len() <= SHORT_LIST + 1 || app.scm.show_all.contains(&(rel.to_path_buf(), staged)) {
        list
    } else {
        &list[..SHORT_LIST]
    }
}

/// Under a long change list: "… 25 more", or "Show fewer" once open.
fn more_line(app: &mut QellApp, ui: &mut egui::Ui, rel: &Path, staged: bool, len: usize) {
    if len <= SHORT_LIST + 1 {
        return;
    }
    let key = (rel.to_path_buf(), staged);
    let open = app.scm.show_all.contains(&key);
    let text = if open { "Show fewer".to_string() } else { format!("… {} more", len - SHORT_LIST) };
    let r = ui
        .add(egui::Label::new(RichText::new(text).size(px(12.0)).color(app.palette.text_dim)).sense(egui::Sense::click()))
        .on_hover_cursor(CursorIcon::PointingHand);
    if r.clicked() && !app.scm.show_all.remove(&key) {
        app.scm.show_all.insert(key);
    }
}

/// The repository's stashes, folded by default: apply, pop or drop each;
/// the header's button stashes the current changes.
fn show_stashes(app: &mut QellApp, ui: &mut egui::Ui, rel: &Path, busy: bool, has_changes: bool) {
    use crate::app::StashAction;
    let dim = app.palette.text_dim;
    let dir = app.root.join(rel);
    let list = app.scm.stashes.entry(rel.to_path_buf()).or_insert_with(|| qell_git::refs::stashes(&dir)).clone();
    let stashes = list.unwrap_or_default();
    let open = app.scm.stashes_open.contains(rel);
    ui.add_space(4.0);
    let mut toggle = false;
    let mut stash_now = false;
    ui.horizontal(|ui| {
        let arrow = if open { icons::CHEVRON_DOWN } else { icons::CHEVRON_RIGHT };
        let h = ui.add(
            egui::Label::new(RichText::new(arrow.to_string()).font(icons::font(px(11.0))).color(dim)).sense(egui::Sense::click()),
        );
        let t = ui.add(egui::Label::new(RichText::new("STASHES").size(px(11.0)).strong().color(dim)).sense(egui::Sense::click()));
        ui.label(RichText::new(stashes.len().to_string()).size(px(11.0)).color(dim));
        toggle = h.clicked() || t.on_hover_cursor(CursorIcon::PointingHand).clicked();
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let b = egui::Button::new(RichText::new(icons::ADD.to_string()).font(icons::font(px(13.0))).color(dim)).frame(false);
            stash_now = ui
                .add_enabled(!busy && has_changes, b)
                .on_hover_text("Stash the changes")
                .on_disabled_hover_text("Nothing to stash")
                .on_hover_cursor(CursorIcon::PointingHand)
                .clicked();
        });
    });
    if toggle {
        if open {
            app.scm.stashes_open.remove(rel);
        } else {
            app.scm.stashes_open.insert(rel.to_path_buf());
        }
    }
    if stash_now {
        app.pick_git_in(rel.to_path_buf(), crate::app::PaletteMode::StashMessage { untracked: true });
    }
    if !open {
        return;
    }
    if stashes.is_empty() {
        ui.label(RichText::new("No stashes.").size(px(12.0)).color(dim));
        return;
    }
    let now = std::time::SystemTime::now();
    let mut action = None;
    for s in &stashes {
        ui.horizontal(|ui| {
            ui.add_space(14.0);
            let when = std::time::UNIX_EPOCH + std::time::Duration::from_secs(s.time.max(0) as u64);
            let text = crate::gitops::short_stash(&s.message);
            ui.label(RichText::new(&text).size(px(12.0))).on_hover_text(format!("{}\n{}", s.reference(), s.message));
            ui.label(RichText::new(super::sidebar::ago(when, now)).size(px(11.0)).color(dim));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let small = |t: &str| egui::Button::new(RichText::new(t).size(px(11.0)).color(dim)).frame(false);
                if ui.add_enabled(!busy, small("Drop")).on_hover_text("Delete this stash").clicked() {
                    action = Some((s.clone(), StashAction::Drop));
                }
                if ui.add_enabled(!busy, small("Pop")).on_hover_text("Bring the changes back and remove the stash").clicked() {
                    action = Some((s.clone(), StashAction::Pop));
                }
                if ui.add_enabled(!busy, small("Apply")).on_hover_text("Bring the changes back, keep the stash").clicked() {
                    action = Some((s.clone(), StashAction::Apply));
                }
            });
        });
    }
    if let Some((stash, what)) = action {
        app.stash_button(rel, stash, what);
    }
}

// ---- graph -------------------------------------------------------------

/// A repository's loaded history.
pub struct GraphState {
    /// What the history was loaded for (branch, position, changes); a
    /// different key means it is stale.
    key: String,
    commits: Vec<qell_git::graph::Commit>,
    rows: Vec<qell_git::graph::Row>,
    error: Option<String>,
    loading: bool,
}

/// Graph lanes. Branches have to be told apart, so these keep a hue,
/// taken from the terminal's own quiet sixteen.
const LANE_COLORS: [Color32; 5] = [
    Color32::from_rgb(0xd9, 0xb9, 0x8a),
    Color32::from_rgb(0xe5, 0x6b, 0x5e),
    Color32::from_rgb(0x9d, 0xb8, 0x82),
    Color32::from_rgb(0x86, 0xb9, 0xb1),
    Color32::from_rgb(0xb9, 0x9d, 0xc8),
];
const GRAPH_ROW: f32 = 22.0;
const LANE_W: f32 = 11.0;
const MAX_LANES: usize = 12;
const HISTORY: usize = 300;

fn graph_key(st: &RepoStatus) -> String {
    format!("{:?}/{}/{}/{}", st.branch, st.ahead, st.behind, st.changes.len())
}

fn time_ago(t: i64) -> String {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(t);
    let s = (now - t).max(0);
    let (n, unit) = match s {
        0..60 => return "just now".into(),
        60..3600 => (s / 60, "minute"),
        3600..86_400 => (s / 3600, "hour"),
        86_400..2_592_000 => (s / 86_400, "day"),
        2_592_000..31_536_000 => (s / 2_592_000, "month"),
        _ => (s / 31_536_000, "year"),
    };
    format!("{n} {unit}{} ago", if n == 1 { "" } else { "s" })
}

impl ScmState {
    /// Take finished history loads.
    fn poll_graphs(&mut self) {
        for (repo, key, result) in self.graph_rx.try_iter() {
            let g = self.graphs.entry(repo).or_insert_with(|| GraphState {
                key: String::new(),
                commits: Vec::new(),
                rows: Vec::new(),
                error: None,
                loading: false,
            });
            g.loading = false;
            g.key = key;
            match result {
                Ok(commits) => {
                    g.rows = qell_git::graph::layout(&commits);
                    g.commits = commits;
                    g.error = None;
                }
                Err(e) => {
                    g.commits.clear();
                    g.rows.clear();
                    g.error = Some(e);
                }
            }
        }
    }

    /// Load the history of `repo` in the background if it is missing or stale.
    fn ensure_graph(&mut self, root: &Path, repo: &Path, key: String, ctx: &egui::Context) {
        let g = self.graphs.get(repo);
        if g.is_some_and(|g| g.loading || g.key == key) {
            return;
        }
        let entry = self.graphs.entry(repo.to_path_buf()).or_insert_with(|| GraphState {
            key: String::new(),
            commits: Vec::new(),
            rows: Vec::new(),
            error: None,
            loading: false,
        });
        entry.loading = true;
        let (tx, dir, repo, ctx) = (self.graph_tx.clone(), root.join(repo), repo.to_path_buf(), ctx.clone());
        std::thread::spawn(move || {
            let result = qell_git::graph::log(&dir, HISTORY);
            let _ = tx.send((repo, key, result));
            ctx.request_repaint();
        });
    }
}

/// Paint one row of the graph: its lines and the commit's dot.
fn paint_graph_row(p: &egui::Painter, rect: egui::Rect, row: &qell_git::graph::Row, merge: bool, head: bool, bg: Color32) {
    use qell_git::graph::Half;
    let x = |lane: usize| rect.left() + 7.0 + lane.min(MAX_LANES) as f32 * LANE_W;
    let (top, mid, bottom) = (rect.top(), rect.center().y, rect.bottom());
    for s in &row.segments {
        let color = LANE_COLORS[s.color % LANE_COLORS.len()];
        let stroke = egui::Stroke::new(1.6_f32, color);
        let (y0, y1) = if s.half == Half::Top { (top, mid) } else { (mid, bottom) };
        let (x0, x1) = (x(s.from), x(s.to));
        if s.from == s.to {
            p.line_segment([egui::pos2(x0, y0), egui::pos2(x1, y1)], stroke);
        } else {
            // A smooth curve between lanes.
            let ym = (y0 + y1) / 2.0;
            let curve = egui::epaint::CubicBezierShape::from_points_stroke(
                [egui::pos2(x0, y0), egui::pos2(x0, ym), egui::pos2(x1, ym), egui::pos2(x1, y1)],
                false,
                Color32::TRANSPARENT,
                stroke,
            );
            p.add(curve);
        }
    }
    let color = LANE_COLORS[row.lane % LANE_COLORS.len()];
    let c = egui::pos2(x(row.lane), mid);
    if head {
        // The checked-out commit: a ring.
        p.circle_filled(c, 5.0, bg);
        p.circle_stroke(c, 4.5, egui::Stroke::new(2.0_f32, color));
    } else if merge {
        p.circle_filled(c, 4.0, bg);
        p.circle_stroke(c, 3.5, egui::Stroke::new(1.6_f32, color));
    } else {
        p.circle_filled(c, 3.8, color);
    }
}

/// Branch / tag badges before a commit's subject.
fn ref_badges(job: &mut egui::text::LayoutJob, refs: &[String], accent: Color32, dim: Color32) {
    for r in refs {
        let (icon, name, color) = if let Some(b) = r.strip_prefix("HEAD -> ") {
            (icons::SOURCE_CONTROL, b, accent)
        } else if let Some(t) = r.strip_prefix("tag: ") {
            ('\u{ea66}', t, dim)
        } else if r == "HEAD" {
            (icons::SOURCE_CONTROL, "HEAD", accent)
        } else if r.contains('/') {
            ('\u{ebaa}', r.as_str(), dim) // remote branch
        } else {
            (icons::SOURCE_CONTROL, r.as_str(), dim)
        };
        job.append(&icon.to_string(), 0.0, egui::TextFormat { font_id: icons::font(px(11.0)), color, ..Default::default() });
        job.append(
            name,
            2.0,
            egui::TextFormat {
                font_id: egui::FontId::proportional(px(11.0)),
                color,
                background: Color32::TRANSPARENT,
                ..Default::default()
            },
        );
        job.append(" ", 0.0, egui::TextFormat { font_id: egui::FontId::proportional(px(11.0)), ..Default::default() });
    }
}

fn show_graph(app: &mut QellApp, ui: &mut egui::Ui, repos: &[(PathBuf, RepoStatus)]) {
    let dim = app.palette.text_dim;
    if repos.is_empty() {
        return;
    }
    // Which repository: the one picked, else the active file's, else the first.
    let picked = app.scm.graph_repo.clone().filter(|r| repos.iter().any(|(p, _)| p == r));
    let repo = picked.or_else(|| app.active_repo().map(|(r, _)| r.to_path_buf())).unwrap_or_else(|| repos[0].0.clone());
    let Some(st) = repos.iter().find(|(p, _)| *p == repo).map(|(_, s)| s) else { return };

    let mut refresh = false;
    ui.horizontal(|ui| {
        let chevron = if app.scm.graph_folded { "▸" } else { "▾" };
        let t = ui
            .add(
                egui::Label::new(RichText::new(format!("{chevron} GRAPH")).size(px(11.0)).strong().color(dim))
                    .sense(egui::Sense::click()),
            )
            .on_hover_text(if app.scm.graph_folded { "Show the history" } else { "Fold the history" })
            .on_hover_cursor(CursorIcon::PointingHand);
        if t.clicked() {
            app.scm.graph_folded = !app.scm.graph_folded;
        }
        if repos.len() > 1 {
            egui::ComboBox::from_id_salt("graph_repo")
                .selected_text(RichText::new(repo_name(app, &repo)).size(px(11.0)))
                .show_ui(ui, |ui| {
                    for (r, _) in repos {
                        let name = repo_name(app, r);
                        if ui.selectable_label(*r == repo, name).clicked() {
                            app.scm.graph_repo = Some(r.clone());
                        }
                    }
                });
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let b =
                egui::Button::new(RichText::new(icons::REFRESH.to_string()).font(icons::font(px(12.0))).color(dim)).frame(false);
            refresh = ui.add(b).on_hover_text("Reload history").on_hover_cursor(CursorIcon::PointingHand).clicked();
        });
    });
    if refresh {
        app.scm.graphs.remove(&repo);
    }
    if app.scm.graph_folded {
        return;
    }
    let root = app.root.clone();
    let ctx = ui.ctx().clone();
    app.scm.ensure_graph(&root, &repo, graph_key(st), &ctx);

    let mut toggle: Option<qell_git::graph::Commit> = None;
    let mut open: Option<(qell_git::graph::Commit, qell_git::graph::ChangedFile)> = None;
    let mut copy: Option<(String, &'static str)> = None;
    egui::ScrollArea::vertical().id_salt("scm-graph").auto_shrink([false, false]).show(ui, |ui| {
        let Some(g) = app.scm.graphs.get(&repo) else { return };
        if let Some(e) = &g.error {
            let msg = if e.contains("does not have any commits") || e.contains("unknown revision") {
                "No commits yet."
            } else {
                e.as_str()
            };
            ui.label(RichText::new(msg).size(px(12.0)).color(dim));
            return;
        }
        if g.commits.is_empty() {
            if g.loading {
                ui.add(egui::Spinner::new().size(px(14.0)));
            }
            return;
        }

        let accent = app.palette.accent;
        let text = app.palette.text;
        let bg = app.palette.panel_bg;
        let hover_bg = app.palette.hover;
        let head_hash =
            g.commits.iter().find(|c| c.refs.iter().any(|r| r == "HEAD" || r.starts_with("HEAD -> "))).map(|c| c.hash.clone());
        let lanes = g.rows.iter().map(|r| r.width).max().unwrap_or(1).min(MAX_LANES + 1);
        let graph_w = 10.0 + lanes as f32 * LANE_W;
        ui.spacing_mut().item_spacing.y = 0.0;
        for (c, row) in g.commits.iter().zip(&g.rows) {
            let expanded = app.scm.expanded.contains(&c.hash);
            let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), px(GRAPH_ROW)), egui::Sense::click());
            if ui.is_rect_visible(rect) {
                let p = ui.painter_at(rect);
                let row_bg = if resp.hovered() || expanded { hover_bg } else { bg };
                if row_bg != bg {
                    p.rect_filled(rect, 0.0, row_bg);
                }
                if expanded {
                    p.rect_stroke(
                        rect.shrink(0.5),
                        2.0,
                        egui::Stroke::new(1.0_f32, accent.gamma_multiply(0.7)),
                        egui::StrokeKind::Inside,
                    );
                }
                let is_head = head_hash.as_deref() == Some(c.hash.as_str());
                paint_graph_row(&p, rect, row, c.parents.len() > 1, is_head, row_bg);

                let mut job = egui::text::LayoutJob::default();
                ref_badges(&mut job, &c.refs, accent, dim);
                job.append(
                    &c.subject,
                    0.0,
                    egui::TextFormat { font_id: egui::FontId::proportional(px(12.5)), color: text, ..Default::default() },
                );
                job.wrap = egui::text::TextWrapping::truncate_at_width(rect.width() - graph_w - 4.0);
                let galley = ui.fonts_mut(|f| f.layout_job(job));
                p.galley(egui::pos2(rect.left() + graph_w, rect.center().y - galley.size().y / 2.0), galley, text);
            }
            let files_note = match app.scm.commit_files.get(&c.hash) {
                Some(Ok(files)) => format!("{} file{} changed", files.len(), if files.len() == 1 { "" } else { "s" }),
                _ => "Click to see the files it changed".to_string(),
            };
            let resp = resp.on_hover_cursor(CursorIcon::PointingHand).on_hover_ui(|ui| {
                ui.label(RichText::new(&c.subject).strong());
                ui.label(RichText::new(format!("{} · {} · {}", c.short_hash(), c.author, time_ago(c.time))).color(dim));
                if !c.refs.is_empty() {
                    ui.label(RichText::new(c.refs.join(", ")).size(px(11.0)).color(dim));
                }
                ui.label(RichText::new(files_note).size(px(11.0)).color(dim));
            });
            resp.context_menu(|ui| {
                if ui.button("Copy Commit Hash").clicked() {
                    copy = Some((c.hash.clone(), "hash"));
                    ui.close();
                }
                if ui.button("Copy Commit Message").clicked() {
                    copy = Some((c.subject.clone(), "message"));
                    ui.close();
                }
            });
            if resp.clicked() {
                toggle = Some(c.clone());
            }

            // The commit's files, under it, with the graph's lines running past.
            if !expanded {
                continue;
            }
            let through: Vec<(usize, usize)> =
                row.segments.iter().filter(|s| s.half == qell_git::graph::Half::Bottom).map(|s| (s.to, s.color)).collect();
            let rows: Vec<Result<&qell_git::graph::ChangedFile, &str>> = match app.scm.commit_files.get(&c.hash) {
                Some(Ok(files)) if files.is_empty() => vec![Err("No file changes.")],
                Some(Ok(files)) => files.iter().map(Ok).collect(),
                Some(Err(e)) => vec![Err(e.as_str())],
                None => vec![Err("Loading…")],
            };
            for item in rows {
                let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), px(GRAPH_ROW)), egui::Sense::click());
                if !ui.is_rect_visible(rect) {
                    continue;
                }
                let p = ui.painter_at(rect);
                if resp.hovered() && item.is_ok() {
                    p.rect_filled(rect, 0.0, hover_bg);
                }
                for (lane, color) in &through {
                    let x = rect.left() + 7.0 + (*lane).min(MAX_LANES) as f32 * LANE_W;
                    let stroke = egui::Stroke::new(1.6_f32, LANE_COLORS[color % LANE_COLORS.len()]);
                    p.line_segment([egui::pos2(x, rect.top()), egui::pos2(x, rect.bottom())], stroke);
                }
                let x0 = rect.left() + graph_w + 8.0;
                match item {
                    Ok(f) => {
                        let color = app.palette.git_color(f.status);
                        let name = f.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                        let dir = f.path.parent().map(|d| d.display().to_string()).unwrap_or_default();
                        let icon = app.config.file_icons.then(|| icons::for_file(&f.path));
                        let name_color = if f.status == FileStatus::Deleted { dim } else { text };
                        let mut job = super::sidebar::icon_label(icon, &name, name_color, app.font_size);
                        if f.status == FileStatus::Deleted {
                            if let Some(s) = job.sections.last_mut() {
                                s.format.strikethrough = egui::Stroke::new(1.0_f32, dim);
                            }
                        }
                        if !dir.is_empty() {
                            job.append(
                                &dir,
                                6.0,
                                egui::TextFormat {
                                    font_id: egui::FontId::proportional(px(11.0)),
                                    color: dim,
                                    ..Default::default()
                                },
                            );
                        }
                        job.wrap = egui::text::TextWrapping::truncate_at_width(rect.right() - x0 - 22.0);
                        let galley = ui.fonts_mut(|fo| fo.layout_job(job));
                        p.galley(egui::pos2(x0, rect.center().y - galley.size().y / 2.0), galley, text);
                        p.text(
                            rect.right_center() - egui::vec2(8.0, 0.0),
                            egui::Align2::RIGHT_CENTER,
                            f.status.badge(),
                            egui::FontId::proportional(px(12.0)),
                            color,
                        );
                        let resp = resp.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(match &f.old_path {
                            Some(old) => format!("{} → {}\nClick to open the changes", old.display(), f.path.display()),
                            None => format!("{}\nClick to open the changes", f.path.display()),
                        });
                        if resp.clicked() {
                            open = Some((c.clone(), f.clone()));
                        }
                    }
                    Err(msg) => {
                        p.text(
                            egui::pos2(x0, rect.center().y),
                            egui::Align2::LEFT_CENTER,
                            msg,
                            egui::FontId::proportional(px(12.0)),
                            dim,
                        );
                    }
                }
            }
        }
    });
    if let Some(c) = toggle {
        if !app.scm.expanded.remove(&c.hash) {
            app.scm.expanded.insert(c.hash.clone());
            if !app.scm.commit_files.contains_key(&c.hash) {
                let files = qell_git::graph::changed_files(&app.root.join(&repo), &c);
                app.scm.commit_files.insert(c.hash.clone(), files);
            }
        }
    }
    if let Some((c, f)) = open {
        app.open_commit_diff(&repo, &c, &f);
    }
    if let Some((value, what)) = copy {
        ui.ctx().copy_text(value);
        app.notify(format!("Copied commit {what}"));
    }
}
