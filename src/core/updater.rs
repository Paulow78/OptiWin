use chrono::{DateTime, Utc};
use regex::Regex;
use serde::Serialize;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use url::Url;

use crate::core::common::{unique_suffix, CancelToken, Job, Os, Paths, Store, APP_VERSION};
use crate::core::github_tools::GitHubTools;
use crate::core::usb::{Hashing, WinDownload};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct SemVer {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
}

impl SemVer {
    pub fn text(self) -> String {
        if self.patch > 0 {
            format!("{}.{}.{}", self.major, self.minor, self.patch)
        } else {
            format!("{}.{}", self.major, self.minor)
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct UpdateInfo {
    pub version: SemVer,
    pub version_text: String,
    pub tag: String,
    pub name: String,
    pub notes: String,
    pub highlights: String,
    pub page_url: String,
    pub exe_url: String,
    pub sums_url: Option<String>,
    pub sha256: Option<String>,
    pub size: i64,
}

static TAG_RX: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^v?(\d{1,4})\.(\d{1,4})(?:\.(\d{1,5}))?$").unwrap());
static HASH_RX: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[0-9a-f]{64}$").unwrap());
static MD_STRIP_RX: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\*\*|`").unwrap());

pub struct Updater;

impl Updater {
    #[allow(dead_code)]
    pub const REPO: &'static str = "Paulow78/OptiWin";
    pub const EXE_NAME: &'static str = "OptiTech.exe";
    pub const RELEASES_PAGE: &'static str = "https://github.com/Paulow78/OptiWin/releases";
    const API: &'static str = "https://api.github.com/repos/Paulow78/OptiWin/releases/latest";
    const MAX_EXE_BYTES: i64 = 64 << 20;

    pub fn current() -> SemVer {
        Self::parse_tag(APP_VERSION).unwrap_or(SemVer {
            major: 26,
            minor: 12,
            patch: 2,
        })
    }

    pub fn parse_tag(tag: &str) -> Option<SemVer> {
        let caps = TAG_RX.captures(tag.trim())?;
        let major = caps[1].parse().ok()?;
        let minor = caps[2].parse().ok()?;
        let patch = caps.get(3).and_then(|m| m.as_str().parse().ok()).unwrap_or(0);
        Some(SemVer {
            major,
            minor,
            patch,
        })
    }

    pub fn is_newer(candidate: SemVer, current: SemVer) -> bool {
        candidate > current
    }

    /// Seuls les serveurs de GitHub, et seulement en HTTPS.
    pub fn is_trusted_url(url_str: &str) -> bool {
        let Ok(u) = Url::parse(url_str) else {
            return false;
        };
        if u.scheme() != "https" {
            return false;
        }
        let Some(h) = u.host_str().map(|s| s.to_ascii_lowercase()) else {
            return false;
        };
        h == "github.com" || h == "api.github.com" || h.ends_with(".githubusercontent.com")
    }

    pub fn clean_hash(h: &str) -> Option<String> {
        let low = h.trim().to_ascii_lowercase();
        if HASH_RX.is_match(&low) {
            Some(low)
        } else {
            None
        }
    }

    pub fn parse_sums(text: &str, file: &str) -> Option<String> {
        for raw in text.lines() {
            let parts: Vec<&str> = raw.split_whitespace().collect();
            if parts.len() < 2 {
                continue;
            }
            let fname = parts[parts.len() - 1].trim_start_matches('*');
            if fname.eq_ignore_ascii_case(file) {
                return Self::clean_hash(parts[0]);
            }
        }
        None
    }

    pub fn highlights(notes: &str, max: usize) -> String {
        let mut lines = Vec::new();
        for raw in notes.lines() {
            let l = raw.trim();
            let Some(rest) = l.strip_prefix("- ") else {
                continue;
            };
            let mut clean = MD_STRIP_RX.replace_all(rest, "").trim().to_string();
            if clean.chars().count() > 150 {
                clean = format!("{}…", clean.chars().take(147).collect::<String>().trim_end());
            }
            lines.push(format!("•  {}", clean));
            if lines.len() >= max {
                break;
            }
        }
        lines.join("\n")
    }

    pub fn parse_release(json: &str) -> Option<UpdateInfo> {
        let v = serde_json::from_str::<serde_json::Value>(json).ok()?;
        if v.get("draft").and_then(|x| x.as_bool()).unwrap_or(false)
            || v.get("prerelease")
                .and_then(|x| x.as_bool())
                .unwrap_or(false)
        {
            return None;
        }
        let tag = v.get("tag_name").and_then(|x| x.as_str()).unwrap_or("");
        let version = Self::parse_tag(tag)?;
        let name = v
            .get("name")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string();
        let notes = v
            .get("body")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string();
        let raw_page = v.get("html_url").and_then(|x| x.as_str()).unwrap_or("");
        let page_url = if Self::is_trusted_url(raw_page) {
            raw_page.to_string()
        } else {
            Self::RELEASES_PAGE.to_string()
        };

        let mut exe_url = None;
        let mut sums_url = None;
        let mut sha256 = None;
        let mut size = 0i64;

        if let Some(assets) = v.get("assets").and_then(|x| x.as_array()) {
            for a in assets {
                let aname = a.get("name").and_then(|x| x.as_str()).unwrap_or("");
                let aurl = a
                    .get("browser_download_url")
                    .and_then(|x| x.as_str())
                    .unwrap_or("");
                if !Self::is_trusted_url(aurl) {
                    continue;
                }
                if aname.eq_ignore_ascii_case(Self::EXE_NAME) {
                    exe_url = Some(aurl.to_string());
                    size = a.get("size").and_then(|x| x.as_i64()).unwrap_or(0);
                    if let Some(dg) = a.get("digest").and_then(|x| x.as_str()) {
                        if let Some(hex_part) = dg.strip_prefix("sha256:") {
                            sha256 = Self::clean_hash(hex_part);
                        }
                    }
                } else if aname.eq_ignore_ascii_case("SHA256SUMS.txt") {
                    sums_url = Some(aurl.to_string());
                }
            }
        }
        let exe_url = exe_url?;
        Some(UpdateInfo {
            version_text: version.text(),
            highlights: Self::highlights(&notes, 5),
            version,
            tag: tag.to_string(),
            name,
            notes,
            page_url,
            exe_url,
            sums_url,
            sha256,
            size,
        })
    }

    fn get_text(url: &str, max_bytes: usize, token: &CancelToken) -> Result<String, String> {
        token.check()?;
        if !Self::is_trusted_url(url) {
            return Err("Adresse refusée.".to_string());
        }
        let resp = GitHubTools::http_agent()
            .get(url)
            .set("Accept", "application/vnd.github+json, text/plain")
            .call()
            .map_err(|e| format!("Requête mise à jour échouée : {}", e))?;
        let final_url = resp.get_url().to_string();
        if !Self::is_trusted_url(&final_url) {
            return Err(format!("Serveur inattendu : {}", final_url));
        }
        let mut buf = Vec::new();
        resp.into_reader()
            .take((max_bytes + 1) as u64)
            .read_to_end(&mut buf)
            .map_err(|e| e.to_string())?;
        if buf.len() > max_bytes {
            return Err("Réponse trop volumineuse.".to_string());
        }
        String::from_utf8(buf).map_err(|e| e.to_string())
    }

    pub fn check(token: &CancelToken) -> Result<Option<UpdateInfo>, String> {
        Store::set_setting("update.lastCheck", Some(&Utc::now().to_rfc3339()));
        let json = Self::get_text(Self::API, 4 << 20, token)?;
        let Some(info) = Self::parse_release(&json) else {
            return Ok(None);
        };
        if Self::is_newer(info.version, Self::current()) {
            Ok(Some(info))
        } else {
            Ok(None)
        }
    }

    pub fn auto_enabled() -> bool {
        Store::setting("update.auto").as_deref() != Some("0")
    }

    pub fn set_auto_enabled(v: bool) {
        Store::set_setting("update.auto", if v { None } else { Some("0") });
    }

    pub fn due() -> bool {
        let Some(last) = Store::setting("update.lastCheck") else {
            return true;
        };
        let Ok(dt) = DateTime::parse_from_rfc3339(&last) else {
            return true;
        };
        (Utc::now() - dt.with_timezone(&Utc)).num_hours() >= 20
    }

    pub fn download(u: &UpdateInfo, job: &Job) -> Result<PathBuf, String> {
        let mut expected = u.sha256.clone();
        if let Some(sums_url) = &u.sums_url {
            job.status("Lecture de l'empreinte publiée");
            let txt = Self::get_text(sums_url, 1 << 16, &job.token)?;
            if let Some(from_sums) = Self::parse_sums(&txt, Self::EXE_NAME) {
                if let Some(exp) = &expected {
                    if exp != &from_sums {
                        return Err("Les deux empreintes publiées pour cette version ne concordent pas : mise à jour refusée.".to_string());
                    }
                }
                expected = Some(from_sums);
            }
        }
        let expected = expected.ok_or_else(|| {
            "Cette version n'a pas d'empreinte SHA-256 publiée : mise à jour refusée.".to_string()
        })?;
        if u.size > Self::MAX_EXE_BYTES {
            return Err("Fichier anormalement volumineux : mise à jour refusée.".to_string());
        }
        let dest = std::env::temp_dir().join(format!(
            "OptiTech-{}-{}.exe",
            u.version.text(),
            unique_suffix()
        ));
        job.status(format!("Téléchargement d'OptiTech {}", u.version.text()));
        job.progress(0.0);
        WinDownload::download_with_trust(&u.exe_url, &dest, u.size, "", job, Self::is_trusted_url)?;
        job.status("Contrôle de l'empreinte");
        if let Err(e) = Self::verify(&dest, &expected) {
            let _ = fs::remove_file(&dest);
            return Err(e);
        }
        job.log("Empreinte SHA-256 conforme à celle de la release.");
        Ok(dest)
    }

    pub fn verify(path: &Path, expected_sha256: &str) -> Result<(), String> {
        let actual = Hashing::sha256(path, None)?.to_ascii_lowercase();
        let expected = Self::clean_hash(expected_sha256)
            .ok_or_else(|| "Empreinte attendue invalide.".to_string())?;
        if actual != expected {
            return Err("L'empreinte du fichier téléchargé ne correspond pas à celle de la release : mise à jour refusée.".to_string());
        }
        let meta = fs::metadata(path).map_err(|e| e.to_string())?;
        let mut f = File::open(path).map_err(|e| e.to_string())?;
        let mut magic = [0u8; 2];
        f.read_exact(&mut magic).map_err(|e| e.to_string())?;
        if meta.len() < 1024 || magic != [b'M', b'Z'] {
            return Err("Le fichier téléchargé n'est pas un exécutable Windows.".to_string());
        }
        Ok(())
    }

    pub fn swap(current: &Path, fresh: &Path) -> Result<(), String> {
        let old = PathBuf::from(format!("{}.old", current.display()));
        if old.exists() {
            let _ = fs::remove_file(&old);
        }
        fs::rename(current, &old).map_err(|e| format!("Déplacement ancien exe impossible : {}", e))?;
        let move_new = fs::rename(fresh, current).or_else(|_| {
            fs::copy(fresh, current)?;
            let _ = fs::remove_file(fresh);
            Ok::<(), std::io::Error>(())
        });
        if let Err(e) = move_new {
            let _ = fs::rename(&old, current);
            return Err(format!("Installation nouvel exe impossible : {}", e));
        }
        Ok(())
    }

    pub fn install_and_restart(fresh: &Path) -> Result<(), String> {
        let current = Paths::exe();
        Self::swap(&current, fresh)?;
        Store::add_history(
            "update",
            "Mise à jour d'OptiTech",
            &format!("Depuis la version {}", Self::current().text()),
        );
        let flag = if Os::is_admin() { "--elevated" } else { "--limited" };
        let _ = std::process::Command::new(&current)
            .args([flag, "--after-update"])
            .spawn();
        Ok(())
    }

    pub fn cleanup_old() {
        let old = PathBuf::from(format!("{}.old", Paths::exe().display()));
        if old.exists() {
            let _ = fs::remove_file(&old);
        }
    }
}
