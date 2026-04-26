#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

use eframe::egui;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::env;
use std::fs;
use std::io::{self, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::UNIX_EPOCH;

#[derive(Clone, Deserialize, Serialize)]
struct ModManifestEntry {
    path: String,
    sha256: String,
    size: u64,
    modified_unix: i64,
}

#[derive(Clone, Deserialize, Serialize)]
struct ModManifest {
    generated_at_unix: i64,
    entries: Vec<ModManifestEntry>,
}

struct UiModEntry {
    path: String,
    sha256: String,
    status: ModStatus,
    ckan_identifier: Option<String>,
}

#[derive(Clone)]
struct ServerEntry {
    name: String,
    address: String,
    version: Option<String>,
    password_required: bool,
    compatible: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ModStatus {
    Ok,
    Mismatch,
    MissingInReference,
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([760.0, 560.0]),
        ..Default::default()
    };

    eframe::run_native(
        "VMP Launcher",
        options,
        Box::new(|_cc| Box::new(LauncherApp::default())),
    )
}

struct LauncherApp {
    game_path: String,
    exe_name: String,
    profile_name: String,
    run_ckan: bool,
    wait_ckan: bool,
    ckan_exe: String,
    game_args: String,
    reference_manifest_path: String,
    mod_entries: Vec<UiModEntry>,
    selected_mod_index: Option<usize>,
    server_entries: Vec<ServerEntry>,
    server_filter: String,
    selected_server_index: Option<usize>,
    connected_server: Option<ServerEntry>,
    server_password: String,
    current_mod_version: String,
    show_only_compatible_servers: bool,
    logs: Vec<String>,
}

impl Default for LauncherApp {
    fn default() -> Self {
        let server_entries = discover_live_servers("VMP");
        Self {
            game_path: String::new(),
            exe_name: "KSP_x64.exe".to_string(),
            profile_name: String::new(),
            run_ckan: false,
            wait_ckan: true,
            ckan_exe: String::new(),
            game_args: String::new(),
            reference_manifest_path: String::new(),
            mod_entries: Vec::new(),
            selected_mod_index: None,
            server_entries,
            server_filter: String::new(),
            selected_server_index: None,
            connected_server: None,
            server_password: String::new(),
            current_mod_version: "VMP".to_string(),
            show_only_compatible_servers: true,
            logs: vec!["VMP Launcher ready".to_string()],
        }
    }
}

impl eframe::App for LauncherApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        egui::TopBottomPanel::top("top").show(ctx, |ui| {
            ui.colored_label(egui::Color32::from_rgb(120, 200, 255), "VMP Launcher");
            ui.colored_label(
                egui::Color32::from_rgb(200, 220, 240),
                "Desktop launcher for Vlad Multiplayer"
            );
        });

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.add_space(4.0);
            egui::Frame::default()
                .fill(egui::Color32::from_rgb(30, 34, 45))
                .inner_margin(8.0)
                .show(ui, |ui| {
                    ui.colored_label(egui::Color32::from_rgb(255, 214, 128), "Launch Settings");
                    ui.horizontal(|ui| {
                        ui.label("Game Path:");
                        ui.text_edit_singleline(&mut self.game_path);
                        if ui.button("Browse...").clicked() {
                            if let Some(path) = rfd::FileDialog::new().pick_folder() {
                                self.game_path = path.display().to_string();
                                self.log(format!("Selected game path: {}", self.game_path));
                            }
                        }
                        if ui.button("Auto Detect").clicked() {
                            match find_ksp_root_from_steam() {
                                Some(path) => {
                                    self.game_path = path.display().to_string();
                                    self.log(format!("Steam auto-detected KSP: {}", self.game_path));
                                }
                                None => self.log("Auto-detect failed. Set game path manually.".to_string()),
                            }
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label("Executable:");
                        ui.text_edit_singleline(&mut self.exe_name);
                        ui.label("Profile:");
                        ui.text_edit_singleline(&mut self.profile_name);
                        ui.label("Args:");
                        ui.text_edit_singleline(&mut self.game_args);
                    });
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut self.run_ckan, "Run CKAN");
                        ui.checkbox(&mut self.wait_ckan, "Wait for CKAN");
                        ui.label("CKAN.exe:");
                        ui.text_edit_singleline(&mut self.ckan_exe);
                        if ui.button("Find CKAN").clicked() {
                            match find_ckan_exe() {
                                Some(path) => {
                                    self.ckan_exe = path.display().to_string();
                                    self.log(format!("Found CKAN: {}", self.ckan_exe));
                                }
                                None => self.log("Could not find CKAN automatically".to_string()),
                            }
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label("Reference Manifest:");
                        ui.text_edit_singleline(&mut self.reference_manifest_path);
                        if ui.button("Browse...").clicked() {
                            if let Some(path) = rfd::FileDialog::new()
                                .add_filter("JSON", &["json"])
                                .pick_file()
                            {
                                self.reference_manifest_path = path.display().to_string();
                            }
                        }
                    });
                });

            ui.add_space(6.0);
            ui.columns(2, |columns| {
                let (left_slice, right_slice) = columns.split_at_mut(1);
                let left = &mut left_slice[0];
                let right = &mut right_slice[0];

                egui::Frame::default()
                    .fill(egui::Color32::from_rgb(28, 45, 35))
                    .inner_margin(8.0)
                    .show(left, |ui| {
                        ui.colored_label(egui::Color32::from_rgb(120, 255, 180), "Server Browser");
                        ui.horizontal(|ui| {
                            ui.label("Search:");
                            ui.text_edit_singleline(&mut self.server_filter);
                        });
                        ui.horizontal(|ui| {
                            ui.label("Current Mod Version:");
                            ui.text_edit_singleline(&mut self.current_mod_version);
                        });
                        ui.checkbox(
                            &mut self.show_only_compatible_servers,
                            "Only show current-version servers",
                        );
                        ui.horizontal(|ui| {
                            ui.label("Server Password:");
                            ui.add(egui::TextEdit::singleline(&mut self.server_password).password(true));
                        });
                        ui.horizontal(|ui| {
                            if ui.button("Scan Servers").clicked() {
                                self.server_entries = discover_live_servers(self.current_mod_version.trim());
                                self.log(format!("Loaded {} servers", self.server_entries.len()));
                            }
                            if let Some(server) = &self.connected_server {
                                ui.colored_label(
                                    egui::Color32::from_rgb(140, 250, 140),
                                    format!("Connected: {}", server.name),
                                );
                            } else {
                                ui.colored_label(
                                    egui::Color32::from_rgb(230, 200, 130),
                                    "Disconnected",
                                );
                            }
                        });

                        let filtered_servers: Vec<(usize, ServerEntry)> = self
                            .server_entries
                            .iter()
                            .cloned()
                            .enumerate()
                            .filter(|(_, s)| {
                                if self.show_only_compatible_servers {
                                    if !s.compatible {
                                        return false;
                                    }
                                }
                                if self.server_filter.trim().is_empty() {
                                    return true;
                                }
                                let q = self.server_filter.to_ascii_lowercase();
                                s.name.to_ascii_lowercase().contains(&q)
                                    || s.address.to_ascii_lowercase().contains(&q)
                            })
                            .collect();

                        egui::ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                            if filtered_servers.is_empty() {
                                ui.colored_label(
                                    egui::Color32::from_rgb(230, 200, 130),
                                    "No servers found for current filter. Try unchecking current-version filter.",
                                );
                            }
                            for (idx, server) in &filtered_servers {
                                let selected = self.selected_server_index == Some(*idx);
                                let version = server.version.clone().unwrap_or_else(|| "unknown".to_string());
                                let lock = if server.password_required { "[PW]" } else { "[OPEN]" };
                                let compatibility = if server.compatible {
                                    "compatible"
                                } else {
                                    "incompatible"
                                };
                                let label = format!(
                                    "{lock} {} [{}] ({}) - {}",
                                    server.name, version, server.address, compatibility
                                );
                                let rich = if server.compatible {
                                    egui::RichText::new(label).color(egui::Color32::from_rgb(180, 255, 180))
                                } else {
                                    egui::RichText::new(label).color(egui::Color32::from_rgb(255, 120, 120))
                                };
                                if ui.selectable_label(selected, rich).clicked() {
                                    self.selected_server_index = Some(*idx);
                                }
                            }
                        });

                        ui.horizontal(|ui| {
                            if ui
                                .add(egui::Button::new("Connect").fill(egui::Color32::from_rgb(70, 140, 255)))
                                .clicked()
                            {
                                if let Some(idx) = self.selected_server_index {
                                    if let Some(server) = self.server_entries.get(idx).cloned() {
                                        if !server.compatible {
                                            self.log(format!(
                                                "Cannot connect to {}: incompatible Luna Multiplayer server.",
                                                server.address
                                            ));
                                            return;
                                        }
                                        if server.password_required && self.server_password.trim().is_empty() {
                                            self.log("Server requires password.".to_string());
                                        } else {
                                            self.connected_server = Some(server.clone());
                                            self.log(format!("Connected to {}", server.address));
                                            match self.resolve_and_validate() {
                                                Ok(root) => {
                                                    if let Err(err) = self.refresh_mod_entries(&root) {
                                                        self.log(format!("Mod refresh failed: {err}"));
                                                    }
                                                }
                                                Err(err) => self.log(format!("Cannot refresh mods: {err}")),
                                            }
                                        }
                                    }
                                } else {
                                    self.log("Select a server first.".to_string());
                                }
                            }
                            if ui
                                .add(egui::Button::new("Disconnect").fill(egui::Color32::from_rgb(175, 70, 70)))
                                .clicked()
                            {
                                self.connected_server = None;
                                self.selected_mod_index = None;
                                self.log("Disconnected from server.".to_string());
                            }
                        });
                    });

                egui::Frame::default()
                    .fill(egui::Color32::from_rgb(25, 36, 52))
                    .inner_margin(8.0)
                    .show(right, |ui| {
                        ui.colored_label(egui::Color32::from_rgb(120, 200, 255), "Mod Compatibility");
                        if self.connected_server.is_none() {
                            ui.colored_label(
                                egui::Color32::from_rgb(230, 200, 130),
                                "Connect to a server to display good mods.",
                            );
                        } else {
                            let mismatch_count = self
                                .mod_entries
                                .iter()
                                .filter(|m| m.status != ModStatus::Ok)
                                .count();
                            if mismatch_count > 0 {
                                let warning = format!("WARNING: {mismatch_count} mismatch(es) detected");
                                let button = egui::Button::new(warning)
                                    .fill(egui::Color32::from_rgb(245, 212, 66));
                                if ui.add(button).clicked() {
                                    if let Some(idx) = self.first_warning_index() {
                                        self.selected_mod_index = Some(idx);
                                    }
                                }
                            }

                            let good_indices: Vec<usize> = self
                                .mod_entries
                                .iter()
                                .enumerate()
                                .filter_map(|(i, m)| if m.status == ModStatus::Ok { Some(i) } else { None })
                                .collect();
                            egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                                for idx in good_indices {
                                    let row = &self.mod_entries[idx];
                                    let is_selected = self.selected_mod_index == Some(idx);
                                    let text = egui::RichText::new(format!("OK | {}", row.path))
                                        .color(egui::Color32::from_rgb(120, 255, 140));
                                    if ui.selectable_label(is_selected, text).clicked() {
                                        self.selected_mod_index = Some(idx);
                                    }
                                }
                            });

                            if let Some(idx) = self.selected_mod_index {
                                if let Some(row) = self.mod_entries.get(idx) {
                                    let selected_sha = row.sha256.clone();
                                    let selected_ckan = row.ckan_identifier.clone();
                                    ui.colored_label(
                                        egui::Color32::from_rgb(160, 220, 255),
                                        format!("SHA256: {}", selected_sha),
                                    );
                                    if let Some(module_id) = selected_ckan {
                                        if ui.button("Remove from CKAN").clicked() {
                                            match self.resolve_and_validate() {
                                                Ok(root) => {
                                                    match self.remove_mod_from_ckan(&root, &module_id) {
                                                        Ok(_) => {
                                                            self.log(format!("Removed CKAN module: {module_id}"));
                                                            if let Err(err) = self.refresh_mod_entries(&root) {
                                                                self.log(format!("Refresh failed: {err}"));
                                                            }
                                                        }
                                                        Err(err) => self.log(format!(
                                                            "Failed to remove CKAN module '{module_id}': {err}"
                                                        )),
                                                    }
                                                }
                                                Err(err) => self.log(format!("Cannot remove mod: {err}")),
                                            }
                                        }
                                    } else {
                                        ui.colored_label(
                                            egui::Color32::from_rgb(200, 170, 120),
                                            "No CKAN mapping for selected DLL",
                                        );
                                    }
                                }
                            }
                        }
                    });
            });

            ui.add_space(8.0);
            egui::Frame::default()
                .fill(egui::Color32::from_rgb(25, 36, 52))
                .inner_margin(8.0)
                .show(ui, |ui| {
                    ui.colored_label(egui::Color32::from_rgb(120, 200, 255), "Status Log");
                    egui::ScrollArea::vertical().max_height(160.0).show(ui, |ui| {
                        for entry in &self.logs {
                            ui.label(entry);
                        }
                    });
                    if self.logs.is_empty() {
                        ui.colored_label(
                            egui::Color32::from_rgb(200, 170, 120),
                            "No log messages yet.",
                        );
                    }
                });

            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button("Validate").clicked() {
                    match self.resolve_and_validate() {
                        Ok(root) => {
                            self.log(format!("Validation OK: {}", root.display()));
                            if let Err(err) = self.refresh_mod_entries(&root) {
                                self.log(format!("Mod refresh failed: {err}"));
                            }
                        }
                        Err(err) => self.log(format!("Validation failed: {err}")),
                    }
                }

                if ui.button("Deploy Profile").clicked() {
                    match self.resolve_and_validate() {
                        Ok(root) => match self.deploy_profile_if_requested(&root, false) {
                            Ok(_) => self.log("Profile deployment complete".to_string()),
                            Err(err) => self.log(format!("Profile deployment failed: {err}")),
                        },
                        Err(err) => self.log(format!("Cannot deploy profile: {err}")),
                    }
                }

                if ui.button("Dry Run").clicked() {
                    if let Err(err) = self.execute_launch_flow(true) {
                        self.log(format!("Dry run failed: {err}"));
                    }
                }

                if ui.button("Launch").clicked() {
                    if let Err(err) = self.execute_launch_flow(false) {
                        self.log(format!("Launch failed: {err}"));
                    }
                }
            });
        });
    }
}

