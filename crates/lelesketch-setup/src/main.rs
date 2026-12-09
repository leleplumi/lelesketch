//! Windows per-user GUI installer and uninstaller for `lelesketch`.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::fs;
#[cfg(feature = "bundled")]
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use eframe::egui::{self, Color32, CornerRadius, Stroke, Vec2};
#[cfg(feature = "bundled")]
use flate2::read::GzDecoder;
use lelesketch_core::decode_image_bytes;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const BG_PANEL: Color32 = Color32::from_rgb(30, 32, 38);
const BG_CARD: Color32 = Color32::from_rgb(23, 25, 30);
const BORDER_SUBTLE: Color32 = Color32::from_rgb(58, 62, 72);
const ACCENT_BLUE: Color32 = Color32::from_rgb(61, 174, 233);
const TEXT_PRIMARY: Color32 = Color32::from_rgb(235, 238, 245);
const TEXT_MUTED: Color32 = Color32::from_rgb(156, 163, 176);

const ICON_PNG: &[u8] = include_bytes!("../../lelesketch-app/assets/icon.png");

#[cfg(feature = "bundled")]
const BUNDLED_EXE_GZ: &[u8] = include_bytes!("../payload/lelesketch.exe.gz");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Lang {
    PtBr,
    En,
}

impl Lang {
    fn detect() -> Self {
        for var in ["LANG", "LC_ALL"] {
            if let Ok(val) = std::env::var(var)
                && val.to_lowercase().contains("pt")
            {
                return Self::PtBr;
            }
        }
        Self::PtBr
    }

    fn tr(self, pt: &'static str, en: &'static str) -> &'static str {
        match self {
            Self::PtBr => pt,
            Self::En => en,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum SetupPhase {
    Ready,
    Installed,
    Uninstalled,
    Error(String),
}

struct SetupApp {
    lang: Lang,
    uninstall_mode: bool,
    install_dir: PathBuf,
    installed_version: Option<String>,
    was_update: bool,
    start_menu_shortcut: bool,
    desktop_shortcut: bool,
    associate_lele: bool,
    launch_after: bool,
    phase: SetupPhase,
    logo_tex: Option<egui::TextureHandle>,
}

impl SetupApp {
    fn new(uninstall_mode: bool) -> Self {
        let install_dir = default_install_dir();
        let installed_version = query_installed_version(&install_dir);
        Self {
            lang: Lang::detect(),
            uninstall_mode,
            install_dir,
            installed_version,
            was_update: false,
            start_menu_shortcut: true,
            desktop_shortcut: true,
            associate_lele: true,
            launch_after: true,
            phase: SetupPhase::Ready,
            logo_tex: None,
        }
    }

    fn is_already_installed(&self) -> bool {
        self.installed_version.is_some() || self.install_dir.join("lelesketch.exe").exists()
    }

    fn ensure_logo(&mut self, ctx: &egui::Context) {
        if self.logo_tex.is_some() {
            return;
        }
        if let Ok(buf) = decode_image_bytes(ICON_PNG) {
            let img = egui::ColorImage::from_rgba_unmultiplied(
                [buf.width() as usize, buf.height() as usize],
                buf.as_bytes(),
            );
            self.logo_tex = Some(ctx.load_texture("setup_logo", img, egui::TextureOptions::LINEAR));
        }
    }

    fn run_install(&mut self) {
        let updating = self.is_already_installed();
        match perform_install(
            &self.install_dir,
            self.start_menu_shortcut,
            self.desktop_shortcut,
            self.associate_lele,
        ) {
            Ok(()) => {
                self.was_update = updating;
                self.installed_version = Some(env!("CARGO_PKG_VERSION").to_owned());
                self.phase = SetupPhase::Installed;
                if self.launch_after {
                    let exe = self.install_dir.join("lelesketch.exe");
                    let _ = Command::new(exe).spawn();
                }
            }
            Err(err) => {
                self.phase = SetupPhase::Error(err);
            }
        }
    }

    fn run_uninstall(&mut self) {
        match perform_uninstall(&self.install_dir) {
            Ok(()) => {
                self.phase = SetupPhase::Uninstalled;
            }
            Err(err) => {
                self.phase = SetupPhase::Error(err);
            }
        }
    }
}

impl eframe::App for SetupApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.ensure_logo(&ctx);

        egui::CentralPanel::default()
            .frame(
                egui::Frame::NONE
                    .fill(BG_PANEL)
                    .inner_margin(egui::Margin::same(18)),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if let Some(tex) = &self.logo_tex {
                        ui.add(
                            egui::Image::new((tex.id(), Vec2::splat(38.0)))
                                .corner_radius(CornerRadius::same(6)),
                        );
                        ui.add_space(10.0);
                    }
                    ui.vertical(|ui| {
                        ui.label(
                            egui::RichText::new(format!(
                                "lelesketch v{}",
                                env!("CARGO_PKG_VERSION")
                            ))
                            .strong()
                            .size(16.0)
                            .color(TEXT_PRIMARY),
                        );
                        let sub = if self.uninstall_mode {
                            self.lang.tr(
                                "Desinstalador do aplicativo",
                                "Application uninstaller",
                            )
                        } else {
                            self.lang.tr(
                                "Instalador oficial para Windows",
                                "Official Windows installer",
                            )
                        };
                        ui.label(egui::RichText::new(sub).size(11.5).color(TEXT_MUTED));
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::TOP), |ui| {
                        let lang_label = match self.lang {
                            Lang::PtBr => "PT-BR",
                            Lang::En => "EN",
                        };
                        if ui.small_button(lang_label).clicked() {
                            self.lang = match self.lang {
                                Lang::PtBr => Lang::En,
                                Lang::En => Lang::PtBr,
                            };
                        }
                    });
                });

