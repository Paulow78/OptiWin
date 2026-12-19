use serde::Serialize;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;
use url::Url;

use crate::core::adb::Adb;
use crate::core::common::{unique_suffix, CancelToken, Fmt, Job, Paths, Store};
use crate::core::updater::Updater;

#[derive(Clone, Debug, Serialize)]
pub struct GhAsset {
    pub name: String,
    pub url: String,
    pub size: i64,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct GhRelease {
    pub tag: String,
    pub assets: Vec<GhAsset>,
}

#[derive(Clone, Debug, Serialize)]
pub struct AndroidRepoApp {
    pub id: String,
    pub name: String,
    pub repo: String,
    pub desc: String,
    pub hint: String,
    pub preferred_match: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct WinModuleDto {
    pub id: String,
    pub name: String,
    pub repo: String,
    pub tag: String,
    pub desc: String,
    pub folder_name: String,
    pub exe_name: String,
    pub asset_filter: String,
    pub winget_id: String,
    pub is_portable_zip: bool,
    pub is_setup_exe: bool,
    pub installed_path: Option<String>,
    pub status_text: String,
    pub action_label: String,
}

pub struct GitHubTools;

impl GitHubTools {
    pub fn phone_foss_apps() -> Vec<AndroidRepoApp> {
        let a = |id: &str, name: &str, repo: &str, desc: &str, hint: &str, pref: &str| AndroidRepoApp {
            id: id.into(),
            name: name.into(),
            repo: repo.into(),
            desc: desc.into(),
            hint: hint.into(),
            preferred_match: pref.into(),
        };
        vec![
            a("shizuku", "Shizuku", "RikkaApps/Shizuku", "Permet aux apps comme Canta d'utiliser les droits ADB sur le téléphone sans PC ni root.", "Requis pour Canta", "release.apk"),
            a("canta", "Canta", "samolego/Canta", "Débloatez n'importe quelle application directement depuis le téléphone (avec Shizuku).", "Liste UAD-NG intégrée", "release.apk"),
            a("obtainium", "Obtainium", "ImranR98/Obtainium", "Met à jour automatiquement toutes vos applications open-source directement depuis GitHub.", "Mises à jour directes", "-release.apk"),
            a("revanced", "ReVanced Manager", "ReVanced/revanced-manager", "Gestionnaire open-source de correctifs pour personnaliser vos applications Android.", "Gestionnaire officiel", "revanced-manager"),
            a("localsend", "LocalSend", "localsend/localsend", "Partage instantané de fichiers entre ce PC et votre smartphone en Wi-Fi local (façon AirDrop).", "Sans cloud", "android"),
        ]
    }

    pub fn tv_foss_apps() -> Vec<AndroidRepoApp> {
        let a = |id: &str, name: &str, repo: &str, desc: &str, hint: &str, pref: &str| AndroidRepoApp {
            id: id.into(),
            name: name.into(),
            repo: repo.into(),
            desc: desc.into(),
            hint: hint.into(),
            preferred_match: pref.into(),
        };
        vec![
            a("smarttube", "SmartTube (Stable)", "yuliskov/SmartTube", "Lecteur YouTube libre pour Android TV sans publicité, avec SponsorBlock, 4K HDR et réglage de vitesse.", "Indispensable TV", "SmartTube_stable"),
            a("jellyfin", "Jellyfin pour Android TV", "jellyfin/jellyfin-androidtv", "Client officiel libre pour lire votre médiathèque Jellyfin (films, séries, musique) sur grand écran.", "Médiathèque libre", "-release.apk"),
            a("localsend", "LocalSend", "localsend/localsend", "Envoyez des APK, vidéos ou photos depuis le PC vers le téléviseur en Wi-Fi local, sans clé USB.", "Partage local", "android"),
        ]
    }