impl LauncherApp {
    fn log(&mut self, msg: String) {
        self.logs.push(msg);
        if self.logs.len() > 500 {
            self.logs.remove(0);
        }
    }

    fn resolve_and_validate(&self) -> Result<PathBuf, String> {
        let root = if self.game_path.trim().is_empty() {
            find_ksp_root_from_steam().ok_or_else(|| {
                "game path is empty and Steam auto-detection failed".to_string()
            })?
        } else {
            PathBuf::from(self.game_path.trim())
        };

        validate_ksp_root(&root, self.exe_name.trim())?;
        Ok(root)
    }

    fn deploy_profile_if_requested(&self, ksp_root: &Path, dry_run: bool) -> Result<(), String> {
        let profile_name = self.profile_name.trim();
        if profile_name.is_empty() {
            return Ok(());
        }

        deploy_profile(profile_name, ksp_root, dry_run)
            .map_err(|e| format!("profile '{profile_name}' error: {e}"))
    }

    fn execute_launch_flow(&mut self, dry_run: bool) -> Result<(), String> {
        let ksp_root = self.resolve_and_validate()?;
        self.log(format!("Using KSP root: {}", ksp_root.display()));

        self.deploy_profile_if_requested(&ksp_root, dry_run)?;
        if !self.profile_name.trim().is_empty() {
            self.log(format!(
                "Profile '{}' {}",
                self.profile_name.trim(),
                if dry_run { "would be deployed" } else { "deployed" }
            ));
        }

        if self.run_ckan {
            run_ckan(
                if self.ckan_exe.trim().is_empty() {
                    None
                } else {
                    Some(PathBuf::from(self.ckan_exe.trim()))
                },
                self.wait_ckan,
                &ksp_root,
                dry_run,
            )?;
            self.log("CKAN step complete".to_string());
        }

        let manifest_hash = generate_lobby_manifest(&ksp_root, dry_run)
            .map_err(|e| format!("failed to generate lobby manifest: {e}"))?;
        self.log(format!("Lobby manifest hash: {manifest_hash}"));

        let exe_path = ksp_root.join(self.exe_name.trim());
        let parsed_args = if self.game_args.trim().is_empty() {
            Vec::new()
        } else {
            shlex::split(&self.game_args).ok_or_else(|| {
                "failed to parse game args. Check quotes in Game Args field.".to_string()
            })?
        };

        if dry_run {
            self.log(format!("[dry-run] would launch: {}", exe_path.display()));
            if !parsed_args.is_empty() {
                self.log(format!("[dry-run] args: {:?}", parsed_args));
            }
            return Ok(());
        }

        Command::new(&exe_path)
            .args(parsed_args)
            .current_dir(&ksp_root)
            .spawn()
            .map_err(|e| format!("failed to launch game: {e}"))?;

        self.log(format!("Launched {}", exe_path.display()));
        Ok(())
    }

