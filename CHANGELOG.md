# Changelog

All notable changes to Qell. Versions follow [Semantic Versioning](https://semver.org);
0.x releases are previews, and things may still change between them.

## [Unreleased]

### Added

- **Cody in Settings**, with a personality to set: his language (pick one
  or type any), his humour (*Calm*, *Balanced* as before, *Playful*), a
  free *Style* line ("blunt", "tutoie-moi"…), how often he speaks, and
  the LLM command and model he talks through (`[companion] humor`,
  `style`, `model`).
- **Talk to Cody from the terminal**: `cody <question>` in a terminal of
  Qell, with anything piped in (`terraform plan | cody what changes?`).
  He reads what you pipe, the files you name and the code in front of
  you; his answer prints in the terminal and shows in his bubble.
- **Cody fixes code**, when you ask: *Fix this code* in his menu, a
  question that starts with "fix", or the *Fix it?* button he shows after
  a save or a failed test run while the file has errors. He proposes the
  change in his bubble; *Do it* and he flies to the line and types it.
  One undo puts it back; a key or a click finishes it at once.

### Removed

- **Problem messages written at the end of their line**: while typing,
  the code is often incomplete for a moment, and a message appearing and
  changing beside it was more distracting than helpful. The squiggle
  stays, its message shows on hover and in Problems. The
  `inline_problems` setting is gone (an old value in `config.toml` is
  ignored).

### Fixed

- The agent panel no longer widens on its own as the chat fills up, and
  can always be made narrower again: it is as wide as you make it, and a
  line too long for it is cut at the edge.

## [0.3.0] — 2026-12-15

### Added

- **Several folders in one window**: *File → Add Folder to Workspace…*
  shows another folder beside the first, as its own section of the tree
  (with its branch, and *Remove Folder from Workspace* in its menu).
  Search, Go to File, go to definition and Source Control cover every
  folder; language servers start inside the folder a file is in. The
  folders come back with the first one, like its tabs.
- **Several windows**: *File → New Window…* (`Ctrl/⌘+Shift+N`) opens a
  folder in a window of its own, in the same app (one Dock icon, one menu
  bar). Each window keeps its folders, tabs, terminals and servers;
  settings apply to all. *Close Window* (`Ctrl/⌘+Shift+W`) closes one,
  Quit closes them all, each asking about its unsaved files, and the
  windows come back at the next launch.
- **The 20 most used languages**: C++, Java, C#, Kotlin, PHP, Ruby,
  Swift, Dart, Scala, Lua, R and SQL join Python, JavaScript, TypeScript,
  Go, Rust, C, shell and HTML/CSS. Each has its tree-sitter grammar
  (colours, folding, brackets), its definitions read without a server
  (Outline, go to definition, Go to Symbol), its language server (with
  alternatives where there are several: `csharp-ls`/OmniSharp,
  `kotlin-lsp`/`kotlin-language-server`, `intelephense`/`phpactor`,
  `ruby-lsp`/`solargraph`), its project markers, and a formatter where one
  reads stdin (`google-java-format`, `ktfmt`, `swift-format`, `scalafmt`,
  `stylua`). Nothing is installed by Qell.
- Grammars whose queries mark `@spell` (Swift's comments) and name
  keywords `keyword.function`/`keyword.return` (`fun`, `func`, `def`,
  `end`) are coloured right.

### Changed

- **A new icon**: the `q` on an 8×8 LED matrix, on a rounded tile, in
  three colourways — Graphite (the app's), Ember and Paper. Settings →
  Appearance → **App Icon** (`app_icon`) picks the one in the Dock or
  taskbar, and switches it at once. The website, the docs and the README
  use it too.

### Fixed

- **Files changed from the terminal took up to a minute or two to show in
  the tree** (moved, renamed, new, modified), in a folder of many
  repositories: git's status went round them a few at a time. A command
  that ends in Qell's terminal now refreshes its repository's status, the
  tree and the search index at once.
- **The bottom panel shrank when you opened Problems** (or Tests) with
  little or nothing in it, and stayed small for the terminal after: it now
  keeps the height you gave it.
- **Files and folders sat on rows of different heights in the file tree**
  (and in *Most used*): every row is now the same height.
- **Saving did nothing for a file Qell had no formatter for** — a Python
  file, an `.ini`, a file of an unknown type — with *Format on Save* on
  (the default): the save waited for a formatting that never came. Such a
  file is now saved as it is.
- **Python**: highlighting, the outline and go to definition without a
  server, and its language server — `pyright`, else `basedpyright`,
  `pylsp` or `jedi-language-server`, whichever is installed. A language
  can now list several servers, the first one installed is used.

## [0.2.3] — 2026-12-09

### Added

- **Cody**, a companion: a small round face that floats over the window,
  reacts to tests, errors and commits, and comments on your code or
  answers questions through the LLM you choose. Off by default (*Cody:
  Summon or Dismiss*); he speaks at moments, never on a timer, and has a
  quiet mode. Settings under `[companion]`.
- Cody may also remark on the commands you run in Qell's terminal (a tip,
  the likely cause of a failure, a joke); `commands = false` stops that.

### Fixed

- **The Search view, the Explorer and the bottom panel ignored the editor's
  font size** (Search kept its own sizes, Problems and Tests stopped at
  13). Every pane now scales with it — Source Control, Search, Explorer,
  Outline, Problems, Tests, the terminal tabs and the find bar — text
  boxes and rows included.
- **The pointer flickered when resizing the terminal panel**, between the
  resize arrows and the normal pointer, and the drag could scroll the
  editor instead: the editor's thin scroll bar sat on the panel's border
  and fought its handle. Scroll bars now keep clear of panel borders.
- **Shift+Tab on a selection deleted it** on macOS (the key also arrives
  as a control character, which was typed over the selection). Tab and
  Shift+Tab now indent and outdent every selected line as a block, as one
  undo step, keeping the selection; tab-indented files (Go, Makefiles)
  get a tab rather than spaces.

## [0.2.2] — 2026-12-04

### Changed

- **Agent chat**: the agent's answers are rendered as Markdown (headings,
  lists, tables, code blocks) and your own messages stand out; the input
  grows with what you type instead of hiding it; `open_in_tab = true`
  under `[agent]` opens the chat as an editor tab.

### Fixed

- A file edited by an agent with its own tools is reloaded in its tab as
  soon as the edit is done, instead of showing "changed on disk".
- The sidebar couldn't be made narrower while the agent chat was shown.

## [0.2.1] — 2026-12-04

### Added

- **Homebrew**: `brew install --cask sudo-bngz/tap/qell` on macOS, with a
  `qell` command in the `PATH`. The cask follows each published release.

### Fixed

- **zsh history in Qell's terminal**: on macOS, Qell's shells kept a
  history of their own instead of yours, so commands typed elsewhere weren't
  there and those typed in Qell weren't kept. The daily log's shell hook
  started zsh from a folder of Qell's, and macOS's `/etc/zshrc` put the
  history file there.

## [0.2.0] — 2026-12-04

### Added

- **Agent chat** — a chat with a coding agent (opencode, Claude Code, or
  any agent speaking the Agent Client Protocol) in the sidebar
  (`Ctrl/⌘+Shift+I`) or in an editor tab. *Ask Agent About This…* in the
  tree's and the editor's menus attaches a file, a folder or a selection.
  The agent reads files as they are in the editor, its edits land in your
  tabs and in the local history, and its requests for permission are shown
  with the diff or the command. Qell ships and downloads no agent: it
  starts the one you installed. Settings under `[agent]`.

## [0.1.2] — 2026-12-03

Includes 0.1.1, which was never published.

### Added

- **Local history** — a copy of each file every time it's saved, kept on
  your machine for 30 days, git or not. *Local History: Show File History…*
  compares a version with the file now; *Restore Version…* brings it back,
  unsaved and undoable. Settings under `[history]`.
- **Tasks** — *Tasks: Run Task…* (`Ctrl/⌘+Shift+B`) lists your project's
  commands: `.qell/tasks.toml`, Makefile targets, package.json scripts and
  justfile recipes, nearest the open file. The one you pick runs in a
  terminal tab of its own; *Run Last Task Again* repeats it.
- **Memory guard** — past 2 GB (`memory_warning_mb`), Qell writes a report
  of what holds its memory (index, terminals, open files, diagnostics,
  language servers, git) and shows ⚠ in the status bar, a click away.

### Changed

- **Qell reopens the folder you had last** when started without one (from
  the Dock, Spotlight or `qell` alone), instead of `/`. *File → Open
  Recent…* lists the folders opened before; switching folder now brings
  back that folder's tabs and shells and puts away the others.
- **Source Control** keeps the Graph in a pane of its own below the
  changes, with a divider to drag, and folds: click ▾ GRAPH to fold it, a
  repository's name to fold its changes. Change lists longer than nine
  files show the first eight and "… N more".
- Release builds keep their function names, so a `sample` or a crash
  report says where things happened.

### Fixed

- **A crash while editing** ("Attempt to index past end of Rope"): a line
  number from before a file got shorter — from a language server, folds,
  blame or a test run — was looked up after it did. Such a line is now
  empty instead.
- The Kubernetes view's ASCII logo had its letters touching.
- The terminal's grid was briefly made 1,447 columns wide on the first
  frame.
- Source Control's text follows the editor's font size, like the rest of
  the window.

## [0.1.0] — 2026-11-27

The first release: a native code editor in Rust (egui), terminal-like and
quiet — nothing is downloaded or run in the background unless you ask.

### Editor

- Multiple cursors, word wrap, minimap, bracket pair colours and indent guides (#4, #6, #8, #11, #21)
- Find and replace in the file, toggle comment, auto-closing brackets and quotes (#14, #22, #23)
- Vim mode with a command line (#12)
- Code folding by indentation, sticky scroll and an Outline section (#59, #64)
- Split editor, side by side, with a cursor per side, saved in the session (#61, #63)
- Markdown live preview (#57)
- Pictures, video and sound open in a viewer (#37)
- Tabs count to their tab stop for clicks, the cursor and wrapping (#62)
- Asks before closing tabs or the window with unsaved changes (#55)
- Notices files changed outside Qell (#19)
- Dead keys and input methods (⌥N for ~ on a Mac) in the editor and terminal (#70)

### Languages

- Syntax highlighting for about twenty languages, alea included; TypeScript on JavaScript's queries (#1, #50)
- Language servers: go to definition, completion, rename, quick fixes, go to symbol (#3, #24, #25, #36)
- Signature help while typing a call, and inlay hints (#65)
- Format on demand and on save; saving never waits on a stuck formatter (#20, #49)
- Problems tab, messages at line end, errors underlined in the file tree (#51, #52, #54)

### Git

- Change marks in the gutter; stage or revert a change from there (#13, #27)
- Blame column (#60)
- Branches: switch (local and remote), create, delete; stash, pop, apply, drop (#66)
- Merge conflicts: Accept Current / Incoming / Both on each block (#67)
- Each repository's branch shown in the file tree (#48)

### Terminal

- Integrated terminals with selection, copy and a right-click menu (#9)
- Shells come back in the folders they were in (#56)
- Draws prompt symbols the bundled fonts lack with the system's fonts (#53)

### Explorer and search

- Search and replace across files (#3, #26)
- Shortcuts to the files and folders you open most (#15, #17)
- Order by name, last modified or use, or show only changes (#45)
- Handles big workspaces with hundreds of repositories (#47)

### Cloud

- Kubernetes: a k9s-style cluster view — describe, edit, logs, shell, port-forward, delete, live CPU and memory (#28–#35)
- AWS: a k9s-style view of Lambda, CloudFront, CodeDeploy, S3, EC2, CodePipeline, CodeBuild, ECS, RDS, IAM, SSM, Step Functions, SQS, Cognito and API Gateway; sign in again with one key (#38–#40, #58)

### Tests and journal

- Run tests from a ▶ in the gutter (Go, Rust, Jest, Vitest, pytest), results in a Tests tab (#68)
- Daily log: Qell keeps a local record of your day and an LLM of your choice writes a stand-up summary (#69)

### Look

- A terminal look in near-black and white, the syntax colours kept, file icons in colour (#42, #43, #46)
- Native menu bar on macOS; right-click menus in the tree, editor and tabs (#2, #10)
- Zoom scales the whole window (#44)

### Reliability

- Session restore: tabs, cursors, the split and the terminals' folders (#16, #56, #63)
- Crash reports; a broken frame no longer closes the window; unsaved tabs are backed up and put back after a crash (#71)
- Release builds: a universal macOS app and a Linux archive (#72), with the LED logo as the app icon (#74)