                ui.add_space(12.0);
                ui.separator();
                ui.add_space(10.0);

                egui::Frame::NONE
                    .fill(BG_CARD)
                    .stroke(Stroke::new(1.0, BORDER_SUBTLE))
                    .corner_radius(CornerRadius::same(5))
                    .inner_margin(egui::Margin::same(14))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        match &self.phase {
                            SetupPhase::Ready => {
                                ui.label(
                                    egui::RichText::new(self.lang.tr(
                                        "Pasta de instalação:",
                                        "Install location:",
                                    ))
                                    .size(11.5)
                                    .color(TEXT_MUTED),
                                );
                                ui.label(
                                    egui::RichText::new(self.install_dir.display().to_string())
                                        .monospace()
                                        .size(11.0)
                                        .color(TEXT_PRIMARY),
                                );
                                if !self.uninstall_mode && self.is_already_installed() {
                                    let ver = self
                                        .installed_version
                                        .as_deref()
                                        .unwrap_or("existing");
                                    ui.add_space(4.0);
                                    ui.label(
                                        egui::RichText::new(match self.lang {
                                            Lang::PtBr => format!(
                                                "Versão instalada detectada (v{ver}) — seus projetos e configurações serão mantidos."
                                            ),
                                            Lang::En => format!(
                                                "Existing installation detected (v{ver}) — your projects and preferences will be preserved."
                                            ),
                                        })
                                        .size(11.0)
                                        .color(ACCENT_BLUE),
                                    );
                                }
                                ui.add_space(10.0);

                                if self.uninstall_mode {
                                    ui.label(
                                        egui::RichText::new(self.lang.tr(
                                            "Isso removerá o lelesketch, os atalhos e as associações do Windows (seus projetos e configurações serão preservados).",
                                            "This will remove lelesketch, its shortcuts, and Windows file associations (your projects and preferences are preserved).",
                                        ))
                                        .size(12.0)
                                        .color(TEXT_PRIMARY),
                                    );
                                } else {
                                    ui.checkbox(
                                        &mut self.start_menu_shortcut,
                                        self.lang.tr(
                                            "Criar atalho no Menu Iniciar",
                                            "Create Start Menu shortcut",
                                        ),
                                    );
                                    ui.checkbox(
                                        &mut self.desktop_shortcut,
                                        self.lang.tr(
                                            "Criar atalho na Área de Trabalho",
                                            "Create Desktop shortcut",
                                        ),
                                    );
                                    ui.checkbox(
                                        &mut self.associate_lele,
                                        self.lang.tr(
                                            "Associar arquivos .lele ao lelesketch",
                                            "Associate .lele project files with lelesketch",
                                        ),
                                    );
                                    ui.checkbox(
                                        &mut self.launch_after,
                                        self.lang.tr(
                                            "Abrir o lelesketch ao finalizar",
                                            "Launch lelesketch after setup",
                                        ),
                                    );
                                }
                            }
                            SetupPhase::Installed => {
                                let title_txt = if self.was_update {
                                    self.lang.tr("Atualização concluída!", "Update complete!")
                                } else {
                                    self.lang.tr("Instalação concluída!", "Installation complete!")
                                };
                                let desc_txt = if self.was_update {
                                    self.lang.tr(
                                        "O lelesketch foi atualizado mantendo todos os seus dados.",
                                        "lelesketch has been updated with all your data preserved.",
                                    )
                                } else {
                                    self.lang.tr(
                                        "O lelesketch foi instalado e adicionado ao Menu Iniciar.",
                                        "lelesketch has been installed and added to your Start Menu.",
                                    )
                                };
                                ui.label(
                                    egui::RichText::new(title_txt)
                                        .strong()
                                        .size(14.0)
                                        .color(Color32::from_rgb(100, 210, 140)),
                                );
                                ui.add_space(6.0);
                                ui.label(
                                    egui::RichText::new(desc_txt)
                                        .size(12.0)
                                        .color(TEXT_PRIMARY),
                                );
                            }
                            SetupPhase::Uninstalled => {
                                ui.label(
                                    egui::RichText::new(self.lang.tr(
                                        "Desinstalação concluída.",
                                        "Uninstall complete.",
                                    ))
                                    .strong()
                                    .size(14.0)
                                    .color(Color32::from_rgb(100, 210, 140)),
                                );
                                ui.add_space(6.0);
                                ui.label(
                                    egui::RichText::new(self.lang.tr(
                                        "Os arquivos do aplicativo e atalhos foram removidos.",
                                        "Application files and shortcuts have been removed.",
                                    ))
                                    .size(12.0)
                                    .color(TEXT_PRIMARY),
                                );
                            }
                            SetupPhase::Error(err) => {
                                ui.label(
                                    egui::RichText::new(self.lang.tr("Erro", "Error"))
                                        .strong()
                                        .size(14.0)
                                        .color(Color32::from_rgb(235, 110, 110)),
                                );
                                ui.add_space(4.0);
                                ui.label(
                                    egui::RichText::new(err)
                                        .size(11.5)
                                        .color(TEXT_PRIMARY),
                                );
                            }
                        }
                    });

                ui.add_space(14.0);
                ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
                    ui.horizontal(|ui| {
                        match &self.phase {
                            SetupPhase::Ready => {
                                if self.uninstall_mode {
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                egui::RichText::new(
                                                    self.lang.tr("Desinstalar", "Uninstall"),
                                                )
                                                .strong()
                                                .color(Color32::WHITE),
                                            )
                                            .fill(Color32::from_rgb(190, 68, 76))
                                            .min_size(Vec2::new(120.0, 30.0)),
                                        )
                                        .clicked()
                                    {
                                        self.run_uninstall();
                                    }
                                } else {
                                    let action_label = if self.is_already_installed() {
                                        self.lang.tr("Atualizar", "Update")
                                    } else {
                                        self.lang.tr("Instalar", "Install")
                                    };
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                egui::RichText::new(action_label)
                                                    .strong()
                                                    .color(Color32::WHITE),
                                            )
                                            .fill(ACCENT_BLUE)
                                            .min_size(Vec2::new(120.0, 30.0)),
                                        )
                                        .clicked()
                                    {
                                        self.run_install();
                                    }
                                    if self.is_already_installed()
                                        && ui
                                            .add(
                                                egui::Button::new(
                                                    self.lang.tr("Desinstalar", "Uninstall"),
                                                )
                                                .min_size(Vec2::new(100.0, 30.0)),
                                            )
                                            .clicked()
                                    {
                                        self.run_uninstall();
                                    }
                                }
                                if ui
                                    .add(
                                        egui::Button::new(self.lang.tr("Cancelar", "Cancel"))
                                            .min_size(Vec2::new(90.0, 30.0)),
                                    )
                                    .clicked()
                                {
                                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                                }
                            }
                            SetupPhase::Installed | SetupPhase::Uninstalled => {
                                if ui
                                    .add(
                                        egui::Button::new(self.lang.tr("Concluir", "Finish"))
                                            .fill(ACCENT_BLUE)
                                            .min_size(Vec2::new(120.0, 30.0)),
                                    )
                                    .clicked()
                                {
                                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                                }
                            }
                            SetupPhase::Error(_) => {
                                if ui
                                    .add(
                                        egui::Button::new(self.lang.tr("Fechar", "Close"))
                                            .min_size(Vec2::new(100.0, 30.0)),
                                    )
                                    .clicked()
                                {
                                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                                }
                            }
                        }
                    });
                });
            });
    }
}