    fn refresh_mod_entries(&mut self, ksp_root: &Path) -> Result<(), String> {
        let local_manifest = build_mod_manifest(ksp_root)
            .map_err(|e| format!("cannot build local mod manifest: {e}"))?;
        let local_map: HashMap<String, ModManifestEntry> = local_manifest
            .entries
            .iter()
            .cloned()
            .map(|entry| (entry.path.to_ascii_lowercase(), entry))
            .collect();

        let reference_map = if self.reference_manifest_path.trim().is_empty() {
            HashMap::new()
        } else {
            let manifest_path = PathBuf::from(self.reference_manifest_path.trim());
            let content = fs::read_to_string(&manifest_path)
                .map_err(|e| format!("cannot read reference manifest: {e}"))?;
            let parsed: ModManifest = serde_json::from_str(&content)
                .map_err(|e| format!("invalid reference manifest JSON: {e}"))?;
            parsed
                .entries
                .into_iter()
                .map(|entry| (entry.path.to_ascii_lowercase(), entry))
                .collect()
        };

        let ckan_map = load_ckan_file_to_module_map(ksp_root);

        let mut rows = Vec::new();
        for local in &local_manifest.entries {
            let key = local.path.to_ascii_lowercase();
            let status = match reference_map.get(&key) {
                Some(reference) => {
                    if reference.sha256.eq_ignore_ascii_case(&local.sha256) {
                        ModStatus::Ok
                    } else {
                        ModStatus::Mismatch
                    }
                }
                None => {
                    if reference_map.is_empty() {
                        ModStatus::Ok
                    } else {
                        ModStatus::MissingInReference
                    }
                }
            };
            rows.push(UiModEntry {
                path: local.path.clone(),
                sha256: local.sha256.clone(),
                status,
                ckan_identifier: ckan_map.get(&key).cloned(),
            });
        }

        for (ref_key, reference_entry) in &reference_map {
            if !local_map.contains_key(ref_key) {
                rows.push(UiModEntry {
                    path: reference_entry.path.clone(),
                    sha256: reference_entry.sha256.clone(),
                    status: ModStatus::Mismatch,
                    ckan_identifier: None,
                });
            }
        }

        rows.sort_by(|a, b| a.path.to_ascii_lowercase().cmp(&b.path.to_ascii_lowercase()));
        self.mod_entries = rows;
        self.selected_mod_index = if self.mod_entries.is_empty() {
            None
        } else {
            self.first_warning_index().or(Some(0))
        };
        self.log(format!("Loaded {} mod entries", self.mod_entries.len()));
        Ok(())
    }

