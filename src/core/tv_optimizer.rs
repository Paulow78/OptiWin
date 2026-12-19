use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::LazyLock;
use std::time::{Duration, Instant};

use crate::core::adb::Adb;
use crate::core::common::{CancelToken, Fmt, Job, Store};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct TvInfo {
    pub brand: String,
    pub model: String,
    pub android: String,
    pub serial: String,
    pub abi: String,
    pub sdk: i32,
    pub storage_free: i64,
    pub storage_total: i64,
    pub ram_total: i64,
    pub ram_free: i64,
    pub name: String,
    pub id: String,
}

impl TvInfo {
    pub fn finalize(&mut self) {
        self.name = format!("{} {}", capitalize(&self.brand), self.model)
            .trim()
            .to_string();
        let raw = if !self.serial.is_empty() {
            self.serial.clone()
        } else {
            format!("{}-{}", self.brand, self.model)
        };
        self.id = raw
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
            .collect::<String>()
            .to_ascii_lowercase();
    }
}

pub fn capitalize(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(c) => format!("{}{}", c.to_uppercase(), chars.as_str()),
        None => String::new(),
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TvItem {
    pub package: String,
    pub label: String,
    pub note: String,
    pub group: String,
    pub tier: String,
    pub recommended: bool,
    pub detail: String,
    pub selected: bool,
}

pub const G_ADS: &str = "Publicités et recommandations";
pub const G_TRACK: &str = "Pistage et télémétrie";
pub const G_BRAND: &str = "Extras du fabricant";
pub const G_VOICE: &str = "Assistant vocal";
pub const G_APPS: &str = "Applications préinstallées";

static GETPROP_RX: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^\[([^\]]+)\]:\s*\[([^\]]*)\]").unwrap());

const PROTECTED_EXACT: &[&str] = &[
    "android",
    "com.android.systemui",
    "com.android.settings",
    "com.android.tv.settings",
    "com.android.tv",
    "com.android.shell",
    "com.android.vending",
    "com.android.bluetooth",
    "com.android.packageinstaller",
    "com.google.android.packageinstaller",
    "com.google.android.gms",
    "com.google.android.gsf",
    "com.google.android.webview",
    "com.google.android.ext.services",
    "com.google.android.apps.mediashell",
    "com.google.android.tvlauncher",
    "com.google.android.apps.tv.launcherx",
    "com.google.android.leanbacklauncher",
    "com.google.android.tv.remote.service",
    "com.xiaomi.mitv.updateservice",
    "com.google.android.youtube.tv",
    "com.google.android.tts",
    "com.google.android.backdrop",
    "com.nvidia.ota",
];

const PROTECTED_PREFIX: &[&str] = &[
    "com.android.providers.",
    "com.android.inputmethod.",
    "com.google.android.inputmethod.",
    "com.droidlogic.",
    "com.mediatek.",
    "com.android.server.",
    "com.google.android.permissioncontroller",
    "com.android.permissioncontroller",
    "com.realtek.",
    "com.amlogic.",
];

pub struct TvOptimizer;