fn load_setup_icon() -> Option<egui::IconData> {
    let buf = decode_image_bytes(ICON_PNG).ok()?;
    Some(egui::IconData {
        rgba: buf.as_bytes().to_vec(),
        width: buf.width(),
        height: buf.height(),
    })
}

fn default_install_dir() -> PathBuf {
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        return PathBuf::from(local).join("Programs").join("lelesketch");
    }
    PathBuf::from(r"C:\Program Files\lelesketch")
}

fn start_menu_shortcut_path() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|appdata| {
        PathBuf::from(appdata)
            .join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs")
            .join("lelesketch.lnk")
    })
}

fn desktop_shortcut_path() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE")
        .map(|home| PathBuf::from(home).join("Desktop").join("lelesketch.lnk"))
}

fn read_payload_exe_bytes() -> Result<Vec<u8>, String> {
    #[cfg(feature = "bundled")]
    {
        let mut decoder = GzDecoder::new(BUNDLED_EXE_GZ);
        let mut out = Vec::new();
        decoder
            .read_to_end(&mut out)
            .map_err(|e| format!("Failed decompressing bundled payload: {e}"))?;
        Ok(out)
    }
    #[cfg(not(feature = "bundled"))]
    {
        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(Path::to_path_buf))
            .ok_or_else(|| "Cannot resolve installer directory".to_owned())?;
        let sidecar = exe_dir.join("lelesketch.exe");
        if sidecar.exists() {
            return fs::read(&sidecar).map_err(|e| format!("Failed reading lelesketch.exe: {e}"));
        }
        Err("No lelesketch.exe payload found beside installer (build with --features bundled for standalone setup.exe).".to_owned())
    }
}

