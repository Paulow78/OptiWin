use chrono::Local;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::net::{IpAddr, SocketAddr, UdpSocket};
use std::path::Path;
use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use crate::core::common::{
    unique_suffix, xml_escape, CancelToken, Fmt, Job, Native, Os, Paths, Proc, Ps, Store,
};
use crate::core::metrics::{NetworkSnapshot, TopProcesses};
use crate::core::reg::{Hive, Reg};
use crate::core::startup::StartupManager;
use crate::core::sysinfo::{SysInfo, SysSnapshot};
use crate::core::tweak_catalog::TweakCatalog;
use crate::core::usb::RescueKit;

static PCT_RX: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(\d{1,3}(?:[.,]\d+)?)\s*%").unwrap());
static CPU_INTEL_RX: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"i[3579]-(\d{4,5})").unwrap());
static CPU_ULTRA_RX: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"Core\(?.*Ultra").unwrap());
static CPU_RYZEN_RX: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"Ryzen\s+(?:Threadripper\s+)?\d\s+(\d)\d{3}").unwrap());
static POWER_PLAN_RX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"([0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12})\s+\(([^)]+)\)\s*(\*?)").unwrap()
});
static GUID_RX: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[0-9a-fA-F\-]{36}$").unwrap());

#[derive(Clone, Debug, Serialize)]
pub struct ToolMeta {
    pub id: String,
    pub title: String,
    pub desc: String,
    pub icon: String,
    pub duration: String,
    pub needs_admin: bool,
    pub can_run: bool,
    pub confirm: Option<String>,
    pub pick_folder: bool,
}

pub struct Tools;

impl Tools {
    const TASK_NAME: &'static str = r"OptiTech\Entretien";
    const LEGACY_TASK_NAME: &'static str = r"OptiWin\Entretien";

    pub fn tracked(job: &Job, exe: &str, args: &str) -> Result<i32, String> {
        Proc::run_raw(
            exe,
            args,
            |l| {
                if let Some(c) = PCT_RX.captures(l) {
                    if let Ok(v) = c[1].replace(',', ".").parse::<f64>() {
                        if v <= 100.0 {
                            job.progress(v);
                        }
                    }
                    if l.contains("[==") || l.contains("[ ") || l.len() < 60 {
                        return;
                    }
                }
                job.log(l.trim());
            },
            &job.token,
            None,
        )
    }

    pub fn catalog() -> Vec<ToolMeta> {
        let admin = Os::is_admin();
        let weekly = Self::weekly_installed();
        let sched = MaintenanceSchedule::load().summary_text();
        let mk = |id: &str,
                  icon: &str,
                  title: &str,
                  desc: &str,
                  dur: &str,
                  needs_admin: bool,
                  confirm: Option<&str>,
                  pick_folder: bool| ToolMeta {
            id: id.into(),
            title: title.into(),
            desc: desc.into(),
            icon: icon.into(),
            duration: dur.into(),
            needs_admin,
            can_run: !needs_admin || admin,
            confirm: confirm.map(|s| s.into()),
            pick_folder,
        };

        vec![
            mk("repair", "shield", "Réparer les fichiers système", "DISM puis SFC : compare Windows à une copie saine et remplace ce qui est abîmé.", "10 à 30 min", true, None, false),
            mk("defrag", "drive", "Optimiser les disques", "TRIM sur les SSD, défragmentation sur les disques durs : Windows choisit selon le type.", "1 à 60 min", true, None, false),
            mk("chkdsk", "search", "Analyser le disque système", "Recherche les erreurs du système de fichiers, sans rien bloquer ni modifier.", "2 à 10 min", true, None, false),
            mk("netreset", "globe", "Réparer la connexion réseau", "Vide le cache DNS, réinitialise Winsock et la pile IP. Un redémarrage sera nécessaire.", "Quelques secondes", true, Some("Les réglages IP manuels (adresse fixe) peuvent être réinitialisés. Continuer ?"), false),
            mk("dnsflush", "globe", "Vider le cache DNS", "Utile quand un site reste inaccessible alors que le réseau fonctionne.", "Immédiat", false, None, false),
            mk("wureset", "refresh", "Réparer Windows Update", "Arrête les services, met de côté les caches de mises à jour puis relance le tout.", "1 min", true, Some("L'historique des mises à jour affiché dans Windows sera réinitialisé. Continuer ?"), false),
            mk("icons", "monitor", "Reconstruire le cache d'icônes", "Corrige les icônes blanches ou incorrectes. L'Explorateur redémarre.", "Quelques secondes", false, None, false),
            mk("spooler", "file", "Débloquer la file d'impression", "Arrête le spouleur, vide les documents coincés en file d'attente et relance le service.", "Quelques secondes", true, None, false),
            mk("netdiag", "wifi", "Diagnostic rapide de la connexion", "Teste la carte réseau, la latence vers votre box, vers Internet et la résolution DNS.", "Quelques secondes", false, None, false),
            mk("license", "info", "État d'activation de Windows", "Vérifie si la licence Windows est permanente ou temporaire, sans rien modifier.", "Quelques secondes", false, None, false),
            mk("drivers", "download", "Sauvegarder les pilotes", "Copie tous les pilotes installés dans un dossier, à réinjecter après une réinstallation.", "1 à 5 min", true, None, true),
            mk("rescue", "usb", "Ajouter le kit de secours à une clé", "Copier ses fichiers et réparer le démarrage d'un PC en panne. Choisissez la racine d'une clé d'installation de Windows.", "Immédiat", false, None, true),
            mk("battery", "activity", "Rapport de batterie", "Usure réelle comparée à la capacité d'origine, historique d'autonomie.", "Immédiat", false, None, false),
            mk("report", "cpu", "Exporter un rapport système", "Fiche texte de la machine, à joindre à une demande d'aide.", "Immédiat", false, None, false),
            mk("memtest", "cpu", "Tester la mémoire vive", "Programme le Diagnostic de mémoire Windows au prochain redémarrage. Plantages aléatoires et écrans bleus viennent souvent d'une barrette défaillante.", "10 à 30 min, au redémarrage", true, Some("Le test s'exécute avant Windows, au prochain redémarrage, puis Windows reprend la main. Programmer le test ?"), false),
            mk("energy", "activity", "Rapport d'énergie", "Observe le PC pendant 60 secondes et liste ce qui l'empêche de dormir ou gaspille de l'énergie.", "1 min", true, None, false),
            mk("store", "grid", "Réparer le Microsoft Store", "Vide le cache du Store et réenregistre l'application. Pour un Store qui ne s'ouvre plus ou ne télécharge plus.", "1 min", false, None, false),
            mk(
                "weekly",
                "clock",
                if weekly { "Retirer l'entretien automatique" } else { "Entretien automatique du PC" },
                &if weekly {
                    format!("Actif ({}). Personnalisable dans Nettoyer › Automatisation. Lancer retire la tâche.", sched)
                } else {
                    "Nettoie automatiquement vos caches selon votre planning (personnalisable dans Nettoyer › Automatisation).".to_string()
                },
                "Immédiat",
                true,
                None,
                false,
            ),
        ]
    }

