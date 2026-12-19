use regex::Regex;
use serde::Serialize;
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;
use url::Url;

use crate::core::common::{unique_suffix, CancelToken, Fmt, Job, Paths, Proc, Store};
use crate::core::github_tools::{extract_zip_safe, move_dir, GitHubTools};
use crate::core::metrics::NetworkSnapshot;
use crate::core::tv_optimizer::TvOptimizer;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
use crate::core::common::CREATE_NO_WINDOW;

#[derive(Clone, Debug, Serialize)]
pub struct TvDevice {
    pub serial: String,
    pub state: String,
    pub ready: bool,
}

const PACKAGE_ID: &str = "Google.PlatformTools";
const GOOGLE_ZIP_URL: &str =
    "https://dl.google.com/android/repository/platform-tools-latest-windows.zip";
const ANIM_KEYS: [&str; 3] = [
    "window_animation_scale",
    "transition_animation_scale",
    "animator_duration_scale",
];
const ALLOWED_SCALES: [&str; 4] = ["0", "0.25", "0.5", "1"];
const ALLOWED_KEYS: [i32; 12] = [3, 4, 19, 20, 21, 22, 23, 24, 25, 26, 85, 164];

static HOST_RX: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[A-Za-z0-9][A-Za-z0-9.\-]{0,252}(:\d{1,5})?$").unwrap());
static DNS_HOST_RX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^[A-Za-z0-9]([A-Za-z0-9\-]{0,61}[A-Za-z0-9])?(\.[A-Za-z0-9]([A-Za-z0-9\-]{0,61}[A-Za-z0-9])?)+$").unwrap()
});
static PKG_RX: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[A-Za-z][A-Za-z0-9_]*(\.[A-Za-z0-9_]+)+$").unwrap());
static PAIR_CODE_RX: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\d{6}$").unwrap());
static NUM_RX: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\d+(\.\d+)?$").unwrap());
static SRC_IP_RX: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\bsrc\s+(\d{1,3}(?:\.\d{1,3}){3})\b").unwrap());
static INET_IP_RX: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\binet\s+(\d{1,3}(?:\.\d{1,3}){3})/").unwrap());

static SERVER_STARTED: AtomicBool = AtomicBool::new(false);

pub struct Adb;

impl Adb {
    pub fn is_valid_host(h: &str) -> bool {
        HOST_RX.is_match(h)
    }
    pub fn is_valid_package(p: &str) -> bool {
        p.len() <= 200 && PKG_RX.is_match(p)
    }
    pub fn is_valid_pair_code(c: &str) -> bool {
        PAIR_CODE_RX.is_match(c)
    }
    pub fn is_valid_dns_host(h: &str) -> bool {
        h.len() <= 253 && DNS_HOST_RX.is_match(h)
    }
    pub fn is_valid_anim_scale(s: &str) -> bool {
        ALLOWED_SCALES.contains(&s)
    }
    pub fn is_valid_remote_key(key: i32) -> bool {
        ALLOWED_KEYS.contains(&key)
    }
    pub fn with_port(h: &str) -> String {
        if h.contains(':') {
            h.to_string()
        } else {
            format!("{}:5555", h)
        }
    }

    pub fn is_trusted_google_url(url_str: &str) -> bool {
        let Ok(u) = Url::parse(url_str) else {
            return false;
        };
        if u.scheme() != "https" {
            return false;
        }
        let Some(h) = u.host_str().map(|s| s.to_ascii_lowercase()) else {
            return false;
        };
        h == "dl.google.com"
            || h.ends_with(".google.com")
            || h.ends_with(".googleusercontent.com")
            || h.ends_with(".gvt1.com")
    }

