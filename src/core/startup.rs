use chrono::Utc;
use regex::Regex;
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use crate::core::common::{Native, Os, Paths, Store};
#[cfg(windows)]
use crate::core::common::Ps;
use crate::core::reg::{Hive, Reg, RegValue};

const RUN: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Run";
const RUN32: &str = r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Run";
const APPROVED: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\";

static USELESS_RX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)onedrive|teams|spotify|discord|steam|epic|adobe|acrobat|creative cloud|skype|itunes|ccleaner|dropbox|autolaunch|updater|update|zoom|battle\.net|origin|ubisoft|riot|cortana|phone ?link").unwrap()
});

#[derive(Clone, Debug, Serialize)]
pub struct StartupItem {
    pub id: String,
    pub name: String,
    pub command: String,
    pub source: String,
    pub publisher: String,
    pub meta: String,
    pub often_useless: bool,
    pub needs_admin: bool,
    pub can_toggle: bool,
    pub is_on: bool,
    pub exe_path: Option<String>,
    pub can_reveal: bool,
    pub approved_hive: String,
    pub approved_key: String,
    pub approved_name: String,
}

impl StartupItem {
    #[allow(dead_code)]
    pub fn matches(&self, query: &str) -> bool {
        let q = query.trim().to_lowercase();
        if q.is_empty() {
            return true;
        }
        self.name.to_lowercase().contains(&q)
            || self.command.to_lowercase().contains(&q)
            || self.publisher.to_lowercase().contains(&q)
    }
}

/// Gestionnaire de démarrage réversible via StartupApproved (identique au Gestionnaire des tâches).
pub struct StartupManager;

