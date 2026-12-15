//! What was open last time: the tabs of each workspace, so reopening Qell
//! picks up where you left off.
//!
//! Kept in `~/.config/qell/session.json`, per workspace root, written when
//! the tabs change and when Qell closes.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// One remembered tab.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tab {
    pub path: PathBuf,
    /// Where the cursor was.
    #[serde(default)]
    pub line: usize,
    #[serde(default)]
    pub col: usize,
}

/// One remembered shell: where it was.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shell {
    pub cwd: PathBuf,
}

/// The editor split in two: the tab on the side without focus (an index
/// into the tabs), and where its cursor was when both sides showed the
/// same tab.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Split {
    pub other: usize,
    pub right_focused: bool,
    /// Share of the width the left side takes.
    #[serde(default = "half")]
    pub ratio: f32,
    #[serde(default)]
    pub other_cursor: Option<(usize, usize)>,
}

fn half() -> f32 {
    0.5
}

/// The tabs of one workspace.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Workspace {
    #[serde(default)]
    pub tabs: Vec<Tab>,
    /// Which tab was in front.
    #[serde(default)]
    pub active: usize,
    /// The shells of the terminal panel, each started again in its folder.
    #[serde(default)]
    pub shells: Vec<Shell>,
    /// Which shell was in front.
    #[serde(default)]
    pub active_shell: usize,
    /// Whether the terminal panel was showing.
    #[serde(default)]
    pub panel: bool,
    /// The editor was split.
    #[serde(default)]
    pub split: Option<Split>,
    /// Folders added to the window besides this one (File: Add Folder to
    /// Workspace…).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub folders: Vec<PathBuf>,
}

/// Shells remembered per workspace, at most.
const MAX_SHELLS: usize = 12;

/// Tabs remembered per workspace, at most this many each.
const MAX_TABS: usize = 60;
/// Workspaces remembered; the least recently saved is dropped.
const MAX_ROOTS: usize = 40;

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Store {
    #[serde(default)]
    roots: HashMap<PathBuf, Workspace>,
    /// Roots in the order they were last saved, oldest first.
    #[serde(default)]
    order: Vec<PathBuf>,
    /// The folders of the windows open when Qell last closed, the first
    /// window first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    windows: Vec<PathBuf>,
}

impl Store {
    pub fn path() -> PathBuf {
        crate::config::config_dir().join("session.json")
    }