    pub fn run_tool(id: &str, folder: Option<&str>, job: &Job) -> Result<(), String> {
        let sys = Paths::system_drive();
        match id {
            "repair" => {
                job.status("Réparation de l'image Windows (DISM)");
                job.progress(0.0);
                let a = Self::tracked(job, "DISM.exe", "/Online /Cleanup-Image /RestoreHealth")?;
                job.status("Vérification des fichiers système (SFC)");
                job.progress(0.0);
                let b = Self::tracked(job, "sfc.exe", "/scannow")?;
                job.set_summary(if a == 0 && b == 0 {
                    "Réparation terminée.".to_string()
                } else {
                    format!("Terminé avec des avertissements : voir le journal (DISM {}, SFC {}).", a, b)
                });
            }
            "defrag" => {
                job.status("Optimisation de tous les volumes");
                Self::tracked(job, "defrag.exe", "/C /O /U /V")?;
                job.set_summary("Disques optimisés.");
            }
            "chkdsk" => {
                job.status(format!("Analyse de {}", sys));
                let c = Self::tracked(job, "chkdsk.exe", &format!("{} /scan", sys))?;
                job.set_summary(if c == 0 {
                    "Aucune erreur détectée."
                } else {
                    "Des problèmes ont été signalés : voir le journal."
                });
            }
            "netreset" => {
                let _ = Proc::run_raw("ipconfig.exe", "/flushdns", |l| job.log(l), &job.token, None);
                let _ = Proc::run_raw("netsh.exe", "winsock reset", |l| job.log(l), &job.token, None);
                let _ = Proc::run_raw("netsh.exe", "int ip reset", |l| job.log(l), &job.token, None);
                job.set_summary("Réseau réinitialisé. Redémarrez pour terminer.");
            }
            "dnsflush" => {
                let _ = Proc::run_raw("ipconfig.exe", "/flushdns", |l| job.log(l), &job.token, None);
                job.set_summary("Cache DNS vidé.");
            }
            "wureset" => {
                for s in ["wuauserv", "bits", "cryptsvc", "msiserver"] {
                    let _ = Proc::run_raw("net.exe", &format!("stop {} /y", s), |l| job.log(l), &job.token, None);
                }
                let win = Paths::windows_dir();
                let stamp = Local::now().format("%Y%m%d%H%M").to_string();
                for d in [win.join("SoftwareDistribution"), win.join(r"System32\catroot2")] {
                    if d.exists() {
                        let target = format!("{}.old{}", d.display(), stamp);
                        match fs::rename(&d, &target) {
                            Ok(_) => job.log(format!("Mis de côté : {}", d.display())),
                            Err(e) => job.log(format!("Impossible de déplacer {} : {}", d.display(), e)),
                        }
                    }
                }
                for s in ["cryptsvc", "bits", "wuauserv"] {
                    let _ = Proc::run_raw("net.exe", &format!("start {}", s), |l| job.log(l), &job.token, None);
                }
                job.set_summary(format!(
                    "Windows Update réinitialisé. Les anciens dossiers portent le suffixe .old{}.",
                    stamp
                ));
            }
            "icons" => {
                let dir = Paths::local_app_data().join(r"Microsoft\Windows\Explorer");
                let _ = Proc::run_raw("taskkill.exe", "/F /IM explorer.exe", |_| {}, &job.token, None);
                std::thread::sleep(Duration::from_millis(800));
                if let Ok(entries) = fs::read_dir(&dir) {
                    for e in entries.flatten() {
                        let name = e.file_name().to_string_lossy().to_ascii_lowercase();
                        if name.starts_with("iconcache_") && name.ends_with(".db") {
                            let _ = fs::remove_file(e.path());
                        }
                    }
                }
                std::thread::sleep(Duration::from_millis(1500));
                let _ = std::process::Command::new("explorer.exe").spawn();
                job.set_summary("Cache d'icônes reconstruit.");
            }
            "spooler" => {
                let dir = Paths::system32_dir().join(r"spool\PRINTERS");
                job.status("Arrêt du service d'impression");
                let _ = Proc::run_raw("net.exe", "stop spooler /y", |l| job.log(l), &job.token, None);
                let mut removed = 0usize;
                if let Ok(entries) = fs::read_dir(&dir) {
                    for e in entries.flatten() {
                        if e.path().is_file() {
                            match fs::remove_file(e.path()) {
                                Ok(_) => removed += 1,
                                Err(err) => job.log(format!(
                                    "  Ignoré : {} ({})",
                                    e.file_name().to_string_lossy(),
                                    err
                                )),
                            }
                        }
                    }
                }
                job.status("Redémarrage du service d'impression");
                let _ = Proc::run_raw("net.exe", "start spooler", |l| job.log(l), &job.token, None);
                job.set_summary(if removed == 0 {
                    "Service relancé : aucun document coincé.".to_string()
                } else {
                    format!(
                        "{} et service relancé.",
                        Fmt::n(removed, "fichier retiré", Some("fichiers retirés"))
                    )
                });
            }
            "netdiag" => {
                let nics = NetworkSnapshot::read();
                if nics.is_empty() {
                    job.set_summary("Aucune carte réseau active détectée.");
                    return Ok(());
                }
                let mut gw: Option<String> = None;
                for n in &nics {
                    job.log(format!("{} — {}", n.name, n.detail));
                    if gw.is_none() && !n.gateway.is_empty() {
                        gw = Some(n.gateway.clone());
                    }
                }
                job.status("Test de la passerelle locale");
                job.progress(35.0);
                let gw_ms = gw.as_deref().and_then(|h| ping_ms(h, &job.token));
                job.log(format!(
                    "Passerelle ({}) : {}",
                    gw.as_deref().unwrap_or("inconnue"),
                    gw_ms.map(|m| format!("{} ms", m)).unwrap_or_else(|| "sans réponse".into())
                ));
                job.status("Test d'accès Internet et DNS");
                job.progress(70.0);
                let inet_ms = ping_ms("1.1.1.1", &job.token);
                job.log(format!(
                    "Internet (1.1.1.1) : {}",
                    inet_ms.map(|m| format!("{} ms", m)).unwrap_or_else(|| "sans réponse".into())
                ));
                let dns_ms = Dns::measure("1.1.1.1", &job.token)?;
                job.log(format!(
                    "Résolution DNS (1.1.1.1) : {}",
                    if dns_ms.is_infinite() {
                        "sans réponse".into()
                    } else {
                        format!("{} ms", dns_ms.round() as i64)
                    }
                ));
                job.progress(100.0);
                job.set_summary(if let Some(im) = inet_ms {
                    format!(
                        "Connexion OK : box {}, Internet {} ms ({}).",
                        gw_ms.map(|m| format!("{} ms", m)).unwrap_or_else(|| "—".into()),
                        im,
                        nics[0].speed_text
                    )
                } else if let Some(gm) = gw_ms {
                    format!("Box joignable ({} ms), mais pas d'accès Internet.", gm)
                } else {
                    "Aucun accès réseau détecté.".to_string()
                });
            }
            "license" => {
                job.status("Lecture de l'état de la licence");
                let slmgr = Paths::system32_dir().join("slmgr.vbs");
                let lines = Mutex::new(Vec::<String>::new());
                let _ = Proc::run_raw(
                    "cscript.exe",
                    &format!("//Nologo \"{}\" /xpr", slmgr.display()),
                    |l| {
                        let t = l.trim();
                        if !t.is_empty() {
                            job.log(t);
                            if let Ok(mut g) = lines.lock() {
                                g.push(t.to_string());
                            }
                        }
                    },
                    &job.token,
                    None,
                );
                let last = lines.into_inner().ok().and_then(|mut v| v.pop());
                job.set_summary(last.unwrap_or_else(|| "État lu : voir le journal.".into()));
            }
            "drivers" => {
                let dst = folder.ok_or_else(|| "Aucun dossier sélectionné.".to_string())?;
                job.status("Export des pilotes");
                Proc::run_checked(
                    "DISM.exe",
                    &format!("/Online /Export-Driver /Destination:\"{}\"", dst),
                    |l| job.log(l),
                    &job.token,
                )?;
                job.set_summary(format!("Pilotes sauvegardés dans {}.", dst));
            }
            "rescue" => {
                let dst = folder.ok_or_else(|| "Aucun dossier sélectionné.".to_string())?;
                let target = Path::new(dst).join("OptiTech").join("Secours");
                RescueKit::write_to(&target)?;
                job.set_summary(format!(
                    "Kit de secours copié dans {}. Le mode d'emploi est dans LISEZMOI.txt.",
                    target.display()
                ));
            }
            "battery" => {
                let path = std::env::temp_dir().join("OptiTech-batterie.html");
                Proc::run_checked(
                    "powercfg.exe",
                    &format!("/batteryreport /output \"{}\"", path.display()),
                    |l| job.log(l),
                    &job.token,
                )?;
                let _ = Native::open_shell(&path.to_string_lossy());
                job.set_summary("Rapport ouvert dans le navigateur.");
            }
            "report" => {
                let docs = Paths::user_profile().join("Documents");
                let _ = fs::create_dir_all(&docs);
                let path = docs.join(format!(
                    "OptiTech-Rapport-{}.txt",
                    Local::now().format("%Y-%m-%d_%H-%M")
                ));
                fs::write(&path, Self::build_report()).map_err(|e| e.to_string())?;
                let _ = Native::open_shell(&path.to_string_lossy());
                job.set_summary(format!("Rapport enregistré : {}", path.display()));
            }
            "memtest" => {
                Proc::run_checked("bcdedit.exe", "/bootsequence {memdiag}", |l| job.log(l), &job.token)?;
                Store::add_history("memtest", "Diagnostic de mémoire", "Programmé au prochain redémarrage");
                job.set_summary("Test programmé. Redémarrez quand vous voulez : le résultat s'affiche à l'écran, puis dans l'Observateur d'événements.");
            }
            "energy" => {
                let path = std::env::temp_dir().join("OptiTech-energie.html");
                job.status("Observation du système pendant 60 secondes");
                job.progress(-1.0);
                let n = Proc::run_raw(
                    "powercfg.exe",
                    &format!("/energy /duration 60 /output \"{}\"", path.display()),
                    |l| job.log(l),
                    &job.token,
                    None,
                )?;
                if !path.is_file() {
                    return Err("Le rapport n'a pas été produit : voir le journal.".to_string());
                }
                let _ = Native::open_shell(&path.to_string_lossy());
                job.set_summary(if n > 0 {
                    format!("{} point(s) signalé(s) : rapport ouvert dans le navigateur.", n)
                } else {
                    "Rapport ouvert dans le navigateur.".into()
                });
            }
            "store" => {
                job.status("Vidage du cache du Store");
                let _ = Proc::run_raw("wsreset.exe", "", |l| job.log(l), &job.token, None);
                job.status("Réenregistrement du Store");
                let (_, err) = Ps::run(
                    "Get-AppxPackage Microsoft.WindowsStore | ForEach-Object { Add-AppxPackage -DisableDevelopmentMode -Register ($_.InstallLocation + '\\AppXManifest.xml') -ErrorAction SilentlyContinue }",
                    &job.token,
                );
                if !err.is_empty() {
                    job.log(&err);
                }
                job.set_summary("Store réparé. S'il reste muet, redémarrez le PC.");
            }
            "weekly" => {
                if Self::weekly_installed() {
                    Self::remove_maintenance(job)?;
                } else {
                    let s = MaintenanceSchedule::load();
                    Self::apply_maintenance(&s, job)?;
                    job.set_summary(format!(
                        "Entretien programmé ({}). Ne déplacez pas OptiTech.exe.",
                        s.summary_text()
                    ));
                }
            }
            _ => return Err(format!("Outil inconnu : {}", id)),
        }
        Ok(())
    }

