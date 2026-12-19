use chrono::Local;
use serde::Serialize;
use std::collections::HashMap;

use crate::core::common::{CancelToken, Logger, Native, Os, Proc, Ps, Store};
use crate::core::reg::{Hive, Reg, RegError, RegValue};
use crate::core::sysinfo::SysInfo;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Risk {
    Safe,
    Moderate,
    Advanced,
}

impl Risk {
    pub fn label(self) -> &'static str {
        match self {
            Risk::Safe => "Sûr",
            Risk::Moderate => "Modéré",
            Risk::Advanced => "Avancé",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Effect {
    Immediate,
    Explorer,
    Logoff,
    Reboot,
}

impl Effect {
    pub fn label(self) -> &'static str {
        match self {
            Effect::Immediate => "",
            Effect::Explorer => "Explorateur",
            Effect::Logoff => "Reconnexion",
            Effect::Reboot => "Redémarrage",
        }
    }
}

/// Profils bitflags (compatibles 1:1 avec OptiTech C#).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Prof(pub u32);

impl Prof {
    pub const NONE: Prof = Prof(0);
    pub const OLD_PC: Prof = Prof(1);
    pub const FRESH: Prof = Prof(2);
    pub const GAMING: Prof = Prof(4);
    pub const LAPTOP: Prof = Prof(8);
    pub const PRIVACY: Prof = Prof(16);
    pub const ALL5: Prof = Prof(1 | 2 | 4 | 8 | 16);

    pub fn contains(self, other: Prof) -> bool {
        (self.0 & other.0) != 0
    }

