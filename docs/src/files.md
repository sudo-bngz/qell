# Files and search

## Opening a folder

A window works on a folder — a project, or a folder holding several
repositories — and can take more. Give it on the command line
(`qell ~/src/shop`), or use **File → Open Folder…** (`Ctrl/⌘+Alt+O`).

Opened without one — from the Dock, Spotlight or `qell` alone — Qell
**reopens the folder you had last**, with its tabs, split and shells.
**File → Open Recent…** lists the folders opened before, with how many tabs
each had; switching keeps the tabs of the folder you leave for next time
(files with unsaved changes stay open) and brings back those of the folder
you open.

## Several folders in one window

**File → Add Folder to Workspace…** (also in the menu of the tree's empty
space) shows another folder beside the first, wherever it is on disk — the
API in `~/src/shop`, its Terraform in `~/infra`. Each folder becomes a
section of the tree, with its branch; its menu has **Remove Folder from
Workspace** (the files stay where they are).

Everything works across them: **Search** and **Go to File** cover every
folder (results say which one: `infra/main.tf`), **Source Control** lists
the repositories of all of them, and language servers start inside the
folder a file belongs to. Terminals, agents and tasks start in the first
folder.

The folders are remembered with the first one: open it again, from the Dock
or **Open Recent…**, and they come back with its tabs (with **Restore
Session** on, the default). A folder inside another one of the window can't
be added — it is already there.

## Several windows

**File → New Window…** (`Ctrl/⌘+Shift+N`) opens a folder in a window of its
own, in the same Qell: one Dock icon, one menu bar (its actions go to the
window in front). Each window has its folders, tabs, terminals, language
servers and agents; settings changed in one apply to all. Asking for a
folder already open in a window brings that window forward.

**Close Window** (`Ctrl/⌘+Shift+W`) closes the one in front, asking about
its unsaved files first; closing the first window while others are open
keeps Qell running. **Quit** closes them all, each window asking about its
own unsaved files — answer Cancel in one and Qell stays open.

Opened again from the Dock (or `qell` alone), Qell brings back every window
that was open, each with its folders and tabs.

## The file tree

The Explorer (`Ctrl/⌘+Shift+E`) shows the folder you opened, with an icon
and colour per file type and git's state on every file.

- **Shortcuts** — above the tree sit the folders you work in most (the
  repositories, in a folder that holds several), then the files you open
  most. Pin the ones you always want there; *MOST USED* can switch to
  *RECENT*.
- **Order and filter** — the words under the workspace's name: `name`,
  `modified` (last changed first, with how long ago — a folder counts the
  newest change inside it) and `used` (opened most first). `changed` shows
  only what git sees as changed. The choice is kept.
- **Branches** — each repository's folder shows the branch it's on.
- **Errors** — a file with errors has a curly red line under its name, and
  so do the folders holding it.
- **Right-click** for New File and New Folder, Rename and Delete in place
  (Delete moves to the Trash after asking), Reveal in Finder, Open in
  Integrated Terminal and Copy Path.

Qell handles big workspaces — a `~/src` with hundreds of repositories: the
index is updated file by file as things change, not walked again.

## Go to file

`Ctrl/⌘+P` searches the whole workspace by name as you type (`crt` finds
`api/cart.go`); `Enter` opens it in the focused side of the editor.

## Search in files

`Ctrl/⌘+Shift+F` searches every file of the workspace. The workspace is
indexed in memory (respecting `.gitignore` and `ignore` in the
[configuration](configuration.md)), so results come as you type, even in
large trees. Toggles for case, whole word and regular expressions; click a
match to open it there.

**Replace across files** — the chevron in the Search view opens a replace
box. *Replace All* asks once, then changes every match. Files open in a
tab are changed in the editor and left unsaved, so you can read them over
and undo; the others are written to disk.

## Go to symbol

`Ctrl/⌘+Shift+O` lists what the open file defines, to type into:
functions, types and methods, and Terraform blocks as `local.env` or
`aws_s3_bucket.logs`.

## Go to definition without a server

When no language server is installed, `F12` and `Ctrl`/`⌘`+click use
Qell's own index: tree-sitter tags for Rust, Go, C, JavaScript and
TypeScript, and `var.`, `local.`, `module.`, `data.` and resource addresses
for Terraform. Several matches are listed in the Search view.