    fn task_exists(folder: &str) -> bool {
        #[cfg(not(windows))]
        {
            let _ = folder;
            false
        }
        #[cfg(windows)]
        {
            // Le Planificateur de tâches range chaque tâche dans le registre (TaskCache) et dans
            // System32\Tasks : une lecture directe évite un PowerShell, soit une seconde par appel.
            let tree = format!(
                r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Schedule\TaskCache\Tree\{}\Entretien",
                folder
            );
            if Reg::key_exists(Hive::LocalMachine, &tree) {
                return true;
            }
            if Paths::system32_dir().join("Tasks").join(folder).join("Entretien").is_file() {
                return true;
            }
            if Os::is_admin() {
                // En administrateur, ces deux emplacements sont lisibles : leur absence est fiable.
                return false;
            }
            let script = format!(
                "try {{ $s=New-Object -ComObject Schedule.Service; $s.Connect(); $null=$s.GetFolder('\\{}').GetTask('Entretien'); '1' }} catch {{ '0' }}",
                folder
            );
            Ps::run_quick(&script).trim() == "1"
        }
    }

    pub fn weekly_installed() -> bool {
        Self::task_exists("OptiTech") || Self::task_exists("OptiWin")
    }

    pub fn weekly_xml(exe: &str) -> String {
        MaintenanceSchedule::default_weekly().build_xml(exe)
    }