impl TvOptimizer {
    pub fn catalog() -> Vec<TvItem> {
        let i = |pkg: &str, label: &str, group: &str, rec: bool, note: &str| TvItem {
            detail: if note.is_empty() {
                pkg.to_string()
            } else {
                format!("{}  ·  {}", note, pkg)
            },
            package: pkg.to_string(),
            label: label.to_string(),
            note: note.to_string(),
            group: group.to_string(),
            tier: if rec { "Recommandé" } else { "Optionnel" }.to_string(),
            recommended: rec,
            selected: rec,
        };
        vec![
            // Publicités et rangées sponsorisées
            i("com.google.android.tvrecommendations", "Recommandations Google", G_ADS, true, "Rangées sponsorisées de l'accueil"),
            i("com.google.android.leanbacklauncher.recommendations", "Recommandations de l'ancien accueil", G_ADS, true, "Android TV 8 et antérieur"),
            i("com.google.android.partnersetup", "Partenaires Google TV", G_ADS, true, "Suggestions et préchargements partenaires"),
            i("com.nvidia.shield.appselector", "Sélecteur d'apps NVIDIA Shield", G_ADS, true, "Suggestions commerciales Shield"),
            i("com.xm.webcontent", "Contenus web Xiaomi", G_ADS, true, "Rangées promotionnelles PatchWall"),
            i("com.xiaomi.floatingframe", "Bandeaux flottants Xiaomi", G_ADS, true, "Fenêtres promotionnelles"),
            i("com.xiaomi.mitv.shop", "Boutique Xiaomi", G_ADS, true, "Vitrine commerciale intégrée"),
            i("com.sony.dtv.sonyselect", "Sony Select", G_ADS, true, "Vitrine d'applications sponsorisées"),
            i("com.sony.dtv.promos", "Promotions Sony", G_ADS, true, "Bannières promotionnelles Bravia"),
            i("org.droidtv.nettvrecommender", "Recommandations Philips", G_ADS, true, "Suggestions NetTV"),
            i("org.droidtv.nettvadvert", "Publicités Philips", G_ADS, true, "Régie NetTV"),
            i("com.tcl.messagebox", "Boîte de messages TCL", G_ADS, true, "Messages promotionnels"),
            i("com.tcl.appmarket2", "Boutique d'apps TCL", G_ADS, true, "Boutique redondante avec le Play Store"),
            i("com.hisense.store.tv", "Boutique Hisense", G_ADS, true, "Vitrine promotionnelle"),

            // Pistage et télémétrie
            i("com.google.android.feedback", "Envoi d'avis à Google", G_TRACK, true, "Rapports et commentaires"),
            i("com.google.android.tv.bugreportsender", "Envoi de rapports de bogue", G_TRACK, true, "Collecte de diagnostics"),
            i("com.google.android.gms.location.history", "Historique de localisation Google", G_TRACK, true, ""),
            i("com.google.android.syncadapters.calendar", "Synchro agenda Google", G_TRACK, true, "Tâche de fond inutile sur TV"),
            i("com.google.android.syncadapters.contacts", "Synchro contacts Google", G_TRACK, true, "Tâche de fond inutile sur TV"),
            i("com.miui.tv.analytics", "Statistiques Xiaomi", G_TRACK, true, "Mesure d'usage"),
            i("com.xiaomi.statistic", "Télémétrie Xiaomi", G_TRACK, true, ""),
            i("com.tcl.bi", "Statistiques TCL", G_TRACK, true, "Mesure d'usage"),
            i("com.tcl.usercenter", "Compte et suivi TCL", G_TRACK, true, ""),
            i("com.sony.dtv.networkrecommendation", "Recommandations réseau Sony", G_TRACK, true, "Suggestions fondées sur l'usage"),
            i("com.nvidia.stats", "Statistiques NVIDIA Shield", G_TRACK, true, "Envoi de télémétrie Shield"),
            i("com.nvidia.feedback", "Avis et diagnostics NVIDIA", G_TRACK, true, ""),
            i("com.nvidia.diagtools", "Diagnostics NVIDIA", G_TRACK, true, "Télémétrie de fond"),
            i("com.nvidia.shield.registration", "Enregistrement NVIDIA Shield", G_TRACK, true, "Collecte et inscription Shield"),
            i("com.nvidia.shieldtech.hooks", "Télémétrie accessoires Shield", G_TRACK, false, "Utile uniquement avec la manette NVIDIA officielle"),
            i("tv.samba.ssm", "Samba TV", G_TRACK, true, "Reconnaissance automatique de ce que vous regardez (ACR)"),
            i("com.nielsen.", "Mesure d'audience Nielsen", G_TRACK, true, "Suivi d'audience"),
            i("com.hisense.tv.analytics", "Télémétrie Hisense", G_TRACK, true, ""),

            // Extras du fabricant
            i("com.google.android.onetimeinitializer", "Initialisation unique Google", G_BRAND, true, "Inutile après le premier démarrage"),
            i("com.android.dreams.basic", "Écrans de veille basiques", G_BRAND, false, "Écrans de veille Android génériques"),
            i("com.android.dreams.phototable", "Écran de veille albums photo", G_BRAND, false, ""),
            i("com.google.android.marvin.talkback", "TalkBack (lecteur d'écran)", G_BRAND, false, "Accessibilité vocale — garder si utilisé"),
            i("com.nvidia.shield.welcome", "Bienvenue NVIDIA Shield", G_BRAND, true, "Écran d'introduction Shield"),
            i("com.nvidia.shield.ask", "Assistant d'aide NVIDIA Shield", G_BRAND, true, "FAQ et conseils Shield"),
            i("com.nvidia.osc", "Service Shield OSC", G_BRAND, true, "Service annexe Shield"),
            i("com.nvidia.benchmarkblocker", "Limiteur benchmarks NVIDIA", G_BRAND, false, "Profil spécifique NVIDIA Shield"),
            i("com.nvidia.nvgamecast", "NVIDIA GameStream", G_BRAND, false, "Service arrêté par NVIDIA (préférez Sunshine/Moonlight)"),
            i("com.nvidia.tegrazone3", "NVIDIA Games", G_BRAND, false, "Si vous n'utilisez pas GeForce NOW"),
            i("com.nvidia.tegrazone.app", "Ancien NVIDIA Games", G_BRAND, false, "Si vous n'utilisez pas GeForce NOW"),
            i("com.xiaomi.mitv.tvmanager", "Gestionnaire TV Xiaomi", G_BRAND, true, "Service d'arrière-plan"),
            i("com.xiaomi.mitv.handbook", "Manuel Xiaomi", G_BRAND, true, ""),
            i("com.xiaomi.mimusic2", "Mi Musique", G_BRAND, true, ""),
            i("com.xiaomi.mitv.payment", "Paiements Xiaomi", G_BRAND, true, "Inutile hors écosystème Xiaomi"),
            i("com.xiaomi.mitv.mediaexplorer", "Explorateur Xiaomi", G_BRAND, false, "Doublon si vous utilisez VLC/Kodi"),
            i("com.mitv.gallery", "Galerie Xiaomi", G_BRAND, false, "Diaporama de photos"),
            i("com.sony.dtv.demomode", "Mode démonstration Sony", G_BRAND, true, "Réservé aux magasins"),
            i("com.sony.dtv.demosupport", "Assistance démonstration Sony", G_BRAND, true, "Réservé aux magasins"),
            i("com.sony.dtv.livingdecor", "Living Decor Sony", G_BRAND, false, "Écran de veille décoratif"),
            i("com.sony.dtv.osat.album", "Album photo Sony", G_BRAND, false, ""),
            i("org.droidtv.demome", "Démonstration Philips", G_BRAND, true, "Réservé aux magasins"),
            i("com.tcl.partnercustomizer", "Personnalisation partenaires TCL", G_BRAND, false, "Applications suggérées à l'installation"),
            i("com.tcl.browser", "Navigateur TCL", G_BRAND, false, ""),
            i("com.tcl.tcast", "MagiConnect / T-Cast TCL", G_BRAND, false, "Doublon de Chromecast"),

            // Assistant vocal
            i("com.google.android.katniss", "Assistant Google", G_VOICE, false, "Le bouton micro de la télécommande ne répondra plus"),
            i("com.google.android.speech.pumpkin", "Reconnaissance vocale hors ligne", G_VOICE, false, ""),

            // Applications préinstallées
            i("com.google.android.play.games", "Google Play Jeux", G_APPS, true, ""),
            i("com.google.android.videos", "Google Play Films", G_APPS, true, "Remplacé par Google TV"),
            i("com.google.android.videos.tv", "Google Play Films TV", G_APPS, true, "Remplacé par Google TV"),
            i("com.google.android.music", "Google Play Musique", G_APPS, true, "Service arrêté"),
            i("com.google.android.calendar", "Google Agenda TV", G_APPS, true, "Inutile sur un téléviseur"),
            i("com.google.android.youtube.tvmusic", "YouTube Music", G_APPS, false, ""),
            i("com.google.android.youtube.tvkids", "YouTube Kids", G_APPS, false, ""),
            i("com.netflix.ninja", "Netflix", G_APPS, false, "Si vous ne l'utilisez pas"),
            i("com.amazon.amazonvideo.livingroom", "Prime Video", G_APPS, false, "Si vous ne l'utilisez pas"),
            i("com.amazon.avod.thirdpartyclient", "Prime Video (OEM)", G_APPS, false, "Si vous ne l'utilisez pas"),
            i("com.disney.disneyplus", "Disney+", G_APPS, false, "Si vous ne l'utilisez pas"),
            i("com.spotify.tv.android", "Spotify", G_APPS, false, "Si vous ne l'utilisez pas"),
            i("com.apple.atve.androidtv.appletv", "Apple TV", G_APPS, false, "Si vous ne l'utilisez pas"),
            i("com.wbd.stream", "Max (HBO)", G_APPS, false, "Si vous ne l'utilisez pas"),
            i("com.hbo.hbonow", "HBO (ancien)", G_APPS, false, "Si vous ne l'utilisez pas"),
            i("com.cbs.ott", "Paramount+", G_APPS, false, "Si vous ne l'utilisez pas"),
            i("com.peacocktv.peacockandroid", "Peacock TV", G_APPS, false, "Si vous ne l'utilisez pas"),
            i("com.canal.android.canal", "CANAL+", G_APPS, false, "Si vous ne l'utilisez pas"),
            i("tv.molotov.app", "Molotov TV", G_APPS, false, "Si vous ne l'utilisez pas"),
            i("tv.twitch.android.app", "Twitch", G_APPS, false, "Si vous ne l'utilisez pas"),
            i("com.zhiliaoapp.musically.tv", "TikTok TV", G_APPS, true, "Réseau social préinstallé"),
            i("com.facebook.katana", "Facebook", G_APPS, true, ""),
            i("tv.pluto.android", "Pluto TV", G_APPS, false, "Si vous ne l'utilisez pas"),
            i("com.tubitv", "Tubi TV", G_APPS, false, "Streaming financé par la pub"),
            i("com.rakuten.tv.android", "Rakuten TV", G_APPS, false, "Si vous ne l'utilisez pas"),
            i("com.redbull.rbtv", "Red Bull TV", G_APPS, false, "Si vous ne l'utilisez pas"),
            i("com.plexapp.android", "Plex", G_APPS, false, "Si vous préférez Jellyfin ou Kodi"),
            i("com.espn.score_center", "ESPN", G_APPS, false, "Si vous ne l'utilisez pas"),
        ]
    }