    pub fn load() -> Self {
        std::fs::read_to_string(Self::path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }

    /// The tabs of a workspace, skipping files that have gone.
    pub fn take(&self, root: &Path) -> Workspace {
        let Some(ws) = self.roots.get(root) else { return Workspace::default() };
        let mut out = Workspace::default();
        for (i, tab) in ws.tabs.iter().enumerate() {
            if tab.path.is_file() {
                if i == ws.active {
                    out.active = out.tabs.len();
                }
                // The split stays when the other side's file is still there.
                if let Some(s) = ws.split.as_ref().filter(|s| s.other == i) {
                    out.split = Some(Split { other: out.tabs.len(), ..s.clone() });
                }
                out.tabs.push(tab.clone());
            }
        }
        // A folder that has gone starts nowhere; the others keep their order.
        for (i, shell) in ws.shells.iter().enumerate() {
            if shell.cwd.is_dir() {
                if i == ws.active_shell {
                    out.active_shell = out.shells.len();
                }
                out.shells.push(shell.clone());
            }
        }
        out.panel = ws.panel && !out.shells.is_empty();
        out.folders = ws.folders.iter().filter(|f| f.is_dir()).cloned().collect();
        out
    }

    /// Remember a workspace's tabs, and write the file.
    pub fn save(&mut self, root: &Path, mut ws: Workspace) {
        ws.tabs.truncate(MAX_TABS);
        ws.shells.truncate(MAX_SHELLS);
        ws.active_shell = ws.active_shell.min(ws.shells.len().saturating_sub(1));
        ws.active = ws.active.min(ws.tabs.len().saturating_sub(1));
        if ws.split.as_ref().is_some_and(|s| s.other >= ws.tabs.len()) {
            ws.split = None;
        }
        self.order.retain(|p| p != root);
        self.order.push(root.to_path_buf());
        self.roots.insert(root.to_path_buf(), ws);
        while self.order.len() > MAX_ROOTS {
            let old = self.order.remove(0);
            self.roots.remove(&old);
        }
        self.write();
    }

    /// Folders opened before, most recent first, that are still there —
    /// never `/` (where a Dock-launched app starts) or the home folder.
    pub fn recent(&self) -> Vec<PathBuf> {
        let home = dirs::home_dir();
        self.order
            .iter()
            .rev()
            .filter(|p| p.parent().is_some() && Some(p.as_path()) != home.as_deref() && p.is_dir())
            .cloned()
            .collect()
    }

    /// The folders of the windows open last time that are still there.
    pub fn windows(&self) -> Vec<PathBuf> {
        self.windows.iter().filter(|p| p.is_dir()).cloned().collect()
    }

    /// Remember which windows are open (written with the next save).
    pub fn set_windows(&mut self, windows: Vec<PathBuf>) {
        if self.windows != windows {
            self.windows = windows;
            self.write();
        }
    }

    /// How many tabs a folder had open last time.
    pub fn tab_count(&self, root: &Path) -> usize {
        self.roots.get(root).map_or(0, |w| w.tabs.len())
    }

    fn write(&self) {
        let path = Self::path();
        let _ = std::fs::create_dir_all(path.parent().unwrap_or(&path));
        match serde_json::to_string(self) {
            Ok(text) => {
                if let Err(e) = std::fs::write(&path, text) {
                    log::warn!("cannot write {}: {e}", path.display());
                }
            }
            Err(e) => log::warn!("cannot encode the session: {e}"),
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn recent_folders_newest_first_and_still_there() {
        let base = std::env::temp_dir().join(format!("qell-recent-{}", std::process::id()));
        let (a, b, gone) = (base.join("a"), base.join("b"), base.join("gone"));
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        let mut store = super::Store::default();
        for root in [&a, &gone, &b, &a] {
            store.order.retain(|p| p != root);
            store.order.push(root.clone());
        }
        store.order.insert(0, std::path::PathBuf::from("/"));
        assert_eq!(store.recent(), [a.clone(), b.clone()]);
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn windows_and_folders_come_back_while_they_exist() {
        let dir = tempfile::tempdir().unwrap();
        let (a, b, gone) = (dir.path().join("a"), dir.path().join("b"), dir.path().join("gone"));
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        let mut store = super::Store { windows: vec![a.clone(), gone.clone(), b.clone()], ..Default::default() };
        assert_eq!(store.windows(), [a.clone(), b.clone()]);
        store.roots.insert(a.clone(), super::Workspace { folders: vec![b.clone(), gone], ..Default::default() });
        assert_eq!(store.take(&a).folders, [b]);
        // Read back from what is written.
        let text = serde_json::to_string(&store).unwrap();
        let back: super::Store = serde_json::from_str(&text).unwrap();
        assert_eq!(back.windows, store.windows);
    }

    #[test]
    fn split_follows_its_tab_or_goes() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("a.go");
        let b = dir.path().join("b.go");
        let gone = dir.path().join("gone.go");
        std::fs::write(&a, "").unwrap();
        std::fs::write(&b, "").unwrap();
        let tab = |p: &std::path::Path| Tab { path: p.to_path_buf(), line: 0, col: 0 };
        let split = |other| Some(Split { other, right_focused: true, ratio: 0.4, other_cursor: Some((3, 1)) });
        let mut store = Store::default();
        store.roots.insert(
            dir.path().to_path_buf(),
            Workspace { tabs: vec![tab(&gone), tab(&a), tab(&b)], active: 1, split: split(2), ..Default::default() },
        );
        let ws = store.take(dir.path());
        assert_eq!(ws.split, split(1), "b moved up when gone.go was dropped");
        store.roots.get_mut(dir.path()).unwrap().split = split(0);
        assert_eq!(store.take(dir.path()).split, None, "its file is gone");
    }

    use super::*;

    fn tab(path: &Path) -> Tab {
        Tab { path: path.to_path_buf(), line: 3, col: 7 }
    }

    #[test]
    fn shells_come_back_where_they_were_unless_the_folder_is_gone() {
        let dir = std::env::temp_dir().join(format!("qell-shells-{}", std::process::id()));
        let (a, b) = (dir.join("a"), dir.join("b"));
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        let mut store = Store::default();
        let shells = [a.clone(), dir.join("gone"), b.clone()].map(|cwd| Shell { cwd }).to_vec();
        store.roots.insert(dir.clone(), Workspace { shells, active_shell: 2, panel: true, ..Default::default() });
        let ws = store.take(&dir);
        assert_eq!(ws.shells, vec![Shell { cwd: a }, Shell { cwd: b }]);
        // The one in front is still the one in front, after the gap closes.
        assert_eq!(ws.active_shell, 1);
        assert!(ws.panel);
        std::fs::remove_dir_all(&dir).unwrap();
        // No shells to show: the panel stays shut.
        let none = store.take(&dir);
        assert!(none.shells.is_empty() && !none.panel);
    }

    #[test]
    fn keeps_tabs_per_workspace_and_skips_missing_files() {
        let dir = tempfile::tempdir().unwrap();
        let (root, other) = (dir.path().join("ws"), dir.path().join("other"));
        std::fs::create_dir_all(&root).unwrap();
        let (a, b) = (root.join("a.rs"), root.join("b.rs"));
        std::fs::write(&a, "").unwrap();
        std::fs::write(&b, "").unwrap();

        let mut s = Store::default();
        s.save(&root, Workspace { tabs: vec![tab(&a), tab(&b)], active: 1, ..Default::default() });
        s.save(&other, Workspace { tabs: vec![tab(&a)], active: 0, ..Default::default() });
        assert_eq!(s.take(&root).tabs.len(), 2);
        assert_eq!(s.take(&root).active, 1);
        assert_eq!(s.take(&other).tabs.len(), 1);
        assert!(s.take(Path::new("/never/seen")).tabs.is_empty());

        // A file deleted since: dropped, and the active tab follows.
        std::fs::remove_file(&a).unwrap();
        let ws = s.take(&root);
        assert_eq!(ws.tabs.len(), 1);
        assert_eq!(ws.tabs[0].path, b);
        assert_eq!((ws.active, ws.tabs[0].line, ws.tabs[0].col), (0, 3, 7));
    }

    #[test]
    fn written_and_read_back() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let a = root.join("a.rs");
        std::fs::write(&a, "").unwrap();
        let mut s = Store::default();
        s.save(root, Workspace { tabs: vec![tab(&a)], active: 0, ..Default::default() });
        let text = serde_json::to_string(&s).unwrap();
        let back: Store = serde_json::from_str(&text).unwrap();
        assert_eq!(back.take(root).tabs, vec![tab(&a)]);
        // A file from an older version, without cursor fields.
        let old: Store =
            serde_json::from_str(&format!(r#"{{"roots":{{"{}":{{"tabs":[{{"path":"{}"}}]}}}}}}"#, root.display(), a.display()))
                .unwrap();
        assert_eq!(old.take(root).tabs[0].line, 0);
    }

    #[test]
    fn forgets_the_oldest_workspaces() {
        let mut s = Store::default();
        for i in 0..MAX_ROOTS + 5 {
            s.roots.insert(PathBuf::from(format!("/ws{i}")), Workspace::default());
            s.order.push(PathBuf::from(format!("/ws{i}")));
        }
        s.save(Path::new("/ws-new"), Workspace::default());
        assert_eq!(s.roots.len(), MAX_ROOTS);
        assert!(s.roots.contains_key(Path::new("/ws-new")));
        assert!(!s.roots.contains_key(Path::new("/ws0")));
    }
}