    pub fn remove_maintenance(job: &Job) -> Result<(), String> {
        if Self::task_exists("OptiWin") {
            let _ = Proc::run_raw(
                "schtasks.exe",
                &format!("/Delete /TN \"{}\" /F", Self::LEGACY_TASK_NAME),
                |l| job.log(l),
                &job.token,
                None,
            );
        }
        if Self::task_exists("OptiTech") {
            Proc::run_checked(
                "schtasks.exe",
                &format!("/Delete /TN \"{}\" /F", Self::TASK_NAME),
                |l| job.log(l),
                &job.token,
            )?;
        }
        Store::add_history("weekly", "Entretien automatique", "Désactivé");
        job.set_summary("Entretien automatique désactivé.");
        Ok(())
    }

    pub fn apply_maintenance(s: &MaintenanceSchedule, job: &Job) -> Result<(), String> {
        s.save();
        let xml_path = std::env::temp_dir().join(format!("optitech-task-{}.xml", unique_suffix()));
        let xml = s.build_xml(&Paths::exe().to_string_lossy());
        // schtasks /XML attend UTF-16LE avec BOM lorsque la déclaration indique encoding="UTF-16"
        let mut bytes = vec![0xFFu8, 0xFEu8];
        for u in xml.encode_utf16() {
            bytes.extend_from_slice(&u.to_le_bytes());
        }
        fs::write(&xml_path, bytes).map_err(|e| e.to_string())?;
        let res = Proc::run_checked(
            "schtasks.exe",
            &format!("/Create /TN \"{}\" /XML \"{}\" /F", Self::TASK_NAME, xml_path.display()),
            |l| job.log(l),
            &job.token,
        );
        let _ = fs::remove_file(&xml_path);
        res?;
        if Self::task_exists("OptiWin") {
            let _ = Proc::run_raw(
                "schtasks.exe",
                &format!("/Delete /TN \"{}\" /F", Self::LEGACY_TASK_NAME),
                |l| job.log(l),
                &job.token,
                None,
            );
        }
        Store::add_history("weekly", "Entretien automatique", &s.summary_text());
        Ok(())
    }