    pub fn win_modules() -> Vec<WinModuleDto> {
        let mk = |id: &str,
                  name: &str,
                  repo: &str,
                  tag: &str,
                  desc: &str,
                  folder: &str,
                  exe: &str,
                  filter: &str,
                  winget: &str,
                  zip: bool,
                  setup: bool| {
            let installed = if zip || setup {
                Self::find_portable_tool(folder, exe).map(|p| p.to_string_lossy().into_owned())
            } else {
                None
            };
            let (status_text, action_label) = if zip {
                if installed.is_some() {
                    ("Prêt (portable)", "Lancer")
                } else {
                    ("Portable · GitHub", "Installer")
                }
            } else if setup {
                if installed.is_some() {
                    ("Setup prêt", "Lancer")
                } else {
                    ("Setup officiel", "Télécharger")
                }
            } else {
                ("Officiel · winget", "Installer")
            };
            WinModuleDto {
                id: id.into(),
                name: name.into(),
                repo: repo.into(),
                tag: tag.into(),
                desc: desc.into(),
                folder_name: folder.into(),
                exe_name: exe.into(),
                asset_filter: filter.into(),
                winget_id: winget.into(),
                is_portable_zip: zip,
                is_setup_exe: setup,
                installed_path: installed,
                status_text: status_text.into(),
                action_label: action_label.into(),
            }
        };

        vec![
            mk("powertoys", "Microsoft PowerToys", "microsoft/PowerToys", "Productivité", "FancyZones (fenêtres sur mesure), Command Palette, Color Picker, Text Extractor, Peek et renommage en masse par Microsoft.", "", "", "", "Microsoft.PowerToys", false, false),
            mk("translucenttb", "TranslucentTB", "TranslucentTB/TranslucentTB", "Barre des tâches", "Rend la barre des tâches transparente, acrylique ou floutée selon le contexte (bureau, fenêtre maximisée, Démarrer) en quelques Mo de RAM.", "translucenttb", "TranslucentTB.exe", "portable;x64;!arm64", "", true, false),
            mk("windhawk", "Windhawk", "ramensoftware/windhawk", "Mods Windows", "Marketplace de mods légers pour Windows 11 : styliser la barre des tâches, le menu Démarrer, l'horloge et l'Explorateur.", "windhawk", "windhawk_setup.exe", "setup", "", false, true),
            mk("explorerpatcher", "ExplorerPatcher", "valinet/ExplorerPatcher", "Interface classique", "Restaure un environnement familier sur Windows 11 : barre des tâches classique, Alt+Tab, menu Démarrer et ruban de l'Explorateur.", "explorerpatcher", "ep_setup.exe", "ep_setup", "", false, true),
            mk("batteryhub", "Wireless Device Battery Monitor", "krisgfx9/Wireless-Device-Battery-Monitor", "Batteries 2,4 GHz", "Affiche en barre des tâches la batterie de vos souris, claviers, casques et manettes (dongles Logitech, Razer, SteelSeries, Corsair, AirPods, DualSense).", "batteryhub", "BatteryHub.exe", "portable", "", true, false),
            mk("unigetui", "UniGetUI", "Devolutions/UniGetUI", "Paquets", "Interface graphique complète pour gérer winget, Scoop, Chocolatey et automatiser les mises à jour de tous vos logiciels.", "unigetui", "UniGetUI.exe", "x64;!arm64", "", true, false),
            mk("flyoobe", "Flyoobe", "builtbybel/Flyoobe", "Post-installation", "Assistant post-installation léger pour configurer Windows 11 sans compte forcé, retirer les fonctions IA et choisir vos apps.", "flyoobe", "Flyoobe.exe", "FlyoobeApp", "", true, false),
            mk("localsend", "LocalSend", "localsend/localsend", "Partage local", "Partagez des fichiers entre ce PC, votre smartphone et votre téléviseur en Wi-Fi local (façon AirDrop), sans cloud ni compte.", "localsend", "localsend_app.exe", "LocalSend-;windows-x86-64;!CLI;!arm", "", true, false),
        ]
    }

    pub fn is_trusted_url(url_str: &str) -> bool {
        Updater::is_trusted_url(url_str)
    }

    pub fn http_agent() -> ureq::Agent {
        let builder = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(15))
            .timeout_read(Duration::from_secs(30))
            .user_agent("OptiTech");
        #[cfg(windows)]
        let builder = match ureq::native_tls::TlsConnector::new() {
            Ok(tls) => builder.tls_connector(std::sync::Arc::new(tls)),
            Err(_) => builder,
        };
        builder.build()
    }

