use chrono::{DateTime, Local};
use regex::Regex;
use serde::Serialize;
use std::sync::{LazyLock, Mutex, OnceLock};
use std::time::Duration;

use crate::core::cleaner::Cleaner;
use crate::core::common::{Fmt, Native, Os, Paths};
#[cfg(windows)]
use crate::core::common::Ps;
use crate::core::reg::{Hive, Reg};
use crate::core::tweaks::Prof;

#[derive(Clone, Debug, Serialize)]
pub struct SysSnapshot {
    pub machine: String,
    pub os_name: String,
    pub os_version: String,
    pub cpu: String,
    pub gpu: String,
    pub disk_model: String,
    pub disk_type: String,
    pub disk_health: String,
    pub build: i32,
    pub ubr: i32,
    pub cores: i32,
    pub threads: i32,
    pub cpu_mhz: i32,
    pub ram: i64,
    pub is_laptop: bool,
    pub system_disk_is_hdd: bool,
    pub is_uefi: bool,
    pub secure_boot: bool,
    pub disk_unhealthy: bool,
    pub tpm_major: Option<i32>,
    pub installed_on: Option<String>,
    pub is_fresh_install: bool,
}

static SNAPSHOT: OnceLock<SysSnapshot> = OnceLock::new();
static CPU_PREV: Mutex<(u64, u64)> = Mutex::new((0, 0));

pub struct SysInfo;