    pub fn from_key(k: &str) -> Option<Prof> {
        match k {
            "oldpc" | "OldPc" => Some(Prof::OLD_PC),
            "fresh" | "Fresh" => Some(Prof::FRESH),
            "gaming" | "Gaming" => Some(Prof::GAMING),
            "laptop" | "Laptop" => Some(Prof::LAPTOP),
            "privacy" | "Privacy" => Some(Prof::PRIVACY),
            _ => None,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Prof::OLD_PC => "oldpc",
            Prof::FRESH => "fresh",
            Prof::GAMING => "gaming",
            Prof::LAPTOP => "laptop",
            Prof::PRIVACY => "privacy",
            _ => "custom",
        }
    }
}

impl std::ops::BitOr for Prof {
    type Output = Prof;
    fn bitor(self, rhs: Prof) -> Prof {
        Prof(self.0 | rhs.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PcCondition {
    Always,
    OnHdd,
    NotOnHdd,
    Desktop,
    RamAtLeast15Gb,
    NotInsider,
}

impl PcCondition {
    pub fn eval(self) -> bool {
        let s = SysInfo::current();
        match self {
            PcCondition::Always => true,
            PcCondition::OnHdd => s.system_disk_is_hdd,
            PcCondition::NotOnHdd => !s.system_disk_is_hdd,
            PcCondition::Desktop => !s.is_laptop,
            PcCondition::RamAtLeast15Gb => s.ram >= (15i64 << 30),
            PcCondition::NotInsider => !Os::is_insider(),
        }
    }
}

/// Opération élémentaire et réversible : capture l'état réel avant d'appliquer.
#[derive(Clone, Debug)]
pub enum TweakOp {
    Reg {
        hive: Hive,
        key: String,
        name: String,
        val: Option<RegValue>,
        def: Option<RegValue>,
        prune_up_to: Option<String>,
    },
    Service {
        name: String,
        target: i32,
        def: i32,
    },
    Task {
        path: String,
    },
    Cmd {
        exe: String,
        on_args: String,
        off_args: String,
        check_key: String,
        check_val_name: String,
        check_expected: i32,
        text: String,
    },
    PowerPlanHighPerf,
}

const POWER_HIGH: &str = "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c";
const POWER_BALANCED: &str = "381b4222-f694-41f0-9685-ff5bb260df2e";

impl TweakOp {
    pub fn reg(
        hive: Hive,
        key: &str,
        name: &str,
        val: Option<RegValue>,
        def: Option<RegValue>,
    ) -> Self {
        TweakOp::Reg {
            hive,
            key: key.to_string(),
            name: name.to_string(),
            val,
            def,
            prune_up_to: None,
        }
    }

    pub fn with_prune(mut self, ancestor: &str) -> Self {
        if let TweakOp::Reg {
            ref mut prune_up_to,
            ..
        } = self
        {
            *prune_up_to = Some(ancestor.to_string());
        }
        self
    }

    pub fn needs_admin(&self) -> bool {
        match self {
            TweakOp::Reg { hive, .. } => *hive != Hive::CurrentUser,
            _ => true,
        }
    }

    pub fn optional(&self) -> bool {
        matches!(self, TweakOp::Task { .. })
    }

    pub fn exists(&self) -> bool {
        match self {
            TweakOp::Service { name, .. } => Reg::key_exists(
                Hive::LocalMachine,
                &format!(r"SYSTEM\CurrentControlSet\Services\{}", name),
            ),
            TweakOp::Task { path } => task_query_enabled(path).is_some(),
            _ => true,
        }
    }

    pub fn is_applied(&self) -> bool {
        match self {
            TweakOp::Reg {
                hive,
                key,
                name,
                val,
                ..
            } => {
                let cur = Reg::get(*hive, key, name);
                match (cur, val) {
                    (None, None) => true,
                    (Some(a), Some(b)) => reg_values_equal(&a, b),
                    _ => false,
                }
            }
            TweakOp::Service { name, target, .. } => {
                if !self.exists() {
                    return true;
                }
                let k = format!(r"SYSTEM\CurrentControlSet\Services\{}", name);
                Reg::get_i32(Hive::LocalMachine, &k, "Start").unwrap_or(-1) == *target
            }
            TweakOp::Task { path } => !task_query_enabled(path).unwrap_or(false),
            TweakOp::Cmd {
                check_key,
                check_val_name,
                check_expected,
                ..
            } => Reg::get_i32(Hive::LocalMachine, check_key, check_val_name) == Some(*check_expected),
            TweakOp::PowerPlanHighPerf => active_power_scheme() == POWER_HIGH,
        }
    }

    pub fn capture(&self) -> HashMap<String, String> {
        let mut d = HashMap::new();
        match self {
            TweakOp::Reg {
                hive, key, name, ..
            } => {
                match Reg::get(*hive, key, name) {
                    Some(v) => {
                        d.insert("existed".into(), "1".into());
                        d.insert("kind".into(), v.kind_name().into());
                        d.insert("data".into(), v.encode());
                    }
                    None => {
                        d.insert("existed".into(), "0".into());
                    }
                }
                let mut anc = key.as_str();
                while !anc.is_empty() && !Reg::key_exists(*hive, anc) {
                    anc = Reg::parent_key(anc);
                }
                d.insert("anc".into(), anc.to_string());
            }
            TweakOp::Service { name, .. } => {
                let k = format!(r"SYSTEM\CurrentControlSet\Services\{}", name);
                let cur = Reg::get_i32(Hive::LocalMachine, &k, "Start").unwrap_or(-1);
                d.insert("start".into(), cur.to_string());
            }
            TweakOp::Task { path } => {
                let en = task_query_enabled(path).unwrap_or(false);
                d.insert("enabled".into(), if en { "1" } else { "0" }.into());
            }
            TweakOp::Cmd { .. } => {}
            TweakOp::PowerPlanHighPerf => {
                d.insert("guid".into(), active_power_scheme());
            }
        }
        d
    }

    pub fn apply(&self) -> Result<(), RegError> {
        let tok = CancelToken::new();
        match self {
            TweakOp::Reg {
                hive,
                key,
                name,
                val,
                ..
            } => match val {
                Some(v) => Reg::set(*hive, key, name, v),
                None => Reg::delete_value(*hive, key, name),
            },
            TweakOp::Service { name, target, .. } => {
                let word = service_start_word(*target);
                Proc::run_checked(
                    "sc.exe",
                    &format!("config \"{}\" start= {}", name, word),
                    |_| {},
                    &tok,
                )
                .map_err(RegError::Other)?;
                if *target == 4 {
                    let _ = Proc::run_raw("sc.exe", &format!("stop \"{}\"", name), |_| {}, &tok, None);
                }
                Ok(())
            }
            TweakOp::Task { path } => task_set_enabled(path, false).map_err(RegError::Other),
            TweakOp::Cmd { exe, on_args, .. } => {
                Proc::run_checked(exe, on_args, |_| {}, &tok).map_err(RegError::Other)
            }
            TweakOp::PowerPlanHighPerf => {
                let code = Proc::run_raw(
                    "powercfg.exe",
                    &format!("/setactive {}", POWER_HIGH),
                    |_| {},
                    &tok,
                    None,
                )
                .unwrap_or(1);
                if code != 0 {
                    let _ = Proc::run_raw(
                        "powercfg.exe",
                        &format!("/duplicatescheme {} {}", POWER_HIGH, POWER_HIGH),
                        |_| {},
                        &tok,
                        None,
                    );
                    Proc::run_checked(
                        "powercfg.exe",
                        &format!("/setactive {}", POWER_HIGH),
                        |_| {},
                        &tok,
                    )
                    .map_err(RegError::Other)?;
                }
                Ok(())
            }
        }
    }

    pub fn restore(&self, d: Option<&HashMap<String, String>>) -> Result<(), String> {
        let tok = CancelToken::new();
        match self {
            TweakOp::Reg {
                hive,
                key,
                name,
                def,
                prune_up_to,
                ..
            } => {
                match d {
                    None => match def {
                        None => {
                            let _ = Reg::delete_value(*hive, key, name);
                            if let Some(anc) = prune_up_to {
                                Reg::prune_empty_keys(*hive, key, anc);
                            }
                        }
                        Some(v) => {
                            Reg::set(*hive, key, name, v).map_err(|e| e.to_string())?;
                        }
                    },
                    Some(map) => {
                        if map.get("existed").map(|s| s.as_str()) == Some("1") {
                            let kind = map.get("kind").map(|s| s.as_str()).unwrap_or("String");
                            let data = map.get("data").map(|s| s.as_str()).unwrap_or("");
                            let val = RegValue::decode(kind, data)?;
                            Reg::set(*hive, key, name, &val).map_err(|e| e.to_string())?;
                        } else {
                            let _ = Reg::delete_value(*hive, key, name);
                            if let Some(anc) = map.get("anc") {
                                Reg::prune_empty_keys(*hive, key, anc);
                            }
                        }
                    }
                }
                Ok(())
            }
            TweakOp::Service { name, def, .. } => {
                let mut start = *def;
                if let Some(map) = d {
                    if let Some(v) = map.get("start").and_then(|s| s.parse::<i32>().ok()) {
                        if (2..=4).contains(&v) {
                            start = v;
                        }
                    }
                }
                Proc::run_checked(
                    "sc.exe",
                    &format!("config \"{}\" start= {}", name, service_start_word(start)),
                    |_| {},
                    &tok,
                )?;
                if start == 2 {
                    let _ =
                        Proc::run_raw("sc.exe", &format!("start \"{}\"", name), |_| {}, &tok, None);
                }
                Ok(())
            }
            TweakOp::Task { path } => {
                let enable = d
                    .and_then(|m| m.get("enabled"))
                    .map(|v| v == "1")
                    .unwrap_or(true);
                task_set_enabled(path, enable)
            }
            TweakOp::Cmd { exe, off_args, .. } => Proc::run_checked(exe, off_args, |_| {}, &tok),
            TweakOp::PowerPlanHighPerf => {
                let target = d
                    .and_then(|m| m.get("guid"))
                    .filter(|s| !s.is_empty())
                    .map(|s| s.as_str())
                    .unwrap_or(POWER_BALANCED);
                Proc::run_checked("powercfg.exe", &format!("/setactive {}", target), |_| {}, &tok)
            }
        }
    }

    pub fn describe(&self) -> String {
        match self {
            TweakOp::Reg {
                hive,
                key,
                name,
                val,
                ..
            } => {
                let v = match val {
                    None => "(supprimé)".to_string(),
                    Some(x) => x.display_short(),
                };
                let n = if name.is_empty() { "(défaut)" } else { name };
                format!("{}\\{} › {} = {}", hive.short_name(), key, n, v)
            }
            TweakOp::Service { name, target, .. } => {
                let w = match target {
                    4 => "désactivé",
                    3 => "manuel",
                    _ => "automatique",
                };
                format!("Service {} → {}", name, w)
            }
            TweakOp::Task { path } => format!("Tâche planifiée {} → désactivée", path),
            TweakOp::Cmd { text, .. } => text.clone(),
            TweakOp::PowerPlanHighPerf => "Plan d'alimentation → Performances élevées".to_string(),
        }
    }
}

fn reg_values_equal(a: &RegValue, b: &RegValue) -> bool {
    match (a, b) {
        (RegValue::DWord(x), RegValue::DWord(y)) => x == y,
        (RegValue::QWord(x), RegValue::QWord(y)) => x == y,
        (RegValue::Binary(x), RegValue::Binary(y)) => x == y,
        (RegValue::String(x) | RegValue::ExpandString(x), RegValue::String(y) | RegValue::ExpandString(y)) => {
            x == y
        }
        (RegValue::MultiString(x), RegValue::MultiString(y)) => x == y,
        _ => a.encode() == b.encode(),
    }
}

fn service_start_word(s: i32) -> &'static str {
    match s {
        2 => "auto",
        4 => "disabled",
        _ => "demand",
    }
}

fn active_power_scheme() -> String {
    Reg::get_str(
        Hive::LocalMachine,
        r"SYSTEM\CurrentControlSet\Control\Power\User\PowerSchemes",
        "ActivePowerScheme",
    )
    .unwrap_or_default()
    .to_ascii_lowercase()
}

/// Décode un fichier texte Windows : UTF-16 (avec BOM, comme les tâches planifiées) ou UTF-8.
pub fn decode_windows_text(bytes: &[u8]) -> String {
    if bytes.len() >= 2 && bytes[0] == 0xFF && bytes[1] == 0xFE {
        let units: Vec<u16> = bytes[2..].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        return String::from_utf16_lossy(&units);
    }
    let b = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    String::from_utf8_lossy(b).into_owned()
}

/// État d'une tâche planifiée lu dans sa définition XML (System32\Tasks) : `Task/Settings/Enabled`,
/// absent signifiant activée. `None` si le fichier n'est pas une définition de tâche lisible.
pub fn task_xml_enabled(bytes: &[u8]) -> Option<bool> {
    let text = decode_windows_text(bytes);
    // roxmltree refuse une déclaration « encoding="UTF-16" » une fois le texte décodé : on la retire.
    let body = match (text.find("<?xml"), text.find("?>")) {
        (Some(0), Some(end)) => &text[end + 2..],
        _ => text.trim_start_matches('\u{feff}'),
    };
    let doc = roxmltree::Document::parse(body).ok()?;
    let root = doc.root_element();
    if root.tag_name().name() != "Task" {
        return None;
    }
    let settings = root.children().find(|n| n.is_element() && n.tag_name().name() == "Settings");
    let enabled = settings
        .and_then(|s| s.children().find(|n| n.is_element() && n.tag_name().name() == "Enabled"))
        .and_then(|n| n.text())
        .map(|t| t.trim().eq_ignore_ascii_case("true"));
    Some(enabled.unwrap_or(true))
}

#[cfg(windows)]
mod task_cache {
    use super::*;
    use std::collections::HashSet;
    use std::sync::{LazyLock, Mutex};
    use std::time::{Duration, Instant};

    struct Cache {
        at: Option<Instant>,
        map: HashMap<String, Option<bool>>,
    }

    static CACHE: LazyLock<Mutex<Cache>> = LazyLock::new(|| {
        Mutex::new(Cache {
            at: None,
            map: HashMap::new(),
        })
    });
    static LOAD_LOCK: Mutex<()> = Mutex::new(());

    fn ensure_loaded() {
        let is_fresh = || {
            CACHE
                .lock()
                .map(|c| {
                    c.at.map(|t| t.elapsed() <= Duration::from_secs(30))
                        .unwrap_or(false)
                })
                .unwrap_or(false)
        };
        if is_fresh() {
            return;
        }
        let _guard = LOAD_LOCK.lock().ok();
        if is_fresh() {
            return;
        }
        let mut seen = HashSet::new();
        let mut paths = Vec::new();
        for tw in crate::core::tweak_catalog::TweakCatalog::all() {
            for op in &tw.ops {
                if let TweakOp::Task { path } = op {
                    let key = path.to_ascii_lowercase();
                    if seen.insert(key) {
                        paths.push(path.as_str());
                    }
                }
            }
        }
        let mut fresh = HashMap::new();
        if Os::is_admin() {
            // Lecture directe des définitions (lisibles en administrateur) : aucune requête PowerShell.
            let tasks_dir = crate::core::common::Paths::system32_dir().join("Tasks");
            paths.retain(|p| {
                let rel = p.trim_start_matches('\\');
                let file = tasks_dir.join(rel);
                match std::fs::read(&file) {
                    Ok(bytes) => match super::task_xml_enabled(&bytes) {
                        Some(v) => {
                            fresh.insert(p.to_ascii_lowercase(), Some(v));
                            false
                        }
                        None => true,
                    },
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                        fresh.insert(p.to_ascii_lowercase(), None);
                        false
                    }
                    Err(_) => true,
                }
            });
        }
        if !paths.is_empty() {
            let quoted: Vec<String> = paths.iter().map(|p| Ps::quote(p)).collect();
            let script = format!(
                "$s=New-Object -ComObject Schedule.Service;$s.Connect();@({})|%{{$p=$_;$i=$p.LastIndexOf('\\');try{{$t=$s.GetFolder($p.Substring(0,$i)).GetTask($p.Substring($i+1));if($t.Enabled){{\"$p=1\"}}else{{\"$p=0\"}}}}catch{{\"$p=M\"}}}}",
                quoted.join(",")
            );
            let out = Ps::run_quick(&script);
            for line in out.lines() {
                if let Some((k, v)) = line.trim().rsplit_once('=') {
                    let val = match v {
                        "1" => Some(true),
                        "0" => Some(false),
                        _ => None,
                    };
                    fresh.insert(k.to_ascii_lowercase(), val);
                }
            }
        }
        if let Ok(mut c) = CACHE.lock() {
            c.map = fresh;
            c.at = Some(Instant::now());
        }
    }

    pub fn query(path: &str) -> Option<bool> {
        ensure_loaded();
        let key = path.to_ascii_lowercase();
        if let Ok(c) = CACHE.lock() {
            if let Some(&v) = c.map.get(&key) {
                return v;
            }
        }
        let idx = path.rfind('\\')?;
        let folder = &path[..idx];
        let name = &path[idx + 1..];
        let script = format!(
            "try {{ $s=New-Object -ComObject Schedule.Service; $s.Connect(); $t=$s.GetFolder({}).GetTask({}); if($t.Enabled){{'1'}}else{{'0'}} }} catch {{ '' }}",
            Ps::quote(folder),
            Ps::quote(name)
        );
        let out = Ps::run_quick(&script);
        let res = match out.trim() {
            "1" => Some(true),
            "0" => Some(false),
            _ => None,
        };
        if let Ok(mut c) = CACHE.lock() {
            c.map.insert(key, res);
        }
        res
    }

    pub fn update(path: &str, enabled: bool) {
        if let Ok(mut c) = CACHE.lock() {
            c.map.insert(path.to_ascii_lowercase(), Some(enabled));
        }
    }
}

fn task_query_enabled(path: &str) -> Option<bool> {
    #[cfg(not(windows))]
    {
        let _ = path;
        None
    }
    #[cfg(windows)]
    {
        task_cache::query(path)
    }
}

fn task_set_enabled(path: &str, enable: bool) -> Result<(), String> {
    #[cfg(not(windows))]
    {
        let _ = (path, enable);
        Ok(())
    }
    #[cfg(windows)]
    {
        let idx = path
            .rfind('\\')
            .ok_or_else(|| "Chemin de tâche invalide.".to_string())?;
        let folder = &path[..idx];
        let name = &path[idx + 1..];
        let val = if enable { "$true" } else { "$false" };
        let script = format!(
            "$s=New-Object -ComObject Schedule.Service; $s.Connect(); $t=$s.GetFolder({}).GetTask({}); $t.Enabled={}; 'OK'",
            Ps::quote(folder),
            Ps::quote(name),
            val
        );
        let (out, err) = Ps::run(&script, &CancelToken::new());
        if out.contains("OK") {
            task_cache::update(path, enable);
            Ok(())
        } else {
            Err(if err.is_empty() {
                "Modification de la tâche impossible.".to_string()
            } else {
                err
            })
        }
    }
}

#[derive(Clone, Debug)]
pub struct Tweak {
    pub id: &'static str,
    pub cat: &'static str,
    pub title: &'static str,
    pub desc: &'static str,
    pub risk: Risk,
    pub profiles: Prof,
    pub effect: Effect,
    pub min_build: i32,
    pub max_build: i32,
    pub condition: PcCondition,
    pub warning: Option<&'static str>,
    pub settings_uri: Option<&'static str>,
    pub ops: Vec<TweakOp>,
}

#[derive(Clone, Debug, Serialize)]
pub struct TweakDto {
    pub id: String,
    pub cat: String,
    pub title: String,
    pub desc: String,
    pub warning: Option<String>,
    pub settings_uri: Option<String>,
    pub risk: String,
    pub risk_label: String,
    pub effect: String,
    pub effect_label: String,
    pub needs_admin: bool,
    pub can_toggle: bool,
    pub is_supported: bool,
    pub fits_this_pc: bool,
    pub is_applied: bool,
    pub has_backup: bool,
    pub blocked: bool,
    pub details: String,
}

impl Tweak {
    pub fn min_b(mut self, b: i32) -> Self {
        self.min_build = b;
        self
    }