    pub fn is_protected(pkg: &str) -> bool {
        if pkg.is_empty() {
            return true;
        }
        let low = pkg.to_ascii_lowercase();
        PROTECTED_EXACT.iter().any(|&p| p == low)
            || PROTECTED_PREFIX.iter().any(|&p| low.starts_with(p))
    }

    pub fn parse_packages(text: &str) -> Vec<String> {
        let mut seen = HashSet::new();
        text.lines()
            .map(|l| l.trim())
            .filter_map(|l| l.strip_prefix("package:"))
            .map(|p| p.trim().to_string())
            .filter(|p| Adb::is_valid_package(p) && seen.insert(p.clone()))
            .collect()
    }

    pub fn parse_getprop(text: &str) -> HashMap<String, String> {
        let mut d = HashMap::new();
        for cap in GETPROP_RX.captures_iter(text) {
            d.insert(cap[1].to_string(), cap[2].trim().to_string());
        }
        d
    }

    pub fn parse_df(text: &str) -> (i64, i64) {
        for raw in text.lines().rev() {
            let p: Vec<&str> = raw.split_whitespace().collect();
            if p.len() >= 4 {
                if let (Ok(t), Ok(_u), Ok(a)) =
                    (p[1].parse::<i64>(), p[2].parse::<i64>(), p[3].parse::<i64>())
                {
                    if t > 0 {
                        return (t * 1024, a * 1024);
                    }
                }
            }
        }
        (-1, -1)
    }

