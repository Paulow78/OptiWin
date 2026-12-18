use chrono::Local;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::Path;

use crate::core::apps::AppsCatalog;
use crate::core::common::{unique_suffix, Job, Os, Proc, Store};
use crate::core::startup::StartupManager;
use crate::core::tools::{MaintenanceSchedule, Tools};
use crate::core::tweak_catalog::TweakCatalog;
use crate::core::tweaks::{Risk, TweakEngine};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct PcProfile {
    #[serde(rename = "Format", default = "default_fmt")]
    pub format: i32,
    #[serde(rename = "Created", default)]
    pub created: String,
    #[serde(rename = "Machine", default)]
    pub machine: String,
    #[serde(rename = "Windows", default)]
    pub windows: String,
    #[serde(rename = "Tweaks", default)]
    pub tweaks: Vec<String>,
    #[serde(rename = "StartupOff", default)]
    pub startup_off: Vec<String>,
    #[serde(rename = "RemoveApps", default)]
    pub remove_apps: Vec<String>,
    #[serde(rename = "Software", default)]
    pub software: Vec<String>,
    #[serde(rename = "Maintenance", default)]
    pub maintenance: bool,
}

fn default_fmt() -> i32 {
    1
}

impl PcProfile {
    pub fn summary(&self) -> String {
        format!(
            "{} réglages, {} logiciels, {} programmes coupés au démarrage, {} applications à écarter",
            self.tweaks.len(),
            self.software.len(),
            self.startup_off.len(),
            self.remove_apps.len()
        )
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PlanItem {
    pub id: String,
    pub kind: String, // "tweak" | "startup" | "app" | "software" | "maintenance"
    pub target: String,
    pub group: String,
    pub label: String,
    pub note: String,
    pub available: bool,
    pub selected: bool,
}

const MAX_FILE_SIZE: u64 = 2 << 20;
const MAX_ENTRIES: usize = 2000;
const SYSTEM_PREFIXES: &[&str] = &[
    "Microsoft.VCRedist",
    "Microsoft.VCLibs",
    "Microsoft.DotNet",
    "Microsoft.WindowsAppRuntime",
    "Microsoft.UI.Xaml",
    "Microsoft.Edge",
    "Microsoft.AppInstaller",
    "Microsoft.OneDrive",
    "Microsoft.Teams",
    "Microsoft.WindowsTerminal",
    "Microsoft.Office",
];

pub struct PcProfiles;

impl PcProfiles {
    pub fn filter_software(ids: &[String]) -> Vec<String> {
        let mut seen = HashSet::new();
        let mut out: Vec<String> = ids
            .iter()
            .filter(|i| {
                AppsCatalog::is_valid_winget_id(i)
                    && !SYSTEM_PREFIXES
                        .iter()
                        .any(|p| i.to_ascii_lowercase().starts_with(&p.to_ascii_lowercase()))
                    && seen.insert(i.to_ascii_lowercase())
            })
            .cloned()
            .collect();
        out.sort_by_key(|s| s.to_ascii_lowercase());
        out
    }

    pub fn parse_winget_export(json: &str) -> Vec<String> {
        let mut res = Vec::new();
        let Ok(root) = serde_json::from_str::<serde_json::Value>(json) else {
            return res;
        };
        if let Some(sources) = root.get("Sources").and_then(|x| x.as_array()) {
            for src in sources {
                if let Some(pkgs) = src.get("Packages").and_then(|x| x.as_array()) {
                    for pk in pkgs {
                        if let Some(id) = pk.get("PackageIdentifier").and_then(|x| x.as_str()) {
                            res.push(id.to_string());
                        }
                    }
                }
            }
        }
        res
    }

    pub fn installed_winget(job: &Job) -> Vec<String> {
        let tmp = std::env::temp_dir().join(format!("optitech-export-{}.json", unique_suffix()));
        let _ = Proc::run_raw(
            "winget.exe",
            &format!("export -o \"{}\" --source winget --disable-interactivity", tmp.display()),
            |_| {},
            &job.token,
            None,
        );
        let res = fs::read_to_string(&tmp)
            .map(|t| Self::parse_winget_export(&t))
            .unwrap_or_default();
        let _ = fs::remove_file(&tmp);
        res
    }

    pub fn capture(job: &Job) -> PcProfile {
        let mut p = PcProfile {
            format: 1,
            created: Local::now().to_rfc3339(),
            machine: Os::machine_name(),
            windows: format!("{} {}", Os::product_name(), Os::display_version()),
            ..Default::default()
        };

        job.status("Lecture des réglages");
        job.progress(5.0);
        for t in TweakCatalog::all() {
            if t.is_supported() && t.is_applied() {
                p.tweaks.push(t.id.to_string());
            }
        }

        job.status("Lecture des programmes au démarrage");
        job.progress(20.0);
        let mut seen = HashSet::new();
        p.startup_off = StartupManager::list()
            .into_iter()
            .filter(|i| !i.is_on && seen.insert(i.name.clone()))
            .map(|i| i.name)
            .collect();

        job.status("Lecture des applications");
        job.progress(35.0);
        match AppsCatalog::list_installed() {
            Ok(present) => {
                p.remove_apps = AppsCatalog::all_patterns()
                    .into_iter()
                    .filter(|pat| !present.iter().any(|a| a.pattern == *pat))
                    .collect();
            }
            Err(e) => job.log(format!("Applications non lues : {}", e)),
        }

        job.status("Lecture des logiciels installés");
        job.progress(55.0);
        if AppsCatalog::winget_available() {
            p.software = Self::filter_software(&Self::installed_winget(job));
        } else {
            job.log("winget indisponible : la liste des logiciels ne sera pas incluse.");
        }

        p.maintenance = Tools::weekly_installed();
        job.progress(100.0);
        p
    }

    pub fn save(p: &PcProfile, path: &Path) -> Result<(), String> {
        let json = serde_json::to_string_pretty(p).map_err(|e| e.to_string())?;
        fs::write(path, json).map_err(|e| e.to_string())
    }

    pub fn load(path: &Path) -> Result<PcProfile, String> {
        let meta = fs::metadata(path).map_err(|e| e.to_string())?;
        if meta.len() > MAX_FILE_SIZE {
            return Err("Ce fichier est trop gros pour être un profil OptiTech.".to_string());
        }
        let txt = fs::read_to_string(path).map_err(|e| e.to_string())?;
        let mut p: PcProfile = serde_json::from_str(&txt)
            .map_err(|_| "Ce fichier n'est pas un profil OptiTech lisible.".to_string())?;
        if p.format != 1 {
            return Err("Format de profil inconnu.".to_string());
        }
        let known: HashSet<&str> = TweakCatalog::all().iter().map(|t| t.id).collect();
        let patterns: HashSet<String> = AppsCatalog::all_patterns().into_iter().collect();

        let mut seen_t = HashSet::new();
        p.tweaks = p
            .tweaks
            .into_iter()
            .filter(|id| known.contains(id.as_str()) && seen_t.insert(id.clone()))
            .take(MAX_ENTRIES)
            .collect();

        let mut seen_a = HashSet::new();
        p.remove_apps = p
            .remove_apps
            .into_iter()
            .filter(|pat| patterns.contains(pat) && seen_a.insert(pat.clone()))
            .take(MAX_ENTRIES)
            .collect();

        p.software = Self::filter_software(&p.software)
            .into_iter()
            .take(MAX_ENTRIES)
            .collect();

        let mut seen_s = HashSet::new();
        p.startup_off = p
            .startup_off
            .into_iter()
            .filter(|s| !s.trim().is_empty() && seen_s.insert(s.clone()))
            .take(MAX_ENTRIES)
            .collect();

        Ok(p)
    }

    pub fn build_plan(p: &PcProfile, job: &Job) -> Vec<PlanItem> {
        let mut rows = Vec::new();
        let mut seq = 0usize;
        let mut next_id = || {
            seq += 1;
            format!("plan-{}", seq)
        };

        job.status("Comparaison des réglages");
        job.progress(10.0);
        for id in &p.tweaks {
            let Some(t) = TweakCatalog::by_id(id) else {
                continue;
            };
            if !t.is_supported() || t.is_applied() {
                continue;
            }
            let adv = t.risk == Risk::Advanced;
            let avail = t.can_toggle();
            rows.push(PlanItem {
                id: next_id(),
                kind: "tweak".into(),
                target: t.id.into(),
                group: "Réglages".into(),
                label: t.title.into(),
                available: avail,
                selected: avail && !adv,
                note: if adv {
                    "Réduit la sécurité : à cocher vous-même.".into()
                } else {
                    t.desc.into()
                },
            });
        }

        job.status("Comparaison du démarrage");
        job.progress(30.0);
        let off: HashSet<String> = p.startup_off.iter().map(|s| s.to_ascii_lowercase()).collect();
        for it in StartupManager::list()
            .into_iter()
            .filter(|i| i.is_on && off.contains(&i.name.to_ascii_lowercase()))
        {
            rows.push(PlanItem {
                id: next_id(),
                kind: "startup".into(),
                target: it.id.clone(),
                group: "Démarrage".into(),
                label: format!("Couper {}", it.name),
                note: it.meta,
                available: it.can_toggle,
                selected: it.can_toggle,
            });
        }

        job.status("Comparaison des applications");
        job.progress(50.0);
        let remove: HashSet<&str> = p.remove_apps.iter().map(|s| s.as_str()).collect();
        if let Ok(installed) = AppsCatalog::list_installed() {
            for a in installed
                .into_iter()
                .filter(|x| remove.contains(x.pattern.as_str()))
            {
                let note = if a.note.is_empty() {
                    "Absente de l'ancien PC".to_string()
                } else {
                    format!("Absente de l'ancien PC · {}", a.note)
                };
                rows.push(PlanItem {
                    id: next_id(),
                    kind: "app".into(),
                    target: a.package,
                    group: "Applications à retirer".into(),
                    label: a.label,
                    note,
                    available: true,
                    selected: a.recommended,
                });
            }
        }

        job.status("Comparaison des logiciels");
        job.progress(70.0);
        if !p.software.is_empty() {
            if AppsCatalog::winget_available() {
                let here: HashSet<String> = Self::installed_winget(job)
                    .into_iter()
                    .map(|s| s.to_ascii_lowercase())
                    .collect();
                for id in p
                    .software
                    .iter()
                    .filter(|i| !here.contains(&i.to_ascii_lowercase()))
                {
                    rows.push(PlanItem {
                        id: next_id(),
                        kind: "software".into(),
                        target: id.clone(),
                        group: "Logiciels à installer".into(),
                        label: id.clone(),
                        note: "Depuis la source winget".into(),
                        available: true,
                        selected: true,
                    });
                }
            } else {
                job.log("winget indisponible : installez « Programme d'installation d'application » depuis le Store pour récupérer les logiciels.");
            }
        }

        if p.maintenance && !Tools::weekly_installed() {
            let admin = Os::is_admin();
            rows.push(PlanItem {
                id: next_id(),
                kind: "maintenance".into(),
                target: "weekly".into(),
                group: "Entretien".into(),
                label: "Activer l'entretien automatique".into(),
                note: "Nettoyage hebdomadaire des fichiers temporaires".into(),
                available: admin,
                selected: admin,
            });
        }

        job.progress(100.0);
        rows
    }

    pub fn apply(rows: &[PlanItem], restore_point: bool, job: &Job) -> Result<(), String> {
        let chosen: Vec<&PlanItem> = rows.iter().filter(|r| r.selected && r.available).collect();
        if restore_point && chosen.iter().any(|r| r.kind != "software") {
            job.status("Création d'un point de restauration");
            TweakEngine::create_restore_point("Avant import d'un profil OptiTech", &|l| job.log(l));
        }

        let installed_apps = AppsCatalog::list_installed().unwrap_or_default();
        let mut failed = Vec::new();
        for (i, r) in chosen.iter().enumerate() {
            job.check_cancel()?;
            job.status(&r.label);
            job.progress(100.0 * i as f64 / chosen.len().max(1) as f64);
            let res: Result<(), String> = match r.kind.as_str() {
                "tweak" => match TweakCatalog::by_id(&r.target) {
                    Some(t) => TweakEngine::apply(t),
                    None => Err("Réglage introuvable.".into()),
                },
                "startup" => StartupManager::set_enabled_by_id(&r.target, false),
                "app" => {
                    if let Some(a) = installed_apps.iter().find(|x| x.package == r.target) {
                        AppsCatalog::remove(a, true, job);
                        Ok(())
                    } else {
                        Ok(())
                    }
                }
                "software" => {
                    let code = AppsCatalog::install_by_id(&r.target, &r.label, job)?;
                    if code != 0 && code != -1978335189 {
                        Err(format!("winget a renvoyé le code {}", code))
                    } else {
                        Ok(())
                    }
                }
                "maintenance" => Tools::apply_maintenance(&MaintenanceSchedule::load(), job),
                _ => Ok(()),
            };
            if let Err(e) = res {
                failed.push(r.label.clone());
                job.log(format!("  Échec : {}", e));
            }
        }
        job.progress(100.0);
        let summary = format!(
            "{} sur {} appliqués.{}",
            chosen.len() - failed.len(),
            chosen.len(),
            if failed.is_empty() {
                String::new()
            } else {
                format!(" Échec pour : {}.", failed.join(", "))
            }
        );
        job.set_summary(&summary);
        Store::add_history("profile", "Import d'un profil", &summary);
        Ok(())
    }
}
