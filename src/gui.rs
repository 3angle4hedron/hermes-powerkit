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
    usage_report: Option<crate::usage::UsageReport>,
    kb_stats: crate::knowledge::KbStats,
    subs: Vec<crate::subscriptions::SubscriptionView>,
    token_status: Option<crate::tokens::TokenStatus>,
    tiny: crate::littlebit::TinyStatus,
    compound_name: String,
    compound_packs: String,
    seat_specs: String,
    seat_stop_name: String,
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
            usage_report: crate::usage::load_report(),
            kb_stats: crate::knowledge::stats(),
            subs: crate::subscriptions::discover().entries,
            token_status: crate::tokens::status(None).ok(),
            tiny: crate::littlebit::collect_status(),
            compound_name: String::new(),
            compound_packs: String::new(),
            seat_specs: String::new(),
            seat_stop_name: String::new(),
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

    /// Simple bar + line chart with `ui.painter()`: daily token usage (bars), daily cost (line),
    /// and the knowledge compression savings (green bar at the right).
    fn draw_usage_chart(&self, ui: &mut egui::Ui) {
        let (response, painter) = ui.allocate_painter(
            egui::vec2(ui.available_width().min(760.0), 170.0),
            egui::Sense::hover(),
        );
        let rect = response.rect;
        painter.rect_filled(rect, 4.0, egui::Color32::from_rgb(24, 26, 30));
        let Some(report) = &self.usage_report else {
            painter.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                "No token report yet — click Refresh token graph",
                egui::FontId::monospace(12.0),
                egui::Color32::GRAY,
            );
            return;
        };
        let max_tok = report
            .daily
            .iter()
            .map(|d| d.total_tokens)
            .max()
            .unwrap_or(0);
        let max_cost = report
            .daily
            .iter()
            .map(|d| d.total_cost_usd)
            .fold(0.0_f64, f64::max);
        let kb_tokens = report.knowledge.est_tokens_saved;
        let max_scale = max_tok.max(kb_tokens).max(1);
        let n = report.daily.len().max(1);
        let pad_x = 28.0_f32;
        let pad_y = 26.0_f32;
        let plot_w = (rect.width() - pad_x * 2.0).max(10.0);
        let plot_h = (rect.height() - pad_y * 2.0).max(10.0);
        let slot = plot_w / (n as f32 + 1.0);
        let bottom = rect.bottom() - pad_y;

        for (i, d) in report.daily.iter().enumerate() {
            let x = rect.left() + pad_x + slot * (i as f32 + 0.5);
            let h = (d.total_tokens as f32 / max_scale as f32) * plot_h;
            let bar = egui::Rect::from_min_max(
                egui::pos2(x - slot * 0.32, bottom - h),
                egui::pos2(x + slot * 0.32, bottom),
            );
            painter.rect_filled(bar, 1.0, egui::Color32::from_rgb(70, 130, 200));
        }
        if max_cost > 0.0 {
            let mut prev: Option<egui::Pos2> = None;
            for (i, d) in report.daily.iter().enumerate() {
                let x = rect.left() + pad_x + slot * (i as f32 + 0.5);
                let y = bottom - (d.total_cost_usd / max_cost) as f32 * plot_h;
                let p = egui::pos2(x, y);
                if let Some(q) = prev {
                    painter.line_segment(
                        [q, p],
                        egui::Stroke::new(1.5, egui::Color32::from_rgb(240, 180, 60)),
                    );
                }
                prev = Some(p);
            }
        }
        // Knowledge compression savings (lifetime estimate) beside the daily bars.
        let kx = rect.left() + pad_x + slot * (n as f32 + 0.5);
        let kh = (kb_tokens as f32 / max_scale as f32) * plot_h;
        let kbar = egui::Rect::from_min_max(
            egui::pos2(kx - slot * 0.32, bottom - kh),
            egui::pos2(kx + slot * 0.32, bottom),
        );
        painter.rect_filled(kbar, 1.0, egui::Color32::from_rgb(60, 170, 110));

        painter.text(
            egui::pos2(rect.left() + 4.0, rect.top() + 4.0),
            egui::Align2::LEFT_TOP,
            format!(
                "tokens (blue bars, max {} tok/day) · cost (orange line) · KB saved (green)",
                max_tok
            ),
            egui::FontId::monospace(10.0),
            egui::Color32::LIGHT_GRAY,
        );
        painter.text(
            egui::pos2(rect.left() + pad_x, rect.top() + 20.0),
            egui::Align2::LEFT_TOP,
            format!(
                "KB: {} docs, {} saved (~{} est. tokens)",
                report.knowledge.docs,
                crate::util::human_bytes(report.knowledge.saved_bytes),
                report.knowledge.est_tokens_saved
            ),
            egui::FontId::monospace(10.0),
            egui::Color32::from_rgb(120, 220, 160),
        );
        if let (Some(first), Some(last)) = (report.daily.first(), report.daily.last()) {
            painter.text(
                egui::pos2(rect.left() + pad_x, rect.bottom() - 4.0),
                egui::Align2::LEFT_BOTTOM,
                &first.day,
                egui::FontId::monospace(9.0),
                egui::Color32::GRAY,
            );
            painter.text(
                egui::pos2(rect.right() - pad_x, rect.bottom() - 4.0),
                egui::Align2::RIGHT_BOTTOM,
                &last.day,
                egui::FontId::monospace(9.0),
                egui::Color32::GRAY,
            );
        }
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
                // Prominent token-usage ON/OFF switch with the current provider/model label.
                let token_off = self
                    .token_status
                    .as_ref()
                    .map(|s| s.state == "off")
                    .unwrap_or(false);
                ui.horizontal_wrapped(|ui| {
                    let btn = egui::Button::new(
                        egui::RichText::new(format!(
                            "Token usage: {}",
                            if token_off { "OFF" } else { "ON" }
                        ))
                        .strong(),
                    )
                    .fill(if token_off {
                        egui::Color32::from_rgb(120, 40, 40)
                    } else {
                        egui::Color32::from_rgb(30, 110, 70)
                    });
                    if ui.add(btn).clicked() {
                        self.log.push("── token switch ──".to_string());
                        let res = if token_off {
                            crate::tokens::on(None)
                        } else {
                            crate::tokens::off(None, None, None)
                        };
                        match res {
                            Ok(out) => {
                                self.log.push(out.message);
                                for line in &out.diff {
                                    self.log.push(format!("  {line}"));
                                }
                            }
                            Err(e) => self.log.push(format!("token switch failed: {e}")),
                        }
                        self.token_status = crate::tokens::status(None).ok();
                    }
                    if let Some(st) = &self.token_status {
                        ui.label(format!(
                            "current: provider {} · model {} · profile {} · {}",
                            if st.provider.is_empty() { "(unset)" } else { &st.provider },
                            if st.model.is_empty() { "(unset)" } else { &st.model },
                            st.profile,
                            if st.state == "off" { "metered calls blocked" } else { "metered calls allowed" }
                        ));
                    }
                });
                ui.separator();

                // Subscriptions panel: every known/installed/discovered coding CLI.
                ui.horizontal_wrapped(|ui| {
                    ui.label(egui::RichText::new("Subscriptions").strong());
                    if ui.button("Refresh").clicked() {
                        self.subs = crate::subscriptions::discover().entries;
                    }
                });
                let mut set_default_id: Option<String> = None;
                let subs_snapshot = self.subs.clone();
                for v in &subs_snapshot {
                    ui.horizontal_wrapped(|ui| {
                        ui.monospace(format!(
                            "{:<13} {}  bin:{}  auth:{}  {}",
                            v.id,
                            v.name,
                            if v.installed {
                                v.path.as_deref().unwrap_or("yes")
                            } else {
                                "no"
                            },
                            if v.auth.present {
                                "yes"
                            } else if !v.auth_required {
                                "n/a"
                            } else {
                                "no"
                            },
                            v.setup_state
                        ));
                        if ui.button("Set as Hermes default").clicked() {
                            set_default_id = Some(v.id.clone());
                        }
                    });
                }
                if let Some(id) = set_default_id {
                    self.log.push("── subscriptions use ──".to_string());
                    match crate::subscriptions::use_cli(&id, None, None) {
                        Ok(out) => {
                            self.log.push(out.message);
                            for st in &out.steps {
                                self.log.push(format!(
                                    "{} {}: {}",
                                    if st.ok { "✓" } else { "✗" },
                                    st.name,
                                    st.detail
                                ));
                            }
                        }
                        Err(e) => self.log.push(format!("subscriptions use failed: {e}")),
                    }
                    self.subs = crate::subscriptions::discover().entries;
                    self.token_status = crate::tokens::status(None).ok();
                }
                ui.separator();

                // Tiny models panel: compound packs + multi-seat runtime via LittleBit.
                ui.horizontal_wrapped(|ui| {
                    ui.label(egui::RichText::new("Tiny models").strong());
                    if ui.button("Refresh").clicked() {
                        self.tiny = crate::littlebit::collect_status();
                    }
                    if self.tiny.littlebit {
                        ui.label(crate::littlebit::summary_line(&self.tiny));
                    } else {
                        ui.label("littlebit not installed — run stack-install.sh");
                    }
                });
                ui.label(format!(
                    "Compound packs ({}){}",
                    self.tiny.compounds.len(),
                    if self.tiny.packs_dir.is_empty() {
                        String::new()
                    } else {
                        format!(" in {}", self.tiny.packs_dir)
                    }
                ));
                if self.tiny.compounds.is_empty() {
                    ui.label("  none");
                } else {
                    for c in &self.tiny.compounds {
                        ui.monospace(format!(
                            "  {}  sources={}  skills={}  examples={}  review={}",
                            c.pack_id,
                            if c.sources.is_empty() {
                                "-".to_string()
                            } else {
                                c.sources.join(",")
                            },
                            c.skill_count,
                            c.example_count,
                            c.review_status
                        ));
                    }
                }
                ui.horizontal(|ui| {
                    ui.label("Compound name:");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.compound_name)
                            .desired_width(140.0)
                            .hint_text("slug"),
                    );
                    ui.label("Packs:");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.compound_packs)
                            .desired_width(220.0)
                            .hint_text("a,b,c"),
                    );
                    if ui.button("Build compound").clicked() {
                        let packs: Vec<String> = self
                            .compound_packs
                            .split(',')
                            .map(|p| p.trim().to_string())
                            .filter(|p| !p.is_empty())
                            .collect();
                        self.log.push("── compound build ──".to_string());
                        match crate::littlebit::compound_build(
                            &self.compound_name,
                            &packs,
                            false,
                        ) {
                            Ok(out) => self.log.push(out),
                            Err(e) => self.log.push(format!("compound failed: {e}")),
                        }
                        self.tiny = crate::littlebit::collect_status();
                    }
                });
                ui.label(format!(
                    "Seats ({} recorded, {} up){}",
                    self.tiny.count,
                    self.tiny.up_count,
                    if self.tiny.state_file.is_empty() {
                        String::new()
                    } else {
                        format!(" — {}", self.tiny.state_file)
                    }
                ));
                if self.tiny.seats.is_empty() {
                    ui.label("  none");
                } else {
                    ui.monospace("  SEAT            STATUS  PORT   PID     URL");
                    for s in &self.tiny.seats {
                        ui.monospace(format!(
                            "  {:<14} {:<6} {:<6} {:<7} {}",
                            if s.name.is_empty() { "-" } else { &s.name },
                            if s.status.is_empty() {
                                if s.up {
                                    "up"
                                } else {
                                    "down"
                                }
                            } else {
                                &s.status
                            },
                            s.port,
                            s.pid
                                .map(|p| p.to_string())
                                .unwrap_or_else(|| "-".to_string()),
                            if s.url.is_empty() { "-" } else { &s.url }
                        ));
                    }
                }
                ui.label("Seat specs (one per line, NAME=MODEL[:PORT]):");
                ui.add(
                    egui::TextEdit::multiline(&mut self.seat_specs)
                        .desired_rows(2)
                        .desired_width(560.0)
                        .hint_text("coder=/models/coder.gguf:8081\nwriter=/models/writer.gguf:8082"),
                );
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Start seats").clicked() {
                        let specs: Vec<String> = self
                            .seat_specs
                            .lines()
                            .map(|l| l.trim().to_string())
                            .filter(|l| !l.is_empty())
                            .collect();
                        self.log.push("── start seats ──".to_string());
                        match crate::littlebit::seats_start(&specs) {
                            Ok(out) => self.log.push(out),
                            Err(e) => {
                                self.log.push(format!("start seats failed: {e}"));
                                // Missing llama-server: still show the dry-run plan.
                                match crate::littlebit::seats_plan(&specs) {
                                    Ok(plan) => self.log.push(format!("plan (dry run):\n{plan}")),
                                    Err(pe) => self
                                        .log
                                        .push(format!("plan unavailable: {pe}")),
                                }
                            }
                        }
                        self.tiny = crate::littlebit::collect_status();
                    }
                    if ui.button("Plan seats").clicked() {
                        let specs: Vec<String> = self
                            .seat_specs
                            .lines()
                            .map(|l| l.trim().to_string())
                            .filter(|l| !l.is_empty())
                            .collect();
                        self.log.push("── seat plan (dry run) ──".to_string());
                        match crate::littlebit::seats_plan(&specs) {
                            Ok(plan) => self.log.push(plan),
                            Err(e) => self.log.push(format!("plan unavailable: {e}")),
                        }
                    }
                    ui.label("Stop name:");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.seat_stop_name)
                            .desired_width(120.0)
                            .hint_text("blank = all"),
                    );
                    if ui.button("Stop seats").clicked() {
                        let name = self.seat_stop_name.trim().to_string();
                        self.log.push("── stop seats ──".to_string());
                        match crate::littlebit::seats_stop(if name.is_empty() {
                            None
                        } else {
                            Some(name.as_str())
                        }) {
                            Ok(out) => self.log.push(out),
                            Err(e) => self.log.push(format!("stop seats failed: {e}")),
                        }
                        self.tiny = crate::littlebit::collect_status();
                    }
                });
                ui.separator();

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
                        let _ = crate::hermes_patch::ensure_all();
                    }
                    if ui.button("Build private profiles").clicked() {
                        let opts = crate::private_profiles::PrivateOpts::real(
                            None,
                            std::path::Path::new(&self.install_root),
                            true,
                            false,
                        );
                        let steps = crate::private_profiles::run(&opts);
                        self.push_steps("private profiles", steps);
                    }
                    if ui.button("Doctor").clicked() {
                        let steps = crate::doctor::run(std::path::Path::new(&self.install_root));
                        self.push_steps("doctor", steps);
                    }
                    if ui.button("App doctor (live seats)").clicked() {
                        let steps = crate::app_doctor::run(true);
                        self.push_steps("app doctor", steps);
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
                ui.label("Knowledge & tokens");
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Ingest knowledge bases (compressed)").clicked() {
                        let rep = crate::knowledge::ingest(
                            &crate::knowledge::IngestOpts::default(),
                            std::path::Path::new(&self.backup_root),
                        );
                        self.log.push("── knowledge ingest ──".to_string());
                        self.log.push(format!(
                            "{} candidate(s) from [{}]: {} ingested, {} already indexed, {} duplicate(s), {} pdf skipped, {} empty skipped, {} error(s)",
                            rep.candidates,
                            rep.roots.join(", "),
                            rep.ingested,
                            rep.skipped_existing,
                            rep.duplicates,
                            rep.pdf_skipped,
                            rep.empty_skipped,
                            rep.errors.len()
                        ));
                        self.log.push(format!("KB stats: {}", crate::knowledge::format_stats(&rep.stats)));
                        for e in rep.errors.iter().take(5) {
                            self.log.push(format!("error: {e}"));
                        }
                        self.kb_stats = crate::knowledge::stats();
                    }
                    if ui.button("Refresh token graph").clicked() {
                        let rep = crate::usage::collect_and_save();
                        self.log.push("── token usage ──".to_string());
                        self.log.push(format!(
                            "all time: {} input + {} output hermes tokens, ${:.2}; researcher {} tokens; KB {} saved (~{} tokens)",
                            rep.all_time.hermes_input_tokens,
                            rep.all_time.hermes_output_tokens,
                            rep.all_time.hermes_cost_usd,
                            rep.all_time.researcher_tokens,
                            crate::util::human_bytes(rep.knowledge.saved_bytes),
                            rep.knowledge.est_tokens_saved
                        ));
                        for n in &rep.notes {
                            self.log.push(format!("note: {n}"));
                        }
                        self.usage_report = Some(rep);
                    }
                });
                ui.label(format!(
                    "Knowledge base: {}",
                    crate::knowledge::format_stats(&self.kb_stats)
                ));
                self.draw_usage_chart(ui);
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