impl SysInfo {
    pub fn current() -> &'static SysSnapshot {
        SNAPSHOT.get_or_init(load_snapshot)
    }

    pub fn read_memory() -> (i32, i64, i64) {
        #[cfg(windows)]
        {
            use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
            let mut m = MEMORYSTATUSEX {
                dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
                ..Default::default()
            };
            if unsafe { GlobalMemoryStatusEx(&mut m) }.is_ok() {
                let total = m.ullTotalPhys as i64;
                let used = m.ullTotalPhys.saturating_sub(m.ullAvailPhys) as i64;
                return (m.dwMemoryLoad as i32, used, total);
            }
            (0, 0, 0)
        }
        #[cfg(not(windows))]
        {
            (38, 6i64 << 30, 16i64 << 30)
        }
    }

    pub fn ram_total() -> i64 {
        Self::read_memory().2
    }

    pub fn ram_load() -> i32 {
        Self::read_memory().0
    }

    pub fn ram_used() -> i64 {
        Self::read_memory().1
    }

    pub fn read_battery() -> Option<(i32, bool, bool)> {
        #[cfg(windows)]
        {
            use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
            let mut ps = SYSTEM_POWER_STATUS::default();
            if unsafe { GetSystemPowerStatus(&mut ps) }.is_err() {
                return None;
            }
            if ps.BatteryFlag == 128 || ps.BatteryFlag == 255 || ps.BatteryLifePercent > 100 {
                return None;
            }
            Some((
                ps.BatteryLifePercent as i32,
                ps.ACLineStatus == 1,
                (ps.BatteryFlag & 8) != 0,
            ))
        }
        #[cfg(not(windows))]
        {
            None
        }
    }

    pub fn raw_cpu_times() -> Option<(u64, u64)> {
        #[cfg(windows)]
        {
            use windows::Win32::Foundation::FILETIME;
            use windows::Win32::System::Threading::GetSystemTimes;
            let mut idle = FILETIME::default();
            let mut kernel = FILETIME::default();
            let mut user = FILETIME::default();
            if unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) }.is_err()
            {
                return None;
            }
            let ft = |f: FILETIME| ((f.dwHighDateTime as u64) << 32) | (f.dwLowDateTime as u64);
            let i = ft(idle);
            let t = ft(kernel).saturating_add(ft(user));
            Some((i, t))
        }
        #[cfg(not(windows))]
        {
            Some((1000, 2000))
        }
    }

    pub fn cpu_load() -> f64 {
        let Some((idle, total)) = Self::raw_cpu_times() else {
            return 0.0;
        };
        let Ok(mut prev) = CPU_PREV.lock() else {
            return 0.0;
        };
        let (pi, pt) = *prev;
        *prev = (idle, total);
        if pt == 0 || total <= pt {
            return 0.0;
        }
        let dt = (total - pt) as f64;
        let di = idle.saturating_sub(pi) as f64;
        (100.0 * (dt - di) / dt).clamp(0.0, 100.0)
    }

    pub fn uptime() -> Duration {
        Duration::from_millis(Native::uptime_ms())
    }

    /// Renvoie `(free_bytes, total_bytes)` pour un lecteur ou chemin (ex. `C:\`).
    pub fn disk_space(path: &str) -> Option<(i64, i64)> {
        #[cfg(windows)]
        {
            use windows::core::PCWSTR;
            use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
            let w: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
            let mut avail = 0u64;
            let mut total = 0u64;
            let mut free = 0u64;
            if unsafe {
                GetDiskFreeSpaceExW(
                    PCWSTR(w.as_ptr()),
                    Some(&mut avail),
                    Some(&mut total),
                    Some(&mut free),
                )
            }
            .is_ok()
            {
                return Some((avail as i64, total as i64));
            }
            None
        }
        #[cfg(not(windows))]
        {
            let _ = path;
            Some((180i64 << 30, 512i64 << 30))
        }
    }

    pub fn system_drive_root() -> String {
        format!("{}\\", Paths::system_drive())
    }

    pub fn system_drive_space() -> (i64, i64) {
        Self::disk_space(&Self::system_drive_root()).unwrap_or((0, 0))
    }

    pub fn list_ready_drives() -> Vec<(String, String, i64, i64)> {
        #[cfg(windows)]
        {
            use windows::core::PCWSTR;
            use windows::Win32::Storage::FileSystem::{GetLogicalDrives, GetVolumeInformationW};
            let mask = unsafe { GetLogicalDrives() };
            let mut out = Vec::new();
            for i in 0..26u32 {
                if (mask & (1 << i)) == 0 {
                    continue;
                }
                let root = format!("{}:\\", (b'A' + i as u8) as char);
                let Some((free, total)) = Self::disk_space(&root) else {
                    continue;
                };
                if total <= 0 {
                    continue;
                }
                let w: Vec<u16> = root.encode_utf16().chain(std::iter::once(0)).collect();
                let mut fs_buf = [0u16; 64];
                let fs_name = if unsafe {
                    GetVolumeInformationW(
                        PCWSTR(w.as_ptr()),
                        None,
                        None,
                        None,
                        None,
                        Some(&mut fs_buf),
                    )
                }
                .is_ok()
                {
                    let len = fs_buf.iter().position(|&c| c == 0).unwrap_or(fs_buf.len());
                    String::from_utf16_lossy(&fs_buf[..len])
                } else {
                    String::new()
                };
                out.push((root, fs_name, free, total));
            }
            out
        }
        #[cfg(not(windows))]
        {
            vec![(
                "C:\\".to_string(),
                "NTFS".to_string(),
                180i64 << 30,
                512i64 << 30,
            )]
        }
    }

    pub fn recommended_profile(s: &SysSnapshot) -> Prof {
        static GPU_RX: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"(?i)GeForce|RTX|GTX|Radeon RX|Radeon HD|Radeon R[579]|Intel.*Arc").unwrap()
        });
        if (s.ram > 0 && s.ram < (8i64 << 30)) || s.system_disk_is_hdd || (s.threads > 0 && s.threads <= 2) {
            return Prof::OLD_PC;
        }
        if s.is_fresh_install {
            return Prof::FRESH;
        }
        if s.is_laptop {
            return Prof::LAPTOP;
        }
        if GPU_RX.is_match(&s.gpu) {
            Prof::GAMING
        } else {
            Prof::FRESH
        }
    }

    pub fn profile_name(p: Prof) -> &'static str {
        match p {
            Prof::OLD_PC => "Vieux PC",
            Prof::FRESH => "Fraîchement installé",
            Prof::GAMING => "Jeux",
            Prof::LAPTOP => "Portable",
            Prof::PRIVACY => "Confidentialité",
            _ => "Personnalisé",
        }
    }

    pub fn profile_reason(s: &SysSnapshot, p: Prof) -> String {
        let ram = format!("{} de RAM", Fmt::size(s.ram));
        match p {
            Prof::OLD_PC => format!(
                "{}{} : priorité à la légèreté",
                ram,
                if s.system_disk_is_hdd { ", disque dur" } else { "" }
            ),
            Prof::FRESH => {
                if s.is_fresh_install {
                    if let Some(d) = &s.installed_on {
                        return format!("Windows installé le {} : on retire le superflu", d);
                    }
                }
                "Retirer le superflu et les nuisances de Windows".to_string()
            }
            Prof::LAPTOP => {
                "Portable : moins d'activité en arrière-plan, plus d'autonomie".to_string()
            }
            _ => format!("{}, {} : machine récente", ram, s.disk_type),
        }
    }
}