    fn first_warning_index(&self) -> Option<usize> {
        self.mod_entries
            .iter()
            .position(|m| m.status != ModStatus::Ok)
    }

    fn remove_mod_from_ckan(&self, ksp_root: &Path, module_id: &str) -> Result<(), String> {
        let ckan_exe = if self.ckan_exe.trim().is_empty() {
            find_ckan_exe().ok_or_else(|| "CKAN.exe not found. Set CKAN path first.".to_string())?
        } else {
            PathBuf::from(self.ckan_exe.trim())
        };

        if !ckan_exe.is_file() {
            return Err(format!("CKAN executable not found: {}", ckan_exe.display()));
        }

        let status = Command::new(&ckan_exe)
            .arg("remove")
            .arg(module_id)
            .arg("--headless")
            .current_dir(ksp_root)
            .status()
            .map_err(|e| format!("failed to launch CKAN remove: {e}"))?;

        if !status.success() {
            return Err(format!("CKAN remove exited with {}", status));
        }

        Ok(())
    }
}

fn validate_ksp_root(ksp_root: &Path, exe_name: &str) -> Result<(), String> {
    if !ksp_root.is_dir() {
        return Err(format!("game path is not a directory: {}", ksp_root.display()));
    }

    let game_data = ksp_root.join("GameData");
    if !game_data.is_dir() {
        return Err(format!(
            "missing GameData directory under {}",
            ksp_root.display()
        ));
    }

    let exe_path = ksp_root.join(exe_name);
    if !exe_path.is_file() {
        return Err(format!("missing game executable: {}", exe_path.display()));
    }

    Ok(())
}

