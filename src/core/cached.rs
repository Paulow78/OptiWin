//! Lectures système lentes (PowerShell, winget, powercfg, parcours disque) mises en cache.
//!
//! Chaque page appelait ces lectures à chaque affichage : 3 s pour l'onglet USB, 6 s pour le
//! diagnostic, 3,6 s pour les outils. Elles sont maintenant calculées une fois, en arrière-plan
//! au lancement, puis gardées quelques dizaines de secondes. Toute action qui modifie l'état
//! (bascule d'un programme au démarrage, désinstallation, nettoyage, DNS…) invalide la clé
//! concernée pour que l'écran suivant affiche la réalité.

use std::time::Duration;

use crate::core::apps::{AppsCatalog, BloatApp};
use crate::core::cleaner::Cleaner;
use crate::core::metrics::{CrashReader, CrashRow, DiskHealth, DiskHealthReader, NetAdapterRow, NetworkSnapshot};
use crate::core::perf::Memo;
use crate::core::startup::{StartupItem, StartupManager};
use crate::core::sysinfo::SysInfo;
use crate::core::tools::{CheckItem, PowerPlanRow, PowerPlans, Win11Check};
use crate::core::usb::{Disks, Multiboot, UsbDisk};
use crate::core::wireless_battery::{WirelessBattery, WirelessDeviceBattery};

const fn secs(s: u64) -> Duration {
    Duration::from_secs(s)
}

pub const STARTUP: &str = "startup.list";
pub const APPX: &str = "apps.appx";
pub const WINGET: &str = "apps.winget";
pub const USB_DISKS: &str = "usb.disks";
pub const USB_DISKS_EXT: &str = "usb.disks.ext";
pub const VENTOY: &str = "usb.ventoy";
pub const NETWORK: &str = "net.adapters";
pub const CRASHES: &str = "diag.crashes";
pub const DISK_HEALTH: &str = "diag.disks";
pub const POWER: &str = "tools.power";
pub const WIN11: &str = "tools.win11";
pub const WIRELESS: &str = "sys.wireless";
pub const CLEAN_ESTIMATE: &str = "clean.estimate";

const CLEAN_TTL: Duration = secs(180);

pub fn startup() -> Vec<StartupItem> {
    Memo::get(STARTUP, secs(60), StartupManager::list)
}

pub fn appx() -> Result<Vec<BloatApp>, String> {
    Memo::get(APPX, secs(120), AppsCatalog::list_installed)
}

pub fn winget_available() -> bool {
    Memo::get(WINGET, secs(900), AppsCatalog::winget_available)
}

pub fn usb_disks(include_external: bool) -> Vec<UsbDisk> {
    if include_external {
        Memo::get(USB_DISKS_EXT, secs(20), || Disks::list(true))
    } else {
        Memo::get(USB_DISKS, secs(20), || Disks::list(false))
    }
}

pub fn ventoy_keys() -> Vec<String> {
    Memo::get(VENTOY, secs(20), Multiboot::existing_keys)
}

/// Liste des disques à relire (fin d'écriture d'une clé).
pub fn invalidate_usb() {
    invalidate_for("usb_data");
}

pub fn network() -> Vec<NetAdapterRow> {
    Memo::get(NETWORK, secs(30), NetworkSnapshot::read)
}

pub fn crashes() -> Vec<CrashRow> {
    Memo::get(CRASHES, secs(120), || CrashReader::read_recent(30, 5))
}

pub fn disk_health() -> Result<Vec<DiskHealth>, String> {
    Memo::get(DISK_HEALTH, secs(120), DiskHealthReader::read)
}

pub fn power_plans() -> Vec<PowerPlanRow> {
    Memo::get(POWER, secs(60), PowerPlans::list)
}

pub fn win11() -> Vec<CheckItem> {
    Memo::get(WIN11, secs(600), || Win11Check::run(&SysInfo::current_best()))
}

pub fn wireless() -> Vec<WirelessDeviceBattery> {
    Memo::get(WIRELESS, secs(15), WirelessBattery::read_all)
}

/// Estimation de l'espace récupérable (parcours des dossiers temporaires, caches…).
pub fn clean_estimate() -> i64 {
    Memo::get(CLEAN_ESTIMATE, CLEAN_TTL, Cleaner::quick_estimate)
}

/// Estimation déjà connue, sans lancer le parcours (l'accueil ne doit jamais l'attendre).
pub fn clean_estimate_ready() -> Option<i64> {
    Memo::peek(CLEAN_ESTIMATE, CLEAN_TTL)
}

/// F5 / Actualiser : oublie les lectures dont dépend la page demandée.
pub fn invalidate_for(cmd: &str) {
    let keys: &[&'static str] = match cmd {
        "home_data" => &[STARTUP, WIRELESS],
        "startup_list" => &[STARTUP],
        "apps_data" => &[APPX, WINGET],
        "usb_data" => &[USB_DISKS, USB_DISKS_EXT, VENTOY],
        "diagnostic_data" => &[NETWORK, CRASHES, DISK_HEALTH, WIRELESS],
        "tools_data" => &[NETWORK, POWER, WIN11],
        _ => &[],
    };
    for k in keys {
        Memo::invalidate(k);
    }
}

/// Préchauffage lancé au démarrage, avant même la création de la fenêtre : tout ce dont
/// l'accueil a besoin (fiche système, palette du fond d'écran, état des réglages) est prêt
/// quand WebView2 a fini de s'initialiser, ce qui prend à lui seul une à plusieurs secondes.
pub fn warm_boot() {
    let spawn = |name: &str, f: fn()| {
        let _ = std::thread::Builder::new().name(name.into()).spawn(f);
    };
    spawn("warm-sys", || {
        let _ = SysInfo::current();
        crate::core::perf::Perf::mark("fiche système prête");
        let _ = SysInfo::disk_health();
        crate::core::perf::Perf::mark("santé du disque connue");
    });
    spawn("warm-wallpaper", || {
        let _ = crate::core::wallpaper::WallpaperTheme::resolve(true, false);
        crate::core::perf::Perf::mark("palette du fond d'écran prête");
    });
    spawn("warm-tweaks", || {
        let n = crate::core::tweak_catalog::TweakCatalog::all()
            .iter()
            .filter(|t| t.is_supported())
            .filter(|t| t.is_applied())
            .count();
        crate::core::perf::Perf::mark(&format!("état des réglages lu ({} actifs)", n));
    });
}

/// Préchauffage des pages secondaires, lancé peu après l'affichage de l'accueil.
/// Trois files rangées dans l'ordre des pages ; chaque lecture lente (PowerShell, winget) n'est faite
/// qu'une fois, et une page ouverte pendant le préchauffage attend simplement le même résultat.
pub fn warm_pages() {
    std::thread::sleep(Duration::from_millis(600));
    let lanes: [(&str, fn()); 3] = [
        ("warm-apps", || {
            let _ = startup();
            let _ = winget_available();
            let _ = appx();
            let _ = power_plans();
        }),
        ("warm-clean-usb", || {
            let _ = clean_estimate();
            let _ = usb_disks(false);
            let _ = ventoy_keys();
        }),
        ("warm-diag", || {
            let _ = network();
            let _ = win11();
            let _ = crashes();
            let _ = disk_health();
        }),
    ];
    let handles: Vec<_> = lanes
        .into_iter()
        .filter_map(|(name, f)| std::thread::Builder::new().name(name.into()).spawn(f).ok())
        .collect();
    for h in handles {
        let _ = h.join();
    }
    crate::core::perf::Perf::mark("préchauffage des pages terminé");
}
