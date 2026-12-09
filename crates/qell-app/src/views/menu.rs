//! The menu bar.

use egui::Context;

use crate::app::QellApp;
use crate::commands::Command;

fn item(ui: &mut egui::Ui, app: &mut QellApp, cmd: Command) {
    let label = cmd.label().split_once(": ").map(|(_, l)| l).unwrap_or(cmd.label());
    let shortcut = cmd.shortcut_text(ui.ctx());
    let button = egui::Button::new(label).shortcut_text(shortcut);
    if ui.add(button).clicked() {
        app.pending_commands.push(cmd);
        ui.close();
    }
}

pub fn show(app: &mut QellApp, ctx: &Context) {
    // The native menu bar replaces this one (macOS).
    if app.native_menu {
        return;
    }
    egui::TopBottomPanel::top(app.wid("menu_bar")).show(ctx, |ui| {
        egui::MenuBar::new().ui(ui, |ui| {
            ui.menu_button("File", |ui| {
                item(ui, app, Command::NewFile);
                item(ui, app, Command::OpenFile);
                item(ui, app, Command::OpenFolder);
                item(ui, app, Command::AddFolder);
                ui.separator();
                item(ui, app, Command::Save);
                item(ui, app, Command::SaveAs);
                ui.separator();
                item(ui, app, Command::CloseTab);
                item(ui, app, Command::NewWindow);
                item(ui, app, Command::CloseWindow);
                ui.separator();
                item(ui, app, Command::OpenSettings);
                ui.separator();
                item(ui, app, Command::Quit);
            });
            ui.menu_button("Edit", |ui| {
                item(ui, app, Command::Undo);
                item(ui, app, Command::Redo);
                ui.separator();
                item(ui, app, Command::SelectAll);
                item(ui, app, Command::TriggerCompletion);
                ui.separator();
                item(ui, app, Command::ToggleComment);
                ui.separator();
                item(ui, app, Command::Fold);
                item(ui, app, Command::Unfold);
                item(ui, app, Command::FoldAll);
                item(ui, app, Command::UnfoldAll);
                item(ui, app, Command::RenameSymbol);
                item(ui, app, Command::QuickFix);
                item(ui, app, Command::FormatDocument);
                ui.separator();
                item(ui, app, Command::FindInFile);
                item(ui, app, Command::ReplaceInFile);
                item(ui, app, Command::ReplaceInFiles);
            });
            ui.menu_button("View", |ui| {
                item(ui, app, Command::CommandPalette);
                ui.separator();
                item(ui, app, Command::ShowExplorer);
                item(ui, app, Command::ShowSearch);
                item(ui, app, Command::ShowSourceControl);
                ui.separator();
                item(ui, app, Command::StageHunk);
                item(ui, app, Command::RevertHunk);
                item(ui, app, Command::ToggleBlame);
                item(ui, app, Command::ToggleSidebar);
                item(ui, app, Command::ToggleWordWrap);
                item(ui, app, Command::ToggleMinimap);
                item(ui, app, Command::ToggleVimMode);
                item(ui, app, Command::ToggleTerminal);
                item(ui, app, Command::ShowProblems);
                item(ui, app, Command::MarkdownPreview);
                item(ui, app, Command::SplitEditor);
                item(ui, app, Command::ToggleCluster);
                item(ui, app, Command::ToggleAws);
                item(ui, app, Command::NewTerminal);
                ui.separator();
                item(ui, app, Command::ZoomIn);
                item(ui, app, Command::ZoomOut);
                item(ui, app, Command::ZoomReset);
            });
            ui.menu_button("Go", |ui| {
                item(ui, app, Command::GoBack);
                item(ui, app, Command::GoForward);
                ui.separator();
                item(ui, app, Command::QuickOpen);
                item(ui, app, Command::GoToLine);
                ui.separator();
                item(ui, app, Command::GoToSymbol);
                item(ui, app, Command::GoToDefinition);
                item(ui, app, Command::FindReferences);
            });
            if !app.plugin_commands.is_empty() {
                ui.menu_button("Plugins", |ui| {
                    for name in app.plugin_commands.clone() {
                        if ui.button(&name).clicked() {
                            app.pending_plugin_commands.push(name);
                            ui.close();
                        }
                    }
                });
            }
        });
    });
}