    pub fn parse_meminfo(text: &str, key: &str) -> i64 {
        let pat = format!(r"(?m)^{}:\s*(\d+)\s*kB", regex::escape(key));
        Regex::new(&pat)
            .ok()
            .and_then(|rx| rx.captures(text))
            .and_then(|c| c[1].parse::<i64>().ok())
            .map(|v| v * 1024)
            .unwrap_or(-1)
    }

    pub fn parse_home(text: &str) -> Option<String> {
        for raw in text.lines().rev() {
            let l = raw.trim();
            if let Some((pkg, _)) = l.split_once('/') {
                if Adb::is_valid_package(pkg) {
                    return Some(pkg.to_string());
                }
            }
        }
        None
    }

    pub fn read_info(adb: &Path, serial: &str, token: &CancelToken) -> TvInfo {
        let p = Self::parse_getprop(&Adb::shell(adb, serial, "getprop", token));
        let g = |k: &str| p.get(k).cloned().unwrap_or_default();
        let (st_total, st_free) = Self::parse_df(&Adb::shell(adb, serial, "df -k /data", token));
        let mem = Adb::shell(adb, serial, "cat /proc/meminfo", token);
        let mut info = TvInfo {
            brand: g("ro.product.brand"),
            model: g("ro.product.model"),
            android: g("ro.build.version.release"),
            serial: g("ro.serialno"),
            abi: g("ro.product.cpu.abi"),
            sdk: g("ro.build.version.sdk").parse().unwrap_or(0),
            storage_total: st_total,
            storage_free: st_free,
            ram_total: Self::parse_meminfo(&mem, "MemTotal"),
            ram_free: Self::parse_meminfo(&mem, "MemAvailable"),
            name: String::new(),
            id: String::new(),
        };
        info.finalize();
        info
    }

