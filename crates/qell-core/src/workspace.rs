//! The folders of a workspace, and the paths that name files in them.
//!
//! A window shows one folder or several. With one, a workspace-relative
//! path is relative to it, as it always was (`src/main.rs`). With several,
//! it starts with the folder's label, its name made unique
//! (`api/src/main.rs`, `infra/main.tf`), so every file of every folder has
//! one relative path, and the tree, search, git and quick open can all
//! speak of it the same way.

use std::path::{Component, Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Roots {
    /// The folders, the first one opened first.
    folders: Vec<PathBuf>,
    /// Each folder's name, made unique (`api`, `api (2)`).
    labels: Vec<String>,
}

impl Default for Roots {
    fn default() -> Self {
        Self::single(PathBuf::new())
    }
}

/// Why a folder can't be added.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AddError {
    Already,
    /// Inside a folder of the workspace, already shown in it.
    Inside(PathBuf),
    /// Holds a folder of the workspace.
    Holds(PathBuf),
}

impl std::fmt::Display for AddError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AddError::Already => write!(f, "this folder is already in the workspace"),
            AddError::Inside(p) => write!(f, "it is inside {}, already in the workspace", p.display()),
            AddError::Holds(p) => write!(f, "it holds {}, already in the workspace", p.display()),
        }
    }
}

fn name_of(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| p.display().to_string())
}

impl Roots {
    pub fn single(root: PathBuf) -> Self {
        Self::new(vec![root])
    }

    /// The first folder leads; an empty list stands for no folder.
    pub fn new(folders: Vec<PathBuf>) -> Self {
        let mut folders = folders;
        if folders.is_empty() {
            folders.push(PathBuf::new());
        }
        let mut labels: Vec<String> = Vec::with_capacity(folders.len());
        for f in &folders {
            let base = name_of(f);
            let mut label = base.clone();
            let mut n = 2;
            while labels.contains(&label) {
                label = format!("{base} ({n})");
                n += 1;
            }
            labels.push(label);
        }
        Self { folders, labels }
    }

    pub fn folders(&self) -> &[PathBuf] {
        &self.folders
    }

    /// The folder opened first: where terminals and the agent start.
    pub fn primary(&self) -> &Path {
        &self.folders[0]
    }

    /// The folders added after the first.
    pub fn extra(&self) -> &[PathBuf] {
        &self.folders[1..]
    }

    pub fn is_multi(&self) -> bool {
        self.folders.len() > 1
    }

    /// The label of folder `i` in relative paths and in the tree.
    pub fn label(&self, i: usize) -> &str {
        &self.labels[i]
    }

    /// What a relative path of folder `i` starts with: nothing for a
    /// single folder, its label for several.
    pub fn prefix(&self, i: usize) -> PathBuf {
        if self.is_multi() {
            PathBuf::from(&self.labels[i])
        } else {
            PathBuf::new()
        }
    }

    /// Whether `folder` may join: not there yet, and neither inside nor
    /// around one that is (its files would show twice).
    pub fn can_add(&self, folder: &Path) -> Result<(), AddError> {
        for f in &self.folders {
            if f == folder {
                return Err(AddError::Already);
            }
            if folder.starts_with(f) {
                return Err(AddError::Inside(f.clone()));
            }
            if f.starts_with(folder) {
                return Err(AddError::Holds(f.clone()));
            }
        }
        Ok(())
    }

    /// With `folder` added at the end.
    pub fn with(&self, folder: PathBuf) -> Self {
        let mut folders = self.folders.clone();
        folders.push(folder);
        Self::new(folders)
    }

    /// With `folder` gone (never the first one).
    pub fn without(&self, folder: &Path) -> Self {
        let mut folders = self.folders.clone();
        if folders.len() > 1 {
            if let Some(i) = folders.iter().skip(1).position(|f| f == folder) {
                folders.remove(i + 1);
            }
        }
        Self::new(folders)
    }

    /// The folder holding `path`, by index.
    pub fn folder_of(&self, path: &Path) -> Option<usize> {
        self.folders
            .iter()
            .enumerate()
            .filter(|(_, f)| !f.as_os_str().is_empty() && path.starts_with(f))
            .max_by_key(|(_, f)| f.components().count())
            .map(|(i, _)| i)
    }

    /// The workspace-relative path of an absolute one, if it is in a folder.
    pub fn rel(&self, path: &Path) -> Option<PathBuf> {
        let i = self.folder_of(path)?;
        let inner = path.strip_prefix(&self.folders[i]).ok()?;
        // `join("")` would add a trailing slash.
        Some(if inner.as_os_str().is_empty() { self.prefix(i) } else { self.prefix(i).join(inner) })
    }

    /// The absolute path of a workspace-relative one. One that names no
    /// folder is taken in the first.
    pub fn abs(&self, rel: &Path) -> PathBuf {
        if rel.is_absolute() {
            return rel.to_path_buf();
        }
        if self.is_multi() {
            let mut parts = rel.components();
            if let Some(Component::Normal(first)) = parts.next() {
                if let Some(i) = self.labels.iter().position(|l| first == l.as_str()) {
                    return self.folders[i].join(parts.as_path());
                }
            }
        }
        self.folders[0].join(rel)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: &str) -> PathBuf {
        PathBuf::from(s)
    }

    #[test]
    fn one_folder_keeps_plain_relative_paths() {
        let r = Roots::single(p("/w/shop"));
        assert!(!r.is_multi());
        assert_eq!(r.rel(Path::new("/w/shop/api/cart.go")), Some(p("api/cart.go")));
        assert_eq!(r.abs(Path::new("api/cart.go")), p("/w/shop/api/cart.go"));
        assert_eq!(r.rel(Path::new("/elsewhere/x")), None);
    }

    #[test]
    fn several_folders_prefix_their_label() {
        let r = Roots::new(vec![p("/w/shop"), p("/x/infra"), p("/y/shop")]);
        assert_eq!(r.label(2), "shop (2)");
        assert_eq!(r.rel(Path::new("/w/shop/api/cart.go")), Some(p("shop/api/cart.go")));
        assert_eq!(r.rel(Path::new("/x/infra/main.tf")), Some(p("infra/main.tf")));
        assert_eq!(r.rel(Path::new("/y/shop/a")), Some(p("shop (2)/a")));
        assert_eq!(r.abs(Path::new("infra/main.tf")), p("/x/infra/main.tf"));
        assert_eq!(r.abs(Path::new("shop (2)/a")), p("/y/shop/a"));
        assert_eq!(r.abs(Path::new("infra")), p("/x/infra"));
        assert_eq!(r.rel(Path::new("/x/infra")).unwrap().as_os_str(), "infra");
        // Round trip for every folder.
        for f in r.folders() {
            let file = f.join("deep/file.rs");
            assert_eq!(r.abs(&r.rel(&file).unwrap()), file);
        }
    }

    #[test]
    fn adding_and_removing() {
        let r = Roots::single(p("/w/shop"));
        assert_eq!(r.can_add(Path::new("/w/shop")), Err(AddError::Already));
        assert_eq!(r.can_add(Path::new("/w/shop/api")), Err(AddError::Inside(p("/w/shop"))));
        assert_eq!(r.can_add(Path::new("/w")), Err(AddError::Holds(p("/w/shop"))));
        assert_eq!(r.can_add(Path::new("/w/shop2")), Ok(()));
        let r2 = r.with(p("/x/infra"));
        assert_eq!(r2.extra(), &[p("/x/infra")]);
        assert_eq!(r2.without(Path::new("/x/infra")), r);
        // The first folder stays.
        assert_eq!(r2.without(Path::new("/w/shop")), r2);
    }
}