    pub fn fetch_latest_release(owner_repo: &str, token: &CancelToken) -> Result<GhRelease, String> {
        token.check()?;
        let url = format!("https://api.github.com/repos/{}/releases/latest", owner_repo);
        if !Self::is_trusted_url(&url) {
            return Err("Hôte refusé.".to_string());
        }
        let resp = Self::http_agent()
            .get(&url)
            .set("Accept", "application/vnd.github+json")
            .call()
            .map_err(|e| format!("Requête GitHub échouée : {}", e))?;
        let final_url = resp.get_url().to_string();
        if !Self::is_trusted_url(&final_url) {
            return Err(format!("Redirection inattendue : {}", final_url));
        }
        let body = resp
            .into_string()
            .map_err(|e| format!("Lecture réponse GitHub échouée : {}", e))?;
        Ok(Self::parse_release_json(&body))
    }

    pub fn parse_release_json(json: &str) -> GhRelease {
        let mut rel = GhRelease::default();
        let Ok(v) = serde_json::from_str::<serde_json::Value>(json) else {
            return rel;
        };
        if let Some(tag) = v.get("tag_name").and_then(|x| x.as_str()) {
            rel.tag = tag.to_string();
        }
        if let Some(arr) = v.get("assets").and_then(|x| x.as_array()) {
            for a in arr {
                let name = a.get("name").and_then(|x| x.as_str()).unwrap_or("");
                let url = a
                    .get("browser_download_url")
                    .and_then(|x| x.as_str())
                    .unwrap_or("");
                let size = a.get("size").and_then(|x| x.as_i64()).unwrap_or(0);
                if !name.is_empty() && !url.is_empty() {
                    rel.assets.push(GhAsset {
                        name: name.to_string(),
                        url: url.to_string(),
                        size,
                    });
                }
            }
        }
        rel
    }