    pub fn build_report() -> String {
        let snap = SysInfo::current_full();
        let s = &snap;
        let mut b = String::new();
        b.push_str(&format!("Rapport OptiTech — {}\n", Fmt::datetime_local(Local::now())));
        b.push_str(&format!("Machine      : {}\n", s.machine));
        b.push_str(&format!("Système      : {} {} (build {}.{})\n", s.os_name, s.os_version, s.build, s.ubr));
        b.push_str(&format!("Installé le  : {}\n", s.installed_on.as_deref().unwrap_or("?")));
        b.push_str(&format!("Processeur   : {} — {} cœurs / {} threads\n", s.cpu, s.cores, s.threads));
        b.push_str(&format!("Mémoire      : {} ({} % utilisés)\n", Fmt::size(s.ram), SysInfo::ram_load()));
        b.push_str(&format!("Carte vidéo  : {}\n", s.gpu));
        b.push_str(&format!("Disque       : {} ({}), santé : {}\n", s.disk_model, s.disk_type, s.disk_health));
        b.push_str(&format!("Micrologiciel: {}, Secure Boot {}\n", if s.is_uefi { "UEFI" } else { "BIOS" }, if s.secure_boot { "actif" } else { "inactif" }));
        b.push_str(&format!("Allumé depuis: {}\n\n", Fmt::span(SysInfo::uptime())));

        b.push_str("Lecteurs :\n");
        for (root, fs_name, free, total) in SysInfo::list_ready_drives() {
            b.push_str(&format!(
                "  {} {}  {} libres sur {}\n",
                root,
                fs_name,
                Fmt::size(free),
                Fmt::size(total)
            ));
        }
        b.push_str("\nProgrammes au démarrage :\n");
        for i in StartupManager::list() {
            b.push_str(&format!(
                "  [{}] {} — {}\n",
                if i.is_on { "actif" } else { "inactif" },
                i.name,
                i.command
            ));
        }
        b.push_str("\nProcessus les plus gourmands :\n");
        for p in TopProcesses::read(15) {
            b.push_str(&format!("  {:>8}  {}\n", p.mem_text, p.name));
        }
        b.push_str("\nRéglages OptiTech appliqués :\n");
        for t in TweakCatalog::all().iter().filter(|t| t.is_applied()) {
            b.push_str(&format!("  {}\n", t.title));
        }
        b
    }
}

fn ping_ms(host: &str, token: &CancelToken) -> Option<i64> {
    let out = Proc::capture("ping.exe", &format!("-n 1 -w 2000 {}", host), token);
    let rx = Regex::new(r"(?i)(?:temps|time)[=<]\s*(\d+)\s*ms").ok()?;
    rx.captures(&out)?.get(1)?.as_str().parse().ok()
}

#[derive(Clone, Debug, Serialize)]
pub struct CheckItem {
    pub title: String,
    pub detail: String,
    pub level: String,
}

pub struct Win11Check;

impl Win11Check {
    pub fn run(s: &SysSnapshot) -> Vec<CheckItem> {
        let mut r = Vec::new();
        let mut add = |title: &str, detail: String, level: &str| {
            r.push(CheckItem {
                title: title.to_string(),
                detail,
                level: level.to_string(),
            });
        };

        let is64 = cfg!(target_pointer_width = "64");
        add(
            "Processeur 64 bits, 2 cœurs, 1 GHz",
            format!(
                "{} — {} cœurs, {} GHz",
                s.cpu,
                s.cores,
                Fmt::fr_dec(s.cpu_mhz as f64 / 1000.0, 1)
            ),
            if is64 && s.cores >= 2 && s.cpu_mhz >= 1000 {
                "ok"
            } else {
                "bad"
            },
        );

        let gen = Self::cpu_generation(&s.cpu);
        add(
            "Génération du processeur",
            match gen {
                None => "Non identifiée : consultez la liste officielle de Microsoft.",
                Some(true) => "Génération prise en charge d'après son nom.",
                Some(false) => "Antérieure aux processeurs pris en charge. Installation possible avec les options de la clé USB, sans garantie de mises à jour.",
            }
            .to_string(),
            match gen {
                None => "info",
                Some(true) => "ok",
                Some(false) => "warn",
            },
        );

        add(
            "Mémoire : 4 Go minimum",
            Fmt::size(s.ram),
            if s.ram >= (3900i64 << 20) { "ok" } else { "bad" },
        );

        let (_, total_disk) = SysInfo::system_drive_space();
        if total_disk > 0 {
            add(
                "Disque : 64 Go minimum",
                Fmt::size(total_disk),
                if total_disk >= (60i64 << 30) { "ok" } else { "bad" },
            );
        }

        add(
            "Démarrage UEFI",
            if s.is_uefi { "UEFI" } else { "BIOS hérité" }.to_string(),
            if s.is_uefi { "ok" } else { "bad" },
        );
        add(
            "Secure Boot",
            if s.secure_boot {
                "Actif"
            } else {
                "Inactif, souvent activable dans l'UEFI"
            }
            .to_string(),
            if s.secure_boot { "ok" } else { "warn" },
        );
        match s.tpm_major {
            Some(v) => add(
                "TPM 2.0",
                format!("Version {} détectée", v),
                if v >= 2 { "ok" } else { "bad" },
            ),
            None => add(
                "TPM 2.0",
                if Os::is_admin() {
                    "Non détecté : vérifiez l'option fTPM ou PTT dans l'UEFI."
                } else {
                    "Vérification réservée au mode administrateur."
                }
                .to_string(),
                if Os::is_admin() { "warn" } else { "info" },
            ),
        }
        r
    }

