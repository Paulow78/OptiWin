use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use crate::core::common::{CancelToken, Fmt, HistoryEntry, Job, Os, Paths, Proc, Ps, Store};
use crate::core::reg::{Hive, Reg, RegValue};
use crate::core::sysinfo::SysInfo;
use crate::core::tools::MaintenanceSchedule;

#[derive(Clone, Debug)]
pub struct FsSpec {
    pub root: PathBuf,
    pub pattern: String,
    pub min_age_hours: u64,
    pub recurse: bool,
}

impl FsSpec {
    pub fn new(root: impl Into<PathBuf>, min_age_hours: u64, pattern: &str, recurse: bool) -> Self {
        Self {
            root: root.into(),
            pattern: pattern.to_string(),
            min_age_hours,
            recurse,
        }
    }

    pub fn dir(root: impl Into<PathBuf>) -> Self {
        Self::new(root, 0, "*", true)
    }

    pub fn dir_aged(root: impl Into<PathBuf>, hours: u64) -> Self {
        Self::new(root, hours, "*", true)
    }
}

/// Mesure et suppression de fichiers avec garde-fous stricts :
/// jamais de racine ni dossier sensible, jamais de suivi de lien symbolique / jonction NTFS.
pub struct Fs;

impl Fs {
    fn norm(p: &Path) -> String {
        p.to_string_lossy()
            .replace('/', "\\")
            .trim_end_matches('\\')
            .to_ascii_lowercase()
    }

    fn forbidden_roots() -> Vec<String> {
        let mut list = Vec::new();
        let candidates = [
            Some(Paths::windows_dir()),
            Some(Paths::system32_dir()),
            std::env::var("ProgramFiles").ok().map(PathBuf::from),
            std::env::var("ProgramFiles(x86)").ok().map(PathBuf::from),
            Some(Paths::user_profile()),
            Some(Paths::program_data()),
            Some(Paths::local_app_data()),
            Some(Paths::app_data_roaming()),
            Some(Paths::user_profile().join("Documents")),
            Some(Paths::user_profile().join("Downloads")),
            Some(Paths::user_profile().join("Desktop")),
        ];
        for c in candidates.into_iter().flatten() {
            let n = Self::norm(&c);
            if !n.is_empty() {
                list.push(n);
            }
        }
        list
    }

    pub fn is_safe_root(root: &Path) -> bool {
        let n = Self::norm(root);
        if n.len() <= 3 {
            return false;
        }
        !Self::forbidden_roots().iter().any(|f| f == &n)
    }