    pub fn find() -> Option<PathBuf> {
        let local = Paths::local_app_data();
        let mut candidates = vec![
            Paths::data().join("platform-tools").join("adb.exe"),
            local.join("Android").join("Sdk").join("platform-tools").join("adb.exe"),
            Paths::exe()
                .parent()
                .map(|p| p.join("platform-tools").join("adb.exe"))
                .unwrap_or_default(),
            local.join("Microsoft").join("WinGet").join("Links").join("adb.exe"),
        ];
        if let Ok(home) = std::env::var("ANDROID_HOME") {
            if !home.is_empty() {
                candidates.push(PathBuf::from(home).join("platform-tools").join("adb.exe"));
            }
        }
        if let Ok(path_var) = std::env::var("PATH") {
            let sep = if cfg!(windows) { ';' } else { ':' };
            for dir in path_var.split(sep) {
                let d = dir.trim().trim_matches('"');
                if !d.is_empty() {
                    candidates.push(PathBuf::from(d).join("adb.exe"));
                    #[cfg(not(windows))]
                    candidates.push(PathBuf::from(d).join("adb"));
                }
            }
        }
        let pf = std::env::var("ProgramFiles").unwrap_or_else(|_| r"C:\Program Files".to_string());
        for root in [
            local.join("Microsoft").join("WinGet").join("Packages"),
            PathBuf::from(pf).join("WinGet").join("Packages"),
        ] {
            if let Ok(entries) = fs::read_dir(&root) {
                for e in entries.flatten() {
                    let name = e.file_name().to_string_lossy().into_owned();
                    if name.starts_with(PACKAGE_ID) {
                        let p = e.path().join("platform-tools").join("adb.exe");
                        candidates.push(p);
                    }
                }
            }
        }
        candidates.into_iter().find(|p| p.is_file())
    }

    fn download_official(job: &Job) -> Result<PathBuf, String> {
        let target_dir = Paths::data().join("platform-tools");
        let temp_dir = Paths::data().join(format!("platform-tools-tmp-{}", unique_suffix()));
        let zip_path = Paths::data().join(format!("platform-tools-{}.zip", unique_suffix()));
        let _ = fs::create_dir_all(Paths::data());

        let res = (|| {
            job.status("Téléchargement des outils Android depuis Google (dl.google.com)");
            job.log(format!("Source officielle : {}", GOOGLE_ZIP_URL));
            let resp = GitHubTools::http_agent()
                .get(GOOGLE_ZIP_URL)
                .call()
                .map_err(|e| format!("Téléchargement Google échoué : {}", e))?;
            let final_url = resp.get_url().to_string();
            if !Self::is_trusted_google_url(&final_url) {
                return Err(format!("Redirection inattendue : {}", final_url));
            }
            let total = resp
                .header("Content-Length")
                .and_then(|s| s.parse::<u64>().ok())
                .unwrap_or(0);
            let mut src = resp.into_reader();
            let mut dst = File::create(&zip_path)
                .map_err(|e| format!("Création archive impossible : {}", e))?;
            let mut buf = [0u8; 65_536];
            let mut got = 0u64;
            loop {
                job.check_cancel()?;
                let n = src.read(&mut buf).map_err(|e| e.to_string())?;
                if n == 0 {
                    break;
                }
                dst.write_all(&buf[..n]).map_err(|e| e.to_string())?;
                got += n as u64;
                if got > (64 << 20) {
                    return Err("Archive Google trop volumineuse.".to_string());
                }
                if total > 0 {
                    job.progress((85.0 * got as f64 / total as f64).min(85.0));
                }
            }
            job.log(format!("Archive téléchargée ({}).", Fmt::size(got as i64)));

            job.status("Extraction de platform-tools");
            job.progress(90.0);
            extract_zip_safe(&zip_path, &temp_dir)?;
            let mut extracted = temp_dir.join("platform-tools");
            if !extracted.join("adb.exe").is_file() {
                return Err("adb.exe introuvable dans l'archive officielle.".to_string());
            }
            if target_dir.exists() {
                let _ = fs::remove_dir_all(&target_dir);
            }
            move_dir(&extracted, &target_dir)?;
            extracted = target_dir.join("adb.exe");
            if !extracted.is_file() {
                return Err("Extraction d'adb.exe incomplète.".to_string());
            }
            job.log(format!("Outils Android installés dans {}", target_dir.display()));
            Store::add_history(
                &format!("soft:{}", PACKAGE_ID),
                "Outils Android (Google Platform-Tools)",
                "Installé depuis dl.google.com",
            );
            job.progress(100.0);
            Ok(extracted)
        })();
        let _ = fs::remove_file(&zip_path);
        let _ = fs::remove_dir_all(&temp_dir);
        res
    }

    pub fn ensure(job: &Job) -> Result<PathBuf, String> {
        let exe = match Self::find() {
            Some(p) => p,
            None => Self::download_official(job)?,
        };
        Self::start_server(&exe);
        Ok(exe)
    }