    pub fn cpu_generation(name: &str) -> Option<bool> {
        if let Some(c) = CPU_INTEL_RX.captures(name) {
            let num = &c[1];
            let g: i32 = if num.len() == 5 {
                num[..2].parse().ok()?
            } else {
                num[..1].parse().ok()?
            };
            return Some(g >= 8);
        }
        if CPU_ULTRA_RX.is_match(name) {
            return Some(true);
        }
        if let Some(c) = CPU_RYZEN_RX.captures(name) {
            let g: i32 = c[1].parse().ok()?;
            return Some(g >= 2);
        }
        None
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct DnsResult {
    pub name: String,
    pub primary: String,
    pub secondary: String,
    pub note: String,
    pub ms: f64,
    pub ms_text: String,
    pub is_best: bool,
}

static DNS_SEQ: AtomicU16 = AtomicU16::new(1024);

pub struct Dns;

impl Dns {
    const DOMAINS: [&'static str; 6] = [
        "www.microsoft.com",
        "www.wikipedia.org",
        "www.cloudflare.com",
        "www.google.com",
        "www.amazon.fr",
        "www.lemonde.fr",
    ];
    const TCP_IF: &'static str = r"SYSTEM\CurrentControlSet\Services\Tcpip\Parameters\Interfaces\";

    pub fn candidates() -> Vec<DnsResult> {
        let mk = |n: &str, p: &str, s: &str, note: &str| DnsResult {
            name: n.into(),
            primary: p.into(),
            secondary: s.into(),
            note: note.into(),
            ms: -1.0,
            ms_text: "—".into(),
            is_best: false,
        };
        vec![
            mk("Cloudflare", "1.1.1.1", "1.0.0.1", "Très rapide"),
            mk("Google", "8.8.8.8", "8.8.4.4", "Très répandu"),
            mk("Quad9", "9.9.9.9", "149.112.112.112", "Bloque les domaines malveillants"),
            mk("AdGuard", "94.140.14.14", "94.140.15.15", "Bloque les publicités"),
            mk("OpenDNS", "208.67.222.222", "208.67.220.220", "Filtrage possible"),
        ]
    }

    pub fn build_query(domain: &str) -> Vec<u8> {
        let seq = DNS_SEQ.fetch_add(1, Ordering::Relaxed);
        let mut m = Vec::with_capacity(64);
        m.extend_from_slice(&seq.to_be_bytes());
        m.extend_from_slice(&[1, 0, 0, 1, 0, 0, 0, 0, 0, 0]);
        for part in domain.split('.') {
            let b = part.as_bytes();
            m.push(b.len() as u8);
            m.extend_from_slice(b);
        }
        m.extend_from_slice(&[0, 0, 1, 0, 1]);
        m
    }

    fn query(server: &str, domain: &str) -> Option<f64> {
        let ip: IpAddr = server.parse().ok()?;
        let q = Self::build_query(domain);
        let sock = UdpSocket::bind("0.0.0.0:0").ok()?;
        sock.set_read_timeout(Some(Duration::from_millis(1500))).ok()?;
        sock.connect(SocketAddr::new(ip, 53)).ok()?;
        let start = Instant::now();
        sock.send(&q).ok()?;
        let mut buf = [0u8; 512];
        let n = sock.recv(&mut buf).ok()?;
        let ms = start.elapsed().as_secs_f64() * 1000.0;
        if n < 12 || buf[0] != q[0] || buf[1] != q[1] || (buf[3] & 0x0F) != 0 {
            return None;
        }
        Some(ms)
    }

    pub fn measure(server: &str, token: &CancelToken) -> Result<f64, String> {
        let mut times = Vec::new();
        for d in Self::DOMAINS {
            token.check()?;
            if let Some(t) = Self::query(server, d) {
                times.push(t);
            }
        }
        if times.is_empty() {
            return Ok(f64::INFINITY);
        }
        times.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        Ok(times[times.len() / 2])
    }

    pub fn benchmark(token: &CancelToken) -> Result<Vec<DnsResult>, String> {
        let mut list = Self::candidates();
        let mut best_ms = f64::INFINITY;
        for c in &mut list {
            let ms = Self::measure(&c.primary, token)?;
            c.ms = if ms.is_infinite() { -2.0 } else { ms };
            c.ms_text = if ms.is_infinite() {
                "Sans réponse".into()
            } else {
                format!("{} ms", ms.round() as i64)
            };
            if ms < best_ms {
                best_ms = ms;
            }
        }
        if best_ms.is_finite() {
            for c in &mut list {
                if c.ms >= 0.0 && (c.ms - best_ms).abs() < 1e-6 {
                    c.is_best = true;
                    break;
                }
            }
        }
        Ok(list)
    }

    pub fn current_summary() -> String {
        let mut parts = Vec::new();
        for n in crate::core::cached::network() {
            let manual = Reg::get_str(Hive::LocalMachine, &format!("{}{}", Self::TCP_IF, n.id), "NameServer")
                .map(|s| !s.is_empty())
                .unwrap_or(false);
            let dns_txt = if n.dns.is_empty() {
                "aucun".to_string()
            } else {
                n.dns.join(", ")
            };
            parts.push(format!(
                "{} : {} {}",
                n.name,
                dns_txt,
                if manual { "(manuel)" } else { "(automatique)" }
            ));
        }
        if parts.is_empty() {
            "Aucune carte réseau active.".to_string()
        } else {
            parts.join("   ·   ")
        }
    }

    pub fn apply(primary: &str, secondary: &str, job: &Job) -> Result<(), String> {
        let _: IpAddr = primary.parse().map_err(|_| "IP DNS primaire invalide.".to_string())?;
        let _: IpAddr = secondary.parse().map_err(|_| "IP DNS secondaire invalide.".to_string())?;
        for n in NetworkSnapshot::read() {
            let bkey = format!("dns.backup.{}", n.id);
            if Store::setting(&bkey).is_none() {
                let prev = Reg::get_str(
                    Hive::LocalMachine,
                    &format!("{}{}", Self::TCP_IF, n.id),
                    "NameServer",
                )
                .unwrap_or_default();
                Store::set_setting(&bkey, Some(&prev));
            }
            Proc::run_checked(
                "netsh.exe",
                &format!(
                    "interface ipv4 set dnsservers name=\"{}\" static {} primary validate=no",
                    n.name, primary
                ),
                |l| job.log(l),
                &job.token,
            )?;
            let _ = Proc::run_raw(
                "netsh.exe",
                &format!(
                    "interface ipv4 add dnsservers name=\"{}\" {} index=2 validate=no",
                    n.name, secondary
                ),
                |l| job.log(l),
                &job.token,
                None,
            );
            job.log(format!("{} : DNS réglé sur {} et {}", n.name, primary, secondary));
        }
        let _ = Proc::run_raw("ipconfig.exe", "/flushdns", |_| {}, &job.token, None);
        Store::add_history("dns", &format!("DNS : {}", primary), "Appliqué");
        Ok(())
    }

    pub fn restore_original(job: &Job) -> Result<(), String> {
        for n in NetworkSnapshot::read() {
            let bkey = format!("dns.backup.{}", n.id);
            let saved = Store::setting(&bkey).unwrap_or_default();
            let list: Vec<&str> = saved
                .split([',', ' '])
                .filter(|s| !s.is_empty())
                .collect();
            if list.is_empty() {
                Proc::run_checked(
                    "netsh.exe",
                    &format!("interface ipv4 set dnsservers name=\"{}\" dhcp", n.name),
                    |l| job.log(l),
                    &job.token,
                )?;
            } else {
                Proc::run_checked(
                    "netsh.exe",
                    &format!(
                        "interface ipv4 set dnsservers name=\"{}\" static {} primary validate=no",
                        n.name, list[0]
                    ),
                    |l| job.log(l),
                    &job.token,
                )?;
                for (idx, ip) in list.iter().enumerate().skip(1) {
                    let _ = Proc::run_raw(
                        "netsh.exe",
                        &format!(
                            "interface ipv4 add dnsservers name=\"{}\" {} index={} validate=no",
                            n.name,
                            ip,
                            idx + 1
                        ),
                        |l| job.log(l),
                        &job.token,
                        None,
                    );
                }
            }
            Store::set_setting(&bkey, None);
            job.log(format!("{} : réglage DNS d'origine restauré.", n.name));
        }
        let _ = Proc::run_raw("ipconfig.exe", "/flushdns", |_| {}, &job.token, None);
        Store::add_history("dns", "DNS", "Réglage d'origine restauré");
        Ok(())
    }
}

/// Planning personnalisable du nettoyage automatique du PC.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MaintenanceSchedule {
    pub frequency: String,
    pub day_of_week: usize,
    pub day_of_month: usize,
    pub hour: usize,
    pub minute: usize,
    pub start_when_available: bool,
    pub skip_on_battery: bool,
    pub categories: Vec<String>,
}

impl MaintenanceSchedule {
    pub const SAFE_DEFAULTS: [&'static str; 6] =
        ["temp.user", "temp.win", "thumbs", "shader", "wer", "logs"];
    pub const ALLOWED_AUTO: [&'static str; 11] = [
        "temp.user",
        "temp.win",
        "browsers",
        "apps.cache",
        "thumbs",
        "shader",
        "wu",
        "dopt",
        "wer",
        "dumps",
        "logs",
    ];
    const XML_DAYS: [&'static str; 7] = [
        "Sunday",
        "Monday",
        "Tuesday",
        "Wednesday",
        "Thursday",
        "Friday",
        "Saturday",
    ];
    const FR_DAYS: [&'static str; 7] = [
        "dimanche", "lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi",
    ];

    pub fn default_weekly() -> Self {
        Self {
            frequency: "weekly".to_string(),
            day_of_week: 0,
            day_of_month: 1,
            hour: 12,
            minute: 0,
            start_when_available: true,
            skip_on_battery: true,
            categories: Self::SAFE_DEFAULTS.iter().map(|s| s.to_string()).collect(),
        }
    }

    pub fn load() -> Self {
        let mut s = Self::default_weekly();
        if let Some(f) = Store::setting("auto.clean.freq") {
            if matches!(f.as_str(), "daily" | "weekly" | "biweekly" | "monthly" | "logon") {
                s.frequency = f;
            }
        }
        if let Some(v) = Store::setting("auto.clean.dow").and_then(|x| x.parse::<usize>().ok()) {
            if v <= 6 {
                s.day_of_week = v;
            }
        }
        if let Some(v) = Store::setting("auto.clean.dom").and_then(|x| x.parse::<usize>().ok()) {
            if (1..=28).contains(&v) {
                s.day_of_month = v;
            }
        }
        if let Some(v) = Store::setting("auto.clean.hour").and_then(|x| x.parse::<usize>().ok()) {
            if v <= 23 {
                s.hour = v;
            }
        }
        if let Some(v) = Store::setting("auto.clean.min").and_then(|x| x.parse::<usize>().ok()) {
            if v <= 59 {
                s.minute = v;
            }
        }
        if let Some(v) = Store::setting("auto.clean.missed") {
            s.start_when_available = v == "1";
        }
        if let Some(v) = Store::setting("auto.clean.battery") {
            s.skip_on_battery = v == "1";
        }
        if let Some(cats) = Store::setting("auto.clean.cats") {
            let mut seen = HashSet::new();
            let parsed: Vec<String> = cats
                .split(',')
                .filter(|c| Self::ALLOWED_AUTO.contains(c) && seen.insert((*c).to_string()))
                .map(|c| c.to_string())
                .collect();
            if !parsed.is_empty() {
                s.categories = parsed;
            }
        }
        s
    }

    pub fn save(&self) {
        Store::begin_batch();
        Store::set_setting("auto.clean.freq", Some(&self.frequency));
        Store::set_setting("auto.clean.dow", Some(&self.day_of_week.min(6).to_string()));
        Store::set_setting(
            "auto.clean.dom",
            Some(&self.day_of_month.clamp(1, 28).to_string()),
        );
        Store::set_setting("auto.clean.hour", Some(&self.hour.min(23).to_string()));
        Store::set_setting("auto.clean.min", Some(&self.minute.min(59).to_string()));
        Store::set_setting(
            "auto.clean.missed",
            Some(if self.start_when_available { "1" } else { "0" }),
        );
        Store::set_setting(
            "auto.clean.battery",
            Some(if self.skip_on_battery { "1" } else { "0" }),
        );
        Store::set_setting("auto.clean.cats", Some(&self.safe_categories().join(",")));
        Store::end_batch();
    }

    pub fn safe_categories(&self) -> Vec<String> {
        let mut seen = HashSet::new();
        let list: Vec<String> = self
            .categories
            .iter()
            .filter(|c| Self::ALLOWED_AUTO.contains(&c.as_str()) && seen.insert((*c).clone()))
            .cloned()
            .collect();
        if list.is_empty() {
            Self::SAFE_DEFAULTS.iter().map(|s| s.to_string()).collect()
        } else {
            list
        }
    }

    pub fn summary_text(&self) -> String {
        let time = if self.minute > 0 {
            format!("{:02} h {:02}", self.hour.min(23), self.minute.min(59))
        } else {
            format!("{:02} h", self.hour.min(23))
        };
        let d = Self::FR_DAYS[self.day_of_week.min(6)];
        let n = self.safe_categories().len();
        let when = match self.frequency.as_str() {
            "daily" => format!("Chaque jour à {}", time),
            "biweekly" => format!("Toutes les 2 semaines ({} à {})", d, time),
            "monthly" => format!("Le {} de chaque mois à {}", self.day_of_month.clamp(1, 28), time),
            "logon" => "À l'ouverture de session".to_string(),
            _ => format!("Chaque {} à {}", d, time),
        };
        format!("{} · {}", when, Fmt::n(n, "catégorie", None))
    }

    pub fn build_xml(&self, exe: &str) -> String {
        let h = self.hour.min(23);
        let m = self.minute.min(59);
        let boundary = format!("2026-01-04T{:02}:{:02}:00", h, m);
        let day_tag = Self::XML_DAYS[self.day_of_week.min(6)];
        let dom = self.day_of_month.clamp(1, 28);
        let trigger = match self.frequency.as_str() {
            "daily" => format!(
                "<CalendarTrigger><StartBoundary>{}</StartBoundary><ScheduleByDay><DaysInterval>1</DaysInterval></ScheduleByDay></CalendarTrigger>",
                boundary
            ),
            "biweekly" => format!(
                "<CalendarTrigger><StartBoundary>{}</StartBoundary><ScheduleByWeek><DaysOfWeek><{}/></DaysOfWeek><WeeksInterval>2</WeeksInterval></ScheduleByWeek></CalendarTrigger>",
                boundary, day_tag
            ),
            "monthly" => format!(
                "<CalendarTrigger><StartBoundary>{}</StartBoundary><ScheduleByMonth><DaysOfMonth><Day>{}</Day></DaysOfMonth><Months><January/><February/><March/><April/><May/><June/><July/><August/><September/><October/><November/><December/></Months></ScheduleByMonth></CalendarTrigger>",
                boundary, dom
            ),
            "logon" => "<LogonTrigger><Enabled>true</Enabled><Delay>PT2M</Delay></LogonTrigger>".to_string(),
            _ => format!(
                "<CalendarTrigger><StartBoundary>{}</StartBoundary><ScheduleByWeek><DaysOfWeek><{}/></DaysOfWeek><WeeksInterval>1</WeeksInterval></ScheduleByWeek></CalendarTrigger>",
                boundary, day_tag
            ),
        };
        let swa = if self.start_when_available { "true" } else { "false" };
        let bat = if self.skip_on_battery { "true" } else { "false" };
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-16\"?>\r\n\
             <Task version=\"1.2\" xmlns=\"http://schemas.microsoft.com/windows/2004/02/mit/task\">\r\n\
             <RegistrationInfo><Description>Entretien automatique OptiTech : {}</Description></RegistrationInfo>\r\n\
             <Triggers>{}</Triggers>\r\n\
             <Principals><Principal id=\"Author\"><RunLevel>HighestAvailable</RunLevel><LogonType>InteractiveToken</LogonType></Principal></Principals>\r\n\
             <Settings><StartWhenAvailable>{}</StartWhenAvailable><DisallowStartIfOnBatteries>{}</DisallowStartIfOnBatteries><StopIfGoingOnBatteries>{}</StopIfGoingOnBatteries><ExecutionTimeLimit>PT1H</ExecutionTimeLimit><Priority>7</Priority></Settings>\r\n\
             <Actions><Exec><Command>{}</Command><Arguments>--maintenance</Arguments></Exec></Actions>\r\n\
             </Task>",
            xml_escape(&self.summary_text()),
            trigger,
            swa,
            bat,
            bat,
            xml_escape(exe)
        )
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct PowerPlanRow {
    pub guid: String,
    pub name: String,
    pub is_active: bool,
    pub state_label: String,
    pub can_activate: bool,
}

pub struct PowerPlans;

impl PowerPlans {
    pub const ULTIMATE_GUID: &'static str = "e9a42b02-d5df-448d-aa00-03f14749eb61";

    pub fn parse_list(text: &str) -> Vec<PowerPlanRow> {
        let mut res = Vec::new();
        for raw in text.lines() {
            if let Some(c) = POWER_PLAN_RX.captures(raw) {
                let active = &c[3] == "*";
                res.push(PowerPlanRow {
                    guid: c[1].to_ascii_lowercase(),
                    name: c[2].trim().to_string(),
                    is_active: active,
                    state_label: if active { "Actif" } else { "Activer" }.to_string(),
                    can_activate: !active,
                });
            }
        }
        res
    }

    pub fn list() -> Vec<PowerPlanRow> {
        let out = Proc::capture("powercfg.exe", "/list", &CancelToken::new());
        Self::parse_list(&out)
    }

    pub fn set_active(guid: &str, name: &str) -> Result<(), String> {
        if !GUID_RX.is_match(guid) {
            return Err("Identifiant de plan invalide.".to_string());
        }
        Proc::run_checked("powercfg.exe", &format!("/setactive {}", guid), |_| {}, &CancelToken::new())?;
        Store::add_history(&format!("power:{}", guid), "Mode d'alimentation", name);
        Ok(())
    }

    pub fn unlock_ultimate() -> bool {
        Proc::run_raw(
            "powercfg.exe",
            &format!("-duplicatescheme {}", Self::ULTIMATE_GUID),
            |_| {},
            &CancelToken::new(),
            None,
        )
        .map(|c| c == 0)
        .unwrap_or(false)
    }
}
