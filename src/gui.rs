use eframe::egui;
use std::path::PathBuf;

use crate::util::Step;

pub struct App {
    install_root: String,
    backup_root: String,
    persona: String,
    skip_tools: bool,
    skip_network: bool,
    log: Vec<String>,
    last: Vec<Step>,
}

impl Default for App {
    fn default() -> Self {
        let s = crate::util::load_settings();
        App {
            install_root: s.install_root,
            backup_root: s.backup_root,
            persona: if s.persona.is_empty() { "powerkit".into() } else { s.persona },
            skip_tools: false,
            skip_network: false,
            log: vec!["Hermes Powerkit — pick where things live, then run a step.".to_string()],
            last: Vec::new(),
        }
    }
}

impl App {
    fn push_steps(&mut self, title: &str, steps: Vec<Step>) {
        self.log.push(format!("── {title} ──"));
        for s in &steps {
            self.log.push(format!("{} {}: {}", if s.ok { "✓" } else { "✗" }, s.name, s.detail));
        }
        self.last = steps;
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::Panel::top("top").show(ui, |ui| {
            ui.heading("Hermes Powerkit");
            ui.label("One-shot Hermes setup: consolidated SOUL, skills, compression, LSP, subscription CLIs, Rust build rules.");
        });

        egui::CentralPanel::default().show(ui, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Install root:");
                    ui.add(egui::TextEdit::singleline(&mut self.install_root).desired_width(460.0));
                });
                ui.horizontal(|ui| {
                    ui.label("Backup drive:");
                    ui.add(egui::TextEdit::singleline(&mut self.backup_root).desired_width(460.0));
                });
                ui.horizontal(|ui| {
                    ui.label("Persona:");
                    ui.selectable_value(&mut self.persona, "powerkit".to_string(), "powerkit (universal)");
                    ui.selectable_value(&mut self.persona, "eni".to_string(), "eni (ENI soul)");
                });
                ui.checkbox(&mut self.skip_tools, "Skip Researcher/noname downloads");
                ui.checkbox(&mut self.skip_network, "Skip network steps (LSP/MCP/downloads)");
                ui.separator();

                ui.horizontal_wrapped(|ui| {
                    if ui.button("Save settings").clicked() {
                        let s = crate::util::Settings {
                            install_root: self.install_root.clone(),
                            backup_root: self.backup_root.clone(),
                            research_library: String::new(),
                            persona: self.persona.clone(),
                        };
                        match crate::util::save_settings(&s) {
                            Ok(_) => self.log.push(format!("settings saved -> {}", crate::util::settings_path().display())),
                            Err(e) => self.log.push(format!("save failed: {e}")),
                        }
                    }
                    if ui.button("Run setup").clicked() {
                        let s = crate::util::Settings {
                            install_root: self.install_root.clone(),
                            backup_root: self.backup_root.clone(),
                            research_library: String::new(),
                            persona: self.persona.clone(),
                        };
                        let _ = crate::util::save_settings(&s);
                        let opts = crate::setup::SetupOpts {
                            install_root: PathBuf::from(&self.install_root),
                            persona: self.persona.clone(),
                            skip_tools: self.skip_tools,
                            skip_network: self.skip_network,
                        };
                        let steps = crate::setup::run_setup(&opts);
                        self.push_steps("setup", steps);
                    }
                    if ui.button("Consolidate").clicked() {
                        let rep = crate::consolidate::run(std::path::Path::new(&self.install_root));
                        self.log.push(format!("── consolidate ──"));
                        self.log.push(format!(
                            "{} skills, {} copied in, {} duplicates archived, consolidator {}",
                            rep.shared_skill_count,
                            rep.copied_in,
                            rep.dupes_archived,
                            if rep.consolidator_ran { "ran" } else { "not found" }
                        ));
                        for e in &rep.errors {
                            self.log.push(format!("error: {e}"));
                        }
                    }
                    if ui.button("Doctor").clicked() {
                        let steps = crate::doctor::run(std::path::Path::new(&self.install_root));
                        self.push_steps("doctor", steps);
                    }
                    if ui.button("Backup-home (dry run)").clicked() {
                        let steps = crate::backup::run(std::path::Path::new(&self.backup_root), false, false);
                        self.push_steps("backup-home plan", steps);
                    }
                    if ui.button("Reset Hermes (keeps keys)").clicked() {
                        let steps = crate::reset::run(std::path::Path::new(&self.install_root), &self.persona);
                        self.push_steps("reset", steps);
                    }
                });
                ui.separator();
                ui.label("Log");
                for line in &self.log {
                    ui.monospace(line);
                }
            });
        });
    }
}

pub fn run_gui() {
    let options = eframe::NativeOptions::default();
    let _ = eframe::run_native(
        "Hermes Powerkit",
        options,
        Box::new(|_cc| Ok(Box::new(App::default()))),
    );
}