    pub fn max_b(mut self, b: i32) -> Self {
        self.max_build = b;
        self
    }

    pub fn cond(mut self, c: PcCondition) -> Self {
        self.condition = c;
        self
    }

    pub fn warn(mut self, w: &'static str) -> Self {
        self.warning = Some(w);
        self
    }

    pub fn manual(mut self, uri: &'static str) -> Self {
        self.settings_uri = Some(uri);
        self
    }

    pub fn needs_admin(&self) -> bool {
        self.ops.iter().any(|o| o.needs_admin())
    }

    pub fn blocked(&self) -> bool {
        Store::setting(&format!("blocked.{}", self.id)).is_some()
    }

    pub fn is_supported(&self) -> bool {
        let b = Os::build();
        b >= self.min_build && b <= self.max_build && self.ops.iter().any(|o| o.exists())
    }

    pub fn fits_this_pc(&self) -> bool {
        self.condition.eval()
    }

    pub fn can_toggle(&self) -> bool {
        !self.needs_admin() || Os::is_admin()
    }

    pub fn is_applied(&self) -> bool {
        let live: Vec<&TweakOp> = self.ops.iter().filter(|o| o.exists()).collect();
        let mut core: Vec<&TweakOp> = live.iter().copied().filter(|o| !o.optional()).collect();
        if core.is_empty() {
            core = live;
        }
        !core.is_empty() && core.iter().all(|o| o.is_applied())
    }