fn load_snapshot() -> SysSnapshot {
    let installed_dt: Option<DateTime<Local>> = Os::install_date();
    let is_fresh = installed_dt
        .map(|d| (Local::now() - d).num_days() < 45)
        .unwrap_or(false);
    let mut snap = SysSnapshot {
        machine: Os::machine_name(),
        os_name: Os::product_name().to_string(),
        os_version: Os::display_version().to_string(),
        cpu: "Inconnu".to_string(),
        gpu: "Inconnue".to_string(),
        disk_model: "Inconnu".to_string(),
        disk_type: "Inconnu".to_string(),
        disk_health: "Inconnue".to_string(),
        build: Os::build(),
        ubr: Os::ubr(),
        cores: 0,
        threads: std::thread::available_parallelism()
            .map(|n| n.get() as i32)
            .unwrap_or(4),
        cpu_mhz: 0,
        ram: SysInfo::ram_total(),
        is_laptop: SysInfo::read_battery().is_some(),
        system_disk_is_hdd: false,
        is_uefi: detect_uefi(),
        secure_boot: Reg::get_i32(
            Hive::LocalMachine,
            r"SYSTEM\CurrentControlSet\Control\SecureBoot\State",
            "UEFISecureBootEnabled",
        ) == Some(1),
        disk_unhealthy: false,
        tpm_major: None,
        installed_on: installed_dt.map(Fmt::date_local),
        is_fresh_install: is_fresh,
    };

    // Lecture ultra-rapide registre CPU (< 1 ms)
    if let Some(raw_cpu) = Reg::get_str(
        Hive::LocalMachine,
        r"HARDWARE\DESCRIPTION\System\CentralProcessor\0",
        "ProcessorNameString",
    ) {
        let cleaned = raw_cpu
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .replace("(R)", "")
            .replace("(TM)", "");
        if !cleaned.is_empty() {
            snap.cpu = cleaned;
        }
    }
    if let Some(mhz) = Reg::get_i32(
        Hive::LocalMachine,
        r"HARDWARE\DESCRIPTION\System\CentralProcessor\0",
        "~MHz",
    ) {
        snap.cpu_mhz = mhz;
    }

    // Lecture ultra-rapide registre GPU (< 1 ms)
    let gpu_class = r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}";
    let mut gpus = Vec::new();
    for sub in Reg::enum_subkeys(Hive::LocalMachine, gpu_class) {
        if sub.len() == 4 && sub.chars().all(|c| c.is_ascii_digit()) {
            if let Some(name) = Reg::get_str(
                Hive::LocalMachine,
                &format!(r"{}\{}", gpu_class, sub),
                "DriverDesc",
            ) {
                let n = name.trim().to_string();
                if !n.is_empty()
                    && !n.contains("Basic")
                    && !n.contains("Remote")
                    && !n.contains("Virtual")
                    && !gpus.contains(&n)
                {
                    gpus.push(n);
                }
            }
        }
    }
    if !gpus.is_empty() {
        snap.gpu = gpus.join(" + ");
    }

    // Requête PowerShell unique regroupant cœurs physiques, disque système et TPM
    #[cfg(windows)]
    {
        let letter = Paths::system_drive().chars().next().unwrap_or('C');
        let disk_num = crate::core::usb::Disks::disk_number_of(letter);
        let script = format!(
            "$cpu = Get-CimInstance Win32_Processor | Select-Object -First 1 NumberOfCores,NumberOfLogicalProcessors,MaxClockSpeed,Name;\
             $pd = Get-PhysicalDisk | Where-Object {{ $_.DeviceId -eq '{}' }} | Select-Object -First 1 FriendlyName,MediaType,BusType,HealthStatus;\
             $tpm = $null; try {{ $tpm = Get-CimInstance -Namespace root\\cimv2\\security\\microsofttpm -ClassName Win32_Tpm -ErrorAction Stop | Select-Object -First 1 SpecVersion }} catch {{}};\
             [pscustomobject]@{{ Cores=$cpu.NumberOfCores; Threads=$cpu.NumberOfLogicalProcessors; Mhz=$cpu.MaxClockSpeed; CpuName=$cpu.Name;\
               DiskModel=$pd.FriendlyName; DiskMedia=[string]$pd.MediaType; DiskBus=[string]$pd.BusType; DiskHealth=[string]$pd.HealthStatus; Tpm=$tpm.SpecVersion }} | ConvertTo-Json -Compress",
            disk_num
        );
        let out = Ps::run_quick(&script);
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&out) {
            if let Some(c) = v.get("Cores").and_then(|x| x.as_i64()) {
                if c > 0 {
                    snap.cores = c as i32;
                }
            }
            if let Some(t) = v.get("Threads").and_then(|x| x.as_i64()) {
                if t > 0 {
                    snap.threads = t as i32;
                }
            }
            if let Some(m) = v.get("Mhz").and_then(|x| x.as_i64()) {
                if m > 0 {
                    snap.cpu_mhz = m as i32;
                }
            }
            if snap.cpu == "Inconnu" {
                if let Some(cn) = v.get("CpuName").and_then(|x| x.as_str()) {
                    let clean = cn
                        .split_whitespace()
                        .collect::<Vec<_>>()
                        .join(" ")
                        .replace("(R)", "")
                        .replace("(TM)", "");
                    if !clean.is_empty() {
                        snap.cpu = clean;
                    }
                }
            }
            if let Some(dm) = v.get("DiskModel").and_then(|x| x.as_str()) {
                if !dm.trim().is_empty() {
                    snap.disk_model = dm.trim().to_string();
                }
            }
            let media = v.get("DiskMedia").and_then(|x| x.as_str()).unwrap_or("");
            let bus = v.get("DiskBus").and_then(|x| x.as_str()).unwrap_or("");
            snap.system_disk_is_hdd = media.eq_ignore_ascii_case("HDD") || media == "3";
            snap.disk_type = if snap.system_disk_is_hdd {
                "HDD"
            } else if bus.eq_ignore_ascii_case("NVMe") || bus == "17" {
                "SSD NVMe"
            } else if media.eq_ignore_ascii_case("SSD") || media == "4" {
                "SSD"
            } else {
                "Inconnu"
            }
            .to_string();
            let health = v.get("DiskHealth").and_then(|x| x.as_str()).unwrap_or("");
            snap.disk_health = match health {
                "Healthy" | "0" => "Bonne",
                "Warning" | "1" => {
                    snap.disk_unhealthy = true;
                    "Avertissement"
                }
                "Unhealthy" | "2" => {
                    snap.disk_unhealthy = true;
                    "Défaillant"
                }
                _ => "Inconnue",
            }
            .to_string();
            if let Some(spec) = v.get("Tpm").and_then(|x| x.as_str()) {
                if let Some(first) = spec.split(['.', ',']).next() {
                    if let Ok(maj) = first.trim().parse::<i32>() {
                        snap.tpm_major = Some(maj);
                    }
                }
            }
        }
    }

    if snap.cores <= 0 {
        snap.cores = (snap.threads / 2).max(1);
    }
    snap
}