impl StartupManager {
    pub fn list() -> Vec<StartupItem> {
        let mut r = Vec::new();
        Self::read_run(&mut r, Hive::CurrentUser, RUN, "Run", "Registre (utilisateur)", false);
        Self::read_run(
            &mut r,
            Hive::LocalMachine,
            RUN,
            "Run",
            "Registre (tous les utilisateurs)",
            true,
        );
        Self::read_run(&mut r, Hive::LocalMachine, RUN32, "Run32", "Registre 32 bits", true);

        let user_startup = Paths::app_data_roaming()
            .join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs")
            .join("Startup");
        let common_startup = Paths::program_data()
            .join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs")
            .join("Startup");
        Self::read_folder(
            &mut r,
            &user_startup,
            Hive::CurrentUser,
            "Dossier Démarrage (utilisateur)",
            false,
        );
        Self::read_folder(
            &mut r,
            &common_startup,
            Hive::LocalMachine,
            "Dossier Démarrage (tous les utilisateurs)",
            true,
        );

        r.sort_by(|a, b| {
            let oa = if a.is_on { 0 } else { 1 };
            let ob = if b.is_on { 0 } else { 1 };
            oa.cmp(&ob)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        r
    }

    fn read_run(
        list: &mut Vec<StartupItem>,
        hive: Hive,
        key: &str,
        approved: &str,
        source: &str,
        admin: bool,
    ) {
        for name in Reg::enum_value_names(hive, key) {
            if name.is_empty() {
                continue;
            }
            let cmd = Reg::get_str(hive, key, &name).unwrap_or_default();
            let exe = Self::exe_from(&cmd);
            list.push(Self::make(
                &name,
                &cmd,
                source,
                exe,
                hive,
                &format!("{}{}", APPROVED, approved),
                &name,
                admin,
            ));
        }
    }

    fn read_folder(
        list: &mut Vec<StartupItem>,
        dir: &Path,
        hive: Hive,
        source: &str,
        admin: bool,
    ) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for e in entries.flatten() {
            let path = e.path();
            if !path.is_file() {
                continue;
            }
            let fname = e.file_name().to_string_lossy().into_owned();
            if fname.eq_ignore_ascii_case("desktop.ini") {
                continue;
            }
            let exe = if fname.to_ascii_lowercase().ends_with(".lnk") {
                resolve_lnk(&path)
            } else {
                Some(path.to_string_lossy().into_owned())
            };
            let stem = path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| fname.clone());
            let cmd = exe
                .clone()
                .unwrap_or_else(|| path.to_string_lossy().into_owned());
            list.push(Self::make(
                &stem,
                &cmd,
                source,
                exe,
                hive,
                &format!("{}StartupFolder", APPROVED),
                &fname,
                admin,
            ));
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn make(
        name: &str,
        cmd: &str,
        source: &str,
        exe: Option<String>,
        hive: Hive,
        approved_key: &str,
        approved_name: &str,
        admin: bool,
    ) -> StartupItem {
        let exe_file = exe
            .as_deref()
            .and_then(|p| Path::new(p).file_name().and_then(|s| s.to_str()))
            .unwrap_or("");
        let often_useless = USELESS_RX.is_match(name) || USELESS_RX.is_match(exe_file);
        let can_reveal = exe.as_deref().map(|p| Path::new(p).exists()).unwrap_or(false);
        let is_on = Self::is_enabled(hive, approved_key, approved_name);
        let publisher = String::new();
        let meta = if publisher.is_empty() {
            source.to_string()
        } else {
            format!("{} · {}", publisher, source)
        };
        StartupItem {
            id: format!("{}|{}|{}", hive.short_name(), approved_key, approved_name),
            name: name.to_string(),
            command: cmd.to_string(),
            source: source.to_string(),
            publisher,
            meta,
            often_useless,
            needs_admin: admin,
            can_toggle: !admin || Os::is_admin(),
            is_on,
            exe_path: exe,
            can_reveal,
            approved_hive: hive.short_name().to_string(),
            approved_key: approved_key.to_string(),
            approved_name: approved_name.to_string(),
        }
    }

    fn is_enabled(hive: Hive, key: &str, name: &str) -> bool {
        match Reg::get_bytes(hive, key, name) {
            None => true,
            Some(b) if b.is_empty() => true,
            Some(b) => (b[0] & 1) == 0,
        }
    }

    pub fn set_enabled(item: &StartupItem, on: bool) -> Result<(), String> {
        if item.needs_admin && !Os::is_admin() {
            return Err("Droits administrateur requis.".to_string());
        }
        let hive = if item.approved_hive == "HKCU" {
            Hive::CurrentUser
        } else {
            Hive::LocalMachine
        };
        let mut data = [0u8; 12];
        data[0] = if on { 2 } else { 3 };
        if !on {
            // Windows FILETIME (100-ns intervals since 1601-01-01)
            let unix_secs = Utc::now().timestamp() as u64;
            let filetime = (unix_secs + 11_644_473_600) * 10_000_000;
            data[4..12].copy_from_slice(&filetime.to_le_bytes());
        }
        Reg::set(hive, &item.approved_key, &item.approved_name, &RegValue::Binary(data.to_vec()))
            .map_err(|e| e.to_string())?;
        Store::add_history(
            &format!("startup:{}", item.name),
            &format!("Démarrage : {}", item.name),
            if on { "Activé" } else { "Désactivé" },
        );
        Ok(())
    }

    pub fn set_enabled_by_id(id: &str, on: bool) -> Result<(), String> {
        let items = Self::list();
        let item = items
            .into_iter()
            .find(|i| i.id == id)
            .ok_or_else(|| "Élément de démarrage introuvable.".to_string())?;
        Self::set_enabled(&item, on)
    }

    #[allow(dead_code)]
    pub fn reveal(exe_path: &str) {
        Native::reveal_in_explorer(Path::new(exe_path));
    }

    pub fn exe_from(cmd: &str) -> Option<String> {
        let trimmed = cmd.trim();
        if trimmed.is_empty() {
            return None;
        }
        let expanded = expand_env_vars(trimmed);
        if let Some(rest) = expanded.strip_prefix('"') {
            return rest.find('"').filter(|&i| i > 0).map(|i| rest[..i].to_string());
        }
        let lower = expanded.to_ascii_lowercase();
        if let Some(i) = lower.find(".exe") {
            return Some(expanded[..i + 4].to_string());
        }
        expanded.split_whitespace().next().map(|s| s.to_string())
    }
}

fn expand_env_vars(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '%' {
            if let Some(j) = chars[i + 1..].iter().position(|&c| c == '%') {
                let var: String = chars[i + 1..i + 1 + j].iter().collect();
                if let Ok(val) = std::env::var(&var) {
                    out.push_str(&val);
                    i += j + 2;
                    continue;
                }
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

fn resolve_lnk(path: &Path) -> Option<String> {
    #[cfg(windows)]
    {
        let script = format!(
            "try {{ (New-Object -ComObject WScript.Shell).CreateShortcut({}).TargetPath }} catch {{ '' }}",
            Ps::quote(&path.to_string_lossy())
        );
        let out = Ps::run_quick(&script);
        let t = out.trim();
        if t.is_empty() {
            None
        } else {
            Some(t.to_string())
        }
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        None
    }
}

pub fn _unused_pathbuf_anchor() -> PathBuf {
    PathBuf::new()
}