    pub fn details(&self) -> String {
        self.ops
            .iter()
            .map(|o| o.describe())
            .collect::<Vec<_>>()
            .join("\n")
    }

    pub fn to_dto(&self) -> TweakDto {
        TweakDto {
            id: self.id.to_string(),
            cat: self.cat.to_string(),
            title: self.title.to_string(),
            desc: self.desc.to_string(),
            warning: self.warning.map(|s| s.to_string()),
            settings_uri: self.settings_uri.map(|s| s.to_string()),
            risk: format!("{:?}", self.risk),
            risk_label: self.risk.label().to_string(),
            effect: format!("{:?}", self.effect),
            effect_label: self.effect.label().to_string(),
            needs_admin: self.needs_admin(),
            can_toggle: self.can_toggle(),
            is_supported: self.is_supported(),
            fits_this_pc: self.fits_this_pc(),
            is_applied: self.is_applied(),
            has_backup: Store::has_backup(self.id),
            blocked: self.blocked(),
            details: self.details(),
        }
    }
}

pub struct TweakEngine;

impl TweakEngine {
    pub fn apply(t: &Tweak) -> Result<(), String> {
        if t.needs_admin() && !Os::is_admin() {
            return Err("Droits administrateur requis.".to_string());
        }
        let mut snaps: Vec<HashMap<String, String>> = Vec::with_capacity(t.ops.len());
        let mut done: Vec<(&TweakOp, HashMap<String, String>)> = Vec::new();
        let mut warnings: Vec<String> = Vec::new();

        for op in &t.ops {
            let mut d = HashMap::new();
            if !op.exists() {
                d.insert("skip".into(), "1".into());
                snaps.push(d);
                continue;
            }
            let captured = op.capture();
            match op.apply() {
                Ok(()) => {
                    done.push((op, captured.clone()));
                    snaps.push(captured);
                }
                Err(err) => {
                    if !op.optional() {
                        // Nettoyage de la clé éventuellement créée juste avant l'échec
                        if matches!(op, TweakOp::Reg { .. }) {
                            let _ = op.restore(Some(&captured));
                        }
                        // Rollback tout-ou-rien des opérations précédentes
                        for (prev_op, prev_cap) in done.iter().rev() {
                            if let Err(re) = prev_op.restore(Some(prev_cap)) {
                                Logger::error(&format!("Retour arrière {} : {}", t.id, re));
                            }
                        }
                        if matches!(err, RegError::AccessDenied(_))
                            && matches!(op, TweakOp::Reg { .. })
                        {
                            // Protection UCPD Windows : mémoriser pour ne plus proposer dans les profils.
                            Store::set_setting(
                                &format!("blocked.{}", t.id),
                                Some(&Local::now().to_rfc3339()),
                            );
                            let hint = if t.settings_uri.is_some() {
                                " Faites-le dans les Paramètres."
                            } else {
                                ""
                            };
                            return Err(format!(
                                "Windows protège ce réglage : seul Windows peut le modifier.{}",
                                hint
                            ));
                        }
                        return Err(err.to_string());
                    }
                    d.insert("skip".into(), "1".into());
                    snaps.push(d);
                    warnings.push(format!("{} : {}", op.describe(), err));
                }
            }
        }

        // Ne jamais écraser la sauvegarde d'origine lors d'une seconde application.
        if !Store::has_backup(t.id) {
            Store::set_backup(t.id, snaps);
        }
        if t.blocked() {
            Store::set_setting(&format!("blocked.{}", t.id), None);
        }
        Store::add_history(t.id, t.title, "Appliqué");
        for w in warnings {
            Logger::error(&format!("Partiel {} : {}", t.id, w));
        }
        Native::broadcast_setting_change();
        Ok(())
    }