    pub fn pick_apk_asset<'a>(
        assets: &'a [GhAsset],
        abi: &str,
        preferred_substring: &str,
    ) -> Option<&'a GhAsset> {
        let apks: Vec<&GhAsset> = assets
            .iter()
            .filter(|a| {
                let low = a.name.to_ascii_lowercase();
                low.ends_with(".apk") && !low.contains("debug") && !low.contains("fdroid")
            })
            .collect();
        if apks.is_empty() {
            return None;
        }
        if apks.len() == 1 {
            return Some(apks[0]);
        }
        let pref_low = preferred_substring.to_ascii_lowercase();
        let mut pool: Vec<&GhAsset> = if !pref_low.is_empty() {
            apks.iter()
                .copied()
                .filter(|a| a.name.to_ascii_lowercase().contains(&pref_low))
                .collect()
        } else {
            apks.clone()
        };
        if pool.is_empty() {
            pool = apks;
        }
        if pool.len() == 1 {
            return Some(pool[0]);
        }
        let norm_abi = abi.to_ascii_lowercase();
        if norm_abi.contains("arm64") {
            if let Some(h) = pool
                .iter()
                .copied()
                .find(|a| a.name.to_ascii_lowercase().contains("arm64"))
            {
                return Some(h);
            }
        }
        if norm_abi.contains("armeabi") || norm_abi.contains("arm32") {
            if let Some(h) = pool.iter().copied().find(|a| {
                let low = a.name.to_ascii_lowercase();
                low.contains("armeabi") || low.contains("arm32")
            }) {
                return Some(h);
            }
        }
        if norm_abi.contains("x86_64") {
            if let Some(h) = pool.iter().copied().find(|a| {
                let low = a.name.to_ascii_lowercase();
                low.contains("x86_64") || low.contains("x64")
            }) {
                return Some(h);
            }
        }
        pool.iter()
            .copied()
            .find(|a| a.name.to_ascii_lowercase().contains("universal"))
            .or_else(|| pool.first().copied())
    }

    pub fn download_asset(url: &str, dest: &Path, max_bytes: u64, job: &Job) -> Result<(), String> {
        job.check_cancel()?;
        if !Self::is_trusted_url(url) {
            let host = Url::parse(url)
                .ok()
                .and_then(|u| u.host_str().map(|s| s.to_string()))
                .unwrap_or_default();
            return Err(format!("Hôte de téléchargement refusé : {}", host));
        }
        let resp = Self::http_agent()
            .get(url)
            .call()
            .map_err(|e| format!("Téléchargement échoué : {}", e))?;
        let final_url = resp.get_url().to_string();
        if !Self::is_trusted_url(&final_url) {
            return Err(format!("Redirection inattendue : {}", final_url));
        }
        let total = resp
            .header("Content-Length")
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(0);
        if let Some(p) = dest.parent() {
            let _ = fs::create_dir_all(p);
        }
        let mut src = resp.into_reader();
        let mut dst = File::create(dest).map_err(|e| format!("Création fichier impossible : {}", e))?;
        let mut buf = [0u8; 65_536];
        let mut got = 0u64;
        loop {
            job.check_cancel()?;
            let n = src
                .read(&mut buf)
                .map_err(|e| format!("Erreur lecture réseau : {}", e))?;
            if n == 0 {
                break;
            }
            dst.write_all(&buf[..n])
                .map_err(|e| format!("Erreur écriture fichier : {}", e))?;
            got += n as u64;
            if got > max_bytes {
                let _ = fs::remove_file(dest);
                return Err("Fichier trop volumineux.".to_string());
            }
            if total > 0 {
                job.progress((90.0 * got as f64 / total as f64).min(90.0));
            }
        }
        let name = dest.file_name().and_then(|s| s.to_str()).unwrap_or("fichier");
        job.log(format!("Téléchargé : {} ({}).", name, Fmt::size(got as i64)));
        Ok(())
    }

    pub fn install_android_from_github(
        adb: &Path,
        serial: &str,
        app: &AndroidRepoApp,
        abi: &str,
        job: &Job,
    ) -> Result<String, String> {
        job.status(format!("Recherche de la dernière version de {} sur GitHub", app.name));
        let rel = Self::fetch_latest_release(&app.repo, &job.token)?;
        let asset = Self::pick_apk_asset(&rel.assets, abi, &app.preferred_match).ok_or_else(|| {
            format!(
                "Aucun fichier .apk trouvé dans la dernière release de {}.",
                app.repo
            )
        })?;
        let tmp_apk = std::env::temp_dir().join(format!("optitech-{}-{}.apk", app.id, unique_suffix()));
        let res = (|| {
            job.status(format!("Téléchargement de {} ({})", asset.name, rel.tag));
            Self::download_asset(&asset.url, &tmp_apk, 200 << 20, job)?;
            Adb::install_apk(adb, serial, &tmp_apk, job)?;
            job.progress(100.0);
            Ok(rel.tag.clone())
        })();
        let _ = fs::remove_file(&tmp_apk);
        res
    }

    pub fn ensure_scrcpy(job: &Job) -> Result<PathBuf, String> {
        Self::ensure_portable_zip("Genymobile/scrcpy", "scrcpy", "scrcpy.exe", "win64", job)
    }

    pub fn launch_scrcpy(
        scrcpy_exe: &Path,
        serial: &str,
        turn_screen_off: bool,
        window_title: &str,
    ) -> Result<(), String> {
        let mut cmd = std::process::Command::new(scrcpy_exe);
        cmd.arg("-s").arg(serial);
        if turn_screen_off {
            cmd.arg("--turn-screen-off").arg("--stay-awake");
        }
        cmd.arg("--window-title").arg(window_title.replace('"', ""));
        if let Some(dir) = scrcpy_exe.parent() {
            cmd.current_dir(dir);
        }
        cmd.spawn()
            .map(|_| ())
            .map_err(|e| format!("Impossible de lancer scrcpy : {}", e))
    }

    fn is_primary_exe(path: &Path) -> bool {
        let n = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if !n.ends_with(".exe") {
            return false;
        }
        !n.contains("unins")
            && !n.contains("crash")
            && !n.contains("updater")
            && !n.contains("elevate")
            && !n.contains("createdump")
    }

    fn pick_exe_in_dir(dir: &Path, preferred_exe: &str) -> Option<PathBuf> {
        if !dir.is_dir() {
            return None;
        }
        if !preferred_exe.is_empty() {
            let exact = dir.join(preferred_exe);
            if exact.is_file() {
                return Some(exact);
            }
            if let Some(found) = find_file_recursive(dir, |p| {
                p.file_name()
                    .and_then(|s| s.to_str())
                    .map(|n| n.eq_ignore_ascii_case(preferred_exe))
                    .unwrap_or(false)
            }) {
                return Some(found);
            }
        }
        let mut all = Vec::new();
        collect_files_recursive(dir, &mut all);
        all.retain(|p| Self::is_primary_exe(p));
        all.sort_by_key(|p| p.to_string_lossy().len());
        all.into_iter().next()
    }

    pub fn find_portable_tool(folder_name: &str, exe_name: &str) -> Option<PathBuf> {
        let dir = Paths::data().join("tools").join(folder_name);
        Self::pick_exe_in_dir(&dir, exe_name)
    }

    pub fn asset_matches(name: &str, filter_spec: &str) -> bool {
        if filter_spec.is_empty() {
            return true;
        }
        let low = name.to_ascii_lowercase();
        for tok in filter_spec.split(';').map(|s| s.trim()).filter(|s| !s.is_empty()) {
            if let Some(neg) = tok.strip_prefix('!') {
                if low.contains(&neg.to_ascii_lowercase()) {
                    return false;
                }
            } else if !low.contains(&tok.to_ascii_lowercase()) {
                return false;
            }
        }
        true
    }

    pub fn ensure_portable_zip(
        owner_repo: &str,
        folder_name: &str,
        exe_name: &str,
        asset_filter: &str,
        job: &Job,
    ) -> Result<PathBuf, String> {
        if let Some(existing) = Self::find_portable_tool(folder_name, exe_name) {
            return Ok(existing);
        }
        job.status(format!("Recherche de la dernière version de {} sur GitHub", folder_name));
        let rel = Self::fetch_latest_release(owner_repo, &job.token)?;
        let asset = rel
            .assets
            .iter()
            .find(|a| {
                a.name.to_ascii_lowercase().ends_with(".zip")
                    && Self::asset_matches(&a.name, asset_filter)
            })
            .or_else(|| {
                rel.assets.iter().find(|a| {
                    let l = a.name.to_ascii_lowercase();
                    l.ends_with(".zip") && !l.contains("arm64")
                })
            })
            .ok_or_else(|| format!("Archive portable introuvable sur {}.", owner_repo))?;

        let tools_root = Paths::data().join("tools");
        let target_dir = tools_root.join(folder_name);
        let tmp_dir = tools_root.join(format!("{}-tmp-{}", folder_name, unique_suffix()));
        let zip_path = std::env::temp_dir().join(format!("optitech-{}-{}.zip", folder_name, unique_suffix()));
        let _ = fs::create_dir_all(&tools_root);

        let res = (|| {
            job.status(format!("Téléchargement de {} ({})", asset.name, rel.tag));
            Self::download_asset(&asset.url, &zip_path, 250 << 20, job)?;
            job.status(format!("Extraction de {}", folder_name));
            job.progress(94.0);
            extract_zip_safe(&zip_path, &tmp_dir)?;
            let hit = Self::pick_exe_in_dir(&tmp_dir, exe_name).ok_or_else(|| {
                format!("Aucun exécutable trouvé dans l'archive {}.", asset.name)
            })?;
            let src_dir = hit
                .parent()
                .ok_or_else(|| "Dossier d'extraction introuvable.".to_string())?;
            if target_dir.exists() {
                let _ = fs::remove_dir_all(&target_dir);
            }
            move_dir(src_dir, &target_dir)?;
            let final_exe = target_dir.join(hit.file_name().unwrap_or_default());
            Store::add_history(
                &format!("tool:{}", folder_name),
                &format!("Outil portable : {}", folder_name),
                &format!("Installé ({})", rel.tag),
            );
            job.progress(100.0);
            Ok(final_exe)
        })();
        let _ = fs::remove_file(&zip_path);
        let _ = fs::remove_dir_all(&tmp_dir);
        res
    }

    pub fn ensure_portable_exe(
        owner_repo: &str,
        folder_name: &str,
        exe_file_name: &str,
        asset_filter: &str,
        job: &Job,
    ) -> Result<PathBuf, String> {
        if let Some(existing) = Self::find_portable_tool(folder_name, exe_file_name) {
            return Ok(existing);
        }
        job.status(format!("Recherche de la dernière version de {} sur GitHub", folder_name));
        let rel = Self::fetch_latest_release(owner_repo, &job.token)?;
        let asset = rel
            .assets
            .iter()
            .find(|a| {
                let l = a.name.to_ascii_lowercase();
                l.ends_with(".exe")
                    && Self::asset_matches(&a.name, asset_filter)
                    && !l.contains("arm64")
            })
            .or_else(|| {
                rel.assets.iter().find(|a| {
                    let l = a.name.to_ascii_lowercase();
                    l.ends_with(".exe") && !l.contains("arm64")
                })
            })
            .ok_or_else(|| format!("Exécutable introuvable sur {}.", owner_repo))?;

        let target_dir = Paths::data().join("tools").join(folder_name);
        let _ = fs::create_dir_all(&target_dir);
        let dest = target_dir.join(exe_file_name);
        job.status(format!("Téléchargement de {} ({})", asset.name, rel.tag));
        Self::download_asset(&asset.url, &dest, 200 << 20, job)?;
        Store::add_history(
            &format!("tool:{}", folder_name),
            &format!("Outil : {}", folder_name),
            &format!("Téléchargé ({})", rel.tag),
        );
        job.progress(100.0);
        Ok(dest)
    }
}