    pub fn start_server(exe: &Path) {
        if SERVER_STARTED.load(Ordering::Relaxed) {
            return;
        }
        let mut cmd = Command::new(exe);
        cmd.arg("start-server")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        if let Some(d) = exe.parent() {
            cmd.current_dir(d);
        }
        #[cfg(windows)]
        cmd.creation_flags(CREATE_NO_WINDOW);
        let _ = cmd.status();
        SERVER_STARTED.store(true, Ordering::Relaxed);
    }

    pub fn stop_server() {
        if !SERVER_STARTED.swap(false, Ordering::Relaxed) {
            return;
        }
        if let Some(exe) = Self::find() {
            let mut cmd = Command::new(&exe);
            cmd.arg("kill-server")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            #[cfg(windows)]
            cmd.creation_flags(CREATE_NO_WINDOW);
            let _ = cmd.spawn();
        }
    }

    pub fn out(exe: &Path, raw_args: &str, token: &CancelToken) -> String {
        let sb = Mutex::new(String::new());
        let _ = Proc::run_raw(
            &exe.to_string_lossy(),
            raw_args,
            |l| {
                if let Ok(mut g) = sb.lock() {
                    g.push_str(l);
                    g.push('\n');
                }
            },
            token,
            exe.parent(),
        );
        sb.into_inner().unwrap_or_default()
    }

    pub fn shell(exe: &Path, serial: &str, command: &str, token: &CancelToken) -> String {
        Self::out(exe, &format!("-s {} shell {}", serial, command), token)
    }

    pub fn pair(exe: &Path, host_port: &str, code: &str, job: &Job) -> Result<String, String> {
        let h = host_port.trim();
        let c = code.trim();
        if !Self::is_valid_host(h) || !h.contains(':') {
            return Err("Adresse d'appairage invalide : indiquez IP:port (ex. 192.168.1.25:37421).".to_string());
        }
        if !Self::is_valid_pair_code(c) {
            return Err("Code d'appairage invalide : 6 chiffres attendus.".to_string());
        }
        job.status(format!("Appairage avec {}", h));
        let o = Self::out(exe, &format!("pair {} {}", h, c), &job.token)
            .trim()
            .to_string();
        job.log(&o);
        if !o.to_ascii_lowercase().contains("successfully paired") {
            return Err(format!(
                "Appairage refusé : {}",
                if o.is_empty() {
                    "vérifiez l'adresse IP, le port et le code à 6 chiffres."
                } else {
                    &o
                }
            ));
        }
        Ok(o)
    }

    pub fn parse_wifi_ip(text: &str) -> Option<String> {
        let cap = SRC_IP_RX
            .captures(text)
            .or_else(|| INET_IP_RX.captures(text))?;
        let ip_str = cap.get(1)?.as_str();
        let ip: Ipv4Addr = ip_str.parse().ok()?;
        if ip.is_loopback() {
            return None;
        }
        Some(ip.to_string())
    }

    pub fn enable_tcpip(exe: &Path, serial: &str, job: &Job) -> Result<String, String> {
        job.status("Lecture de l'adresse Wi-Fi de l'appareil");
        let ip = Self::parse_wifi_ip(&Self::shell(exe, serial, "ip route", &job.token))
            .or_else(|| {
                Self::parse_wifi_ip(&Self::shell(
                    exe,
                    serial,
                    "ip -f inet addr show wlan0",
                    &job.token,
                ))
            })
            .ok_or_else(|| {
                "Impossible de lire l'adresse Wi-Fi de l'appareil. Vérifiez qu'il est connecté au même réseau Wi-Fi que ce PC.".to_string()
            })?;
        job.status("Activation du débogage réseau (port 5555)");
        let res = Self::out(exe, &format!("-s {} tcpip 5555", serial), &job.token)
            .trim()
            .to_string();
        job.log(res);
        if !job.token.sleep_ms(1500) {
            return Err("Opération annulée.".to_string());
        }
        let target = format!("{}:5555", ip);
        job.status(format!("Connexion Wi-Fi à {}", target));
        let conn = Self::out(exe, &format!("connect {}", target), &job.token)
            .trim()
            .to_string();
        job.log(&conn);
        if !conn.to_ascii_lowercase().contains("connected to") {
            return Err(format!(
                "Mode Wi-Fi activé sur {}, mais la connexion directe a échoué : {}",
                ip, conn
            ));
        }
        Ok(target)
    }

