//! User configuration, read from `~/.config/qell/config.toml`.
//!
//! Every field has a default, so an absent or partial file is fine. The
//! file is written out with the defaults the first time Qell runs so users
//! have something to edit. The Settings screen saves back into the same
//! file with [`Config::save`], editing values in place so the user's own
//! comments and ordering survive.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Qell's icon in the Dock or taskbar (and the window's, where it has one).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AppIcon {
    /// Dark grey, white dots: the icon of the app itself.
    #[default]
    Graphite,
    /// Warm brown, cream dots.
    Ember,
    /// Light, dark dots and a red cursor.
    Paper,
}

impl AppIcon {
    pub const ALL: [AppIcon; 3] = [AppIcon::Graphite, AppIcon::Ember, AppIcon::Paper];

    pub fn label(self) -> &'static str {
        match self {
            AppIcon::Graphite => "Graphite",
            AppIcon::Ember => "Ember",
            AppIcon::Paper => "Paper",
        }
    }
}

/// The order of the file tree, folders always before files.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TreeSort {
    /// Alphabetical, the usual.
    #[default]
    Name,
    /// Last changed first; a folder counts as changed when anything in it
    /// did, as far as the index knows.
    Modified,
    /// Opened most first; a folder counts what was opened inside it.
    Used,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Editor font size in points.
    pub font_size: f32,
    /// Spaces inserted by the Tab key.
    pub tab_size: usize,
    /// Close brackets and quotes as you type them, and wrap a selection
    /// when you type one around it.
    pub auto_close: bool,
    /// Format the file when it is saved, when a formatter is available.
    pub format_on_save: bool,
    /// Ask language servers for completions while typing (not only on Ctrl+Space).
    pub auto_complete: bool,
    /// Vim keys: Normal / Insert / Visual modes and the `:` command line.
    pub vim_mode: bool,
    /// Wrap long lines at the window's width instead of scrolling sideways.
    pub word_wrap: bool,
    /// Show the whole file in miniature on the right of the editor.
    pub minimap: bool,
    /// Colour bracket pairs by nesting depth, unmatched ones in red.
    pub bracket_pair_colors: bool,
    /// Vertical lines at each indentation level, the current block's brighter.
    pub indent_guides: bool,
    /// An Outline section under the file tree, listing what the open file defines.
    pub outline: bool,
    /// Keep the lines opening the blocks scrolled into at the top of the editor.
    pub sticky_scroll: bool,
    /// Show the language server's inlay hints (types, parameter names) in the code.
    pub inlay_hints: bool,
    /// Scale of the whole interface (1.0 = 100%).
    pub ui_scale: f32,
    /// Show file-type icons in the file tree and tabs.
    pub file_icons: bool,
    /// Qell's icon in the Dock or taskbar: graphite, ember or paper.
    pub app_icon: AppIcon,
    /// Colour the file tree and tabs by git status.
    pub git_status: bool,
    /// Folder levels searched for git repositories below the workspace
    /// (for a folder holding several repos). 0: only the workspace's own.
    pub git_scan_depth: usize,
    /// Reopen the files that were open when Qell last closed.
    pub restore_session: bool,
    /// Shortcuts at the top of the file tree: how many to show (0: none).
    pub shortcuts: usize,
    /// Order them by last opened rather than by how often they are used.
    pub shortcuts_recent: bool,
    /// How each folder of the file tree is ordered.
    pub tree_sort: TreeSort,
    /// Show only what git sees as changed in the file tree.
    pub tree_changed: bool,
    /// Show each repository's current branch beside its folder.
    pub tree_branches: bool,
    /// Write the message of a line's error or warning after its end.
    pub inline_problems: bool,
    /// Write a memory report and warn when Qell uses more than this many
    /// MB (0: never).
    pub memory_warning_mb: u64,
    /// Show the file tree on startup.
    pub show_sidebar: bool,
    /// Show the terminal panel on startup.
    pub show_terminal: bool,
    /// Shell command for new terminals, e.g. `zsh -l`. Empty: `$SHELL`.
    pub shell: String,
    /// The kubectl the cluster view runs (a path, or a name on the PATH).
    pub kubectl: String,
    /// The aws CLI the AWS view runs (a path, or a name on the PATH).
    pub aws: String,
    /// Terminal font size in points. 0: same as the editor.
    pub terminal_font_size: f32,
    /// Names hidden from the file tree.
    pub tree_hidden: Vec<String>,
    /// Directories and names the quick-open file list skips.
    pub ignore: Vec<String>,
    /// Extra language-server commands, overriding the built-ins, keyed by
    /// language id. Example: `rust = ["rust-analyzer"]`.
    pub lsp: BTreeMap<String, Vec<String>>,
    /// How to format each language, overriding Qell's built-in commands
    /// (`[format] terraform = ["tofu", "fmt", "-"]`). An empty list turns
    /// formatting off for that language.
    #[serde(default)]
    pub format: BTreeMap<String, Vec<String>>,
    /// The activity journal and its daily log (`[journal]`).
    #[serde(default)]
    pub journal: JournalConfig,
    /// Cody, the companion (`[companion]`).
    #[serde(default)]
    pub companion: crate::companion::CompanionConfig,
    /// The coding agent chat sessions talk to (`[agent]`).
    #[serde(default)]
    pub agent: crate::agent::AgentConfig,
    /// Local history: a copy of each file when it is saved (`[history]`).
    #[serde(default)]
    pub history: HistoryConfig,
}

