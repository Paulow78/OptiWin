use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex};

use crate::core::adb::Adb;
use crate::core::cached;
use crate::core::apps::AppsCatalog;
use crate::core::cleaner::{Cleaner, DiskAnalyzer, DuplicateFinder};
use crate::core::common::{
    CancelToken, Fmt, Job, JobEvent, Native, Os, Paths, Store, APP_VERSION,
};
use crate::core::github_tools::GitHubTools;
use crate::core::metrics::{Metrics, TopProcesses};
use crate::core::pc_profile::{PcProfile, PcProfiles, PlanItem};
use crate::core::phone_optimizer::{PhoneInfo, PhoneOptimizer};
use crate::core::startup::StartupManager;
use crate::core::sysinfo::{Health, SysInfo};
use crate::core::perf::Memo;
use crate::core::tools::{Dns, MaintenanceSchedule, PowerPlans, Tools};
use crate::core::tv_optimizer::{TvInfo, TvOptimizer};
use crate::core::tweak_catalog::{
    TweakCatalog, CATEGORIES, PERSONALIZE_GROUPS, PRESET_CLASSIC, PRESET_DEV, PRESET_ZEN,
    WIZARD_DEBLOAT, WIZARD_DESKTOP, WIZARD_UPDATES,
};
use crate::core::tweaks::{Effect, Prof, TweakEngine};
use crate::core::updater::{UpdateInfo, Updater};
use crate::core::usb::{
    hop_readiness, BootableWriter, CustomIsoOptions, EsdFile, FlashOptions, Hashing,
    ImageCustomizer, IsoBuilder, IsoProbe, Multiboot, RawImage, WinDownload,
};
use crate::core::wallpaper::WallpaperTheme;

pub type EmitFn = Arc<dyn Fn(Value) + Send + Sync>;

#[derive(Deserialize)]
pub struct IpcRequest {
    pub id: u64,
    pub cmd: String,
    #[serde(default)]
    pub payload: Value,
}

#[derive(Serialize)]
struct IpcResponse {
    #[serde(rename = "type")]
    kind: &'static str,
    id: u64,
    ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    data: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

static JOB_SEQ: AtomicU64 = AtomicU64::new(1);
static ACTIVE_JOBS: LazyLock<Mutex<HashMap<u64, CancelToken>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

#[derive(Default)]
struct SessionCache {
    adb_exe: Option<PathBuf>,
    tv_serial: Option<String>,
    tv_info: Option<TvInfo>,
    phone_serial: Option<String>,
    phone_info: Option<PhoneInfo>,
    esd_files: Vec<EsdFile>,
    pending_update: Option<UpdateInfo>,
    last_profile: Option<PcProfile>,
}

static SESSION: LazyLock<Mutex<SessionCache>> = LazyLock::new(|| Mutex::new(SessionCache::default()));

/// Dispatche une requête IPC sur un thread de travail pour ne jamais bloquer WebView2.
pub fn handle_message(raw: &str, emit: EmitFn, on_theme_change: Arc<dyn Fn(bool) + Send + Sync>) {
    let req: IpcRequest = match serde_json::from_str(raw) {
        Ok(r) => r,
        Err(e) => {
            emit(json!({ "type": "error", "error": format!("IPC invalide : {}", e) }));
            return;
        }
    };
    std::thread::spawn(move || {
        let t0 = std::time::Instant::now();
        let res = dispatch(&req.cmd, req.payload, emit.clone(), on_theme_change);
        crate::core::perf::Perf::ipc(&req.cmd, t0.elapsed().as_millis());
        let resp = match res {
            Ok(data) => IpcResponse {
                kind: "rpc",
                id: req.id,
                ok: true,
                data: Some(data),
                error: None,
            },
            Err(err) => IpcResponse {
                kind: "rpc",
                id: req.id,
                ok: false,
                data: None,
                error: Some(err),
            },
        };
        if let Ok(val) = serde_json::to_value(resp) {
            emit(val);
        }
    });
}

fn spawn_job<F>(title: &str, emit: EmitFn, work: F) -> Value
where
    F: FnOnce(Job) -> Result<Value, String> + Send + 'static,
{
    let job_id = JOB_SEQ.fetch_add(1, Ordering::Relaxed);
    let emit_ev = emit.clone();
    let cb = Arc::new(move |ev: JobEvent| {
        emit_ev(json!({
            "type": "job_event",
            "job_id": job_id,
            "event": ev,
        }));
    });
    let job = Job::new(Some(cb));
    if let Ok(mut g) = ACTIVE_JOBS.lock() {
        g.insert(job_id, job.token.clone());
    }
    let title_s = title.to_string();
    std::thread::spawn(move || {
        let out = work(job.clone());
        if let Ok(mut g) = ACTIVE_JOBS.lock() {
            g.remove(&job_id);
        }
        match out {
            Ok(result) => {
                let summary = job.summary();
                emit(json!({
                    "type": "job_done",
                    "job_id": job_id,
                    "ok": true,
                    "title": title_s,
                    "summary": if summary.is_empty() { "Terminé.".to_string() } else { summary },
                    "result": result,
                }));
            }
            Err(err) => {
                emit(json!({
                    "type": "job_done",
                    "job_id": job_id,
                    "ok": false,
                    "title": title_s,
                    "error": err,
                }));
            }
        }
    });
    json!({ "job_id": job_id, "title": title })
}

fn str_arg(p: &Value, k: &str) -> String {
    p.get(k)
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string()
}

fn bool_arg(p: &Value, k: &str, def: bool) -> bool {
    p.get(k).and_then(|v| v.as_bool()).unwrap_or(def)
}

fn vec_str_arg(p: &Value, k: &str) -> Vec<String> {
    p.get(k)
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(|s| s.to_string()))
                .collect()
        })
        .unwrap_or_default()
}