    pub fn revert(t: &Tweak) -> Result<(), String> {
        if t.needs_admin() && !Os::is_admin() {
            return Err("Droits administrateur requis.".to_string());
        }
        let snaps = Store::get_backup(t.id);
        for i in (0..t.ops.len()).rev() {
            let op = &t.ops[i];
            if !op.exists() {
                continue;
            }
            let d = snaps.as_ref().and_then(|v| v.get(i));
            if d.map(|m| m.contains_key("skip")).unwrap_or(false) {
                continue;
            }
            op.restore(d)?;
        }
        Store::remove_backup(t.id);
        Store::add_history(t.id, t.title, "Annulé");
        Native::broadcast_setting_change();
        Ok(())
    }

    pub fn restart_explorer() {
        #[cfg(windows)]
        {
            let tok = CancelToken::new();
            let _ = Proc::run_raw("taskkill.exe", "/F /IM explorer.exe", |_| {}, &tok, None);
            std::thread::sleep(std::time::Duration::from_millis(2500));
            let running = Proc::capture("tasklist.exe", "/FI \"IMAGENAME eq explorer.exe\"", &tok);
            if !running.to_ascii_lowercase().contains("explorer.exe") {
                let _ = std::process::Command::new("explorer.exe").spawn();
            }
        }
    }