/// `[history]`: the versions of your files Qell keeps when it saves them,
/// on this machine only.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HistoryConfig {
    /// Keep a copy of a file each time it is saved.
    pub enabled: bool,
    /// Days a version is kept.
    pub keep_days: i64,
    /// Versions kept per file, the newest.
    pub max_per_file: usize,
    /// Files bigger than this (in KB) aren't kept.
    pub max_file_kb: u64,
}

impl Default for HistoryConfig {
    fn default() -> Self {
        Self { enabled: true, keep_days: 30, max_per_file: 100, max_file_kb: 1024 }
    }
}

/// `[journal]`: what Qell keeps of your day, and how the daily log is
/// written.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct JournalConfig {
    /// Keep a record of saves, test runs, git commands and terminal
    /// commands (on this machine only).
    pub enabled: bool,
    /// Qell's own terminals report the commands they run (a hook added to
    /// the zsh or bash Qell starts).
    pub shell_integration: bool,
    /// The command that writes the summary, given the day's activity on
    /// stdin: `claude -p`, `ollama run llama3.1`, `llm -m gpt-4o-mini`…
    /// Tried first.
    pub command: String,
    /// Anthropic API key, when no command is set. Empty: the
    /// `ANTHROPIC_API_KEY` environment variable.
    pub api_key: String,
    /// The model the API is asked with.
    pub model: String,
    /// The language the log is written in.
    pub language: String,
    /// Where the daily logs go. Empty: `<data>/qell/journal`.
    pub dir: String,
    /// Days of activity kept.
    pub keep_days: i64,
}

impl Default for JournalConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            shell_integration: true,
            command: String::new(),
            api_key: String::new(),
            model: "claude-haiku-5-5".into(),
            language: "English".into(),
            dir: String::new(),
            keep_days: 60,
        }
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            font_size: 14.0,
            tab_size: 4,
            auto_close: true,
            format_on_save: true,
            auto_complete: true,
            vim_mode: false,
            word_wrap: false,
            minimap: true,
            bracket_pair_colors: true,
            indent_guides: true,
            outline: true,
            sticky_scroll: true,
            inlay_hints: true,
            ui_scale: 1.0,
            file_icons: true,
            app_icon: AppIcon::Graphite,
            git_status: true,
            git_scan_depth: 3,
            restore_session: true,
            shortcuts: 6,
            shortcuts_recent: false,
            tree_sort: TreeSort::Name,
            tree_changed: false,
            tree_branches: true,
            inline_problems: true,
            memory_warning_mb: 2048,
            show_sidebar: true,
            show_terminal: true,
            shell: String::new(),
            kubectl: "kubectl".into(),
            aws: "aws".into(),
            terminal_font_size: 0.0,
            tree_hidden: vec![".git".into(), ".DS_Store".into()],
            ignore: vec![".git".into(), "target".into(), "node_modules".into(), ".terraform".into(), "dist".into()],
            lsp: Default::default(),
            format: Default::default(),
            journal: Default::default(),
            history: Default::default(),
            agent: Default::default(),
            companion: Default::default(),
        }
    }
}

pub fn config_dir() -> PathBuf {
    dirs::config_dir().unwrap_or_else(|| PathBuf::from(".")).join("qell")
}

pub fn config_path() -> PathBuf {
    config_dir().join("config.toml")
}

pub fn plugins_dir() -> PathBuf {
    config_dir().join("plugins")
}

impl Config {
    /// Where to look for git repositories, from these settings.
    pub fn git_scan(&self) -> qell_git::ScanOptions {
        let mut skip: Vec<String> = self.ignore.iter().filter(|n| *n != ".git").cloned().collect();
        skip.extend(qell_git::ScanOptions::default().skip);
        skip.dedup();
        qell_git::ScanOptions { depth: self.git_scan_depth, skip }
    }

    /// Load the config, writing a default file on first run. Errors fall
    /// back to defaults (logged); use [`Config::parse`] to surface them.
    pub fn load() -> Self {
        let path = config_path();
        match std::fs::read_to_string(&path) {
            Ok(s) => Self::parse(&s).unwrap_or_else(|e| {
                log::error!("{}: {e}; using defaults", path.display());
                Self::default()
            }),
            Err(_) => {
                let cfg = Self::default();
                if std::fs::create_dir_all(config_dir()).is_ok() {
                    let _ = std::fs::create_dir_all(plugins_dir());
                    if let Err(e) = cfg.save_to(&path) {
                        log::warn!("cannot write {}: {e}", path.display());
                    }
                }
                cfg
            }
        }
    }