fn backup_old_path(path: &Path) -> PathBuf {
    let mut os = path.as_os_str().to_os_string();
    os.push(".old");
    PathBuf::from(os)
}

fn write_binary_replacing(target_path: &Path, bytes: &[u8]) -> Result<(), String> {
    let old_path = backup_old_path(target_path);
    let _ = fs::remove_file(&old_path);
    if target_path.exists() {
        fs::rename(target_path, &old_path)
            .map_err(|e| format!("Failed replacing {}: {e}", target_path.display()))?;
    }
    if let Err(err) = fs::write(target_path, bytes) {
        if old_path.exists() {
            let _ = fs::rename(&old_path, target_path);
        }
        return Err(format!("Failed writing {}: {err}", target_path.display()));
    }
    let _ = fs::remove_file(&old_path);
    Ok(())
}

fn copy_binary_replacing(src_path: &Path, target_path: &Path) {
    let old_path = backup_old_path(target_path);
    let _ = fs::remove_file(&old_path);
    if target_path.exists() && fs::rename(target_path, &old_path).is_err() {
        return;
    }
    if fs::copy(src_path, target_path).is_err() && old_path.exists() {
        let _ = fs::rename(&old_path, target_path);
        return;
    }
    let _ = fs::remove_file(&old_path);
}