    pub fn create_restore_point(description: &str, log: &dyn Fn(&str)) -> bool {
        if !Os::is_admin() {
            log("Point de restauration : droits administrateur requis.");
            return false;
        }
        const K: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\SystemRestore";
        let prev = Reg::get_i32(Hive::LocalMachine, K, "SystemRestorePointCreationFrequency");
        let _ = Reg::set(
            Hive::LocalMachine,
            K,
            "SystemRestorePointCreationFrequency",
            &RegValue::DWord(0),
        );
        let script = format!(
            "Enable-ComputerRestore -Drive \"$env:SystemDrive\\\" -ErrorAction SilentlyContinue; Checkpoint-Computer -Description {} -RestorePointType MODIFY_SETTINGS -ErrorAction Stop; 'OK'",
            Ps::quote(description)
        );
        let (out, err) = Ps::run(&script, &CancelToken::new());
        let ok = out.contains("OK");
        if ok {
            log("Point de restauration créé.");
        } else {
            log(&format!("Point de restauration impossible : {}", err));
        }
        match prev {
            Some(v) => {
                let _ = Reg::set(
                    Hive::LocalMachine,
                    K,
                    "SystemRestorePointCreationFrequency",
                    &RegValue::DWord(v),
                );
            }
            None => {
                let _ = Reg::delete_value(
                    Hive::LocalMachine,
                    K,
                    "SystemRestorePointCreationFrequency",
                );
            }
        }
        ok
    }
}

#[cfg(test)]
mod task_xml_tests {
    use super::task_xml_enabled;

