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
static DISK_HEALTH: OnceLock<String> = OnceLock::new();

/// Libellé du type de disque d'après le bus (17 = NVMe) et la pénalité de recherche (vraie pour un disque dur).
pub fn disk_type_label(bus_type: u32, seek_penalty: Option<bool>) -> &'static str {
    match seek_penalty {
        Some(true) => "HDD",
        _ if bus_type == 17 => "SSD NVMe",
        Some(false) => "SSD",
        None => "Inconnu",
    }
}

/// Traduit l'état renvoyé par le stockage Windows et le reporte dans le snapshot.
fn apply_health(s: &mut SysSnapshot, raw: &str) {
    let (label, bad) = match raw.trim() {
        "Healthy" | "0" => ("Bonne", false),
        "Warning" | "1" => ("Avertissement", true),
        "Unhealthy" | "2" => ("Défaillant", true),
        _ => ("Inconnue", false),
    };
    s.disk_health = label.to_string();
    s.disk_unhealthy = bad;
}

fn read_disk_health() -> String {
    #[cfg(windows)]
    {
        let letter = Paths::system_drive().chars().next().unwrap_or('C');
        let disk_num = crate::core::usb::Disks::disk_number_of(letter);
        if disk_num < 0 {
            return String::new();
        }
        // Classe CIM du stockage plutôt que Get-PhysicalDisk : évite de charger le module Storage complet.
        let script = format!(
            "$d = Get-CimInstance -Namespace root\\Microsoft\\Windows\\Storage -ClassName MSFT_PhysicalDisk -ErrorAction SilentlyContinue | Where-Object {{ $_.DeviceId -eq '{}' }} | Select-Object -First 1; if ($d) {{ [string]$d.HealthStatus }}",
            disk_num
        );
        Ps::run_quick(&script).trim().to_string()
    }
    #[cfg(not(windows))]
    {
        String::new()
    }
}