    pub fn free_storage(adb: &Path, serial: &str, token: &CancelToken) -> i64 {
        Self::parse_df(&Adb::shell(adb, serial, "df -k /data", token)).1
    }

    pub fn build_plan(enabled_packages: &[String], home_package: Option<&str>) -> Vec<TvItem> {
        let catalog = Self::catalog();
        let mut seen = HashSet::new();
        let mut res = Vec::new();
        for pkg in enabled_packages {
            if !seen.insert(pkg.clone()) || !Adb::is_valid_package(pkg) || Self::is_protected(pkg) {
                continue;
            }
            if let Some(home) = home_package {
                if pkg.eq_ignore_ascii_case(home) {
                    continue;
                }
            }
            let matched = catalog.iter().find(|c| {
                if c.package.ends_with('.') {
                    pkg.to_ascii_lowercase()
                        .starts_with(&c.package.to_ascii_lowercase())
                } else {
                    pkg.eq_ignore_ascii_case(&c.package)
                }
            });
            if let Some(m) = matched {
                res.push(TvItem {
                    package: pkg.clone(),
                    label: m.label.clone(),
                    note: m.note.clone(),
                    group: m.group.clone(),
                    tier: m.tier.clone(),
                    recommended: m.recommended,
                    detail: if m.note.is_empty() {
                        pkg.clone()
                    } else {
                        format!("{}  ·  {}", m.note, pkg)
                    },
                    selected: m.recommended,
                });
            }
        }
        let order = [G_ADS, G_TRACK, G_BRAND, G_APPS, G_VOICE];
        res.sort_by(|a, b| {
            let ga = order.iter().position(|&g| g == a.group).unwrap_or(99);
            let gb = order.iter().position(|&g| g == b.group).unwrap_or(99);
            ga.cmp(&gb)
                .then_with(|| b.recommended.cmp(&a.recommended))
                .then_with(|| a.label.to_lowercase().cmp(&b.label.to_lowercase()))
        });
        res
    }

    pub fn analyze(adb: &Path, serial: &str, token: &CancelToken) -> Vec<TvItem> {
        let enabled = Self::parse_packages(&Adb::shell(adb, serial, "pm list packages -e", token));
        let home = Self::parse_home(&Adb::shell(
            adb,
            serial,
            "cmd package resolve-activity --brief -c android.intent.category.HOME -a android.intent.action.MAIN",
            token,
        ));
        Self::build_plan(&enabled, home.as_deref())
    }

    pub fn connect(adb: &Path, host: &str, job: &Job) -> Result<String, String> {
        let host = host.trim();
        let target = if !host.is_empty() {
            if !Adb::is_valid_host(host) {
                return Err("Adresse invalide.".to_string());
            }
            let t = Adb::with_port(host);
            job.status(format!("Connexion à {}", t));
            let o = Adb::out(adb, &format!("connect {}", t), &job.token)
                .trim()
                .to_string();
            job.log(&o);
            let low = o.to_ascii_lowercase();
            if !low.contains("connected to") && !low.contains("authenticate") {
                return Err(format!(
                    "L'appareil ne répond pas à {}. Vérifiez que le débogage réseau y est activé, et que le PC et l'appareil sont sur le même réseau.",
                    t
                ));
            }
            Some(t)
        } else {
            None
        };

        let deadline = Instant::now() + Duration::from_secs(90);
        let mut told = false;
        loop {
            job.check_cancel()?;
            let devs = Adb::devices(adb, &job.token);
            let picked = match &target {
                Some(t) => devs.iter().find(|d| d.serial == *t),
                None => devs.iter().find(|d| d.ready).or_else(|| devs.first()),
            };
            if let Some(d) = picked {
                if d.ready {
                    return Ok(d.serial.clone());
                }
            } else if target.is_none() {
                return Err("Aucun appareil détecté. Indiquez une adresse IP, ou branchez l'appareil en USB avec le débogage activé.".to_string());
            }
            if !told {
                told = true;
                job.status("Regardez l'écran de l'appareil : cochez « Toujours autoriser », puis validez");
                job.progress(-1.0);
            }
            if Instant::now() > deadline {
                return Err("L'appareil n'a pas autorisé ce PC. Relancez la connexion et validez la demande affichée à l'écran.".to_string());
            }
            if !job.token.sleep_ms(1500) {
                return Err("Opération annulée.".to_string());
            }
        }
    }