    fn utf16(s: &str) -> Vec<u8> {
        let mut v = vec![0xFF, 0xFE];
        v.extend(s.encode_utf16().flat_map(|u| u.to_le_bytes()));
        v
    }

    const TASK: &str = r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <Triggers><LogonTrigger><Enabled>true</Enabled></LogonTrigger></Triggers>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    {ENABLED}
  </Settings>
  <Actions Context="Author"><Exec><Command>%windir%\system32\compattelrunner.exe</Command></Exec></Actions>
</Task>"#;

    #[test]
    fn reads_enabled_flag_from_settings_only() {
        let off = TASK.replace("{ENABLED}", "<Enabled>false</Enabled>");
        assert_eq!(task_xml_enabled(&utf16(&off)), Some(false));
        let on = TASK.replace("{ENABLED}", "<Enabled>true</Enabled>");
        assert_eq!(task_xml_enabled(&utf16(&on)), Some(true));
        // Absent : la tâche est active par défaut, même si un déclencheur porte son propre <Enabled>.
        let default = TASK.replace("{ENABLED}", "");
        assert_eq!(task_xml_enabled(&utf16(&default)), Some(true));
        assert_eq!(task_xml_enabled(off.as_bytes()), Some(false));
    }

    #[test]
    fn rejects_non_task_files() {
        assert_eq!(task_xml_enabled(b"pas du xml"), None);
        assert_eq!(task_xml_enabled(&utf16("<Autre><Settings><Enabled>false</Enabled></Settings></Autre>")), None);
        assert_eq!(task_xml_enabled(&[]), None);
    }
}