fn deploy_profile(profile_name: &str, ksp_root: &Path, dry_run: bool) -> io::Result<()> {
    let launcher_dir = launcher_root_dir()?;
    let src = launcher_dir
        .join("profiles")
        .join(profile_name)
        .join("GameData")
        .join("VladMultiplayer");

    if !src.is_dir() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!("profile source not found: {}", src.display()),
        ));
    }

    let dst = ksp_root.join("GameData").join("VladMultiplayer");

    if dry_run {
        return Ok(());
    }

    if dst.exists() {
        fs::remove_dir_all(&dst)?;
    }
    fs::create_dir_all(&dst)?;
    copy_dir_recursive(&src, &dst)?;

    Ok(())
}

fn run_ckan(
    explicit_ckan_exe: Option<PathBuf>,
    wait_ckan: bool,
    ksp_root: &Path,
    dry_run: bool,
) -> Result<(), String> {
    let ckan_exe = if let Some(path) = explicit_ckan_exe {
        path
    } else {
        find_ckan_exe().ok_or_else(|| {
            "CKAN requested but CKAN.exe not found. Set it manually in the launcher.".to_string()
        })?
    };

    if !ckan_exe.is_file() {
        return Err(format!("CKAN executable not found: {}", ckan_exe.display()));
    }

    if dry_run {
        return Ok(());
    }

    let mut cmd = Command::new(&ckan_exe);
    cmd.current_dir(ksp_root);

    if wait_ckan {
        cmd.status()
            .map_err(|e| format!("failed to launch CKAN: {e}"))?;
    } else {
        cmd.spawn()
            .map_err(|e| format!("failed to launch CKAN: {e}"))?;
    }

    Ok(())
}

