use eframe::egui;
use std::path::PathBuf;

use crate::util::Step;

pub struct App {
    install_root: String,
    backup_root: String,
    skip_tools: bool,
    skip_network: bool,
    new_name: String,
    new_purpose: String,
    log: Vec<String>,
    last: Vec<Step>,
}

impl Default for App {
    fn default() -> Self {
        let s = crate::util::load_settings();
        App {
            install_root: s.install_root,
            backup_root: s.backup_root,
            skip_tools: false,
            skip_network: false,
            new_name: String::new(),
            new_purpose: String::new(),
            log: vec!["Hermes Powerkit — pick where things live, then run a step.".to_string()],
            last: Vec::new(),
        }
    }
}

impl App {
    fn push_steps(&mut self, title: &str, steps: Vec<Step>) {
        self.log.push(format!("── {title} ──"));
        for s in &steps {
            self.log.push(format!(
                "{} {}: {}",
                if s.ok { "✓" } else { "✗" },
                s.name,
                s.detail
            ));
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
                ui.checkbox(&mut self.skip_tools, "Skip Researcher/noname downloads");
                ui.checkbox(&mut self.skip_network, "Skip network steps (LSP/MCP/downloads)");
                ui.separator();

                ui.horizontal_wrapped(|ui| {
                    if ui.button("Save settings").clicked() {
                        let s = crate::util::Settings {
                            install_root: self.install_root.clone(),
                            backup_root: self.backup_root.clone(),
                            research_library: String::new(),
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
                        };
                        let _ = crate::util::save_settings(&s);
                        let opts = crate::setup::SetupOpts {
                            install_root: PathBuf::from(&self.install_root),
                            skip_tools: self.skip_tools,
                            skip_network: self.skip_network,
                        };
                        let steps = crate::setup::run_setup(&opts);
                        self.push_steps("setup", steps);
                    }
                    if ui.button("Consolidate").clicked() {
                        let rep = crate::consolidate::run(std::path::Path::new(&self.install_root));
                        self.log.push("── consolidate ──".to_string());
                        self.log.push(format!(
                            "{} skills, {} copied in, {} duplicates archived, consolidator {}",
                            rep.shared_skill_count,
                            rep.copied_in,
                            rep.dupes_archived,
                            if rep.consolidator_ran { "ran" } else { "not found" }
                        ));
                        self.log.push(format!(
                            "default profile: {} skill(s) visible, {} copied from other profiles",
                            rep.default_shared_skill_count, rep.default_copied
                        ));
                        for e in &rep.errors {
                            self.log.push(format!("error: {e}"));
                        }
                    }
                    if ui.button("Sync default skills").clicked() {
                        let rep = crate::profiles::sync_default_skills();
                        let st = crate::profiles::ensure_default_sees_shared();
                        self.log.push("── default profile skills ──".to_string());
                        self.log.push(format!(
                            "{} skill(s) in the shared library, {} copied in from {} profile(s){}",
                            rep.shared_skill_count,
                            rep.copied,
                            rep.profiles_scanned,
                            if rep.errors.is_empty() { String::new() } else { format!(" — {}", rep.errors.join("; ")) }
                        ));
                        self.log.push(format!("{} {}: {}", if st.ok { "✓" } else { "✗" }, st.name, st.detail));
                    }
                    if ui.button("Scan PC + backup for skills").clicked() {
                        let rep = crate::scan::scan_and_report(
                            std::path::Path::new(&self.install_root),
                            &crate::scan::ScanOpts::default(),
                        );
                        self.log.push("── scan ──".to_string());
                        self.log.push(format!(
                            "{} dir(s), {} file(s) scanned; skills {} found / {} imported / {} present",
                            rep.dirs_scanned, rep.files_seen, rep.skills_found, rep.skills_imported, rep.skills_present
                        ));
                        self.log.push(format!(
                            "knowledge bases {}, packs {}, SOUL {}, rules {}, rust projects {}, hermes/AI builds {}",
                            rep.knowledge_bases.len(), rep.packs.len(), rep.soul_files.len(),
                            rep.rule_files.len(), rep.rust_projects, rep.hermes_builds.len()
                        ));
                        for e in rep.errors.iter().take(5) {
                            self.log.push(format!("error: {e}"));
                        }
                    }
                    if ui.button("Organize skills + plugins by category").clicked() {
                        let shared = crate::util::home().join(".agents/skills");
                        let hh = crate::util::hermes_home();
                        let reports = crate::categories::organize_everything(&shared, &hh, true);
                        self.log.push("── organize skills + plugins ──".to_string());
                        for (label, rep) in reports {
                            self.log.push(format!(
                                "{label}: {} item(s), {} moved, {} refiled, {} duplicate(s) archived, {} error(s)",
                                rep.skills_total, rep.moved, rep.refiled, rep.dupes_archived, rep.errors.len()
                            ));
                            for e in rep.errors.iter().take(3) {
                                self.log.push(format!("error: {e}"));
                            }
                        }
                    }
                    if ui.button("Sync SOULs from default").clicked() {
                        let rep = crate::profiles::sync_profile_souls_at(
                            &crate::util::hermes_home(),
                            &std::path::Path::new(&self.install_root).join("attic"),
                        );
                        self.log.push("── sync souls ──".to_string());
                        self.log.push(format!(
                            "{} profile(s): {} filled, {} upgraded, {} custom kept, {} error(s)",
                            rep.profiles_scanned, rep.filled, rep.upgraded, rep.kept_custom, rep.errors.len()
                        ));
                        let st = crate::hermes_patch::ensure_default_soul_seeding();
                        self.log.push(format!("{} {}: {}", if st.ok { "✓" } else { "✗" }, st.name, st.detail));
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
                        let steps = crate::reset::run(std::path::Path::new(&self.install_root));
                        self.push_steps("reset", steps);
                    }
                });
                ui.separator();
                ui.label("New Hermes profile — what should this agent be for? The SOUL is the default's plus its role.");
                ui.horizontal(|ui| {
                    ui.label("Name:");
                    ui.add(egui::TextEdit::singleline(&mut self.new_name).desired_width(220.0).hint_text("triage-bot"));
                });
                ui.horizontal(|ui| {
                    ui.label("Purpose:");
                    ui.add(
                        egui::TextEdit::multiline(&mut self.new_purpose)
                            .desired_rows(2)
                            .desired_width(560.0)
                            .hint_text("Handle support tickets. Escalate legal ones."),
                    );
                });
                if ui.button("Create profile + SOUL").clicked() {
                    let steps = crate::profiles::create_profile(
                        &self.new_name,
                        &self.new_purpose,
                        std::path::Path::new(&self.install_root),
                    );
                    self.push_steps("new profile", steps);
                    if !self.last.iter().any(|s| !s.ok) {
                        self.new_name.clear();
                        self.new_purpose.clear();
                    }
                }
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