pub fn extract_zip_safe(zip_path: &Path, dest_dir: &Path) -> Result<(), String> {
    let f = File::open(zip_path).map_err(|e| format!("Ouverture ZIP impossible : {}", e))?;
    let mut archive =
        zip::ZipArchive::new(f).map_err(|e| format!("Archive ZIP invalide : {}", e))?;
    fs::create_dir_all(dest_dir).map_err(|e| format!("Création dossier extraction : {}", e))?;
    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| format!("Lecture entrée ZIP : {}", e))?;
        let Some(rel) = entry.enclosed_name().map(|p| p.to_path_buf()) else {
            continue;
        };
        let out_path = dest_dir.join(rel);
        if entry.is_dir() {
            let _ = fs::create_dir_all(&out_path);
        } else {
            if let Some(p) = out_path.parent() {
                let _ = fs::create_dir_all(p);
            }
            let mut out_f =
                File::create(&out_path).map_err(|e| format!("Écriture {:?} : {}", out_path, e))?;
            std::io::copy(&mut entry, &mut out_f)
                .map_err(|e| format!("Copie {:?} : {}", out_path, e))?;
        }
    }
    Ok(())
}

pub fn move_dir(src: &Path, dst: &Path) -> Result<(), String> {
    if fs::rename(src, dst).is_ok() {
        return Ok(());
    }
    copy_dir_recursive(src, dst)?;
    let _ = fs::remove_dir_all(src);
    Ok(())
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), String> {
    fs::create_dir_all(dst).map_err(|e| format!("Création dossier {:?} : {}", dst, e))?;
    for e in fs::read_dir(src).map_err(|e| format!("Lecture {:?} : {}", src, e))? {
        let e = e.map_err(|e| e.to_string())?;
        let from = e.path();
        let to = dst.join(e.file_name());
        if from.is_dir() {
            copy_dir_recursive(&from, &to)?;
        } else {
            fs::copy(&from, &to).map_err(|e| format!("Copie {:?} : {}", from, e))?;
        }
    }
    Ok(())
}

fn find_file_recursive<F: Fn(&Path) -> bool>(dir: &Path, pred: F) -> Option<PathBuf> {
    let mut stack = vec![dir.to_path_buf()];
    while let Some(cur) = stack.pop() {
        let Ok(entries) = fs::read_dir(&cur) else {
            continue;
        };
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if pred(&p) {
                return Some(p);
            }
        }
    }
    None
}

fn collect_files_recursive(dir: &Path, acc: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() {
            collect_files_recursive(&p, acc);
        } else {
            acc.push(p);
        }
    }
}