fn launcher_root_dir() -> io::Result<PathBuf> {
    let exe = env::current_exe()?;
    let exe_dir = exe.parent().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::Other,
            "could not resolve launcher executable directory",
        )
    })?;

    let debug_candidate = exe_dir.join("..").join("..");
    if debug_candidate.join("Cargo.toml").is_file() {
        return Ok(debug_candidate.canonicalize()?);
    }

    Ok(exe_dir.to_path_buf())
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> io::Result<()> {
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let src_path = entry.path();
        let dst_path = dst.join(entry.file_name());

        if src_path.is_dir() {
            fs::create_dir_all(&dst_path)?;
            copy_dir_recursive(&src_path, &dst_path)?;
        } else if src_path.is_file() {
            if let Some(parent) = dst_path.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::copy(&src_path, &dst_path)?;
        }
    }

    Ok(())
}

fn generate_lobby_manifest(ksp_root: &Path, dry_run: bool) -> io::Result<String> {
    let manifest = build_mod_manifest(ksp_root)?;
    let game_data = ksp_root.join("GameData");

    let json = serde_json::to_string_pretty(&manifest)
        .map_err(|e| io::Error::new(io::ErrorKind::Other, e.to_string()))?;
    let hash = hash_bytes(json.as_bytes());

    if !dry_run {
        let output_path = game_data
            .join("VladMultiplayer")
            .join("vmp-mod-manifest.json");
        if let Some(parent) = output_path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(output_path, json)?;
    }

    Ok(hash)
}

fn build_mod_manifest(ksp_root: &Path) -> io::Result<ModManifest> {
    let game_data = ksp_root.join("GameData");
    let mut entries = Vec::new();
    collect_mod_manifest_entries(&game_data, &game_data, &mut entries)?;
    entries.sort_by(|a, b| a.path.cmp(&b.path));

    let generated_at_unix = std::time::SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    Ok(ModManifest {
        generated_at_unix,
        entries,
    })
}

fn collect_mod_manifest_entries(
    root: &Path,
    current: &Path,
    entries: &mut Vec<ModManifestEntry>,
) -> io::Result<()> {
    for entry in fs::read_dir(current)? {
        let entry = entry?;
        let path = entry.path();

        if path.is_dir() {
            collect_mod_manifest_entries(root, &path, entries)?;
            continue;
        }

        if !path.is_file() {
            continue;
        }

        let relative = match path.strip_prefix(root) {
            Ok(rel) => rel.to_string_lossy().replace('\\', "/"),
            Err(_) => continue,
        };

        let lower = relative.to_ascii_lowercase();
        if lower.starts_with("squad/") || lower.starts_with("squadexpansion/") || !lower.ends_with(".dll")
        {
            continue;
        }

        let metadata = fs::metadata(&path)?;
        let modified_unix = metadata
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);

        let file_hash = hash_file(&path)?;
        entries.push(ModManifestEntry {
            path: relative,
            sha256: file_hash,
            size: metadata.len(),
            modified_unix,
        });
    }

    Ok(())
}

fn load_ckan_file_to_module_map(ksp_root: &Path) -> HashMap<String, String> {
    let registry_path = ksp_root.join("CKAN").join("registry.json");
    let mut map = HashMap::new();
    let content = match fs::read_to_string(registry_path) {
        Ok(c) => c,
        Err(_) => return map,
    };
    let root: serde_json::Value = match serde_json::from_str(&content) {
        Ok(v) => v,
        Err(_) => return map,
    };

    let available = match root.get("installed_files").and_then(|v| v.as_object()) {
        Some(obj) => obj,
        None => return map,
    };

    for (module_id, files_value) in available {
        let Some(files) = files_value.as_array() else {
            continue;
        };
        for file in files {
            let Some(path) = file.as_str() else {
                continue;
            };
            let normalized = path
                .replace('\\', "/")
                .trim_start_matches('/')
                .to_ascii_lowercase();
            if normalized.starts_with("gamedata/") && normalized.ends_with(".dll") {
                let rel = normalized.trim_start_matches("gamedata/").to_string();
                map.insert(rel, module_id.clone());
            }
        }
    }

    map
}