    fn key(tv_id: &str) -> String {
        format!("tv.off.{}", tv_id)
    }

    pub fn disabled_by_us(tv_id: &str) -> Vec<String> {
        let mut seen = HashSet::new();
        Store::setting(&Self::key(tv_id))
            .unwrap_or_default()
            .split(',')
            .filter(|s| Adb::is_valid_package(s) && seen.insert(s.to_string()))
            .map(|s| s.to_string())
            .collect()
    }

    fn remember(tv_id: &str, pkgs: &[String]) {
        if pkgs.is_empty() {
            Store::set_setting(&Self::key(tv_id), None);
        } else {
            Store::set_setting(&Self::key(tv_id), Some(&pkgs.join(",")));
        }
    }

    pub fn label_of(pkg: &str) -> String {
        let cat = Self::catalog();
        cat.iter()
            .find(|c| {
                if c.package.ends_with('.') {
                    pkg.to_ascii_lowercase()
                        .starts_with(&c.package.to_ascii_lowercase())
                } else {
                    c.package == pkg
                }
            })
            .map(|c| c.label.clone())
            .unwrap_or_else(|| pkg.to_string())
    }

    pub fn disable(adb: &Path, serial: &str, tv: &TvInfo, pkgs: &[String], job: &Job) -> Result<usize, String> {
        let mut ok = 0usize;
        let mut known = Self::disabled_by_us(&tv.id);
        for (i, pkg) in pkgs.iter().enumerate() {
            job.check_cancel()?;
            let label = Self::label_of(pkg);
            job.status(&label);
            job.progress(100.0 * i as f64 / pkgs.len().max(1) as f64);
            if !Adb::is_valid_package(pkg) || Self::is_protected(pkg) {
                job.log(format!("  Ignoré par sécurité : {}", pkg));
                continue;
            }
            if !known.contains(pkg) {
                known.push(pkg.clone());
                Self::remember(&tv.id, &known);
            }
            let o = Adb::shell(adb, serial, &format!("pm disable-user --user 0 {}", pkg), &job.token);
            if o.to_ascii_lowercase().contains("new state: disabled") {
                ok += 1;
            } else {
                known.retain(|x| x != pkg);
                Self::remember(&tv.id, &known);
                job.log(format!("  Refusé par le téléviseur : {}", o.trim()));
            }
        }
        job.progress(100.0);
        if ok > 0 {
            Store::add_history(
                &format!("tv:{}", tv.id),
                &format!("Téléviseur : {}", tv.name),
                &Fmt::n(ok, "application désactivée", Some("applications désactivées")),
            );
        }
        Ok(ok)
    }

    pub fn enable(adb: &Path, serial: &str, tv: &TvInfo, pkg: &str, job: &Job) -> bool {
        if !Adb::is_valid_package(pkg) {
            return false;
        }
        let o = Adb::shell(adb, serial, &format!("pm enable {}", pkg), &job.token);
        let ok = o.to_ascii_lowercase().contains("new state: enabled");
        if ok {
            let mut known = Self::disabled_by_us(&tv.id);
            known.retain(|x| x != pkg);
            Self::remember(&tv.id, &known);
        } else {
            job.log(format!("  {} : {}", pkg, o.trim()));
        }
        ok
    }

    pub fn restore_all(adb: &Path, serial: &str, tv: &TvInfo, job: &Job) -> Result<usize, String> {
        let list = Self::disabled_by_us(&tv.id);
        let mut ok = 0usize;
        for (i, pkg) in list.iter().enumerate() {
            job.check_cancel()?;
            job.status(Self::label_of(pkg));
            job.progress(100.0 * i as f64 / list.len().max(1) as f64);
            if Self::enable(adb, serial, tv, pkg, job) {
                ok += 1;
            }
        }
        job.progress(100.0);
        Store::add_history(
            &format!("tv:{}", tv.id),
            &format!("Téléviseur : {}", tv.name),
            &Fmt::n(ok, "application réactivée", Some("applications réactivées")),
        );
        Ok(ok)
    }

    pub fn trim_caches(adb: &Path, serial: &str, job: &Job) -> i64 {
        let before = Self::free_storage(adb, serial, &job.token);
        Adb::shell(adb, serial, "pm trim-caches 999999M", &job.token);
        let after = Self::free_storage(adb, serial, &job.token);
        if before < 0 || after < 0 {
            -1
        } else {
            (after - before).max(0)
        }
    }
}