    pub fn parse(s: &str) -> Result<Self, toml::de::Error> {
        toml::from_str(s)
    }

    pub fn save(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(config_dir())?;
        self.save_to(&config_path())
    }

    /// Write to `path`, keeping whatever the file already holds (comments,
    /// key order, unknown keys) and only touching values that differ.
    pub fn save_to(&self, path: &Path) -> std::io::Result<()> {
        let existing = std::fs::read_to_string(path).unwrap_or_else(|_| "# Qell configuration\n\n".into());
        let out = self.merge_into(&existing).map_err(std::io::Error::other)?;
        if out != existing {
            std::fs::write(path, out)?;
        }
        Ok(())
    }

    /// Merge into the text of an existing file. Fails when that text isn't
    /// valid TOML: the user is probably mid-edit and their work must not be
    /// overwritten.
    fn merge_into(&self, existing: &str) -> Result<String, String> {
        // Compact form: arrays stay on one line, like people write them.
        let fresh: toml_edit::DocumentMut =
            toml::to_string(self).expect("config serialises").parse().expect("serialised config parses");
        let mut doc = existing
            .parse::<toml_edit::DocumentMut>()
            .map_err(|e| format!("it has a syntax error, fix it first ({})", e.to_string().lines().next().unwrap_or("")))?;
        for (key, item) in fresh.iter() {
            match (doc.get_mut(key), item) {
                (Some(toml_edit::Item::Value(old)), toml_edit::Item::Value(new)) => {
                    if old.to_string().trim() != new.to_string().trim() {
                        let decor = old.decor().clone();
                        *old = new.clone();
                        *old.decor_mut() = decor;
                    }
                }
                (Some(toml_edit::Item::Table(old)), toml_edit::Item::Table(new)) => {
                    // Keep the table (and its comments); sync its entries.
                    let stale: Vec<String> = old.iter().map(|(k, _)| k.to_string()).filter(|k| !new.contains_key(k)).collect();
                    for k in stale {
                        old.remove(&k);
                    }
                    for (k, v) in new.iter() {
                        match (old.get_mut(k), v) {
                            (Some(toml_edit::Item::Value(o)), toml_edit::Item::Value(n)) => {
                                if o.to_string().trim() != n.to_string().trim() {
                                    // Keep the comment and spacing around the value.
                                    let decor = o.decor().clone();
                                    *o = n.clone();
                                    *o.decor_mut() = decor;
                                }
                            }
                            _ => {
                                old.insert(k, v.clone());
                            }
                        }
                    }
                }
                _ => {
                    doc.insert(key, item.clone());
                }
            }
        }
        Ok(doc.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_file_uses_defaults() {
        let c = Config::parse("font_size = 18.0\n").unwrap();
        assert_eq!(c.font_size, 18.0);
        assert_eq!(c.tab_size, Config::default().tab_size);
    }

    #[test]
    fn save_keeps_comments_and_unknown_keys() {
        let existing = "# my settings\nfont_size = 14.0 # big screens: 16\ntab_size = 4\nfuture_option = \"x\"\n\n[lsp]\n# my go server\ngo = [\"gopls\"]\n";
        let mut c = Config::parse(existing).unwrap();
        c.font_size = 16.0;
        c.lsp.insert("rust".into(), vec!["rust-analyzer".into()]);
        let out = c.merge_into(existing).unwrap();
        assert!(out.contains("# my settings"));
        assert!(out.contains("font_size = 16.0 # big screens: 16"), "{out}");
        assert!(out.contains("future_option = \"x\""));
        assert!(out.contains("# my go server"));
        assert!(out.contains("rust = [\"rust-analyzer\"]"));
        // Changing an entry inside [lsp] keeps the comment above it.
        let mut c2 = c.clone();
        c2.lsp.insert("go".into(), vec!["gopls".into(), "-remote=auto".into()]);
        let out2 = c2.merge_into(&out).unwrap();
        assert!(out2.contains("# my go server\ngo = [\"gopls\", \"-remote=auto\"]"), "{out2}");
        assert_eq!(Config::parse(&out).unwrap(), c);
    }

    #[test]
    fn save_round_trips_from_nothing() {
        let c = Config { shell: "zsh -l".into(), ..Default::default() };
        let out = c.merge_into("").unwrap();
        assert_eq!(Config::parse(&out).unwrap(), c);
    }

    #[test]
    fn unchanged_config_is_byte_identical() {
        let c = Config::default();
        let first = c.merge_into("# hi\n").unwrap();
        assert_eq!(c.merge_into(&first).unwrap(), first);
    }

    #[test]
    fn broken_file_is_never_overwritten() {
        assert!(Config::default().merge_into("font_size = \n[[[").is_err());
    }

    #[test]
    fn removed_lsp_override_is_removed() {
        let existing = "[lsp]\ngo = [\"gopls\"]\n";
        let c = Config::default();
        assert!(!c.merge_into(existing).unwrap().contains("gopls"));
    }
}