/// Lit un STORAGE_DEVICE_DESCRIPTOR brut : type de bus, fabricant et modèle (fonction pure testable).
pub fn parse_storage_descriptor(buf: &[u8]) -> Option<(u32, String)> {
    let u32_at = |o: usize| buf.get(o..o + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    let size = (u32_at(4)? as usize).min(buf.len());
    let text_at = |off: u32| -> String {
        let o = off as usize;
        if o == 0 || o >= size {
            return String::new();
        }
        let end = buf[o..size].iter().position(|&c| c == 0).map(|e| o + e).unwrap_or(size);
        String::from_utf8_lossy(&buf[o..end]).trim().to_string()
    };
    let vendor = text_at(u32_at(12)?);
    let product = text_at(u32_at(16)?);
    let bus = u32_at(28)?;
    let model = if vendor.is_empty() || product.to_lowercase().starts_with(&vendor.to_lowercase()) {
        product
    } else {
        format!("{} {}", vendor, product)
    };
    Some((bus, model.split_whitespace().collect::<Vec<_>>().join(" ")))
}

#[cfg(windows)]
mod native {
    use std::ffi::c_void;
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::Storage::FileSystem::{
        CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };
    use windows::Win32::System::Ioctl::{
        PropertyStandardQuery, StorageDeviceProperty, StorageDeviceSeekPenaltyProperty,
        IOCTL_STORAGE_QUERY_PROPERTY, STORAGE_PROPERTY_ID, STORAGE_PROPERTY_QUERY,
    };
    use windows::Win32::System::SystemInformation::{
        GetLogicalProcessorInformation, RelationProcessorCore, SYSTEM_LOGICAL_PROCESSOR_INFORMATION,
    };
    use windows::Win32::System::TpmBaseServices::{Tbsi_GetDeviceInfo, TPM_DEVICE_INFO};
    use windows::Win32::System::IO::DeviceIoControl;

    pub struct DiskInfo {
        pub model: String,
        pub bus_type: u32,
        pub seek_penalty: Option<bool>,
    }

    pub fn physical_cores() -> Option<i32> {
        let mut len = 0u32;
        unsafe {
            let _ = GetLogicalProcessorInformation(None, &mut len);
        }
        let item = std::mem::size_of::<SYSTEM_LOGICAL_PROCESSOR_INFORMATION>();
        if len == 0 || item == 0 {
            return None;
        }
        let mut buf: Vec<SYSTEM_LOGICAL_PROCESSOR_INFORMATION> =
            vec![unsafe { std::mem::zeroed() }; (len as usize).div_ceil(item)];
        unsafe { GetLogicalProcessorInformation(Some(buf.as_mut_ptr()), &mut len) }.ok()?;
        let n = (len as usize / item).min(buf.len());
        let cores = buf[..n].iter().filter(|i| i.Relationship == RelationProcessorCore).count();
        (cores > 0).then_some(cores as i32)
    }

    fn query(h: windows::Win32::Foundation::HANDLE, id: STORAGE_PROPERTY_ID, out: &mut [u8]) -> bool {
        let q = STORAGE_PROPERTY_QUERY {
            PropertyId: id,
            QueryType: PropertyStandardQuery,
            AdditionalParameters: [0u8; 1],
        };
        let mut ret = 0u32;
        unsafe {
            DeviceIoControl(
                h,
                IOCTL_STORAGE_QUERY_PROPERTY,
                Some(&q as *const _ as *const c_void),
                std::mem::size_of::<STORAGE_PROPERTY_QUERY>() as u32,
                Some(out.as_mut_ptr() as *mut c_void),
                out.len() as u32,
                Some(&mut ret),
                None,
            )
        }
        .is_ok()
            && ret > 0
    }

    /// Modèle, bus et type (SSD/HDD) d'un disque physique, sans droits administrateur.
    pub fn disk_info(num: i32) -> Option<DiskInfo> {
        let name: Vec<u16> = format!("\\\\.\\PhysicalDrive{}", num)
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        // Accès 0 : interrogation seulement, rien ne peut être lu ni écrit sur le disque.
        let h = unsafe {
            CreateFileW(
                PCWSTR(name.as_ptr()),
                0,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                None,
                OPEN_EXISTING,
                FILE_FLAGS_AND_ATTRIBUTES(0),
                None,
            )
        }
        .ok()?;
        let mut desc = vec![0u8; 1024];
        let info = if query(h, StorageDeviceProperty, &mut desc) {
            super::parse_storage_descriptor(&desc)
        } else {
            None
        };
        let mut pen = [0u8; 12];
        let seek = if query(h, StorageDeviceSeekPenaltyProperty, &mut pen) {
            Some(pen[8] != 0)
        } else {
            None
        };
        unsafe {
            let _ = CloseHandle(h);
        }
        let (bus_type, model) = info?;
        Some(DiskInfo { model, bus_type, seek_penalty: seek })
    }

    /// Version majeure du TPM (2 pour TPM 2.0), ou None s'il n'y en a pas.
    pub fn tpm_major() -> Option<i32> {
        let mut info = TPM_DEVICE_INFO::default();
        let r = unsafe {
            Tbsi_GetDeviceInfo(
                std::mem::size_of::<TPM_DEVICE_INFO>() as u32,
                &mut info as *mut _ as *mut c_void,
            )
        };
        if r != 0 {
            return None;
        }
        match info.tpmVersion {
            1 => Some(1),
            2 => Some(2),
            _ => None,
        }
    }
}
static CPU_PREV: Mutex<(u64, u64)> = Mutex::new((0, 0));

pub struct SysInfo;

impl SysInfo {
    pub fn current() -> &'static SysSnapshot {
        SNAPSHOT.get_or_init(load_snapshot)
    }

    /// Snapshot complété par la santé du disque si elle est déjà connue (ne bloque jamais).
    pub fn current_best() -> SysSnapshot {
        let mut s = Self::current().clone();
        if let Some(h) = DISK_HEALTH.get() {
            apply_health(&mut s, h);
        }
        s
    }

    /// Snapshot complété par la santé du disque, quitte à l'attendre (rapport, auto-tests).
    pub fn current_full() -> SysSnapshot {
        let mut s = Self::current().clone();
        apply_health(&mut s, Self::disk_health());
        s
    }

    /// État du disque système selon Windows (« Healthy », « Warning »…), lu une fois par session.
    /// Le stockage Windows met une à trois secondes à répondre : le préchauffage l'appelle au lancement.
    pub fn disk_health() -> &'static str {
        DISK_HEALTH.get_or_init(read_disk_health).as_str()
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

    // Cœurs, disque système et TPM lus par les API Windows : quelques millisecondes, sans PowerShell.
    // Seule la santé du disque passe encore par le stockage Windows, en arrière-plan (voir disk_health).
    #[cfg(windows)]
    {
        if let Some(c) = native::physical_cores() {
            snap.cores = c;
        }
        let letter = Paths::system_drive().chars().next().unwrap_or('C');
        let disk_num = crate::core::usb::Disks::disk_number_of(letter);
        if disk_num >= 0 {
            if let Some(d) = native::disk_info(disk_num) {
                if !d.model.is_empty() {
                    snap.disk_model = d.model;
                }
                snap.system_disk_is_hdd = d.seek_penalty == Some(true);
                snap.disk_type = disk_type_label(d.bus_type, d.seek_penalty).to_string();
            }
        }
        snap.tpm_major = native::tpm_major();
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

#[cfg(test)]
mod native_parsing_tests {
    use super::*;

    /// STORAGE_DEVICE_DESCRIPTOR minimal : en-tête de 36 octets puis les chaînes ASCII.
    fn descriptor(vendor: &str, product: &str, bus: u32) -> Vec<u8> {
        let mut b = vec![0u8; 36];
        let mut push = |b: &mut Vec<u8>, s: &str| -> u32 {
            if s.is_empty() {
                return 0;
            }
            let off = b.len() as u32;
            b.extend_from_slice(s.as_bytes());
            b.push(0);
            off
        };
        let v = push(&mut b, vendor);
        let p = push(&mut b, product);
        let size = b.len() as u32;
        b[0..4].copy_from_slice(&1u32.to_le_bytes());
        b[4..8].copy_from_slice(&size.to_le_bytes());
        b[12..16].copy_from_slice(&v.to_le_bytes());
        b[16..20].copy_from_slice(&p.to_le_bytes());
        b[28..32].copy_from_slice(&bus.to_le_bytes());
        b.resize(1024, 0);
        b
    }

    #[test]
    fn storage_descriptor_joins_vendor_and_product() {
        let d = descriptor("WDC     ", "WD10EZEX-08WN4A0  ", 11);
        assert_eq!(parse_storage_descriptor(&d), Some((11, "WDC WD10EZEX-08WN4A0".to_string())));
    }

    #[test]
    fn storage_descriptor_avoids_repeating_the_vendor() {
        let d = descriptor("Samsung", "Samsung SSD 980 PRO 1TB", 17);
        assert_eq!(parse_storage_descriptor(&d), Some((17, "Samsung SSD 980 PRO 1TB".to_string())));
        let nvme = descriptor("", "KINGSTON SNV2S1000G", 17);
        assert_eq!(parse_storage_descriptor(&nvme), Some((17, "KINGSTON SNV2S1000G".to_string())));
    }

    #[test]
    fn storage_descriptor_rejects_short_buffers() {
        assert_eq!(parse_storage_descriptor(&[0u8; 10]), None);
    }

    #[test]
    fn disk_type_prefers_seek_penalty_then_bus() {
        assert_eq!(disk_type_label(11, Some(true)), "HDD");
        assert_eq!(disk_type_label(17, Some(false)), "SSD NVMe");
        assert_eq!(disk_type_label(17, None), "SSD NVMe");
        assert_eq!(disk_type_label(11, Some(false)), "SSD");
        assert_eq!(disk_type_label(11, None), "Inconnu");
    }

    #[test]
    fn disk_health_is_translated() {
        let mut s = SysInfo::current().clone();
        apply_health(&mut s, "Warning");
        assert!(s.disk_unhealthy);
        assert_eq!(s.disk_health, "Avertissement");
        apply_health(&mut s, "Healthy");
        assert!(!s.disk_unhealthy);
        assert_eq!(s.disk_health, "Bonne");
    }
}
