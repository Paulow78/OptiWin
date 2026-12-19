use chrono::Local;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

use crate::core::common::{CancelToken, Fmt, Os, Ps};
#[cfg(windows)]
use crate::core::common::Logger;
use crate::core::startup::StartupManager;
use crate::core::sysinfo::SysInfo;

/// Instantané compatible PascalCase avec le state.json C# existant.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct MetricSnapshot {
    #[serde(rename = "When", default)]
    pub when: String,
    #[serde(rename = "Label", default)]
    pub label: String,
    #[serde(rename = "Cpu", default)]
    pub cpu: f64,
    #[serde(rename = "Ram", default)]
    pub ram: i64,
    #[serde(rename = "Free", default)]
    pub free: i64,
    #[serde(rename = "Processes", default)]
    pub processes: i32,
    #[serde(rename = "Services", default)]
    pub services: i32,
    #[serde(rename = "Startup", default)]
    pub startup: i32,
    #[serde(rename = "BootMs", default = "default_boot_ms")]
    pub boot_ms: i64,
    #[serde(rename = "UptimeMin", default)]
    pub uptime_min: f64,
}

fn default_boot_ms() -> i64 {
    -1
}

impl MetricSnapshot {
    pub fn display_label(&self) -> String {
        format!("{} — {}", self.label, Fmt::when(&self.when))
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct MetricRow {
    pub name: String,
    pub before: String,
    pub after: String,
    pub delta: String,
    pub level: String,
}

pub struct Metrics;

impl Metrics {
    const NOISE: f64 = 0.03;

    pub fn capture(label: &str, token: &CancelToken) -> Result<MetricSnapshot, String> {
        let cpu = Self::idle_cpu(3000, token)?;
        let ram = SysInfo::ram_used();
        let processes = count_processes();
        let services = count_running_services();
        let startup = StartupManager::list().iter().filter(|i| i.is_on).count() as i32;
        let free = SysInfo::system_drive_space().0;
        let boot_ms = Self::last_boot_ms();
        Ok(MetricSnapshot {
            when: Local::now().to_rfc3339(),
            label: label.to_string(),
            cpu,
            ram,
            free,
            processes,
            services,
            startup,
            boot_ms,
            uptime_min: SysInfo::uptime().as_secs_f64() / 60.0,
        })
    }

    fn idle_cpu(ms: u64, token: &CancelToken) -> Result<f64, String> {
        let Some((i1, t1)) = SysInfo::raw_cpu_times() else {
            return Ok(0.0);
        };
        if !token.sleep_ms(ms) {
            return Err("Opération annulée.".to_string());
        }
        let Some((i2, t2)) = SysInfo::raw_cpu_times() else {
            return Ok(0.0);
        };
        if t2 <= t1 {
            return Ok(0.0);
        }
        let dt = (t2 - t1) as f64;
        let di = i2.saturating_sub(i1) as f64;
        Ok((100.0 * (dt - di) / dt).clamp(0.0, 100.0))
    }

    pub fn last_boot_ms() -> i64 {
        #[cfg(windows)]
        {
            let out = Ps::run_quick(
                "try { $e = Get-WinEvent -LogName 'Microsoft-Windows-Diagnostics-Performance/Operational' -FilterXPath '*[System[EventID=100]]' -MaxEvents 1 -ErrorAction Stop; $e.ToXml() } catch { '' }",
            );
            if out.is_empty() {
                return -1;
            }
            Self::parse_boot_event(&out)
        }
        #[cfg(not(windows))]
        {
            -1
        }
    }

    pub fn parse_boot_event(xml: &str) -> i64 {
        let Ok(doc) = roxmltree::Document::parse(xml) else {
            return -1;
        };
        for node in doc.descendants() {
            if node.has_tag_name("Data") && node.attribute("Name") == Some("BootTime") {
                if let Some(txt) = node.text() {
                    if let Ok(v) = txt.trim().parse::<i64>() {
                        return v;
                    }
                }
            }
        }
        -1
    }

    pub fn compare(a: &MetricSnapshot, b: &MetricSnapshot) -> Vec<MetricRow> {
        let mut r = Vec::new();
        let mut add = |name: &str, x: f64, y: f64, f: &dyn Fn(f64) -> String, lower_better: bool| {
            let mut level = "info";
            let mut delta = "Stable".to_string();
            if x < 0.0 || y < 0.0 {
                delta = "—".to_string();
            } else {
                let diff = y - x;
                let bas = x.abs().max(1e-9);
                if diff.abs() / bas >= Self::NOISE {
                    delta = format!("{}{}", if diff > 0.0 { "+" } else { "−" }, f(diff.abs()));
                    level = if (diff < 0.0) == lower_better {
                        "ok"
                    } else {
                        "warn"
                    };
                }
            }
            r.push(MetricRow {
                name: name.to_string(),
                before: if x < 0.0 {
                    "Admin requis".to_string()
                } else {
                    f(x)
                },
                after: if y < 0.0 {
                    "Admin requis".to_string()
                } else {
                    f(y)
                },
                delta,
                level: level.to_string(),
            });
        };

        let sec = |v: f64| {
            if v < 0.0 {
                "Admin requis".to_string()
            } else {
                format!("{} s", Fmt::fr_dec(v / 1000.0, 1))
            }
        };
        let sz = |v: f64| Fmt::size(v as i64);
        let int_f = |v: f64| format!("{}", v.round() as i64);
        let pct_f = |v: f64| format!("{} %", Fmt::fr_dec(v, 1));

        add("Dernier démarrage de Windows", a.boot_ms as f64, b.boot_ms as f64, &sec, true);
        add("Mémoire utilisée", a.ram as f64, b.ram as f64, &sz, true);
        add("Processus", a.processes as f64, b.processes as f64, &int_f, true);
        add("Services en cours", a.services as f64, b.services as f64, &int_f, true);
        add("Programmes au démarrage", a.startup as f64, b.startup as f64, &int_f, true);
        add("Activité du processeur au repos", a.cpu, b.cpu, &pct_f, true);
        add("Espace libre", a.free as f64, b.free as f64, &sz, false);
        r
    }

    pub fn fairness_note(a: &MetricSnapshot, b: &MetricSnapshot) -> String {
        let mut n = Vec::new();
        if a.uptime_min < 5.0 || b.uptime_min < 5.0 {
            n.push("Une mesure a été prise moins de 5 minutes après le démarrage : Windows travaille encore, les chiffres sont gonflés.");
        }
        if b.uptime_min >= a.uptime_min && b.boot_ms == a.boot_ms && a.boot_ms >= 0 {
            n.push("Pas de redémarrage entre ces deux mesures : le temps de démarrage ne peut pas avoir changé, et beaucoup de réglages ne sont pas encore actifs.");
        } else if b.uptime_min >= a.uptime_min {
            n.push("Le PC n'a pas redémarré entre ces deux mesures : beaucoup de réglages ne sont pas encore actifs.");
        }
        if n.is_empty() {
            n.push("Mesures comparables. Pour rester juste, fermez les mêmes applications avant chaque mesure.");
        }
        n.join(" ")
    }
}

fn count_running_services() -> i32 {
    #[cfg(windows)]
    {
        let out = Ps::run_quick(
            "@(Get-CimInstance Win32_Service -Filter \"State='Running'\").Count",
        );
        out.trim().parse().unwrap_or(0)
    }
    #[cfg(not(windows))]
    {
        0
    }
}

fn count_processes() -> i32 {
    #[cfg(windows)]
    {
        list_raw_processes().len() as i32
    }
    #[cfg(not(windows))]
    {
        0
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct ProcRow {
    pub name: String,
    pub bytes: i64,
    pub count: usize,
    pub share: f64,
    pub exe_path: Option<String>,
    pub can_reveal: bool,
    pub mem_text: String,
    pub count_text: String,
}

pub struct TopProcesses;

impl TopProcesses {
    pub fn read(n: usize) -> Vec<ProcRow> {
        let mut groups: HashMap<String, (String, i64, usize, Option<String>)> = HashMap::new();
        for (name, ws, path) in list_raw_processes() {
            let key = name.to_ascii_lowercase();
            let entry = groups
                .entry(key)
                .or_insert_with(|| (name.clone(), 0, 0, None));
            entry.1 += ws;
            entry.2 += 1;
            if entry.3.is_none() && path.is_some() {
                entry.3 = path;
            }
        }
        let mut all: Vec<_> = groups.into_values().collect();
        all.sort_by(|a, b| b.1.cmp(&a.1));
        all.truncate(n);
        let max = all.first().map(|x| x.1.max(1) as f64).unwrap_or(1.0);
        all.into_iter()
            .map(|(name, bytes, count, exe_path)| {
                let can_reveal = exe_path
                    .as_deref()
                    .map(|p| Path::new(p).exists())
                    .unwrap_or(false);
                ProcRow {
                    name,
                    bytes,
                    count,
                    share: 100.0 * (bytes as f64) / max,
                    exe_path,
                    can_reveal,
                    mem_text: Fmt::size(bytes),
                    count_text: if count > 1 {
                        format!("{} instances", count)
                    } else {
                        String::new()
                    },
                }
            })
            .collect()
    }
}

#[cfg(windows)]
fn list_raw_processes() -> Vec<(String, i64, Option<String>)> {
    use windows::core::PWSTR;
    use windows::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    use windows::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_FORMAT,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };

    let mut out = Vec::new();
    let Ok(snap) = (unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }) else {
        return out;
    };
    if snap == INVALID_HANDLE_VALUE {
        return out;
    }
    let mut entry = PROCESSENTRY32W {
        dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut ok = unsafe { Process32FirstW(snap, &mut entry) }.is_ok();
    while ok {
        let len = entry
            .szExeFile
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(entry.szExeFile.len());
        let raw_name = String::from_utf16_lossy(&entry.szExeFile[..len]);
        let name = raw_name
            .strip_suffix(".exe")
            .or_else(|| raw_name.strip_suffix(".EXE"))
            .unwrap_or(&raw_name)
            .to_string();

        let mut ws = 0i64;
        let mut path = None;
        if let Ok(h) = unsafe {
            OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, entry.th32ProcessID)
        } {
            let mut pmc = PROCESS_MEMORY_COUNTERS {
                cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
                ..Default::default()
            };
            if unsafe {
                K32GetProcessMemoryInfo(
                    h,
                    &mut pmc,
                    std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
                )
            }
            .as_bool()
            {
                ws = pmc.WorkingSetSize as i64;
            }
            let mut pbuf = [0u16; 520];
            let mut plen = pbuf.len() as u32;
            if unsafe {
                QueryFullProcessImageNameW(
                    h,
                    PROCESS_NAME_FORMAT(0),
                    PWSTR(pbuf.as_mut_ptr()),
                    &mut plen,
                )
            }
            .is_ok()
            {
                path = Some(String::from_utf16_lossy(&pbuf[..plen as usize]));
            }
            unsafe {
                let _ = CloseHandle(h);
            }
        }
        out.push((name, ws, path));
        ok = unsafe { Process32NextW(snap, &mut entry) }.is_ok();
    }
    unsafe {
        let _ = CloseHandle(snap);
    }
    out
}

#[cfg(not(windows))]
fn list_raw_processes() -> Vec<(String, i64, Option<String>)> {
    Vec::new()
}

#[derive(Clone, Debug, Serialize)]
pub struct DiskFact {
    pub key: String,
    pub value: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct DiskHealth {
    pub name: String,
    pub sub: String,
    pub level: String,
    pub verdict: String,
    pub facts: Vec<DiskFact>,
}

pub struct DiskHealthReader;

impl DiskHealthReader {
    const SCRIPT: &'static str = "$l = @(Get-PhysicalDisk | ForEach-Object { $d=$_; $r=$null; try { $r = $d | Get-StorageReliabilityCounter -ErrorAction Stop } catch {}; \
        [pscustomobject]@{Name=$d.FriendlyName;Media=[string]$d.MediaType;Bus=[string]$d.BusType;Size=$d.Size;Health=[string]$d.HealthStatus;HasCounters=($r -ne $null);\
        Temp=$r.Temperature;TempMax=$r.TemperatureMax;Wear=$r.Wear;Hours=$r.PowerOnHours;Starts=$r.StartStopCycleCount;ReadErr=$r.ReadErrorsUncorrected;WriteErr=$r.WriteErrorsUncorrected} }); \
        ConvertTo-Json -Compress -InputObject $l";

    pub fn read() -> Result<Vec<DiskHealth>, String> {
        let (out, err) = Ps::run(Self::SCRIPT, &CancelToken::new());
        if out.is_empty() && !err.is_empty() {
            return Err(err);
        }
        Ok(Self::parse(&out))
    }

    pub fn parse(json: &str) -> Vec<DiskHealth> {
        let mut res = Vec::new();
        let Ok(root) = serde_json::from_str::<serde_json::Value>(json.trim()) else {
            return res;
        };
        let items: Vec<&serde_json::Value> = match &root {
            serde_json::Value::Array(arr) => arr.iter().collect(),
            serde_json::Value::Object(_) => vec![&root],
            _ => Vec::new(),
        };
        for item in items {
            if let Some(obj) = item.as_object() {
                res.push(Self::build(obj));
            }
        }
        res
    }

    fn build(d: &serde_json::Map<String, serde_json::Value>) -> DiskHealth {
        let s = |k: &str| {
            d.get(k)
                .and_then(|v| {
                    v.as_str()
                        .map(|x| x.to_string())
                        .or_else(|| v.as_i64().map(|x| x.to_string()))
                })
                .unwrap_or_default()
        };
        let n = |k: &str| d.get(k).and_then(|v| v.as_i64());

        let media = s("Media");
        let bus = s("Bus");
        let health_text = s("Health");
        let is_hdd = media == "HDD" || media == "3";
        let dtype = if is_hdd {
            "Disque dur"
        } else if bus == "NVMe" || bus == "17" {
            "SSD NVMe"
        } else if media == "SSD" || media == "4" {
            "SSD"
        } else {
            "Type inconnu"
        };
        let size = n("Size");
        let mut facts = Vec::new();
        let mut issues = Vec::new();
        let mut level = "ok".to_string();
        let mut raise = |lvl: &str, msg: &str| {
            issues.push(msg.to_string());
            if lvl == "bad" || level == "ok" {
                level = lvl.to_string();
            }
        };

        let healthy = health_text == "Healthy" || health_text == "0";
        let state_label = if healthy {
            "Sain"
        } else if health_text == "Warning" || health_text == "1" {
            raise("warn", "Windows signale un avertissement sur ce disque.");
            "Avertissement"
        } else if health_text == "Unhealthy" || health_text == "2" {
            raise("bad", "Windows signale ce disque comme défaillant.");
            "Défaillant"
        } else {
            "Inconnu"
        };
        facts.push(DiskFact {
            key: "État selon Windows".into(),
            value: state_label.into(),
        });

        let has_counters = d
            .get("HasCounters")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let temp = n("Temp");
        let temp_max = n("TempMax");
        let wear = n("Wear");
        let hours = n("Hours");
        let rerr = n("ReadErr").unwrap_or(0);
        let werr = n("WriteErr").unwrap_or(0);

        if let Some(t) = temp.filter(|&v| v > 0) {
            let max_s = temp_max
                .filter(|&m| m > 0)
                .map(|m| format!(" (limite {} °C)", m))
                .unwrap_or_default();
            facts.push(DiskFact {
                key: "Température".into(),
                value: format!("{} °C{}", t, max_s),
            });
            if t >= if is_hdd { 55 } else { 70 } {
                raise("warn", "Température élevée : vérifiez la ventilation.");
            }
        }
        if let Some(w) = wear {
            if !is_hdd {
                facts.push(DiskFact {
                    key: "Usure".into(),
                    value: format!("{} %", w),
                });
                if w >= 90 {
                    raise("bad", "SSD en fin de vie : remplacez-le et sauvegardez vos fichiers.");
                } else if w >= 70 {
                    raise("warn", "SSD bien usé : prévoyez son remplacement.");
                }
            }
        }
        if let Some(h) = hours.filter(|&v| v > 0) {
            let years = h as f64 / 8760.0;
            let yr = if years >= 1.0 {
                format!(" ({} ans)", Fmt::fr_dec(years, 1))
            } else {
                String::new()
            };
            facts.push(DiskFact {
                key: "Temps de fonctionnement".into(),
                value: format!("{} h{}", Fmt::fr_int(h), yr),
            });
        }
        if rerr + werr > 0 {
            facts.push(DiskFact {
                key: "Erreurs non corrigées".into(),
                value: (rerr + werr).to_string(),
            });
            raise("warn", "Le disque a rencontré des erreurs : sauvegardez vos fichiers importants.");
        }

        let verdict = if !issues.is_empty() {
            issues.join(" ")
        } else if !has_counters {
            if Os::is_admin() {
                "Aucun problème signalé. Ce disque ne fournit pas de détails d'usure.".into()
            } else {
                "Aucun problème signalé. Température et usure : mode administrateur requis.".into()
            }
        } else {
            "Aucun problème détecté.".into()
        };

        let sub = match size {
            Some(sz) if sz > 0 => format!("{} · {}", dtype, Fmt::size(sz)),
            _ => dtype.to_string(),
        };
        DiskHealth {
            name: s("Name"),
            sub,
            level,
            verdict,
            facts,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct NetAdapterRow {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub speed_text: String,
    pub ip: String,
    pub gateway: String,
    pub dns: Vec<String>,
    pub detail: String,
}

pub struct NetworkSnapshot;

impl NetworkSnapshot {
    pub fn read() -> Vec<NetAdapterRow> {
        #[cfg(not(windows))]
        {
            Vec::new()
        }
        #[cfg(windows)]
        {
            let script = "$l = @(Get-NetAdapter -ErrorAction SilentlyContinue | Where-Object { $_.Status -eq 'Up' -and ($_.PhysicalMediaType -match '802\\.3|802\\.11|Native 802\\.11' -or $_.Name -match 'Ethernet|Wi-Fi|WLAN') } | ForEach-Object { \
                $a=$_; $ip=(Get-NetIPAddress -InterfaceIndex $a.ifIndex -AddressFamily IPv4 -ErrorAction SilentlyContinue | Select-Object -First 1 -ExpandProperty IPAddress); \
                $gw=(Get-NetRoute -InterfaceIndex $a.ifIndex -DestinationPrefix '0.0.0.0/0' -ErrorAction SilentlyContinue | Select-Object -First 1 -ExpandProperty NextHop); \
                $dns=@(Get-DnsClientServerAddress -InterfaceIndex $a.ifIndex -AddressFamily IPv4 -ErrorAction SilentlyContinue | Select-Object -ExpandProperty ServerAddresses); \
                [pscustomobject]@{ Id=$a.InterfaceGuid; Name=$a.Name; IsWifi=($a.PhysicalMediaType -match '802\\.11' -or $a.Name -match 'Wi-Fi|WLAN'); Speed=$a.LinkSpeed; SpeedBps=$a.Speed; Ip=$ip; Gw=$gw; Dns=$dns } }); \
                ConvertTo-Json -Compress -InputObject $l";
            let out = Ps::run_quick(script);
            let mut res = Vec::new();
            let Ok(root) = serde_json::from_str::<serde_json::Value>(&out) else {
                return res;
            };
            let arr: Vec<&serde_json::Value> = match &root {
                serde_json::Value::Array(a) => a.iter().collect(),
                serde_json::Value::Object(_) => vec![&root],
                _ => Vec::new(),
            };
            for item in arr {
                let ip = item.get("Ip").and_then(|v| v.as_str()).unwrap_or("").to_string();
                let gw = item.get("Gw").and_then(|v| v.as_str()).unwrap_or("").to_string();
                if ip.is_empty() && gw.is_empty() {
                    continue;
                }
                let id = item.get("Id").and_then(|v| v.as_str()).unwrap_or("").to_string();
                let name = item.get("Name").and_then(|v| v.as_str()).unwrap_or("").to_string();
                let is_wifi = item.get("IsWifi").and_then(|v| v.as_bool()).unwrap_or(false);
                let bps = item.get("SpeedBps").and_then(|v| v.as_i64()).unwrap_or(0);
                let speed_text = Self::format_speed(bps);
                let kind = if is_wifi { "Wi-Fi" } else { "Ethernet" }.to_string();
                let dns: Vec<String> = item
                    .get("Dns")
                    .and_then(|v| {
                        v.as_array()
                            .map(|a| {
                                a.iter()
                                    .filter_map(|x| x.as_str().map(|s| s.to_string()))
                                    .collect()
                            })
                            .or_else(|| v.as_str().map(|s| vec![s.to_string()]))
                    })
                    .unwrap_or_default();
                let mut detail = format!("{} · {}", kind, speed_text);
                if !ip.is_empty() {
                    detail.push_str(&format!(" · IP {}", ip));
                }
                if !gw.is_empty() {
                    detail.push_str(&format!(" · Passerelle {}", gw));
                }
                res.push(NetAdapterRow {
                    id,
                    name,
                    kind,
                    speed_text,
                    ip,
                    gateway: gw,
                    dns,
                    detail,
                });
            }
            res
        }
    }

    pub fn format_speed(bps: i64) -> String {
        if bps <= 0 {
            return "Vitesse inconnue".to_string();
        }
        if bps >= 1_000_000_000 {
            let g = bps as f64 / 1_000_000_000.0;
            let s = if (g - g.round()).abs() < 0.05 {
                format!("{}", g.round() as i64)
            } else {
                Fmt::fr_dec(g, 1)
            };
            format!("{} Gbit/s", s)
        } else if bps >= 1_000_000 {
            format!("{} Mbit/s", (bps as f64 / 1_000_000.0).round() as i64)
        } else {
            format!("{} kbit/s", (bps as f64 / 1_000.0).round() as i64)
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct CrashRow {
    pub when: String,
    pub kind: String,
    pub detail: String,
    pub level: String,
}

pub struct CrashReader;

impl CrashReader {
    pub fn read_recent(days: i64, max: usize) -> Vec<CrashRow> {
        #[cfg(not(windows))]
        {
            let _ = (days, max);
            Vec::new()
        }
        #[cfg(windows)]
        {
            let ms = days * 86_400 * 1000;
            let xpath = format!(
                "*[System[(EventID=41 and Provider[@Name='Microsoft-Windows-Kernel-Power']) or (EventID=1001 and Provider[@Name='Microsoft-Windows-WER-SystemErrorReporting'])] and System[TimeCreated[timediff(@SystemTime) <= {}]]]",
                ms
            );
            let script = format!(
                "try {{ @(Get-WinEvent -LogName 'System' -FilterXPath {} -MaxEvents {} -ErrorAction Stop | ForEach-Object {{ $_.ToXml() }}) | ConvertTo-Json -Compress }} catch {{ '[]' }}",
                Ps::quote(&xpath),
                max
            );
            let out = Ps::run_quick(&script);
            let mut res = Vec::new();
            match serde_json::from_str::<serde_json::Value>(&out) {
                Ok(serde_json::Value::Array(arr)) => {
                    for v in arr {
                        if let Some(xml) = v.as_str() {
                            if let Some(row) = Self::parse_event_xml(xml) {
                                res.push(row);
                            }
                        }
                    }
                }
                Ok(serde_json::Value::String(xml)) => {
                    if let Some(row) = Self::parse_event_xml(&xml) {
                        res.push(row);
                    }
                }
                Err(e) => Logger::info(&format!("Journal des plantages : {}", e)),
                _ => {}
            }
            res
        }
    }

    pub fn parse_event_xml(xml: &str) -> Option<CrashRow> {
        if xml.trim().is_empty() {
            return None;
        }
        let doc = roxmltree::Document::parse(xml).ok()?;
        let event_id = doc
            .descendants()
            .find(|n| n.has_tag_name("EventID"))
            .and_then(|n| n.text())
            .map(|s| s.trim())?;
        let when = doc
            .descendants()
            .find(|n| n.has_tag_name("TimeCreated"))
            .and_then(|n| n.attribute("SystemTime"))
            .map(Fmt::when)
            .unwrap_or_default();

        if event_id == "1001" {
            let raw = doc
                .descendants()
                .find(|n| n.has_tag_name("Data") && n.attribute("Name") == Some("param1"))
                .and_then(|n| n.text())
                .unwrap_or("")
                .trim();
            let code_word = raw.split_whitespace().next().unwrap_or("");
            return Some(CrashRow {
                when,
                kind: "Écran bleu (BSOD)".to_string(),
                detail: if !code_word.is_empty() {
                    format!("Code d'arrêt : {}", code_word)
                } else {
                    "Arrêt critique enregistré par Windows.".to_string()
                },
                level: "bad".to_string(),
            });
        }
        if event_id == "41" {
            let bug: i64 = doc
                .descendants()
                .find(|n| n.has_tag_name("Data") && n.attribute("Name") == Some("BugcheckCode"))
                .and_then(|n| n.text())
                .and_then(|t| t.trim().parse().ok())
                .unwrap_or(0);
            let has_bug = bug > 0;
            return Some(CrashRow {
                when,
                kind: if has_bug {
                    "Redémarrage après erreur critique"
                } else {
                    "Arrêt imprévu (coupure ou blocage)"
                }
                .to_string(),
                detail: if has_bug {
                    format!("Code Bugcheck : 0x{:X}", bug)
                } else {
                    "Kernel-Power 41 : coupure de courant, bouton maintenu ou plantage matériel."
                        .to_string()
                },
                level: if has_bug { "bad" } else { "warn" }.to_string(),
            });
        }
        None
    }
}