fn query_installed_version(install_dir: &Path) -> Option<String> {
    let key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\lelesketch";
    if let Ok(out) =
        run_hidden(Command::new("reg.exe").args(["query", key, "/v", "DisplayVersion"]))
        && out.status.success()
    {
        let stdout = String::from_utf8_lossy(&out.stdout);
        for line in stdout.lines() {
            if line.contains("DisplayVersion")
                && let Some(val) = line.split_whitespace().last()
            {
                return Some(val.to_owned());
            }
        }
    }
    install_dir
        .join("lelesketch.exe")
        .exists()
        .then(|| env!("CARGO_PKG_VERSION").to_owned())
}

fn perform_install(
    install_dir: &Path,
    create_start_menu: bool,
    create_desktop: bool,
    associate_lele: bool,
) -> Result<(), String> {
    let exe_bytes = read_payload_exe_bytes()?;
    fs::create_dir_all(install_dir).map_err(|e| {
        format!(
            "Cannot create install directory {}: {e}",
            install_dir.display()
        )
    })?;

    let target_exe = install_dir.join("lelesketch.exe");
    write_binary_replacing(&target_exe, &exe_bytes)?;

    let uninstaller_exe = install_dir.join("uninstall.exe");
    if let Ok(self_exe) = std::env::current_exe()
        && self_exe != uninstaller_exe
    {
        copy_binary_replacing(&self_exe, &uninstaller_exe);
    }

    if create_start_menu && let Some(lnk) = start_menu_shortcut_path() {
        create_windows_shortcut(&lnk, &target_exe, install_dir)?;
    }
    if create_desktop && let Some(lnk) = desktop_shortcut_path() {
        create_windows_shortcut(&lnk, &target_exe, install_dir)?;
    }

    register_uninstaller(install_dir, &target_exe, &uninstaller_exe)?;
    if associate_lele {
        register_lele_association(&target_exe)?;
    }

    Ok(())
}

fn perform_uninstall(install_dir: &Path) -> Result<(), String> {
    if let Some(lnk) = start_menu_shortcut_path() {
        let _ = fs::remove_file(lnk);
    }
    if let Some(lnk) = desktop_shortcut_path() {
        let _ = fs::remove_file(lnk);
    }

    let _ = fs::remove_file(install_dir.join("lelesketch.exe"));
    let _ = fs::remove_file(install_dir.join("lelesketch.exe.old"));
    let _ = fs::remove_file(install_dir.join("uninstall.exe.old"));

    for key in [
        r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\lelesketch",
        r"HKCU\Software\Classes\.lele",
        r"HKCU\Software\Classes\lelesketch.project",
    ] {
        let _ = run_hidden(Command::new("reg.exe").args(["delete", key, "/f"]));
    }

    let uninstaller_path = install_dir.join("uninstall.exe");
    let running_from_install_dir = std::env::current_exe()
        .ok()
        .is_some_and(|p| p == uninstaller_path);

    if running_from_install_dir {
        let dir_str = install_dir.to_string_lossy().to_string();
        let script = format!("ping 127.0.0.1 -n 3 > NUL & rmdir /S /Q \"{dir_str}\"");
        let _ = run_hidden_spawn(Command::new("cmd.exe").args(["/C", &script]));
    } else {
        let _ = fs::remove_dir_all(install_dir);
    }

    Ok(())
}

fn escape_ps_single_quoted(path: &Path) -> String {
    path.to_string_lossy().replace('\'', "''")
}