    pub fn install_apk(exe: &Path, serial: &str, apk_path: &Path, job: &Job) -> Result<(), String> {
        let valid_ext = apk_path
            .extension()
            .and_then(|s| s.to_str())
            .map(|e| e.eq_ignore_ascii_case("apk"))
            .unwrap_or(false);
        if !apk_path.is_file() || !valid_ext {
            return Err("Sélectionnez un fichier .apk valide.".to_string());
        }
        let name = apk_path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("app.apk");
        job.status(format!("Installation de {}", name));
        let sb = Mutex::new(String::new());
        let code = Proc::run_raw(
            &exe.to_string_lossy(),
            &format!("-s {} install -r \"{}\"", serial, apk_path.display()),
            |l| {
                if let Ok(mut g) = sb.lock() {
                    g.push_str(l);
                    g.push('\n');
                }
                job.log(l);
            },
            &job.token,
            exe.parent(),
        )?;
        let text = sb.into_inner().unwrap_or_default();
        if code != 0 || !text.to_ascii_lowercase().contains("success") {
            return Err(format!(
                "L'appareil a refusé l'installation : {}",
                text.trim()
            ));
        }
        Ok(())
    }

    pub fn capture_screenshot(
        exe: &Path,
        serial: &str,
        out_png: &Path,
        token: &CancelToken,
    ) -> Result<(), String> {
        token.check()?;
        let mut cmd = Command::new(exe);
        cmd.args(["-s", serial, "exec-out", "screencap", "-p"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        if let Some(d) = exe.parent() {
            cmd.current_dir(d);
        }
        #[cfg(windows)]
        cmd.creation_flags(CREATE_NO_WINDOW);
        let mut child = cmd
            .spawn()
            .map_err(|e| format!("Capture impossible : {}", e))?;
        let mut out_f = File::create(out_png).map_err(|e| e.to_string())?;
        if let Some(mut stdout) = child.stdout.take() {
            let _ = std::io::copy(&mut stdout, &mut out_f);
        }
        let _ = child.wait();
        let len = fs::metadata(out_png).map(|m| m.len()).unwrap_or(0);
        if len < 128 {
            let _ = fs::remove_file(out_png);
            return Err("Capture impossible : l'écran est peut-être protégé (contenu DRM) ou en veille.".to_string());
        }
        Ok(())
    }

    pub fn send_key(exe: &Path, serial: &str, key_code: i32, token: &CancelToken) -> Result<(), String> {
        if !Self::is_valid_remote_key(key_code) {
            return Err("Touche non autorisée.".to_string());
        }
        Self::shell(exe, serial, &format!("input keyevent {}", key_code), token);
        Ok(())
    }

    pub fn get_global_setting(exe: &Path, serial: &str, key: &str, token: &CancelToken) -> String {
        Self::shell(exe, serial, &format!("settings get global {}", key), token)
            .trim()
            .to_string()
    }

    pub fn get_anim_scale(exe: &Path, serial: &str, token: &CancelToken) -> String {
        let v = Self::get_global_setting(exe, serial, "window_animation_scale", token);
        if v.is_empty() || v == "null" {
            return "1".to_string();
        }
        let Ok(d) = v.parse::<f64>() else {
            return "1".to_string();
        };
        if d <= 0.01 {
            "0"
        } else if d <= 0.35 {
            "0.25"
        } else if d <= 0.75 {
            "0.5"
        } else {
            "1"
        }
        .to_string()
    }

    pub fn set_anim_scale(
        exe: &Path,
        serial: &str,
        store_key: &str,
        device_label: &str,
        scale: &str,
        job: &Job,
    ) -> Result<(), String> {
        if scale == "restore" || scale == "1" {
            let saved = Store::setting(store_key).unwrap_or_default();
            let parts: Vec<&str> = saved.split(',').collect();
            for (i, k) in ANIM_KEYS.iter().enumerate() {
                let v = parts.get(i).copied().unwrap_or("1");
                if NUM_RX.is_match(v) {
                    Self::shell(
                        exe,
                        serial,
                        &format!("settings put global {} {}", k, v),
                        &job.token,
                    );
                } else {
                    Self::shell(exe, serial, &format!("settings delete global {}", k), &job.token);
                }
            }
            Store::set_setting(store_key, None);
            Store::add_history(store_key, device_label, "Animations d'origine rétablies");
            return Ok(());
        }
        if !Self::is_valid_anim_scale(scale) {
            return Err("Échelle d'animation invalide.".to_string());
        }
        if Store::setting(store_key).is_none() {
            let cur: Vec<String> = ANIM_KEYS
                .iter()
                .map(|k| {
                    let v = Self::get_global_setting(exe, serial, k, &job.token);
                    if NUM_RX.is_match(&v) {
                        v
                    } else {
                        "null".to_string()
                    }
                })
                .collect();
            Store::set_setting(store_key, Some(&cur.join(",")));
        }
        for k in ANIM_KEYS {
            Self::shell(
                exe,
                serial,
                &format!("settings put global {} {}", k, scale),
                &job.token,
            );
        }
        Store::add_history(
            store_key,
            device_label,
            &format!("Animations réglées à {}x", scale),
        );
        Ok(())
    }

    pub fn get_private_dns(exe: &Path, serial: &str, token: &CancelToken) -> String {
        let mode = Self::get_global_setting(exe, serial, "private_dns_mode", token);
        if mode.eq_ignore_ascii_case("hostname") {
            let host = Self::get_global_setting(exe, serial, "private_dns_specifier", token);
            if !host.is_empty() && host != "null" {
                return host;
            }
            return "opportunistic".to_string();
        }
        if mode.eq_ignore_ascii_case("off") {
            return "off".to_string();
        }
        "opportunistic".to_string()
    }

    pub fn set_private_dns(
        exe: &Path,
        serial: &str,
        store_key: &str,
        device_label: &str,
        mode: &str,
        host: &str,
        job: &Job,
    ) -> Result<(), String> {
        if Store::setting(store_key).is_none() {
            let cm = Self::get_global_setting(exe, serial, "private_dns_mode", &job.token);
            let ch = Self::get_global_setting(exe, serial, "private_dns_specifier", &job.token);
            let m = if cm == "null" { "" } else { cm.as_str() };
            let h = if ch == "null" { "" } else { ch.as_str() };
            Store::set_setting(store_key, Some(&format!("{}|{}", m, h)));
        }
        if mode == "hostname" {
            if !Self::is_valid_dns_host(host) {
                return Err("Nom d'hôte DNS privé invalide.".to_string());
            }
            Self::shell(exe, serial, "settings put global private_dns_mode hostname", &job.token);
            Self::shell(
                exe,
                serial,
                &format!("settings put global private_dns_specifier {}", host),
                &job.token,
            );
            Store::add_history(store_key, device_label, &format!("DNS privé : {}", host));
        } else if mode == "off" {
            Self::shell(exe, serial, "settings put global private_dns_mode off", &job.token);
            Store::add_history(store_key, device_label, "DNS privé désactivé");
        } else {
            Self::shell(
                exe,
                serial,
                "settings put global private_dns_mode opportunistic",
                &job.token,
            );
            Self::shell(
                exe,
                serial,
                "settings delete global private_dns_specifier",
                &job.token,
            );
            Store::add_history(store_key, device_label, "DNS privé : automatique");
        }
        Ok(())
    }

    pub fn optimize_apps(exe: &Path, serial: &str, job: &Job) -> String {
        job.status("Compilation optimisée des applications (ART / DEX)…");
        job.log("Exécution de la tâche officielle Android « cmd package bg-dexopt-job » (peut prendre 1 à 5 minutes)...");
        let o = Self::shell(exe, serial, "cmd package bg-dexopt-job", &job.token)
            .trim()
            .to_string();
        if !o.is_empty() {
            job.log(&o);
        }
        o
    }

    pub fn list_third_party_apps(exe: &Path, serial: &str, token: &CancelToken) -> Vec<String> {
        let mut list = TvOptimizer::parse_packages(&Self::shell(
            exe,
            serial,
            "pm list packages -3 -e",
            token,
        ));
        list.sort_by_key(|x| x.to_ascii_lowercase());
        list
    }

    pub fn force_stop(exe: &Path, serial: &str, pkg: &str, token: &CancelToken) -> Result<(), String> {
        if !Self::is_valid_package(pkg) {
            return Err("Paquet invalide.".to_string());
        }
        Self::shell(exe, serial, &format!("am force-stop {}", pkg), token);
        Ok(())
    }

    pub fn get_cached_app_freezer(exe: &Path, serial: &str, token: &CancelToken) -> String {
        let v = Self::get_global_setting(exe, serial, "cached_apps_freezer", token);
        if v.eq_ignore_ascii_case("enabled") {
            "enabled".to_string()
        } else if v.eq_ignore_ascii_case("disabled") {
            "disabled".to_string()
        } else {
            "default".to_string()
        }
    }

    pub fn set_cached_app_freezer(
        exe: &Path,
        serial: &str,
        store_key: &str,
        device_label: &str,
        enable: bool,
        job: &Job,
    ) {
        let val = if enable { "enabled" } else { "default" };
        Self::shell(
            exe,
            serial,
            &format!("settings put global cached_apps_freezer {}", val),
            &job.token,
        );
        Store::add_history(
            store_key,
            device_label,
            if enable {
                "Gel des apps en cache activé"
            } else {
                "Gel des apps en cache rétabli (défaut)"
            },
        );
    }

    pub fn parse_devices(text: &str) -> Vec<TvDevice> {
        let mut res = Vec::new();
        for raw in text.lines() {
            let parts: Vec<&str> = raw.split_whitespace().collect();
            if parts.len() < 2 || parts[0] == "List" || parts[0].starts_with('*') {
                continue;
            }
            if !matches!(parts[1], "device" | "unauthorized" | "offline" | "authorizing") {
                continue;
            }
            res.push(TvDevice {
                serial: parts[0].to_string(),
                state: parts[1].to_string(),
                ready: parts[1] == "device",
            });
        }
        res
    }

    pub fn devices(exe: &Path, token: &CancelToken) -> Vec<TvDevice> {
        Self::parse_devices(&Self::out(exe, "devices", token))
    }

    pub fn scan_targets() -> Vec<Ipv4Addr> {
        let mut res = Vec::new();
        let mut seen = HashSet::new();
        for nic in NetworkSnapshot::read() {
            let Ok(ip) = nic.ip.parse::<Ipv4Addr>() else {
                continue;
            };
            let o = ip.octets();
            if ip.is_loopback() || (o[0] == 169 && o[1] == 254) {
                continue;
            }
            for i in 1..255u8 {
                if i == o[3] {
                    continue;
                }
                let cand = Ipv4Addr::new(o[0], o[1], o[2], i);
                if seen.insert(cand) {
                    res.push(cand);
                }
            }
        }
        res
    }

    pub fn scan(job: &Job) -> Result<Vec<String>, String> {
        let targets = Self::scan_targets();
        let total = targets.len().max(1);
        let queue = Arc::new(Mutex::new(targets));
        let found = Arc::new(Mutex::new(Vec::<String>::new()));
        let done = Arc::new(AtomicUsize::new(0));

        let mut handles = Vec::new();
        for _ in 0..48 {
            let q = queue.clone();
            let f = found.clone();
            let d = done.clone();
            let j = job.clone();
            handles.push(std::thread::spawn(move || loop {
                if j.token.is_cancelled() {
                    break;
                }
                let next = q.lock().ok().and_then(|mut v| v.pop());
                let Some(ip) = next else {
                    break;
                };
                let addr = SocketAddr::new(IpAddr::V4(ip), 5555);
                if TcpStream::connect_timeout(&addr, Duration::from_millis(350)).is_ok() {
                    if let Ok(mut g) = f.lock() {
                        g.push(ip.to_string());
                    }
                }
                let cur = d.fetch_add(1, Ordering::Relaxed) + 1;
                j.progress(100.0 * cur as f64 / total as f64);
            }));
        }
        for h in handles {
            let _ = h.join();
        }
        job.check_cancel()?;
        let mut out = found.lock().map(|g| g.clone()).unwrap_or_default();
        out.sort_by_key(|s| {
            s.rsplit('.')
                .next()
                .and_then(|x| x.parse::<u32>().ok())
                .unwrap_or(0)
        });
        Ok(out)
    }
}