fn hash_file(path: &Path) -> io::Result<String> {
    let mut file = fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 8192];

    loop {
        let read = file.read(&mut buf)?;
        if read == 0 {
            break;
        }
        hasher.update(&buf[..read]);
    }

    Ok(format!("{:x}", hasher.finalize()))
}

fn hash_bytes(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    format!("{:x}", hasher.finalize())
}

fn load_server_browser_entries() -> Vec<ServerEntry> {
    let mut servers = Vec::new();
    let mut current_name = String::new();

    let launcher_root = match launcher_root_dir() {
        Ok(path) => path,
        Err(_) => return servers,
    };
    let candidates = [
        launcher_root.join("..").join("MasterServersList").join("DedicatedServersList.txt"),
        launcher_root.join("..").join("MasterServersList").join("MasterServersList.txt"),
        launcher_root.join("MasterServersList").join("DedicatedServersList.txt"),
        launcher_root.join("MasterServersList").join("MasterServersList.txt"),
    ];

    for file in candidates {
        if !file.is_file() {
            continue;
        }
        if let Ok(content) = fs::read_to_string(&file) {
            for raw in content.lines() {
                let line = raw.trim();
                if line.is_empty() {
                    continue;
                }
                if line.starts_with('#') {
                    current_name = line.trim_start_matches('#').trim().to_string();
                    continue;
                }
                if !line.contains(':') {
                    continue;
                }
                let mut parts = line.split('|');
                let address = parts.next().unwrap_or("").trim().to_string();
                if address.is_empty() {
                    continue;
                }
                let version = parts
                    .next()
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());
                let password_required = parts
                    .next()
                    .map(|s| s.trim().eq_ignore_ascii_case("pw"))
                    .unwrap_or(false);
                let name = if current_name.is_empty() {
                    address.clone()
                } else {
                    current_name.clone()
                };
                servers.push(ServerEntry {
                    name,
                    address,
                    version,
                    password_required,
                    compatible: true,
                });
            }
        }
    }

    if servers.is_empty() {
        servers.push(ServerEntry {
            name: "Manual server (edit server lists to add more)".to_string(),
            address: "127.0.0.1:8800".to_string(),
            version: Some("VMP".to_string()),
            password_required: false,
            compatible: true,
        });
    }

    servers
}

fn discover_live_servers(current_mod_version: &str) -> Vec<ServerEntry> {
    let mut discovered: Vec<ServerEntry> = Vec::new();
    let master_servers = load_server_browser_entries();
    for master in master_servers {
        let Some((host, port)) = split_host_port(&master.address) else {
            continue;
        };
        let list_port = port.saturating_add(1);
        let list_items = fetch_master_server_list(&host, list_port);
        for addr in list_items {
            let version = infer_server_version(&addr).or_else(|| Some("LMP".to_string()));
            let compatible = version
                .as_deref()
                .map(|v| v.eq_ignore_ascii_case(current_mod_version))
                .unwrap_or(false);
            discovered.push(ServerEntry {
                name: format!("{} server", host),
                address: addr,
                version,
                password_required: false,
                compatible,
            });
        }
    }

    if discovered.is_empty() {
        let mut fallback = load_server_browser_entries();
        for server in &mut fallback {
            if server.version.is_none() {
                server.version = Some("LMP".to_string());
            }
            server.compatible = server
                .version
                .as_deref()
                .map(|v| v.eq_ignore_ascii_case(current_mod_version))
                .unwrap_or(false);
        }
        return fallback;
    }

    discovered.sort_by(|a, b| a.address.cmp(&b.address));
    discovered.dedup_by(|a, b| a.address.eq_ignore_ascii_case(&b.address));
    discovered
}

fn split_host_port(address: &str) -> Option<(String, u16)> {
    let mut parts = address.split(':');
    let host = parts.next()?.trim().to_string();
    let port = parts.next()?.trim().parse::<u16>().ok()?;
    Some((host, port))
}

fn fetch_master_server_list(host: &str, port: u16) -> Vec<String> {
    let mut list = Vec::new();
    let stream_addr = format!("{host}:{port}");
    let Ok(mut stream) = TcpStream::connect(stream_addr) else {
        return list;
    };

    let request = format!(
        "GET / HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\nUser-Agent: vmp-launcher\r\n\r\n"
    );
    if stream.write_all(request.as_bytes()).is_err() {
        return list;
    }

    let mut response = String::new();
    if stream.read_to_string(&mut response).is_err() {
        return list;
    }

    let body = response
        .split("\r\n\r\n")
        .nth(1)
        .unwrap_or("")
        .replace('\r', "");
    for line in body.lines() {
        let cleaned = line.trim();
        if cleaned.is_empty() || cleaned.starts_with('#') {
            continue;
        }
        if cleaned.contains(':') {
            list.push(cleaned.to_string());
        }
    }

    list
}