fn create_windows_shortcut(lnk: &Path, target_exe: &Path, work_dir: &Path) -> Result<(), String> {
    if let Some(parent) = lnk.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Cannot create shortcut folder: {e}"))?;
    }
    let script = format!(
        "$s=(New-Object -ComObject WScript.Shell).CreateShortcut('{}');$s.TargetPath='{}';$s.WorkingDirectory='{}';$s.IconLocation='{},0';$s.Description='lelesketch 2D Animation Studio';$s.Save()",
        escape_ps_single_quoted(lnk),
        escape_ps_single_quoted(target_exe),
        escape_ps_single_quoted(work_dir),
        escape_ps_single_quoted(target_exe),
    );
    let out = run_hidden(Command::new("powershell.exe").args([
        "-NoProfile",
        "-ExecutionPolicy",
        "Bypass",
        "-Command",
        &script,
    ]))?;
    if !out.status.success() {
        return Err(format!(
            "Shortcut creation failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(())
}

fn register_uninstaller(
    install_dir: &Path,
    target_exe: &Path,
    uninstaller_exe: &Path,
) -> Result<(), String> {
    let key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\lelesketch";
    let uninstall_cmd = format!("\"{}\" --uninstall", uninstaller_exe.display());
    let icon_val = format!("{},0", target_exe.display());
    let loc_val = install_dir.to_string_lossy().to_string();

    reg_add(key, Some("DisplayName"), "REG_SZ", "lelesketch")?;
    reg_add(
        key,
        Some("DisplayVersion"),
        "REG_SZ",
        env!("CARGO_PKG_VERSION"),
    )?;
    reg_add(key, Some("Publisher"), "REG_SZ", "leleplumi")?;
    reg_add(key, Some("DisplayIcon"), "REG_SZ", &icon_val)?;
    reg_add(key, Some("InstallLocation"), "REG_SZ", &loc_val)?;
    reg_add(key, Some("UninstallString"), "REG_SZ", &uninstall_cmd)?;
    reg_add(key, Some("NoModify"), "REG_DWORD", "1")?;
    reg_add(key, Some("NoRepair"), "REG_DWORD", "1")?;
    Ok(())
}

fn register_lele_association(target_exe: &Path) -> Result<(), String> {
    let ext_key = r"HKCU\Software\Classes\.lele";
    reg_add(ext_key, None, "REG_SZ", "lelesketch.project")?;

    let prog_key = r"HKCU\Software\Classes\lelesketch.project";
    reg_add(prog_key, None, "REG_SZ", "lelesketch Project")?;

    let icon_key = r"HKCU\Software\Classes\lelesketch.project\DefaultIcon";
    reg_add(
        icon_key,
        None,
        "REG_SZ",
        &format!("{},0", target_exe.display()),
    )?;

    let cmd_key = r"HKCU\Software\Classes\lelesketch.project\shell\open\command";
    reg_add(
        cmd_key,
        None,
        "REG_SZ",
        &format!("\"{}\" \"%1\"", target_exe.display()),
    )?;
    Ok(())
}

fn reg_add(key: &str, name: Option<&str>, kind: &str, value: &str) -> Result<(), String> {
    let mut cmd = Command::new("reg.exe");
    cmd.args(["add", key]);
    match name {
        Some(n) => {
            cmd.args(["/v", n]);
        }
        None => {
            cmd.arg("/ve");
        }
    }
    cmd.args(["/t", kind, "/d", value, "/f"]);
    let out = run_hidden(&mut cmd)?;
    if !out.status.success() {
        return Err(format!(
            "Registry update failed ({key}): {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(())
}

fn run_hidden(cmd: &mut Command) -> Result<std::process::Output, String> {
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd.output()
        .map_err(|e| format!("Failed spawning helper process: {e}"))
}

fn run_hidden_spawn(cmd: &mut Command) -> Result<std::process::Child, String> {
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd.spawn()
        .map_err(|e| format!("Failed spawning background helper: {e}"))
}

fn main() -> eframe::Result<()> {
    let uninstall_mode = std::env::args().any(|a| a == "--uninstall");
    let title = if uninstall_mode {
        "lelesketch — Uninstall"
    } else {
        "lelesketch Setup"
    };
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([460.0, 340.0])
        .with_resizable(false)
        .with_title(title);
    if let Some(icon) = load_setup_icon() {
        viewport = viewport.with_icon(Arc::new(icon));
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        "lelesketch-setup",
        options,
        Box::new(move |_cc| Ok(Box::new(SetupApp::new(uninstall_mode)))),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn write_binary_replacing_overwrites_existing_cleanly() {
        let dir =
            std::env::temp_dir().join(format!("lelesketch_setup_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let target = dir.join("lelesketch.exe");

        write_binary_replacing(&target, b"old-v1").unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"old-v1");

        write_binary_replacing(&target, b"new-v2").unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"new-v2");
        assert!(!backup_old_path(&target).exists());

        let _ = fs::remove_dir_all(&dir);
    }
}