    fn is_reparse_or_symlink(meta: &fs::Metadata) -> bool {
        if meta.file_type().is_symlink() {
            return true;
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
            if (meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0 {
                return true;
            }
        }
        false
    }

    fn pattern_matches(name: &str, pattern: &str) -> bool {
        if pattern == "*" {
            return true;
        }
        let n = name.to_ascii_lowercase();
        let p = pattern.to_ascii_lowercase();
        if let Some(star) = p.find('*') {
            let pre = &p[..star];
            let suf = &p[star + 1..];
            n.starts_with(pre) && n.ends_with(suf) && n.len() >= pre.len() + suf.len()
        } else {
            n == p
        }
    }

    pub fn measure(specs: &[FsSpec], token: &CancelToken) -> i64 {
        specs
            .iter()
            .map(|s| Self::walk(&s.root, s, false, token))
            .sum()
    }

    pub fn delete(specs: &[FsSpec], token: &CancelToken) -> i64 {
        specs
            .iter()
            .map(|s| Self::walk(&s.root, s, true, token))
            .sum()
    }

    fn walk(dir: &Path, spec: &FsSpec, delete: bool, token: &CancelToken) -> i64 {
        let exact_file = !spec.recurse && spec.pattern != "*";
        if (!Self::is_safe_root(&spec.root) && !exact_file) || !dir.is_dir() {
            return 0;
        }
        let cutoff = if spec.min_age_hours > 0 {
            SystemTime::now()
                .checked_sub(Duration::from_secs(spec.min_age_hours * 3600))
                .unwrap_or(SystemTime::UNIX_EPOCH)
        } else {
            SystemTime::now()
        };

        let Ok(entries) = fs::read_dir(dir) else {
            return 0;
        };
        let mut total = 0i64;
        for entry in entries.flatten() {
            if token.is_cancelled() {
                return total;
            }
            let path = entry.path();
            let Ok(meta) = fs::symlink_metadata(&path) else {
                continue;
            };
            if Self::is_reparse_or_symlink(&meta) {
                continue;
            }
            if meta.is_file() {
                let fname = entry.file_name();
                let fname_s = fname.to_string_lossy();
                if !Self::pattern_matches(&fname_s, &spec.pattern) {
                    continue;
                }
                if spec.min_age_hours > 0 {
                    let mod_new = meta.modified().map(|t| t > cutoff).unwrap_or(true);
                    let cre_new = meta.created().map(|t| t > cutoff).unwrap_or(false);
                    if mod_new || cre_new {
                        continue;
                    }
                }
                let len = meta.len() as i64;
                if delete {
                    let mut perms = meta.permissions();
                    if perms.readonly() {
                        perms.set_readonly(false);
                        let _ = fs::set_permissions(&path, perms);
                    }
                    if fs::remove_file(&path).is_ok() {
                        total += len;
                    }
                } else {
                    total += len;
                }
            } else if meta.is_dir() && spec.recurse {
                total += Self::walk(&path, spec, delete, token);
                if delete && spec.pattern == "*" {
                    let old_enough = spec.min_age_hours == 0
                        || meta.created().map(|t| t < cutoff).unwrap_or(true);
                    if old_enough
                        && fs::read_dir(&path)
                            .map(|mut it| it.next().is_none())
                            .unwrap_or(false)
                    {
                        let _ = fs::remove_dir(&path);
                    }
                }
            }
        }
        total
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct CleanCatDto {
    pub id: String,
    pub group: String,
    pub title: String,
    pub desc: String,
    pub needs_admin: bool,
    pub available: bool,
    pub permanent: bool,
    pub size_unknown: bool,
    pub default_selected: bool,
    pub size: i64,
    pub size_text: String,
}

pub struct Cleaner;

impl Cleaner {
    fn l(rel: &str) -> PathBuf {
        Paths::local_app_data().join(rel)
    }
    fn r(rel: &str) -> PathBuf {
        Paths::app_data_roaming().join(rel)
    }
    fn w(rel: &str) -> PathBuf {
        Paths::windows_dir().join(rel)
    }
    fn pd(rel: &str) -> PathBuf {
        Paths::program_data().join(rel)
    }
    fn sys_root(rel: &str) -> PathBuf {
        PathBuf::from(format!("{}\\{}", Paths::system_drive(), rel))
    }

    fn browser_specs() -> Vec<FsSpec> {
        let mut out = Vec::new();
        for root_rel in [
            r"Google\Chrome\User Data",
            r"Microsoft\Edge\User Data",
            r"BraveSoftware\Brave-Browser\User Data",
            r"Vivaldi\User Data",
            r"Opera Software\Opera Stable",
        ] {
            let root = Self::l(root_rel);
            let Ok(entries) = fs::read_dir(&root) else {
                continue;
            };
            for e in entries.flatten() {
                let p = e.path();
                if !p.is_dir() {
                    continue;
                }
                let name = e.file_name().to_string_lossy().into_owned();
                if name == "Default" || name.starts_with("Profile ") {
                    for sub in [
                        r"Cache\Cache_Data",
                        "Code Cache",
                        "GPUCache",
                        r"Service Worker\CacheStorage",
                        r"Service Worker\ScriptCache",
                    ] {
                        out.push(FsSpec::dir(p.join(sub)));
                    }
                }
            }
        }
        let ff = Self::l(r"Mozilla\Firefox\Profiles");
        if let Ok(entries) = fs::read_dir(&ff) {
            for e in entries.flatten() {
                let p = e.path();
                if p.is_dir() {
                    out.push(FsSpec::dir(p.join("cache2")));
                    out.push(FsSpec::dir(p.join("startupCache")));
                }
            }
        }
        out
    }

    fn app_cache_specs() -> Vec<FsSpec> {
        let mut out = Vec::new();
        for rel in [
            r"discord\Cache\Cache_Data",
            r"discord\Code Cache",
            r"discord\GPUCache",
            r"Code\Cache\Cache_Data",
            r"Code\CachedData",
            r"Code\GPUCache",
        ] {
            let p = Self::r(rel);
            if p.exists() {
                out.push(FsSpec::dir(p));
            }
        }
        for rel in [
            r"Spotify\Data",
            r"Spotify\Browser\Cache\Cache_Data",
            r"Steam\htmlcache\Cache\Cache_Data",
            r"Steam\htmlcache\Code Cache",
        ] {
            let p = Self::l(rel);
            if p.exists() {
                out.push(FsSpec::dir(p));
            }
        }
        out
    }

    pub fn running_browsers() -> Vec<String> {
        #[cfg(windows)]
        {
            let out = Proc::capture("tasklist.exe", "/FO CSV /NH", &CancelToken::new()).to_lowercase();
            let mut found = Vec::new();
            for name in ["chrome", "msedge", "brave", "firefox", "opera", "vivaldi"] {
                if out.contains(&format!("\"{}.exe\"", name)) {
                    found.push(name.to_string());
                }
            }
            found
        }
        #[cfg(not(windows))]
        {
            Vec::new()
        }
    }

    pub fn reboot_pending() -> bool {
        Reg::key_exists(
            Hive::LocalMachine,
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\WindowsUpdate\Auto Update\RebootRequired",
        ) || Reg::key_exists(
            Hive::LocalMachine,
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Component Based Servicing\RebootPending",
        ) || Self::w(r"WinSxS\pending.xml").exists()
    }

    pub fn last_cleanup() -> Option<HistoryEntry> {
        Store::history()
            .into_iter()
            .rev()
            .find(|h| h.id == "clean" || h.id == "maintenance")
    }

    pub fn catalog_meta() -> Vec<CleanCatDto> {
        let admin = Os::is_admin();
        let g1 = "Fichiers temporaires";
        let g2 = "Windows";
        let g3 = "Options à décider";
        let mk = |id: &str,
                  group: &str,
                  title: &str,
                  desc: &str,
                  on: bool,
                  needs_admin: bool,
                  permanent: bool,
                  size_unknown: bool| CleanCatDto {
            id: id.to_string(),
            group: group.to_string(),
            title: title.to_string(),
            desc: desc.to_string(),
            needs_admin,
            available: !needs_admin || admin,
            permanent,
            size_unknown,
            default_selected: on && (!needs_admin || admin),
            size: -1,
            size_text: if size_unknown { "Variable" } else { "—" }.to_string(),
        };

        vec![
            mk("temp.user", g1, "Fichiers temporaires de l'utilisateur", "Fichiers de plus de 24 h, pour ne rien retirer à un programme en cours.", true, false, false, false),
            mk("temp.win", g1, "Fichiers temporaires de Windows", "Dossier Windows\\Temp, fichiers de plus de 24 h.", true, true, false, false),
            mk("browsers", g1, "Caches des navigateurs", "Chrome, Edge, Brave, Firefox, Opera, Vivaldi. Mots de passe, historique et cookies ne sont pas touchés.", true, false, false, false),
            mk("apps.cache", g1, "Caches d'applications (Discord, Spotify, Steam, VS Code)", "Uniquement les caches web et graphiques recréés au besoin. Vos comptes et données ne sont jamais touchés.", true, false, false, false),
            mk("thumbs", g1, "Miniatures de l'Explorateur", "Recréées automatiquement à l'affichage des dossiers.", true, false, false, false),
            mk("shader", g1, "Caches de shaders", "DirectX, NVIDIA et AMD. Recréés au prochain lancement des jeux.", true, false, false, false),
            mk("wu", g2, "Cache de Windows Update", "Mises à jour déjà installées. Ignoré si une installation attend un redémarrage.", true, true, false, false),
            mk("dopt", g2, "Optimisation de la distribution", "Copies de mises à jour conservées pour le partage réseau.", true, true, false, false),
            mk("wer", g2, "Rapports d'erreurs", "Rapports déjà envoyés ou en attente.", true, true, false, false),
            mk("dumps", g2, "Fichiers de vidage après plantage", "Inutiles si vous n'analysez pas un écran bleu en ce moment.", true, true, false, false),
            mk("logs", g2, "Anciens journaux système", "Journaux d'installation de plus de 7 jours.", true, true, false, false),
            mk("winsxs", g3, "Composants Windows remplacés", "Nettoyage officiel par DISM. Peut durer plusieurs minutes.", false, true, false, true),
            mk("setup", g3, "Restes d'installation de Windows", "Dossiers $WINDOWS.~BT, $WINDOWS.~WS et Windows10Upgrade. À éviter pendant une mise à niveau.", false, true, false, false),
            mk("winold", g3, "Ancienne installation (Windows.old)", "Plusieurs Go, mais vous ne pourrez plus revenir à la version précédente de Windows.", false, true, true, false),
            mk("recycle", g3, "Corbeille", "Les fichiers seront supprimés définitivement.", false, false, true, false),
        ]
    }

    fn specs_for(id: &str) -> Vec<FsSpec> {
        match id {
            "temp.user" => vec![FsSpec::dir_aged(std::env::temp_dir(), 24)],
            "temp.win" => vec![FsSpec::dir_aged(Self::w("Temp"), 24)],
            "browsers" => Self::browser_specs(),
            "apps.cache" => Self::app_cache_specs(),
            "thumbs" => vec![FsSpec::new(
                Self::l(r"Microsoft\Windows\Explorer"),
                0,
                "thumbcache_*.db",
                false,
            )],
            "shader" => vec![
                FsSpec::dir(Self::l("D3DSCache")),
                FsSpec::dir(Self::l(r"NVIDIA\DXCache")),
                FsSpec::dir(Self::l(r"NVIDIA\GLCache")),
                FsSpec::dir(Self::l(r"AMD\DxCache")),
                FsSpec::dir(Self::l(r"AMD\GLCache")),
            ],
            "wu" => vec![FsSpec::dir(Self::w(r"SoftwareDistribution\Download"))],
            "dopt" => vec![FsSpec::dir(Self::w(
                r"ServiceProfiles\NetworkService\AppData\Local\Microsoft\Windows\DeliveryOptimization\Cache",
            ))],
            "wer" => vec![
                FsSpec::dir(Self::pd(r"Microsoft\Windows\WER\ReportArchive")),
                FsSpec::dir(Self::pd(r"Microsoft\Windows\WER\ReportQueue")),
                FsSpec::dir(Self::l(r"Microsoft\Windows\WER\ReportArchive")),
                FsSpec::dir(Self::l(r"Microsoft\Windows\WER\ReportQueue")),
            ],
            "dumps" => vec![
                FsSpec::dir(Self::l("CrashDumps")),
                FsSpec::dir(Self::w("Minidump")),
                FsSpec::dir(Self::w("LiveKernelReports")),
                FsSpec::new(Paths::windows_dir(), 0, "MEMORY.DMP", false),
            ],
            "logs" => vec![
                FsSpec::dir_aged(Self::w(r"Logs\CBS"), 168),
                FsSpec::dir_aged(Self::w(r"Logs\DISM"), 168),
            ],
            "setup" => vec![
                FsSpec::dir(Self::sys_root("$WINDOWS.~BT")),
                FsSpec::dir(Self::sys_root("$WINDOWS.~WS")),
                FsSpec::dir(Self::sys_root("Windows10Upgrade")),
            ],
            "winold" => vec![FsSpec::dir(Self::sys_root("Windows.old"))],
            _ => Vec::new(),
        }
    }

    pub fn scan_category(id: &str, token: &CancelToken) -> i64 {
        match id {
            "winsxs" => 0,
            "recycle" => query_recycle_bin_bytes(),
            _ => Fs::measure(&Self::specs_for(id), token),
        }
    }

    pub fn scan_all(token: &CancelToken) -> Vec<CleanCatDto> {
        let mut cats = Self::catalog_meta();
        for c in &mut cats {
            if token.is_cancelled() {
                break;
            }
            if c.size_unknown {
                c.size = 0;
                c.size_text = "Variable".to_string();
            } else {
                let sz = Self::scan_category(&c.id, token);
                c.size = sz;
                c.size_text = if sz == 0 {
                    "Vide".to_string()
                } else {
                    Fmt::size(sz)
                };
            }
        }
        cats
    }

    pub fn clean_category(id: &str, job: &Job) -> i64 {
        match id {
            "browsers" => {
                let run = Self::running_browsers();
                if !run.is_empty() {
                    job.log(format!(
                        "Navigateur ouvert ({}) : les fichiers en cours d'utilisation sont ignorés.",
                        run.join(", ")
                    ));
                }
                Fs::delete(&Self::specs_for(id), &job.token)
            }
            "wu" => {
                if Self::reboot_pending() {
                    job.log("Une mise à jour attend un redémarrage : cache conservé par précaution.");
                    return 0;
                }
                let _ = Proc::run_raw("net.exe", "stop wuauserv /y", |_| {}, &job.token, None);
                let _ = Proc::run_raw("net.exe", "stop bits /y", |_| {}, &job.token, None);
                let freed = Fs::delete(&Self::specs_for(id), &job.token);
                let _ = Proc::run_raw("net.exe", "start bits", |_| {}, &job.token, None);
                let _ = Proc::run_raw("net.exe", "start wuauserv", |_| {}, &job.token, None);
                freed
            }
            "dopt" => {
                let specs = Self::specs_for(id);
                let before = Fs::measure(&specs, &job.token);
                let _ = Ps::run(
                    "Delete-DeliveryOptimizationCache -Force -ErrorAction SilentlyContinue",
                    &job.token,
                );
                (before - Fs::measure(&specs, &job.token)).max(0)
            }
            "winsxs" => {
                let before = SysInfo::system_drive_space().0;
                let _ = Proc::run_raw(
                    "DISM.exe",
                    "/Online /Cleanup-Image /StartComponentCleanup",
                    |l| {
                        if !l.contains('%') {
                            job.log(l);
                        }
                    },
                    &job.token,
                    None,
                );
                (SysInfo::system_drive_space().0 - before).max(0)
            }
            "winold" => {
                let before = SysInfo::system_drive_space().0;
                let key = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\VolumeCaches\Previous Installations";
                if !Reg::key_exists(Hive::LocalMachine, key) {
                    job.log("Nettoyage de disque Windows indisponible.");
                    return 0;
                }
                let _ = Reg::set(Hive::LocalMachine, key, "StateFlags4242", &RegValue::DWord(2));
                let _ = Proc::run_raw("cleanmgr.exe", "/sagerun:4242", |l| job.log(l), &job.token, None);
                (SysInfo::system_drive_space().0 - before).max(0)
            }
            "recycle" => empty_recycle_bin(),
            _ => Fs::delete(&Self::specs_for(id), &job.token),
        }
    }

    pub fn clean_selected(ids: &[String], job: &Job) -> i64 {
        let meta = Self::catalog_meta();
        let chosen: Vec<&CleanCatDto> = meta
            .iter()
            .filter(|c| ids.iter().any(|x| x == &c.id) && c.available)
            .collect();
        let mut total = 0i64;
        for (i, c) in chosen.iter().enumerate() {
            if job.token.is_cancelled() {
                break;
            }
            job.status(&c.title);
            job.progress(100.0 * i as f64 / chosen.len().max(1) as f64);
            let freed = Self::clean_category(&c.id, job);
            total += freed;
            job.log(format!("{} : {}", c.title, Fmt::size(freed)));
        }
        job.progress(100.0);
        Store::add_history("clean", "Nettoyage", &format!("{} libérés", Fmt::size(total)));
        total
    }

    pub fn quick_estimate() -> i64 {
        let tok = CancelToken::new();
        Self::catalog_meta()
            .iter()
            .filter(|c| c.default_selected && !c.size_unknown)
            .map(|c| Self::scan_category(&c.id, &tok))
            .sum()
    }

    pub fn maintenance(job: &Job) -> i64 {
        let chosen = MaintenanceSchedule::load().safe_categories();
        let mut total = 0i64;
        for c in Self::catalog_meta()
            .into_iter()
            .filter(|x| chosen.contains(&x.id) && x.available && !x.permanent && !x.size_unknown)
        {
            if job.token.is_cancelled() {
                break;
            }
            let freed = Self::clean_category(&c.id, job);
            total += freed;
            job.log(format!("{} : {}", c.title, Fmt::size(freed)));
        }
        total
    }
}

#[cfg(windows)]
fn query_recycle_bin_bytes() -> i64 {
    use windows::core::PCWSTR;
    use windows::Win32::UI::Shell::{SHQueryRecycleBinW, SHQUERYRBINFO};
    let mut info = SHQUERYRBINFO {
        cbSize: std::mem::size_of::<SHQUERYRBINFO>() as u32,
        ..Default::default()
    };
    if unsafe { SHQueryRecycleBinW(PCWSTR::null(), &mut info) }.is_ok() {
        info.i64Size
    } else {
        0
    }
}

#[cfg(not(windows))]
fn query_recycle_bin_bytes() -> i64 {
    0
}

#[cfg(windows)]
fn empty_recycle_bin() -> i64 {
    use windows::core::PCWSTR;
    use windows::Win32::UI::Shell::{
        SHEmptyRecycleBinW, SHERB_NOCONFIRMATION, SHERB_NOPROGRESSUI, SHERB_NOSOUND,
    };
    let before = query_recycle_bin_bytes();
    unsafe {
        let _ = SHEmptyRecycleBinW(
            None,
            PCWSTR::null(),
            SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI | SHERB_NOSOUND,
        );
    }
    before
}

#[cfg(not(windows))]
fn empty_recycle_bin() -> i64 {
    0
}

/// Nœud de l'analyseur d'espace disque (sérialisable pour l'exploration interactive dans WebView2).
#[derive(Clone, Debug, Serialize)]
pub struct DirNode {
    pub name: String,
    pub full_path: String,
    pub sub_path: String,
    pub is_file: bool,
    pub is_loose_group: bool,
    pub size: i64,
    pub share: f64,
    pub size_text: String,
    pub kids: Vec<DirNode>,
}

pub struct DiskAnalyzer;

impl DiskAnalyzer {
    const KEEP_FILE_ABOVE: i64 = 50 << 20;

    pub fn scan<F>(root: &Path, token: &CancelToken, on_dir: &F) -> DirNode
    where
        F: Fn(&str),
    {
        let mut node = DirNode {
            name: root.to_string_lossy().into_owned(),
            full_path: root.to_string_lossy().into_owned(),
            sub_path: String::new(),
            is_file: false,
            is_loose_group: false,
            size: 0,
            share: 100.0,
            size_text: "0 o".to_string(),
            kids: Vec::new(),
        };
        Self::walk(root, &mut node, token, on_dir, 0);
        node.size_text = Fmt::size(node.size);
        node
    }

    fn walk<F>(dir: &Path, node: &mut DirNode, token: &CancelToken, on_dir: &F, depth: usize)
    where
        F: Fn(&str),
    {
        if token.is_cancelled() {
            return;
        }
        if depth <= 3 {
            on_dir(&node.full_path);
        }
        let mut loose = 0i64;
        let mut loose_count = 0usize;
        if let Ok(entries) = fs::read_dir(dir) {
            for e in entries.flatten() {
                if token.is_cancelled() {
                    return;
                }
                let p = e.path();
                let Ok(meta) = fs::symlink_metadata(&p) else {
                    continue;
                };
                if Fs::is_reparse_or_symlink(&meta) {
                    continue;
                }
                let name = e.file_name().to_string_lossy().into_owned();
                if meta.is_file() {
                    let len = meta.len() as i64;
                    node.size += len;
                    if len >= Self::KEEP_FILE_ABOVE {
                        node.kids.push(DirNode {
                            name,
                            full_path: p.to_string_lossy().into_owned(),
                            sub_path: String::new(),
                            is_file: true,
                            is_loose_group: false,
                            size: len,
                            share: 0.0,
                            size_text: Fmt::size(len),
                            kids: Vec::new(),
                        });
                    } else {
                        loose += len;
                        loose_count += 1;
                    }
                } else if meta.is_dir() {
                    let mut kid = DirNode {
                        name,
                        full_path: p.to_string_lossy().into_owned(),
                        sub_path: String::new(),
                        is_file: false,
                        is_loose_group: false,
                        size: 0,
                        share: 0.0,
                        size_text: "0 o".to_string(),
                        kids: Vec::new(),
                    };
                    Self::walk(&p, &mut kid, token, on_dir, depth + 1);
                    kid.size_text = Fmt::size(kid.size);
                    node.size += kid.size;
                    node.kids.push(kid);
                }
            }
        }
        if loose_count > 0 {
            node.kids.push(DirNode {
                name: format!("{} petits fichiers", loose_count),
                full_path: node.full_path.clone(),
                sub_path: String::new(),
                is_file: true,
                is_loose_group: true,
                size: loose,
                share: 0.0,
                size_text: Fmt::size(loose),
                kids: Vec::new(),
            });
        }
        node.kids.sort_by(|a, b| b.size.cmp(&a.size));
        if node.size > 0 {
            let total = node.size as f64;
            for k in &mut node.kids {
                k.share = (k.size as f64) * 100.0 / total;
            }
        }
        // Limite la profondeur sérialisée aux 4 premiers niveaux de dossiers pour garder l'IPC fluide, tout en conservant tous les gros fichiers via top_files().
        if depth >= 4 {
            node.kids.retain(|k| k.is_file && !k.is_loose_group);
        }
    }

    pub fn top_files(root: &DirNode, max: usize) -> Vec<DirNode> {
        let mut files = Vec::new();
        Self::collect_files(root, &mut files);
        files.sort_by(|a, b| b.size.cmp(&a.size));
        files.truncate(max);
        let biggest = files.first().map(|f| f.size.max(1) as f64).unwrap_or(1.0);
        files
            .into_iter()
            .map(|f| {
                let parent = Path::new(&f.full_path)
                    .parent()
                    .map(|p| p.to_string_lossy().into_owned())
                    .unwrap_or_default();
                DirNode {
                    name: f.name,
                    full_path: f.full_path,
                    sub_path: parent,
                    is_file: true,
                    is_loose_group: false,
                    size: f.size,
                    share: 100.0 * (f.size as f64) / biggest,
                    size_text: Fmt::size(f.size),
                    kids: Vec::new(),
                }
            })
            .collect()
    }

    fn collect_files(node: &DirNode, acc: &mut Vec<DirNode>) {
        for k in &node.kids {
            if k.is_file {
                if !k.is_loose_group {
                    acc.push(k.clone());
                }
            } else {
                Self::collect_files(k, acc);
            }
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct DuplicateRow {
    pub group_label: String,
    pub name: String,
    pub folder: String,
    pub full_path: String,
    pub size: i64,
    pub size_text: String,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct DuplicateScanResult {
    pub rows: Vec<DuplicateRow>,
    pub group_count: usize,
    pub wasted_bytes: i64,
    pub wasted_text: String,
    pub files_scanned: usize,
}

/// Détecteur de doublons en lecture seule : 3 passes (taille -> 64 Ko SHA-256 -> SHA-256 complet).
/// N'efface jamais rien automatiquement et ignore toujours les liens symboliques.
pub struct DuplicateFinder;

impl DuplicateFinder {
    pub fn scan<F>(
        root: &Path,
        min_bytes: i64,
        token: &CancelToken,
        on_status: &F,
    ) -> Result<DuplicateScanResult, String>
    where
        F: Fn(&str),
    {
        let mut res = DuplicateScanResult::default();
        if !root.is_dir() {
            res.wasted_text = Fmt::size(0);
            return Ok(res);
        }
        let mut by_size: HashMap<i64, Vec<PathBuf>> = HashMap::new();
        Self::walk_collect(
            root,
            min_bytes.max(1),
            &mut by_size,
            &mut res.files_scanned,
            token,
            on_status,
        )?;

        let mut candidates: Vec<(i64, Vec<PathBuf>)> = by_size
            .into_iter()
            .filter(|(_, v)| v.len() > 1)
            .collect();
        candidates.sort_by(|a, b| {
            let wa = a.0 * (a.1.len() as i64 - 1);
            let wb = b.0 * (b.1.len() as i64 - 1);
            wb.cmp(&wa)
        });
        on_status(&format!(
            "Comparaison des empreintes ({} tailles candidates)…",
            candidates.len()
        ));

        let mut groups: Vec<(i64, Vec<PathBuf>)> = Vec::new();
        for (size, paths) in candidates {
            token.check()?;
            let mut by_quick: HashMap<String, Vec<PathBuf>> = HashMap::new();
            for p in paths {
                token.check()?;
                if let Some(h) = hash_file(&p, Some(65_536)) {
                    by_quick.entry(h).or_default().push(p);
                }
            }
            for (_, qlist) in by_quick.into_iter().filter(|(_, v)| v.len() > 1) {
                if size <= 65_536 {
                    groups.push((size, qlist));
                    continue;
                }
                let mut by_full: HashMap<String, Vec<PathBuf>> = HashMap::new();
                for p in qlist {
                    token.check()?;
                    if let Some(h) = hash_file(&p, None) {
                        by_full.entry(h).or_default().push(p);
                    }
                }
                for (_, flist) in by_full.into_iter().filter(|(_, v)| v.len() > 1) {
                    groups.push((size, flist));
                }
            }
        }

        groups.sort_by(|a, b| {
            let wa = a.0 * (a.1.len() as i64 - 1);
            let wb = b.0 * (b.1.len() as i64 - 1);
            wb.cmp(&wa)
        });
        res.group_count = groups.len();
        for (idx, (sz, files)) in groups.into_iter().take(150).enumerate() {
            let waste = sz * (files.len() as i64 - 1);
            res.wasted_bytes += waste;
            let label = format!(
                "Groupe {} — {} copies identiques ({} chacune, {} récupérables)",
                idx + 1,
                files.len(),
                Fmt::size(sz),
                Fmt::size(waste)
            );
            for path in files {
                let name = path
                    .file_name()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let folder = path
                    .parent()
                    .map(|p| p.to_string_lossy().into_owned())
                    .unwrap_or_default();
                res.rows.push(DuplicateRow {
                    group_label: label.clone(),
                    name,
                    folder,
                    full_path: path.to_string_lossy().into_owned(),
                    size: sz,
                    size_text: Fmt::size(sz),
                });
            }
        }
        res.wasted_text = Fmt::size(res.wasted_bytes);
        Ok(res)
    }

    fn walk_collect<F>(
        dir: &Path,
        min_bytes: i64,
        by_size: &mut HashMap<i64, Vec<PathBuf>>,
        count: &mut usize,
        token: &CancelToken,
        on_status: &F,
    ) -> Result<(), String>
    where
        F: Fn(&str),
    {
        token.check()?;
        let Ok(entries) = fs::read_dir(dir) else {
            return Ok(());
        };
        for e in entries.flatten() {
            token.check()?;
            let p = e.path();
            let Ok(meta) = fs::symlink_metadata(&p) else {
                continue;
            };
            if Fs::is_reparse_or_symlink(&meta) {
                continue;
            }
            if meta.is_file() {
                *count += 1;
                if *count % 400 == 0 {
                    on_status(&format!("Inventaire : {} fichiers parcourus…", *count));
                }
                let len = meta.len() as i64;
                if len >= min_bytes {
                    by_size.entry(len).or_default().push(p);
                }
            } else if meta.is_dir() {
                Self::walk_collect(&p, min_bytes, by_size, count, token, on_status)?;
            }
        }
        Ok(())
    }
}

fn hash_file(path: &Path, max_bytes: Option<usize>) -> Option<String> {
    let mut f = File::open(path).ok()?;
    let mut sha = Sha256::new();
    if let Some(limit) = max_bytes {
        let mut buf = vec![0u8; limit];
        let n = f.read(&mut buf).ok()?;
        sha.update(&buf[..n]);
    } else {
        let mut buf = [0u8; 65_536];
        loop {
            let n = f.read(&mut buf).ok()?;
            if n == 0 {
                break;
            }
            sha.update(&buf[..n]);
        }
    }
    Some(hex::encode(sha.finalize()))
}