fn detect_uefi() -> bool {
    #[cfg(windows)]
    {
        use windows::Win32::System::SystemInformation::{
            FirmwareTypeUefi, GetFirmwareType, FIRMWARE_TYPE,
        };
        let mut t = FIRMWARE_TYPE::default();
        unsafe { GetFirmwareType(&mut t).is_ok() && t == FirmwareTypeUefi }
    }
    #[cfg(not(windows))]
    {
        true
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Insight {
    pub level: String,
    pub title: String,
    pub detail: String,
    pub action_label: Option<String>,
    pub action_page: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct HealthResult {
    pub score: i32,
    pub verdict: String,
    pub insights: Vec<Insight>,
}

pub struct Health;

impl Health {
    pub fn compute(
        s: &SysSnapshot,
        cleanable: i64,
        enabled_startup: usize,
        coverage_missing: usize,
    ) -> HealthResult {
        let mut score = 100i32;
        let mut insights: Vec<Insight> = Vec::new();
        let mut add = |cost: i32,
                       lvl: &str,
                       title: String,
                       detail: String,
                       label: Option<&str>,
                       page: Option<&str>| {
            score -= cost;
            insights.push(Insight {
                level: lvl.to_string(),
                title,
                detail,
                action_label: label.map(|x| x.to_string()),
                action_page: page.map(|x| x.to_string()),
            });
        };

        if s.disk_unhealthy {
            add(
                30,
                "bad",
                "Le disque système signale un problème".to_string(),
                format!("État : {}. Sauvegardez vos fichiers dès maintenant.", s.disk_health),
                Some("Voir"),
                Some("diagnostic"),
            );
        }

        let (free, total) = SysInfo::system_drive_space();
        if total > 0 {
            let pct = 100.0 * (free as f64) / (total as f64);
            let root = SysInfo::system_drive_root();
            if pct < 10.0 {
                add(
                    25,
                    "bad",
                    "Disque presque plein".to_string(),
                    format!(
                        "Il reste {} sur {} : Windows ralentit nettement sous 10 %.",
                        Fmt::size(free),
                        root
                    ),
                    Some("Nettoyer"),
                    Some("clean"),
                );
            } else if pct < 20.0 {
                add(
                    10,
                    "warn",
                    "Espace disque limité".to_string(),
                    format!("Il reste {} sur {}.", Fmt::size(free), root),
                    Some("Nettoyer"),
                    Some("clean"),
                );
            }
        }

        if cleanable > (5i64 << 30) {
            add(
                10,
                "warn",
                format!("{} récupérables", Fmt::size(cleanable)),
                "Caches et fichiers temporaires que Windows ne supprime pas seul.".to_string(),
                Some("Nettoyer"),
                Some("clean"),
            );
        } else if cleanable > (1i64 << 30) {
            add(
                5,
                "info",
                format!("{} récupérables", Fmt::size(cleanable)),
                "Caches et fichiers temporaires.".to_string(),
                Some("Nettoyer"),
                Some("clean"),
            );
        }

        if enabled_startup > 10 {
            add(
                10,
                "warn",
                format!("{} programmes au démarrage", enabled_startup),
                "Chacun allonge l'ouverture de session et occupe de la mémoire.".to_string(),
                Some("Trier"),
                Some("startup"),
            );
        } else if enabled_startup > 5 {
            add(
                5,
                "info",
                format!("{} programmes au démarrage", enabled_startup),
                "Quelques-uns sont sans doute superflus.".to_string(),
                Some("Trier"),
                Some("startup"),
            );
        }

        if coverage_missing > 0 {
            let cost = ((coverage_missing as i32) * 2).min(20);
            add(
                cost,
                if coverage_missing > 5 { "warn" } else { "info" },
                format!(
                    "{} {} à appliquer",
                    coverage_missing,
                    if coverage_missing > 1 {
                        "réglages conseillés"
                    } else {
                        "réglage conseillé"
                    }
                ),
                "Pour le profil adapté à ce PC. Tous sont réversibles.".to_string(),
                Some("Voir"),
                Some("optimize"),
            );
        }

        let up = SysInfo::uptime();
        if up.as_secs() > 14 * 86_400 {
            add(
                5,
                "info",
                format!("Allumé depuis {}", Fmt::span(up)),
                "Un redémarrage libère la mémoire et termine les mises à jour.".to_string(),
                None,
                None,
            );
        }

        let ram_pct = SysInfo::ram_load();
        if ram_pct > 85 {
            add(
                10,
                "warn",
                "Mémoire saturée".to_string(),
                format!("{} % de la RAM est utilisée en ce moment.", ram_pct),
                Some("Voir"),
                Some("diagnostic"),
            );
        }

        if Cleaner::reboot_pending() {
            add(
                3,
                "info",
                "Un redémarrage est en attente".to_string(),
                "Une mise à jour de Windows attend un redémarrage pour se terminer.".to_string(),
                None,
                None,
            );
        }

        if s.system_disk_is_hdd {
            add(
                0,
                "info",
                "Windows est sur un disque dur mécanique".to_string(),
                "Un SSD est, de loin, l'amélioration la plus sensible pour ce PC. Les réglages ne remplacent pas ce changement.".to_string(),
                None,
                None,
            );
        }

        if insights.is_empty() {
            insights.push(Insight {
                level: "ok".to_string(),
                title: "Rien à signaler".to_string(),
                detail: "Aucun point mesuré ne demande d'action.".to_string(),
                action_label: None,
                action_page: None,
            });
        }

        score = score.clamp(0, 100);
        insights.sort_by_key(|i| match i.level.as_str() {
            "bad" => 0,
            "warn" => 1,
            "info" => 2,
            _ => 3,
        });

        let verdict = if score >= 85 {
            "Très bon état"
        } else if score >= 65 {
            "Bon état, améliorable"
        } else if score >= 45 {
            "À entretenir"
        } else {
            "Mérite une vraie remise en forme"
        }
        .to_string();

        HealthResult {
            score,
            verdict,
            insights,
        }
    }
}