fn dispatch(
    cmd: &str,
    p: Value,
    emit: EmitFn,
    on_theme_change: Arc<dyn Fn(bool) + Send + Sync>,
) -> Result<Value, String> {
    if bool_arg(&p, "refresh", false) {
        cached::invalidate_for(cmd);
    }
    match cmd {
        // ─────────────── Boot & App Shell ───────────────
        "boot_info" => {
            let dark_setting = Store::setting("theme");
            let is_dark = match dark_setting.as_deref() {
                Some("dark") => true,
                Some("light") => false,
                _ => WallpaperTheme::system_prefers_dark(),
            };
            let lightweight = Store::setting("ui.lightweight").as_deref() == Some("1");
            let palette = WallpaperTheme::resolve(is_dark, lightweight);
            Ok(json!({
                "version": APP_VERSION,
                "is_admin": Os::is_admin(),
                "is_dark": is_dark,
                "lightweight": lightweight,
                "auto_update": Updater::auto_enabled(),
                "palette": palette,
                "machine": SysInfo::current().machine,
                "logs_dir": Paths::logs().to_string_lossy(),
                "data_dir": Paths::data().to_string_lossy(),
            }))
        }

        "set_theme" => {
            let dark = bool_arg(&p, "dark", true);
            Store::set_setting("theme", Some(if dark { "dark" } else { "light" }));
            on_theme_change(dark);
            let lightweight = Store::setting("ui.lightweight").as_deref() == Some("1");
            Ok(json!({
                "is_dark": dark,
                "palette": WallpaperTheme::resolve(dark, lightweight)
            }))
        }

        "set_lightweight" => {
            let lw = bool_arg(&p, "lightweight", false);
            Store::set_setting("ui.lightweight", if lw { Some("1") } else { None });
            let is_dark = Store::setting("theme").as_deref() != Some("light");
            Ok(json!({
                "lightweight": lw,
                "palette": WallpaperTheme::resolve(is_dark, lw)
            }))
        }

        "set_glass_mode" => {
            let mode = str_arg(&p, "mode");
            WallpaperTheme::set_mode(&mode);
            let is_dark = Store::setting("theme").as_deref() != Some("light");
            let lw = Store::setting("ui.lightweight").as_deref() == Some("1");
            Ok(json!({ "palette": WallpaperTheme::resolve(is_dark, lw) }))
        }

        "refresh_glass" => {
            WallpaperTheme::invalidate();
            let is_dark = Store::setting("theme").as_deref() != Some("light");
            let lw = Store::setting("ui.lightweight").as_deref() == Some("1");
            Ok(json!({ "palette": WallpaperTheme::resolve(is_dark, lw) }))
        }

        "relaunch_admin" => {
            Native::launch_exe(&Paths::exe(), Some("--elevated"), true)?;
            Ok(json!({ "launched": true }))
        }

        "open_url" => {
            let url = str_arg(&p, "url");
            if url.starts_with("https://") || url.starts_with("ms-settings:") || url == "diskmgmt.msc" {
                Native::open_shell(&url)?;
            } else {
                return Err("URL non autorisée.".to_string());
            }
            Ok(json!({ "ok": true }))
        }

        "open_path" => {
            let path = str_arg(&p, "path");
            if path.is_empty() {
                return Err("Chemin vide.".into());
            }
            Native::open_shell(&path)?;
            Ok(json!({ "ok": true }))
        }

        "reveal_path" => {
            let path = str_arg(&p, "path");
            if !path.is_empty() {
                Native::reveal_in_explorer(Path::new(&path));
            }
            Ok(json!({ "ok": true }))
        }

        "job_cancel" => {
            let jid = p.get("job_id").and_then(|v| v.as_u64()).unwrap_or(0);
            if let Ok(g) = ACTIVE_JOBS.lock() {
                if let Some(tok) = g.get(&jid) {
                    tok.cancel();
                }
            }
            Ok(json!({ "cancelled": true }))
        }

        // ─────────────── Native Dialogs ───────────────
        "pick_file" => {
            let title = str_arg(&p, "title");
            let ext = str_arg(&p, "ext");
            let multi = bool_arg(&p, "multi", false);
            Ok(pick_file_dialog(&title, &ext, multi))
        }

        "pick_save" => {
            let title = str_arg(&p, "title");
            let ext = str_arg(&p, "ext");
            let default_name = str_arg(&p, "default_name");
            Ok(pick_save_dialog(&title, &ext, &default_name))
        }

        "pick_folder" => {
            let title = str_arg(&p, "title");
            Ok(pick_folder_dialog(&title))
        }

        // ─────────────── 1. Accueil (Home) ───────────────
        "home_data" => {
            let snap = SysInfo::current_best();
            let s = &snap;
            let rec = SysInfo::recommended_profile(s);
            let prof_tweaks = TweakCatalog::for_profile(rec);
            // Les trois lectures indépendantes tournent en parallèle.
            let (missing, startup_on, wireless) = std::thread::scope(|sc| {
                let st = sc.spawn(|| cached::startup().iter().filter(|i| i.is_on).count());
                let wl = sc.spawn(cached::wireless);
                let missing = prof_tweaks.iter().filter(|t| !t.is_applied()).count();
                (missing, st.join().unwrap_or(0), wl.join().unwrap_or_default())
            });
            // L'estimation de l'espace récupérable n'est jamais attendue : elle est calculée en arrière-plan
            // au lancement et compte dès qu'elle est prête.
            let cleanable = if bool_arg(&p, "fast", false) {
                0
            } else {
                cached::clean_estimate_ready().unwrap_or(0)
            };
            let health = Health::compute(s, cleanable, startup_on, missing);
            let (ram_pct, ram_used, ram_total) = SysInfo::read_memory();
            let (free_d, total_d) = SysInfo::system_drive_space();
            let last_clean = Cleaner::last_cleanup().map(|h| format!("{} ({})", h.action, Fmt::when(&h.when)));
            let battery = SysInfo::read_battery().map(|(pct, ac, chg)| {
                json!({
                    "percent": pct,
                    "plugged": ac,
                    "charging": chg,
                    "text": format!("{} % — {}", pct, if chg { "en charge" } else if ac { "sur secteur" } else { "sur batterie" })
                })
            });
            Ok(json!({
                "sys": s,
                "health": health,
                "recommended_profile": rec.key(),
                "recommended_name": SysInfo::profile_name(rec),
                "recommended_reason": SysInfo::profile_reason(s, rec),
                "recommended_total": prof_tweaks.len(),
                "recommended_missing": missing,
                "cleanable_bytes": cleanable,
                "cleanable_text": Fmt::size(cleanable),
                "startup_on": startup_on,
                "ram_pct": ram_pct,
                "ram_used_text": Fmt::size(ram_used),
                "ram_total_text": Fmt::size(ram_total),
                "disk_free_text": Fmt::size(free_d),
                "disk_used_pct": if total_d > 0 { ((total_d - free_d) as f64 * 100.0 / total_d as f64).round() } else { 0.0 },
                "disk_total_text": Fmt::size(total_d),
                "uptime_text": Fmt::span(SysInfo::uptime()),
                "last_cleanup": last_clean,
                "backups_count": Store::backup_ids().len(),
                "weekly_active": Tools::weekly_installed(),
                "wireless": wireless,
                "battery": battery,
            }))
        }

        "live_meters" => {
            let cpu = SysInfo::cpu_load();
            let (ram_pct, ram_used, ram_total) = SysInfo::read_memory();
            Ok(json!({
                "cpu": (cpu * 10.0).round() / 10.0,
                "ram_pct": ram_pct,
                "ram_used": Fmt::size(ram_used),
                "ram_total": Fmt::size(ram_total),
                "uptime": Fmt::span(SysInfo::uptime()),
            }))
        }

        // ─────────────── 2. Optimiser (Tweaks) ───────────────
        "tweaks_list" => {
            let s = SysInfo::current();
            let rec = SysInfo::recommended_profile(s);
            let tweaks: Vec<_> = TweakCatalog::all()
                .iter()
                .filter(|t| t.is_supported())
                .map(|t| t.to_dto())
                .collect();
            let applied_map: HashMap<&str, bool> = tweaks
                .iter()
                .map(|d| (d.id.as_str(), d.is_applied))
                .collect();
            let profiles: Vec<Value> = [
                (Prof::OLD_PC, "Vieux PC", "Allège effets, services et tâches de fond"),
                (Prof::FRESH, "Fraîchement installé", "Retire pub, Bing, Copilot et nuisances"),
                (Prof::GAMING, "Jeux", "Mode Jeu, HAGS, VRR, souris précise, coupe DVR"),
                (Prof::LAPTOP, "Portable", "Réduit l'activité de fond pour l'autonomie"),
                (Prof::PRIVACY, "Confidentialité", "Coupe télémétrie, pubs, suivi et IA cloud"),
            ]
            .iter()
            .map(|(prof, name, desc)| {
                let list = TweakCatalog::for_profile(*prof);
                let todo = list
                    .iter()
                    .filter(|t| !applied_map.get(t.id).copied().unwrap_or(false))
                    .count();
                json!({
                    "key": prof.key(),
                    "name": name,
                    "desc": desc,
                    "recommended": *prof == rec,
                    "total": list.len(),
                    "todo": todo,
                })
            })
            .collect();
            Ok(json!({
                "categories": CATEGORIES,
                "profiles": profiles,
                "tweaks": tweaks,
                "backups_count": Store::backup_ids().len(),
            }))
        }

        "tweak_toggle" => {
            let id = str_arg(&p, "id");
            let enable = bool_arg(&p, "enable", true);
            let t = TweakCatalog::by_id(&id).ok_or_else(|| "Réglage introuvable.".to_string())?;
            if enable {
                TweakEngine::apply(t)?;
            } else {
                TweakEngine::revert(t)?;
            }
            Ok(json!({
                "tweak": t.to_dto(),
                "needs_explorer": t.effect == Effect::Explorer,
                "backups_count": Store::backup_ids().len(),
            }))
        }

        "profile_preview" => {
            let key = str_arg(&p, "profile");
            let prof = Prof::from_key(&key).ok_or_else(|| "Profil inconnu.".to_string())?;
            let list: Vec<_> = TweakCatalog::for_profile(prof)
                .into_iter()
                .map(|t| t.to_dto())
                .collect();
            Ok(json!({
                "key": key,
                "name": SysInfo::profile_name(prof),
                "items": list,
            }))
        }

        "tweaks_apply_batch" => {
            let title = str_arg(&p, "title");
            let ids = vec_str_arg(&p, "ids");
            let restore_point = bool_arg(&p, "restore_point", false);
            let title_eff = if title.is_empty() {
                "Application des réglages".to_string()
            } else {
                title
            };
            Ok(spawn_job(&title_eff, emit, move |job| {
                let todo: Vec<_> = ids
                    .iter()
                    .filter_map(|id| TweakCatalog::by_id(id))
                    .filter(|t| t.is_supported() && t.can_toggle() && !t.is_applied())
                    .collect();
                if todo.is_empty() {
                    job.set_summary("Tous ces réglages sont déjà appliqués.");
                    return Ok(json!({ "ok": 0, "ko": 0, "needs_explorer": false }));
                }
                if restore_point {
                    job.status("Création d'un point de restauration");
                    TweakEngine::create_restore_point("Avant profil OptiTech", &|l| job.log(l));
                }
                let mut ok = 0usize;
                let mut ko = 0usize;
                let mut need_exp = false;
                Store::begin_batch();
                for (i, t) in todo.iter().enumerate() {
                    if job.token.is_cancelled() {
                        break;
                    }
                    job.status(t.title);
                    job.progress(100.0 * i as f64 / todo.len() as f64);
                    match TweakEngine::apply(t) {
                        Ok(()) => {
                            ok += 1;
                            if t.effect == Effect::Explorer {
                                need_exp = true;
                            }
                        }
                        Err(e) => {
                            ko += 1;
                            job.log(format!("  {} : {}", t.title, e));
                        }
                    }
                }
                Store::end_batch();
                job.progress(100.0);
                let mut sum = Fmt::n(ok, "réglage appliqué", None);
                if ko > 0 {
                    sum.push_str(&format!(", {} ignoré(s)", ko));
                }
                if need_exp {
                    sum.push_str(". Cliquez sur « Redémarrer l'Explorateur » pour tout voir immédiatement.");
                } else {
                    sum.push('.');
                }
                job.set_summary(sum);
                Ok(json!({ "ok": ok, "ko": ko, "needs_explorer": need_exp }))
            }))
        }

        "tweaks_revert_ids" => {
            let title = str_arg(&p, "title");
            let ids = vec_str_arg(&p, "ids");
            let title_eff = if title.is_empty() {
                "Rétablissement des réglages".to_string()
            } else {
                title
            };
            Ok(spawn_job(&title_eff, emit, move |job| {
                let targets: Vec<_> = ids
                    .iter()
                    .filter_map(|id| TweakCatalog::by_id(id))
                    .filter(|t| t.can_toggle() && Store::has_backup(t.id))
                    .collect();
                let mut ok = 0usize;
                Store::begin_batch();
                for (i, t) in targets.iter().enumerate() {
                    if job.token.is_cancelled() {
                        break;
                    }
                    job.status(t.title);
                    job.progress(100.0 * i as f64 / targets.len().max(1) as f64);
                    match TweakEngine::revert(t) {
                        Ok(()) => ok += 1,
                        Err(e) => job.log(format!("  {} : {}", t.title, e)),
                    }
                }
                Store::end_batch();
                job.progress(100.0);
                job.set_summary(format!("{}.", Fmt::n(ok, "réglage rétabli", None)));
                Ok(json!({ "ok": ok }))
            }))
        }

        "tweaks_revert_all" => Ok(spawn_job("Annulation de tous les réglages OptiTech", emit, move |job| {
            let ids = Store::backup_ids();
            let mut ok = 0usize;
            Store::begin_batch();
            for (i, id) in ids.iter().enumerate() {
                if job.token.is_cancelled() {
                    break;
                }
                if let Some(t) = TweakCatalog::by_id(id) {
                    if !t.can_toggle() {
                        continue;
                    }
                    job.status(t.title);
                    job.progress(100.0 * i as f64 / ids.len().max(1) as f64);
                    match TweakEngine::revert(t) {
                        Ok(()) => ok += 1,
                        Err(e) => job.log(format!("  {} : {}", t.title, e)),
                    }
                }
            }
            Store::end_batch();
            job.progress(100.0);
            job.set_summary(format!("{}.", Fmt::n(ok, "réglage annulé", None)));
            Ok(json!({ "ok": ok }))
        })),

        "restart_explorer" => {
            TweakEngine::restart_explorer();
            Ok(json!({ "ok": true }))
        }

        // ─────────────── 3. Personnalisation ───────────────
        "personalize_data" => {
            let groups: Vec<Value> = PERSONALIZE_GROUPS
                .iter()
                .map(|(title, ids)| {
                    let items: Vec<_> = ids
                        .iter()
                        .filter_map(|id| TweakCatalog::by_id(id))
                        .filter(|t| t.is_supported())
                        .map(|t| t.to_dto())
                        .collect();
                    json!({ "title": title, "items": items })
                })
                .collect();
            let is_dark = Store::setting("theme").as_deref() != Some("light");
            let lw = Store::setting("ui.lightweight").as_deref() == Some("1");
            Ok(json!({
                "groups": groups,
                "presets": {
                    "zen": PRESET_ZEN,
                    "dev": PRESET_DEV,
                    "classic": PRESET_CLASSIC,
                },
                "wizard": {
                    "debloat": WIZARD_DEBLOAT,
                    "desktop": WIZARD_DESKTOP,
                    "updates": WIZARD_UPDATES,
                },
                "modules": GitHubTools::win_modules(),
                "palette": WallpaperTheme::resolve(is_dark, lw),
            }))
        }

        "module_run" => {
            let id = str_arg(&p, "id");
            let mods = GitHubTools::win_modules();
            let m = mods
                .into_iter()
                .find(|x| x.id == id)
                .ok_or_else(|| "Module introuvable.".to_string())?;
            if let Some(existing) = m.installed_path {
                Native::launch_exe(Path::new(&existing), None, false)?;
                return Ok(json!({ "launched": true, "name": m.name }));
            }
            if m.is_portable_zip {
                let name = m.name.clone();
                return Ok(spawn_job(&format!("Installation portable : {}", name), emit, move |job| {
                    let exe = GitHubTools::ensure_portable_zip(
                        &m.repo,
                        &m.folder_name,
                        &m.exe_name,
                        &m.asset_filter,
                        &job,
                    )?;
                    let _ = Native::launch_exe(&exe, None, false);
                    job.set_summary(format!("{} prêt et lancé.", name));
                    Ok(json!({ "exe": exe.to_string_lossy() }))
                }));
            }
            if m.is_setup_exe {
                let name = m.name.clone();
                return Ok(spawn_job(&format!("Téléchargement : {}", name), emit, move |job| {
                    let exe = GitHubTools::ensure_portable_exe(
                        &m.repo,
                        &m.folder_name,
                        &m.exe_name,
                        &m.asset_filter,
                        &job,
                    )?;
                    let _ = Native::launch_exe(&exe, None, false);
                    job.set_summary("Installateur officiel téléchargé et lancé.");
                    Ok(json!({ "exe": exe.to_string_lossy() }))
                }));
            }
            if !m.winget_id.is_empty() {
                if !AppsCatalog::winget_available() {
                    let _ = Native::open_shell(&format!("https://github.com/{}/releases/latest", m.repo));
                    return Ok(json!({ "opened_github": true }));
                }
                let name = m.name.clone();
                return Ok(spawn_job(&format!("Installation : {}", name), emit, move |job| {
                    let code = AppsCatalog::install_by_id(&m.winget_id, &name, &job)?;
                    job.progress(100.0);
                    if code != 0 && code != -1978335189 {
                        return Err(format!("winget a renvoyé le code {}.", code));
                    }
                    Store::add_history(
                        &format!("soft:{}", m.winget_id),
                        &format!("Module : {}", name),
                        "Installé via winget",
                    );
                    job.set_summary(format!("{} installé avec succès.", name));
                    Ok(json!({ "ok": true }))
                }));
            }
            Err("Mode d'installation non supporté.".into())
        }

        // ─────────────── 4. Nettoyer ───────────────
        "clean_catalog" => {
            let schedule = MaintenanceSchedule::load();
            Ok(json!({
            "categories": Cleaner::catalog_meta(),
            "schedule_summary": schedule.summary_text(),
            "schedule": schedule,
            "weekly_active": Tools::weekly_installed(),
            "drives": SysInfo::list_ready_drives().into_iter().map(|(r, fs_n, free, tot)| json!({
                "root": r, "fs": fs_n, "free_text": Fmt::size(free), "total_text": Fmt::size(tot)
            })).collect::<Vec<_>>(),
            "default_dup_dir": Paths::user_profile().join("Downloads").to_string_lossy(),
            }))
        }

        "clean_scan" => Ok(json!({ "categories": Cleaner::scan_all(&CancelToken::new()) })),

        "clean_run" => {
            let ids = vec_str_arg(&p, "ids");
            Ok(spawn_job("Nettoyage du PC", emit, move |job| {
                let freed = Cleaner::clean_selected(&ids, &job);
                Memo::invalidate(cached::CLEAN_ESTIMATE);
                job.set_summary(format!("Nettoyage terminé : {} libérés.", Fmt::size(freed)));
                Ok(json!({ "freed": freed, "freed_text": Fmt::size(freed) }))
            }))
        }

        "clean_analyze_disk" => {
            let root = str_arg(&p, "root");
            let r_eff = if root.is_empty() {
                SysInfo::system_drive_root()
            } else {
                root
            };
            Ok(spawn_job(&format!("Analyse de {}", r_eff), emit, move |job| {
                job.progress(-1.0);
                let tree = DiskAnalyzer::scan(Path::new(&r_eff), &job.token, &|d| {
                    job.detail(d);
                });
                let top = DiskAnalyzer::top_files(&tree, 30);
                job.progress(100.0);
                job.set_summary(format!("{} analysés ({}).", r_eff, tree.size_text));
                Ok(json!({ "tree": tree, "top_files": top }))
            }))
        }

        "clean_find_dups" => {
            let root = str_arg(&p, "root");
            let min_mb = p.get("min_mb").and_then(|v| v.as_i64()).unwrap_or(1);
            Ok(spawn_job("Recherche de fichiers en double", emit, move |job| {
                job.progress(-1.0);
                let res = DuplicateFinder::scan(
                    Path::new(&root),
                    min_mb.max(0) * (1 << 20),
                    &job.token,
                    &|st| job.detail(st),
                )?;
                job.progress(100.0);
                job.set_summary(format!(
                    "{} parcourus : {} ({} récupérables).",
                    Fmt::n(res.files_scanned, "fichier", None),
                    Fmt::n(res.group_count, "groupe de doublons", Some("groupes de doublons")),
                    res.wasted_text
                ));
                Ok(serde_json::to_value(res).unwrap_or(Value::Null))
            }))
        }

        "maintenance_save" => {
            let sched: MaintenanceSchedule = serde_json::from_value(p)
                .map_err(|e| format!("Planning invalide : {}", e))?;
            Ok(spawn_job("Planification de l'entretien automatique", emit, move |job| {
                Tools::apply_maintenance(&sched, &job)?;
                job.set_summary(format!("Entretien programmé ({}).", sched.summary_text()));
                Ok(json!({
                    "active": true,
                    "summary": sched.summary_text()
                }))
            }))
        }

        "maintenance_disable" => Ok(spawn_job("Désactivation de l'entretien automatique", emit, move |job| {
            Tools::remove_maintenance(&job)?;
            Ok(json!({ "active": false }))
        })),

        "maintenance_run_now" => Ok(spawn_job("Entretien automatique immédiat", emit, move |job| {
            let freed = Cleaner::maintenance(&job);
            Memo::invalidate(cached::CLEAN_ESTIMATE);
            Store::add_history(
                "maintenance",
                "Entretien automatique",
                &format!("{} libérés", Fmt::size(freed)),
            );
            job.set_summary(format!("Entretien terminé : {} libérés.", Fmt::size(freed)));
            Ok(json!({ "freed": freed }))
        })),

        // ─────────────── 5. Démarrage (Startup) ───────────────
        "startup_list" => Ok(json!({ "items": cached::startup() })),

        "startup_toggle" => {
            let id = str_arg(&p, "id");
            let on = bool_arg(&p, "on", true);
            let res = StartupManager::set_enabled_by_id(&id, on);
            Memo::invalidate(cached::STARTUP);
            res?;
            Ok(json!({ "items": cached::startup() }))
        }

        "startup_cut_useless" => {
            let items = StartupManager::list();
            let mut count = 0usize;
            for it in items
                .into_iter()
                .filter(|i| i.is_on && i.often_useless && i.can_toggle)
            {
                if StartupManager::set_enabled(&it, false).is_ok() {
                    count += 1;
                }
            }
            Memo::invalidate(cached::STARTUP);
            Ok(json!({ "cut": count, "items": cached::startup() }))
        }

        // ─────────────── 6. Applications ───────────────
        "apps_data" => {
            let (installed, winget) = std::thread::scope(|sc| {
                let w = sc.spawn(cached::winget_available);
                (cached::appx().unwrap_or_default(), w.join().unwrap_or(false))
            });
            Ok(json!({
                "bloat": installed,
                "software": AppsCatalog::software(),
                "winget_available": winget,
                "packs": {
                    "essentials": AppsCatalog::quick_pack_ids("essentials"),
                    "productivity": AppsCatalog::quick_pack_ids("productivity"),
                    "personalize": AppsCatalog::quick_pack_ids("personalize"),
                    "dev": AppsCatalog::quick_pack_ids("dev"),
                }
            }))
        }

        "apps_remove_bloat" => {
            let packages = vec_str_arg(&p, "packages");
            let provisioned = bool_arg(&p, "provisioned", true);
            Ok(spawn_job("Retrait des applications préinstallées", emit, move |job| {
                let installed = AppsCatalog::list_installed().unwrap_or_default();
                let targets: Vec<_> = installed
                    .into_iter()
                    .filter(|a| packages.contains(&a.package))
                    .collect();
                for (i, a) in targets.iter().enumerate() {
                    job.check_cancel()?;
                    job.status(&a.label);
                    job.progress(100.0 * i as f64 / targets.len().max(1) as f64);
                    AppsCatalog::remove(a, provisioned, &job);
                }
                job.progress(100.0);
                Memo::invalidate(cached::APPX);
                job.set_summary(format!(
                    "{}.",
                    Fmt::n(targets.len(), "application retirée", Some("applications retirées"))
                ));
                Ok(json!({ "removed": targets.len() }))
            }))
        }

        "apps_install" => {
            let ids = vec_str_arg(&p, "ids");
            Ok(spawn_job("Installation de logiciels (winget)", emit, move |job| {
                let catalog = AppsCatalog::software();
                let mut ok = 0usize;
                let mut failed = Vec::new();
                for (i, id) in ids.iter().enumerate() {
                    job.check_cancel()?;
                    let label = catalog
                        .iter()
                        .find(|s| s.id.eq_ignore_ascii_case(id))
                        .map(|s| s.label.clone())
                        .unwrap_or_else(|| id.clone());
                    job.progress(100.0 * i as f64 / ids.len().max(1) as f64);
                    match AppsCatalog::install_by_id(id, &label, &job) {
                        Ok(c) if c == 0 || c == -1978335189 => {
                            ok += 1;
                            Store::add_history(
                                &format!("soft:{}", id),
                                &format!("Logiciel : {}", label),
                                "Installé",
                            );
                        }
                        Ok(c) => {
                            failed.push(format!("{} (code {})", label, c));
                        }
                        Err(e) => {
                            failed.push(format!("{} ({})", label, e));
                        }
                    }
                }
                job.progress(100.0);
                job.set_summary(format!(
                    "{} installé(s) sur {}.{}",
                    ok,
                    ids.len(),
                    if failed.is_empty() {
                        String::new()
                    } else {
                        format!(" Échecs : {}", failed.join(", "))
                    }
                ));
                Ok(json!({ "ok": ok, "failed": failed }))
            }))
        }

        "apps_check_upgrades" => {
            let list = AppsCatalog::list_upgrades(&CancelToken::new());
            Ok(json!({ "upgrades": list }))
        }

        "apps_run_upgrades" => {
            let ids = vec_str_arg(&p, "ids");
            Ok(spawn_job("Mise à jour des logiciels (winget)", emit, move |job| {
                let mut ok = 0usize;
                for (i, id) in ids.iter().enumerate() {
                    job.check_cancel()?;
                    job.progress(100.0 * i as f64 / ids.len().max(1) as f64);
                    if let Ok(c) = AppsCatalog::upgrade_by_id(id, id, &job) {
                        if c == 0 || c == -1978335189 {
                            ok += 1;
                        }
                    }
                }
                job.progress(100.0);
                job.set_summary(format!(
                    "{} mis à jour sur {}.",
                    ok,
                    ids.len()
                ));
                Ok(json!({ "ok": ok }))
            }))
        }

        "apps_search_winget" => {
            let q = str_arg(&p, "query");
            let hits = AppsCatalog::search_winget(&q, &CancelToken::new());
            Ok(json!({ "hits": hits }))
        }

        // ─────────────── 7. Téléviseur (Android TV) ───────────────
        "tv_state" => {
            let g = SESSION.lock().map_err(|_| "Verrou session".to_string())?;
            let disabled = g
                .tv_info
                .as_ref()
                .map(|i| {
                    TvOptimizer::disabled_by_us(&i.id)
                        .into_iter()
                        .map(|pkg| json!({ "package": pkg, "label": TvOptimizer::label_of(&pkg) }))
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            Ok(json!({
                "connected": g.tv_serial.is_some(),
                "serial": g.tv_serial,
                "info": g.tv_info,
                "disabled": disabled,
                "foss_apps": GitHubTools::tv_foss_apps(),
                "scrcpy_ready": GitHubTools::find_portable_tool("scrcpy", "scrcpy.exe").is_some(),
                "catalog_count": TvOptimizer::catalog().len(),
            }))
        }

        "tv_scan" => Ok(spawn_job("Recherche de téléviseurs Android TV sur le réseau", emit, move |job| {
            let ips = Adb::scan(&job)?;
            job.progress(100.0);
            job.set_summary(if ips.is_empty() {
                "Aucun appareil détecté sur le port 5555. Activez le débogage réseau dans les options développeurs.".into()
            } else {
                format!("{} détecté(s) : {}", Fmt::n(ips.len(), "appareil", None), ips.join(", "))
            });
            Ok(json!({ "ips": ips }))
        })),

        "tv_pair" => {
            let host = str_arg(&p, "host");
            let code = str_arg(&p, "code");
            Ok(spawn_job("Appairage sans fil Android TV", emit, move |job| {
                let adb = Adb::ensure(&job)?;
                let msg = Adb::pair(&adb, &host, &code, &job)?;
                job.set_summary("Appairage réussi ! Connectez-vous maintenant avec l'IP:port de débogage.");
                Ok(json!({ "message": msg }))
            }))
        }

        "tv_connect" => {
            let host = str_arg(&p, "host");
            Ok(spawn_job("Connexion au téléviseur Android TV", emit, move |job| {
                let adb = Adb::ensure(&job)?;
                let serial = TvOptimizer::connect(&adb, &host, &job)?;
                job.status("Analyse du téléviseur");
                let info = TvOptimizer::read_info(&adb, &serial, &job.token);
                let plan = TvOptimizer::analyze(&adb, &serial, &job.token);
                let anim = Adb::get_anim_scale(&adb, &serial, &job.token);
                let dns = Adb::get_private_dns(&adb, &serial, &job.token);
                let freezer = Adb::get_cached_app_freezer(&adb, &serial, &job.token);
                let third_party = Adb::list_third_party_apps(&adb, &serial, &job.token);
                let disabled: Vec<Value> = TvOptimizer::disabled_by_us(&info.id)
                    .into_iter()
                    .map(|pkg| json!({ "package": pkg, "label": TvOptimizer::label_of(&pkg) }))
                    .collect();
                if let Ok(mut g) = SESSION.lock() {
                    g.adb_exe = Some(adb);
                    g.tv_serial = Some(serial.clone());
                    g.tv_info = Some(info.clone());
                }
                job.progress(100.0);
                job.set_summary(format!("Connecté à {} (Android {}).", info.name, info.android));
                Ok(json!({
                    "serial": serial,
                    "info": info,
                    "plan": plan,
                    "anim": anim,
                    "dns": dns,
                    "freezer": freezer,
                    "third_party": third_party,
                    "disabled": disabled,
                }))
            }))
        }

        "tv_disable" => {
            let pkgs = vec_str_arg(&p, "packages");
            Ok(spawn_job("Allègement du téléviseur", emit, move |job| {
                let (adb, serial, info) = get_tv_session()?;
                let n = TvOptimizer::disable(&adb, &serial, &info, &pkgs, &job)?;
                let plan = TvOptimizer::analyze(&adb, &serial, &job.token);
                let disabled: Vec<Value> = TvOptimizer::disabled_by_us(&info.id)
                    .into_iter()
                    .map(|pkg| json!({ "package": pkg, "label": TvOptimizer::label_of(&pkg) }))
                    .collect();
                job.set_summary(format!(
                    "{}.",
                    Fmt::n(n, "application désactivée", Some("applications désactivées"))
                ));
                Ok(json!({ "count": n, "plan": plan, "disabled": disabled }))
            }))
        }

        "tv_restore_all" => Ok(spawn_job("Rétablissement des applications TV", emit, move |job| {
            let (adb, serial, info) = get_tv_session()?;
            let n = TvOptimizer::restore_all(&adb, &serial, &info, &job)?;
            let plan = TvOptimizer::analyze(&adb, &serial, &job.token);
            job.set_summary(format!(
                "{}.",
                Fmt::n(n, "application réactivée", Some("applications réactivées"))
            ));
            Ok(json!({ "count": n, "plan": plan, "disabled": [] }))
        })),

        "tv_action" => {
            let action = str_arg(&p, "action");
            let val = str_arg(&p, "value");
            let val2 = str_arg(&p, "value2");
            Ok(spawn_job("Action sur le téléviseur", emit, move |job| {
                let (adb, serial, info) = get_tv_session()?;
                let label = format!("Téléviseur : {}", info.name);
                match action.as_str() {
                    "anim" => {
                        Adb::set_anim_scale(&adb, &serial, &format!("tv.anim.{}", info.id), &label, &val, &job)?;
                        job.set_summary(format!("Animations TV réglées ({}).", val));
                    }
                    "dns" => {
                        Adb::set_private_dns(&adb, &serial, &format!("tv.dns.{}", info.id), &label, &val, &val2, &job)?;
                        job.set_summary("DNS privé mis à jour sur le téléviseur.");
                    }
                    "freezer" => {
                        let enable = val == "1" || val == "enabled";
                        Adb::set_cached_app_freezer(&adb, &serial, &format!("tv.freezer.{}", info.id), &label, enable, &job);
                        job.set_summary(if enable { "Gel des apps en cache activé." } else { "Gel des apps rétabli." });
                    }
                    "trim_caches" => {
                        let gained = TvOptimizer::trim_caches(&adb, &serial, &job);
                        job.set_summary(if gained >= 0 {
                            format!("Caches vidés ({} récupérés).", Fmt::size(gained))
                        } else {
                            "Caches vidés sur le téléviseur.".into()
                        });
                    }
                    "dexopt" => {
                        Adb::optimize_apps(&adb, &serial, &job);
                        job.set_summary("Compilation ART/DEX terminée.");
                    }
                    "install_apk" => {
                        Adb::install_apk(&adb, &serial, Path::new(&val), &job)?;
                        job.set_summary("APK installé sur le téléviseur.");
                    }
                    "install_foss" => {
                        let app = GitHubTools::tv_foss_apps()
                            .into_iter()
                            .find(|a| a.id == val)
                            .ok_or_else(|| "Application TV introuvable.".to_string())?;
                        let tag = GitHubTools::install_android_from_github(&adb, &serial, &app, &info.abi, &job)?;
                        job.set_summary(format!("{} ({}) installé sur le téléviseur.", app.name, tag));
                    }
                    "screenshot" => {
                        let out = Paths::user_profile().join("Pictures").join(format!(
                            "OptiTech-TV-{}.png",
                            chrono::Local::now().format("%Y%m%d-%H%M%S")
                        ));
                        let _ = std::fs::create_dir_all(out.parent().unwrap_or(Path::new(".")));
                        Adb::capture_screenshot(&adb, &serial, &out, &job.token)?;
                        let _ = Native::open_shell(&out.to_string_lossy());
                        job.set_summary(format!("Capture enregistrée : {}", out.display()));
                    }
                    "key" => {
                        let k: i32 = val.parse().map_err(|_| "Code touche invalide.".to_string())?;
                        Adb::send_key(&adb, &serial, k, &job.token)?;
                        job.set_summary("Touche envoyée.");
                    }
                    "force_stop" => {
                        Adb::force_stop(&adb, &serial, &val, &job.token)?;
                        job.set_summary(format!("{} arrêté.", val));
                    }
                    "scrcpy" => {
                        let exe = GitHubTools::ensure_scrcpy(&job)?;
                        GitHubTools::launch_scrcpy(&exe, &serial, false, &format!("OptiTech — {}", info.name))?;
                        job.set_summary("scrcpy lancé.");
                    }
                    _ => return Err("Action TV inconnue.".into()),
                }
                Ok(json!({ "ok": true }))
            }))
        }

        // ─────────────── 8. Téléphone (Android) ───────────────
        "phone_state" => {
            let g = SESSION.lock().map_err(|_| "Verrou session".to_string())?;
            let disabled = g
                .phone_info
                .as_ref()
                .map(|i| PhoneOptimizer::disabled_by_us(&i.id))
                .unwrap_or_default();
            Ok(json!({
                "connected": g.phone_serial.is_some(),
                "serial": g.phone_serial,
                "info": g.phone_info,
                "disabled": disabled,
                "foss_apps": GitHubTools::phone_foss_apps(),
                "scrcpy_ready": GitHubTools::find_portable_tool("scrcpy", "scrcpy.exe").is_some(),
                "catalog_count": PhoneOptimizer::catalog().len(),
            }))
        }

        "phone_pair" => {
            let host = str_arg(&p, "host");
            let code = str_arg(&p, "code");
            Ok(spawn_job("Appairage sans fil Android", emit, move |job| {
                let adb = Adb::ensure(&job)?;
                let msg = Adb::pair(&adb, &host, &code, &job)?;
                job.set_summary("Appairage réussi ! Connectez-vous maintenant avec l'adresse IP:port.");
                Ok(json!({ "message": msg }))
            }))
        }

        "phone_connect" => {
            let host = str_arg(&p, "host");
            Ok(spawn_job("Connexion au smartphone Android", emit, move |job| {
                let adb = Adb::ensure(&job)?;
                let serial = TvOptimizer::connect(&adb, &host, &job)?;
                job.status("Analyse du smartphone");
                let info = PhoneOptimizer::read_info(&adb, &serial, &job.token);
                let plan = PhoneOptimizer::analyze(&adb, &serial, &job.token);
                let anim = Adb::get_anim_scale(&adb, &serial, &job.token);
                let dns = Adb::get_private_dns(&adb, &serial, &job.token);
                let third_party = Adb::list_third_party_apps(&adb, &serial, &job.token);
                let disabled = PhoneOptimizer::disabled_by_us(&info.id);
                if let Ok(mut g) = SESSION.lock() {
                    g.adb_exe = Some(adb);
                    g.phone_serial = Some(serial.clone());
                    g.phone_info = Some(info.clone());
                }
                job.progress(100.0);
                job.set_summary(format!("Connecté à {} (Android {}).", info.name, info.android));
                Ok(json!({
                    "serial": serial,
                    "info": info,
                    "plan": plan,
                    "anim": anim,
                    "dns": dns,
                    "third_party": third_party,
                    "disabled": disabled,
                }))
            }))
        }

        "phone_disable" => {
            let pkgs = vec_str_arg(&p, "packages");
            Ok(spawn_job("Débloatage du smartphone (UAD-NG)", emit, move |job| {
                let (adb, serial, info) = get_phone_session()?;
                let n = PhoneOptimizer::disable(&adb, &serial, &info, &pkgs, &job)?;
                let plan = PhoneOptimizer::analyze(&adb, &serial, &job.token);
                let disabled = PhoneOptimizer::disabled_by_us(&info.id);
                job.set_summary(format!(
                    "{}.",
                    Fmt::n(n, "application allégée", Some("applications allégées"))
                ));
                Ok(json!({ "count": n, "plan": plan, "disabled": disabled }))
            }))
        }

        "phone_restore_all" => Ok(spawn_job("Rétablissement des applications du téléphone", emit, move |job| {
            let (adb, serial, info) = get_phone_session()?;
            let n = PhoneOptimizer::restore_all(&adb, &serial, &info, &job)?;
            let plan = PhoneOptimizer::analyze(&adb, &serial, &job.token);
            job.set_summary(format!(
                "{}.",
                Fmt::n(n, "application rétablie", Some("applications rétablies"))
            ));
            Ok(json!({ "count": n, "plan": plan, "disabled": [] }))
        })),

        "phone_action" => {
            let action = str_arg(&p, "action");
            let val = str_arg(&p, "value");
            let val2 = str_arg(&p, "value2");
            Ok(spawn_job("Action sur le smartphone", emit, move |job| {
                let (adb, serial, info) = get_phone_session()?;
                let label = format!("Téléphone : {}", info.name);
                match action.as_str() {
                    "tcpip" => {
                        let target = Adb::enable_tcpip(&adb, &serial, &job)?;
                        if let Ok(mut g) = SESSION.lock() {
                            g.phone_serial = Some(target.clone());
                        }
                        job.set_summary(format!("Basculé en Wi-Fi sur {} : vous pouvez débrancher le câble USB.", target));
                        return Ok(json!({ "serial": target }));
                    }
                    "anim" => {
                        Adb::set_anim_scale(&adb, &serial, &format!("phone.anim.{}", info.id), &label, &val, &job)?;
                        job.set_summary(format!("Animations réglées ({}).", val));
                    }
                    "dns" => {
                        Adb::set_private_dns(&adb, &serial, &format!("phone.dns.{}", info.id), &label, &val, &val2, &job)?;
                        job.set_summary("DNS privé mis à jour.");
                    }
                    "trim_caches" => {
                        let gained = TvOptimizer::trim_caches(&adb, &serial, &job);
                        job.set_summary(if gained >= 0 {
                            format!("Caches vidés ({} récupérés).", Fmt::size(gained))
                        } else {
                            "Caches vidés.".into()
                        });
                    }
                    "dexopt" => {
                        Adb::optimize_apps(&adb, &serial, &job);
                        job.set_summary("Compilation ART/DEX terminée.");
                    }
                    "shizuku" => {
                        PhoneOptimizer::start_shizuku(&adb, &serial, &job)?;
                        job.set_summary("Service Shizuku démarré sur le smartphone !");
                    }
                    "install_apk" => {
                        Adb::install_apk(&adb, &serial, Path::new(&val), &job)?;
                        job.set_summary("APK installé sur le smartphone.");
                    }
                    "install_foss" => {
                        let app = GitHubTools::phone_foss_apps()
                            .into_iter()
                            .find(|a| a.id == val)
                            .ok_or_else(|| "Application libre introuvable.".to_string())?;
                        let tag = GitHubTools::install_android_from_github(&adb, &serial, &app, &info.abi, &job)?;
                        job.set_summary(format!("{} ({}) installé.", app.name, tag));
                    }
                    "screenshot" => {
                        let out = Paths::user_profile().join("Pictures").join(format!(
                            "OptiTech-Phone-{}.png",
                            chrono::Local::now().format("%Y%m%d-%H%M%S")
                        ));
                        let _ = std::fs::create_dir_all(out.parent().unwrap_or(Path::new(".")));
                        Adb::capture_screenshot(&adb, &serial, &out, &job.token)?;
                        let _ = Native::open_shell(&out.to_string_lossy());
                        job.set_summary(format!("Capture enregistrée : {}", out.display()));
                    }
                    "force_stop" => {
                        Adb::force_stop(&adb, &serial, &val, &job.token)?;
                        job.set_summary(format!("{} arrêté.", val));
                    }
                    "scrcpy" => {
                        let screen_off = val == "off";
                        let exe = GitHubTools::ensure_scrcpy(&job)?;
                        GitHubTools::launch_scrcpy(&exe, &serial, screen_off, &format!("OptiTech — {}", info.name))?;
                        job.set_summary("scrcpy lancé.");
                    }
                    _ => return Err("Action téléphone inconnue.".into()),
                }
                Ok(json!({ "ok": true }))
            }))
        }

        // ─────────────── 9. Réinstaller (Profil PC) ───────────────
        "profile_export" => {
            let path = str_arg(&p, "path");
            if path.is_empty() {
                return Err("Aucun emplacement sélectionné.".into());
            }
            Ok(spawn_job("Création du profil PC", emit, move |job| {
                let prof = PcProfiles::capture(&job);
                PcProfiles::save(&prof, Path::new(&path))?;
                let sum = prof.summary();
                job.set_summary(format!("Profil enregistré : {}.", sum));
                Ok(json!({ "summary": sum, "path": path }))
            }))
        }

        "profile_import" => {
            let path = str_arg(&p, "path");
            let prof = PcProfiles::load(Path::new(&path))?;
            if let Ok(mut g) = SESSION.lock() {
                g.last_profile = Some(prof.clone());
            }
            Ok(spawn_job("Comparaison du profil avec ce PC", emit, move |job| {
                let plan = PcProfiles::build_plan(&prof, &job);
                job.set_summary(if plan.is_empty() {
                    "Ce PC est déjà conforme à ce profil.".into()
                } else {
                    format!("{} changements possibles.", plan.len())
                });
                Ok(json!({ "machine": prof.machine, "plan": plan }))
            }))
        }

        "profile_apply" => {
            let rows: Vec<PlanItem> = serde_json::from_value(
                p.get("rows").cloned().unwrap_or(Value::Array(Vec::new())),
            )
            .map_err(|e| format!("Plan invalide : {}", e))?;
            let restore = bool_arg(&p, "restore_point", true);
            Ok(spawn_job("Application du profil PC", emit, move |job| {
                PcProfiles::apply(&rows, restore, &job)?;
                Ok(json!({ "ok": true }))
            }))
        }

        // ─────────────── 10. USB et ISO ───────────────
        "usb_data" => {
            let include_ext = bool_arg(&p, "include_external", false);
            let (disks, ventoy, (hop_checks, hop_exe)) = std::thread::scope(|sc| {
                let d = sc.spawn(|| cached::usb_disks(include_ext));
                let v = sc.spawn(cached::ventoy_keys);
                let hop = hop_readiness();
                (d.join().unwrap_or_default(), v.join().unwrap_or_default(), hop)
            });
            Ok(json!({
                "disks": disks,
                "ventoy_keys": ventoy,
                "products": WinDownload::products(),
                "hop_checks": hop_checks,
                "hop_exe": hop_exe,
                "is_admin": Os::is_admin(),
            }))
        }

        "usb_inspect_iso" => {
            let path = str_arg(&p, "path");
            let info = IsoProbe::inspect(Path::new(&path))?;
            Ok(serde_json::to_value(info).unwrap_or(Value::Null))
        }

        "usb_flash" => {
            cached::invalidate_usb();
            let opts: FlashOptions =
                serde_json::from_value(p).map_err(|e| format!("Options invalides : {}", e))?;
            Ok(spawn_job("Création de la clé USB bootable", emit, move |job| {
                BootableWriter::run(&opts, &job)?;
                Ok(json!({ "ok": true }))
            }))
        }

        "usb_create_iso" => {
            let src = str_arg(&p, "src_dir");
            let out = str_arg(&p, "out_iso");
            let label = str_arg(&p, "label");
            let no_prompt = bool_arg(&p, "no_prompt", false);
            Ok(spawn_job("Création de l'image ISO", emit, move |job| {
                IsoBuilder::create(Path::new(&src), Path::new(&out), &label, no_prompt, &job)?;
                job.set_summary(format!("ISO créée : {}", out));
                Ok(json!({ "out_iso": out }))
            }))
        }

        "usb_read_editions" => {
            let iso = str_arg(&p, "iso");
            Ok(spawn_job("Lecture des éditions Windows", emit, move |job| {
                let eds = ImageCustomizer::read_editions(&iso, &job)?;
                job.set_summary(format!("{} édition(s) détectée(s).", eds.len()));
                Ok(json!({ "editions": eds }))
            }))
        }

        "usb_custom_iso" => {
            let opts: CustomIsoOptions =
                serde_json::from_value(p).map_err(|e| format!("Options ISO invalides : {}", e))?;
            Ok(spawn_job("Création de l'ISO Windows personnalisée", emit, move |job| {
                ImageCustomizer::run(&opts, &job)?;
                Ok(json!({ "out_iso": opts.out_iso }))
            }))
        }

        "usb_multiboot_install" => {
            cached::invalidate_usb();
            let disk: crate::core::usb::UsbDisk = serde_json::from_value(
                p.get("disk").cloned().unwrap_or(Value::Null),
            )
            .map_err(|e| format!("Disque invalide : {}", e))?;
            let gpt = bool_arg(&p, "gpt", true);
            let images = vec_str_arg(&p, "images");
            Ok(spawn_job("Création de la clé multiboot Ventoy", emit, move |job| {
                let exe = Multiboot::ensure_ventoy(&job)?;
                let root = Multiboot::install(&disk, gpt, &exe, &job)?;
                if !images.is_empty() {
                    Multiboot::copy_images(Path::new(&root), &images, &job, None)?;
                }
                RawImage::flush_volume(&root);
                job.progress(100.0);
                job.set_summary(format!("Clé multiboot prête sur {}.", root));
                Ok(json!({ "root": root }))
            }))
        }

        "usb_multiboot_add" => {
            cached::invalidate_usb();
            let root = str_arg(&p, "root");
            let images = vec_str_arg(&p, "images");
            Ok(spawn_job("Ajout d'images sur la clé Ventoy", emit, move |job| {
                Multiboot::copy_images(Path::new(&root), &images, &job, None)?;
                RawImage::flush_volume(&root);
                job.progress(100.0);
                job.set_summary(format!("{} image(s) ajoutée(s) sur {}.", images.len(), root));
                Ok(json!({ "ok": true }))
            }))
        }

        "usb_win_catalog" => {
            let prod_id = str_arg(&p, "product_id");
            let prod = WinDownload::products()
                .into_iter()
                .find(|x| x.id == prod_id)
                .ok_or_else(|| "Produit Windows inconnu.".to_string())?;
            Ok(spawn_job(&format!("Catalogue de {}", prod.name), emit, move |job| {
                let list = WinDownload::fetch_catalog(&prod, &job)?;
                let langs = WinDownload::languages(&list);
                if let Ok(mut g) = SESSION.lock() {
                    g.esd_files = list.clone();
                }
                job.set_summary(format!("Catalogue lu : {} langues disponibles.", langs.len()));
                Ok(json!({
                    "languages": langs,
                    "files": list,
                }))
            }))
        }

        "usb_win_download" => {
            let lang = str_arg(&p, "lang");
            let arch = str_arg(&p, "arch");
            let label = str_arg(&p, "label");
            let out_iso = str_arg(&p, "out_iso");
            let home_pro = bool_arg(&p, "home_pro_only", true);
            let chosen = SESSION
                .lock()
                .ok()
                .and_then(|g| WinDownload::choose(&g.esd_files, &lang, &arch).cloned())
                .ok_or_else(|| "Aucune image ESD correspondante. Relisez le catalogue.".to_string())?;
            Ok(spawn_job("Téléchargement de Windows depuis Microsoft", emit, move |job| {
                WinDownload::download_and_build(&chosen, Path::new(&out_iso), &label, home_pro, &job)?;
                Ok(json!({ "out_iso": out_iso }))
            }))
        }

        "usb_hash" => {
            let path = str_arg(&p, "path");
            let expected = str_arg(&p, "expected");
            Ok(spawn_job("Calcul de l'empreinte SHA-256", emit, move |job| {
                let actual = Hashing::sha256(Path::new(&path), Some(&job))?;
                job.progress(100.0);
                let exp_clean = expected.trim().replace(' ', "").to_ascii_uppercase();
                let matches = if exp_clean.is_empty() {
                    None
                } else {
                    Some(exp_clean == actual)
                };
                job.set_summary(match matches {
                    Some(true) => "Empreinte SHA-256 identique ! Fichier intègre.".into(),
                    Some(false) => "Attention : l'empreinte ne correspond PAS à celle attendue !".into(),
                    None => format!("SHA-256 : {}", actual),
                });
                Ok(json!({ "sha256": actual, "matches": matches }))
            }))
        }

        "usb_hop_launch" => {
            if let Some(existing) = GitHubTools::find_portable_tool("hop", "hop.exe") {
                Native::launch_exe(&existing, None, true)?;
                return Ok(json!({ "launched": true }));
            }
            Ok(spawn_job("Téléchargement de Hop (Arjun-Ingole/hop)", emit, move |job| {
                let exe = GitHubTools::ensure_portable_exe("Arjun-Ingole/hop", "hop", "hop.exe", "hop", &job)?;
                let _ = Native::launch_exe(&exe, None, true);
                job.set_summary("Hop téléchargé et lancé.");
                Ok(json!({ "exe": exe.to_string_lossy() }))
            }))
        }

        // ─────────────── 11. Diagnostic ───────────────
        "diagnostic_data" => {
            let snaps = Store::metrics();
            let snap_items: Vec<Value> = snaps
                .iter()
                .enumerate()
                .map(|(i, s)| json!({ "index": i, "label": s.display_label(), "snapshot": s }))
                .collect();
            let battery = SysInfo::read_battery().map(|(pct, ac, chg)| {
                format!(
                    "Batterie : {} % — {}",
                    pct,
                    if chg { "en charge" } else if ac { "sur secteur" } else { "sur batterie" }
                )
            });
            let (processes, wireless, networks, crashes, disks) = std::thread::scope(|sc| {
                let pr = sc.spawn(|| TopProcesses::read(8));
                let wl = sc.spawn(cached::wireless);
                let nw = sc.spawn(cached::network);
                let cr = sc.spawn(cached::crashes);
                let dk = cached::disk_health().unwrap_or_default();
                (
                    pr.join().unwrap_or_default(),
                    wl.join().unwrap_or_default(),
                    nw.join().unwrap_or_default(),
                    cr.join().unwrap_or_default(),
                    dk,
                )
            });
            Ok(json!({
                "metrics": snap_items,
                "processes": processes,
                "wireless": wireless,
                "battery_hub_ready": GitHubTools::find_portable_tool("batteryhub", "BatteryHub.exe").is_some(),
                "battery_text": battery,
                "networks": networks,
                "crashes": crashes,
                "disks": disks,
            }))
        }

        "metrics_capture" => {
            let snap = Metrics::capture("Mesure", &CancelToken::new())?;
            Store::add_metric(snap);
            Ok(json!({ "ok": true }))
        }

        "metrics_compare" => {
            let a_idx = p.get("a").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            let b_idx = p.get("b").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            let snaps = Store::metrics();
            let (Some(a), Some(b)) = (snaps.get(a_idx), snaps.get(b_idx)) else {
                return Ok(json!({ "rows": [], "note": "" }));
            };
            let rows = Metrics::compare(a, b);
            let note = if a_idx == b_idx {
                "Première mesure enregistrée. Reprenez-en une après vos changements et un redémarrage pour voir l'écart.".to_string()
            } else {
                Metrics::fairness_note(a, b)
            };
            Ok(json!({ "rows": rows, "note": note }))
        }

        "metrics_clear" => {
            Store::clear_metrics();
            Ok(json!({ "ok": true }))
        }

        // ─────────────── 12. Outils ───────────────
        "tools_data" => {
            let (dns_summary, win11, power) = std::thread::scope(|sc| {
                let d = sc.spawn(Dns::current_summary);
                let w = sc.spawn(cached::win11);
                let pw = cached::power_plans();
                (d.join().unwrap_or_default(), w.join().unwrap_or_default(), pw)
            });
            Ok(json!({
                "tools": Tools::catalog(),
                "dns_candidates": Dns::candidates(),
                "dns_summary": dns_summary,
                "win11_checks": win11,
                "power_plans": power,
                "auto_update": Updater::auto_enabled(),
                "version": APP_VERSION,
            }))
        }

        "tool_run" => {
            let id = str_arg(&p, "id");
            let folder = p.get("folder").and_then(|v| v.as_str()).map(|s| s.to_string());
            let title = Tools::catalog()
                .into_iter()
                .find(|t| t.id == id)
                .map(|t| t.title)
                .unwrap_or_else(|| id.clone());
            Ok(spawn_job(&title, emit, move |job| {
                Tools::run_tool(&id, folder.as_deref(), &job)?;
                Ok(json!({ "ok": true }))
            }))
        }

        "dns_benchmark" => Ok(spawn_job("Benchmark DNS", emit, move |job| {
            job.progress(-1.0);
            let res = Dns::benchmark(&job.token)?;
            job.progress(100.0);
            job.set_summary("Mesure DNS terminée.");
            Ok(json!({ "results": res }))
        })),

        "dns_apply" => {
            let primary = str_arg(&p, "primary");
            let secondary = str_arg(&p, "secondary");
            Ok(spawn_job(&format!("Configuration DNS {}", primary), emit, move |job| {
                let res = Dns::apply(&primary, &secondary, &job);
                Memo::invalidate(cached::NETWORK);
                res?;
                job.set_summary(format!("DNS réglé sur {} / {}.", primary, secondary));
                Ok(json!({ "summary": Dns::current_summary() }))
            }))
        }

        "dns_restore" => Ok(spawn_job("Restauration DNS d'origine", emit, move |job| {
            let res = Dns::restore_original(&job);
            Memo::invalidate(cached::NETWORK);
            res?;
            job.set_summary("Réglage DNS d'origine restauré.");
            Ok(json!({ "summary": Dns::current_summary() }))
        })),

        "power_set" => {
            let guid = str_arg(&p, "guid");
            let name = str_arg(&p, "name");
            let res = PowerPlans::set_active(&guid, &name);
            Memo::invalidate(cached::POWER);
            res?;
            Ok(json!({ "power_plans": cached::power_plans() }))
        }

        "power_unlock_ultimate" => {
            let ok = PowerPlans::unlock_ultimate();
            Memo::invalidate(cached::POWER);
            Ok(json!({ "ok": ok, "power_plans": cached::power_plans() }))
        }

        "update_set_auto" => {
            let enabled = bool_arg(&p, "enabled", true);
            Updater::set_auto_enabled(enabled);
            Ok(json!({ "auto_update": Updater::auto_enabled() }))
        }

        "update_check" => {
            let force = bool_arg(&p, "force", false);
            if !force && (!Updater::auto_enabled() || !Updater::due()) {
                return Ok(json!({ "available": false }));
            }
            match Updater::check(&CancelToken::new())? {
                Some(info) => {
                    if let Ok(mut g) = SESSION.lock() {
                        g.pending_update = Some(info.clone());
                    }
                    Ok(json!({ "available": true, "info": info }))
                }
                None => Ok(json!({ "available": false })),
            }
        }

        "update_install" => {
            let info = SESSION
                .lock()
                .ok()
                .and_then(|g| g.pending_update.clone())
                .ok_or_else(|| "Aucune mise à jour prête.".to_string())?;
            Ok(spawn_job(&format!("Mise à jour vers OptiTech {}", info.version_text), emit, move |job| {
                let fresh = Updater::download(&info, &job)?;
                Updater::install_and_restart(&fresh)?;
                job.set_summary("Mise à jour prête, redémarrage…");
                std::thread::spawn(|| {
                    std::thread::sleep(std::time::Duration::from_millis(600));
                    std::process::exit(0);
                });
                Ok(json!({ "restarting": true }))
            }))
        }

        // ─────────────── 13. Historique ───────────────
        "history_data" => {
            let mut entries: Vec<Value> = Store::history()
                .into_iter()
                .rev()
                .map(|h| {
                    json!({
                        "when": h.when,
                        "when_text": Fmt::when(&h.when),
                        "id": h.id,
                        "title": h.title,
                        "action": h.action,
                    })
                })
                .collect();
            if entries.len() > 500 {
                entries.truncate(500);
            }
            Ok(json!({
                "entries": entries,
                "backups_count": Store::backup_ids().len(),
            }))
        }

        "history_export" => {
            let path = str_arg(&p, "path");
            if path.is_empty() {
                return Err("Aucun chemin sélectionné.".into());
            }
            let lines: Vec<String> = Store::history()
                .into_iter()
                .rev()
                .map(|h| format!("{}\t{}\t{}", Fmt::when(&h.when), h.title, h.action))
                .collect();
            std::fs::write(&path, lines.join("\r\n")).map_err(|e| e.to_string())?;
            Ok(json!({ "ok": true, "path": path }))
        }

        // ─────────────── Demo Job (for --screenshot harness) ───────────────
        "demo_job" => {
            let fail = bool_arg(&p, "fail", false);
            let title = if fail { "Contrôle d'un échec" } else { "Contrôle d'une tâche" };
            Ok(spawn_job(title, emit, move |job| {
                job.status("Étape de contrôle");
                job.progress(40.0);
                job.log("Ligne de journal");
                std::thread::sleep(std::time::Duration::from_millis(350));
                if fail {
                    return Err("Erreur simulée pour le contrôle.".into());
                }
                job.progress(100.0);
                job.set_summary("Tâche terminée sans erreur.");
                Ok(json!({ "ok": true }))
            }))
        }

        _ => Err(format!("Commande IPC inconnue : {}", cmd)),
    }
}

fn get_tv_session() -> Result<(PathBuf, String, TvInfo), String> {
    let g = SESSION.lock().map_err(|_| "Verrou session".to_string())?;
    let adb = g
        .adb_exe
        .clone()
        .or_else(Adb::find)
        .ok_or_else(|| "adb introuvable.".to_string())?;
    let serial = g
        .tv_serial
        .clone()
        .ok_or_else(|| "Aucun téléviseur connecté.".to_string())?;
    let info = g
        .tv_info
        .clone()
        .ok_or_else(|| "Informations du téléviseur absentes.".to_string())?;
    Ok((adb, serial, info))
}

fn get_phone_session() -> Result<(PathBuf, String, PhoneInfo), String> {
    let g = SESSION.lock().map_err(|_| "Verrou session".to_string())?;
    let adb = g
        .adb_exe
        .clone()
        .or_else(Adb::find)
        .ok_or_else(|| "adb introuvable.".to_string())?;
    let serial = g
        .phone_serial
        .clone()
        .ok_or_else(|| "Aucun smartphone connecté.".to_string())?;
    let info = g
        .phone_info
        .clone()
        .ok_or_else(|| "Informations du smartphone absentes.".to_string())?;
    Ok((adb, serial, info))
}

fn pick_file_dialog(title: &str, ext: &str, multi: bool) -> Value {
    #[cfg(windows)]
    {
        let mut d = rfd::FileDialog::new();
        if !title.is_empty() {
            d = d.set_title(title);
        }
        if !ext.is_empty() {
            let exts: Vec<&str> = ext.split(',').map(|s| s.trim()).filter(|s| !s.is_empty()).collect();
            if !exts.is_empty() {
                d = d.add_filter("Fichiers compatibles", &exts);
            }
        }
        if multi {
            let paths: Vec<String> = d
                .pick_files()
                .unwrap_or_default()
                .into_iter()
                .map(|p| p.to_string_lossy().into_owned())
                .collect();
            json!({ "paths": paths })
        } else {
            let path = d.pick_file().map(|p| p.to_string_lossy().into_owned());
            json!({ "path": path })
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (title, ext, multi);
        json!({ "path": null, "paths": [] })
    }
}

fn pick_save_dialog(title: &str, ext: &str, default_name: &str) -> Value {
    #[cfg(windows)]
    {
        let mut d = rfd::FileDialog::new();
        if !title.is_empty() {
            d = d.set_title(title);
        }
        if !default_name.is_empty() {
            d = d.set_file_name(default_name);
        }
        if !ext.is_empty() {
            d = d.add_filter(ext, &[ext]);
        }
        let path = d.save_file().map(|p| p.to_string_lossy().into_owned());
        json!({ "path": path })
    }
    #[cfg(not(windows))]
    {
        let _ = (title, ext, default_name);
        json!({ "path": null })
    }
}

fn pick_folder_dialog(title: &str) -> Value {
    #[cfg(windows)]
    {
        let mut d = rfd::FileDialog::new();
        if !title.is_empty() {
            d = d.set_title(title);
        }
        let path = d.pick_folder().map(|p| p.to_string_lossy().into_owned());
        json!({ "path": path })
    }
    #[cfg(not(windows))]
    {
        let _ = title;
        json!({ "path": null })
    }
}

#[cfg(test)]
mod ui_preview {
    use super::*;

    /// Écrit la réponse JSON des commandes de lecture dans $OPTITECH_DUMP_DIR, pour prévisualiser
    /// l'interface dans un navigateur avec un faux pont IPC. Ne fait rien si la variable est absente.
    #[test]
    fn dump_read_commands_for_ui_preview() {
        let Ok(dir) = std::env::var("OPTITECH_DUMP_DIR") else {
            return;
        };
        let _ = std::fs::create_dir_all(&dir);
        let emit: EmitFn = Arc::new(|_| {});
        let theme: Arc<dyn Fn(bool) + Send + Sync> = Arc::new(|_| {});
        let cmds: &[(&str, Value)] = &[
            ("boot_info", json!({})),
            ("home_data", json!({ "fast": true })),
            ("live_meters", json!({})),
            ("tweaks_list", json!({})),
            ("profile_preview", json!({ "profile": "oldpc" })),
            ("personalize_data", json!({})),
            ("clean_catalog", json!({})),
            ("startup_list", json!({})),
            ("apps_data", json!({})),
            ("usb_data", json!({})),
            ("diagnostic_data", json!({})),
            ("tools_data", json!({})),
            ("history_data", json!({})),
            ("tv_state", json!({})),
            ("phone_state", json!({})),
        ];
        for (cmd, payload) in cmds {
            let res = dispatch(cmd, payload.clone(), emit.clone(), theme.clone());
            let v = match res {
                Ok(v) => json!({ "ok": true, "data": v }),
                Err(e) => json!({ "ok": false, "error": e }),
            };
            let _ = std::fs::write(format!("{}/{}.json", dir, cmd), v.to_string());
        }
    }
}