fn infer_server_version(address: &str) -> Option<String> {
    let lower = address.to_ascii_lowercase();
    if lower.contains("vmp") {
        Some("VMP".to_string())
    } else if lower.contains("lmp") || lower.contains("luna") {
        Some("LMP".to_string())
    } else {
        None
    }
}

#[cfg(windows)]
fn find_ksp_root_from_steam() -> Option<PathBuf> {
    let steam_root = steam_install_path_from_registry()?;
    let libraries = steam_library_paths(&steam_root);

    const KSP_APP_ID: &str = "220200";

    for lib in libraries {
        let lib_steamapps = lib.join("steamapps");
        let default_path = lib_steamapps.join("common").join("Kerbal Space Program");
        if is_valid_ksp_root(&default_path) {
            return Some(default_path);
        }

        let vdf = lib_steamapps.join("libraryfolders.vdf");
        if let Ok(content) = fs::read_to_string(vdf) {
            if content.contains(&format!("\"{}\"", KSP_APP_ID)) && is_valid_ksp_root(&default_path) {
                return Some(default_path);
            }
        }
    }

    None
}

#[cfg(not(windows))]
fn find_ksp_root_from_steam() -> Option<PathBuf> {
    None
}

#[cfg(windows)]
fn steam_install_path_from_registry() -> Option<PathBuf> {
    use winreg::enums::*;
    use winreg::RegKey;

    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);

    let keys = [
        (HKEY_CURRENT_USER, "Software\\Valve\\Steam", "SteamPath"),
        (HKEY_LOCAL_MACHINE, "SOFTWARE\\WOW6432Node\\Valve\\Steam", "InstallPath"),
        (HKEY_LOCAL_MACHINE, "SOFTWARE\\Valve\\Steam", "InstallPath"),
    ];

    for (hive, subkey, value) in keys {
        let reg = match hive {
            HKEY_CURRENT_USER => &hkcu,
            _ => &hklm,
        };

        if let Ok(key) = reg.open_subkey(subkey) {
            if let Ok(path_str) = key.get_value::<String, _>(value) {
                let path = PathBuf::from(path_str);
                if path.is_dir() {
                    return Some(path);
                }
            }
        }
    }

    None
}

#[cfg(not(windows))]
fn steam_install_path_from_registry() -> Option<PathBuf> {
    None
}

#[cfg(windows)]
fn steam_library_paths(steam_root: &Path) -> Vec<PathBuf> {
    let mut libs = vec![steam_root.to_path_buf()];

    let vdf_path = steam_root.join("steamapps").join("libraryfolders.vdf");
    if let Ok(content) = fs::read_to_string(vdf_path) {
        for raw_line in content.lines() {
            let line = raw_line.trim();
            if !line.contains("\"path\"") {
                continue;
            }

            let quotes: Vec<usize> = line.match_indices('"').map(|(idx, _)| idx).collect();
            if quotes.len() >= 4 {
                let value_start = quotes[2] + 1;
                let value_end = quotes[3];
                if value_end > value_start && value_end <= line.len() {
                    let escaped = &line[value_start..value_end];
                    let unescaped = escaped.replace("\\\\", "\\");
                    let path = PathBuf::from(unescaped);
                    if path.is_dir() && !libs.contains(&path) {
                        libs.push(path);
                    }
                }
            }
        }
    }

    libs
}

#[cfg(not(windows))]
fn steam_library_paths(_steam_root: &Path) -> Vec<PathBuf> {
    vec![]
}

fn is_valid_ksp_root(path: &Path) -> bool {
    path.join("GameData").is_dir() && path.join("KSP_x64.exe").is_file()
}

fn find_ckan_exe() -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();

    if let Ok(appdata) = env::var("LOCALAPPDATA") {
        candidates.push(PathBuf::from(appdata).join("CKAN").join("CKAN.exe"));
    }

    if let Ok(program_files) = env::var("ProgramFiles") {
        candidates.push(PathBuf::from(program_files).join("CKAN").join("CKAN.exe"));
    }

    if let Ok(program_files_x86) = env::var("ProgramFiles(x86)") {
        candidates.push(PathBuf::from(program_files_x86).join("CKAN").join("CKAN.exe"));
    }

    for path in candidates {
        if path.is_file() {
            return Some(path);
        }
    }

    None
}
