use chrono::{DateTime, Local, TimeZone, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, LazyLock, Mutex, OnceLock};
use std::time::Duration;

use crate::core::metrics::MetricSnapshot;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Formatage français cohérent (tailles, durées, dates, pluriels).
pub struct Fmt;

impl Fmt {
    pub fn size(bytes: i64) -> String {
        if bytes < 0 {
            return "—".to_string();
        }
        let b = bytes as f64;
        const KB: f64 = 1024.0;
        const MB: f64 = KB * 1024.0;
        const GB: f64 = MB * 1024.0;
        const TB: f64 = GB * 1024.0;
        if b >= TB {
            format!("{} To", Self::fr_dec(b / TB, 1))
        } else if b >= GB {
            format!("{} Go", Self::fr_dec(b / GB, 1))
        } else if b >= MB {
            format!("{} Mo", (b / MB).round() as i64)
        } else if b >= KB {
            format!("{} Ko", (b / KB).round() as i64)
        } else {
            format!("{} o", bytes)
        }
    }

    pub fn fr_dec(v: f64, decimals: usize) -> String {
        let s = format!("{:.*}", decimals, v);
        s.replace('.', ",")
    }

    pub fn fr_int(v: i64) -> String {
        let neg = v < 0;
        let digits = v.unsigned_abs().to_string();
        let mut out = String::with_capacity(digits.len() + digits.len() / 3 + 1);
        if neg {
            out.push('-');
        }
        let len = digits.len();
        for (i, ch) in digits.chars().enumerate() {
            if i > 0 && (len - i) % 3 == 0 {
                out.push('\u{202F}');
            }
            out.push(ch);
        }
        out
    }

    pub fn span(d: Duration) -> String {
        let secs = d.as_secs();
        if secs >= 86_400 {
            let days = secs / 86_400;
            let hours = (secs % 86_400) / 3600;
            format!("{} j {} h", days, hours)
        } else if secs >= 3600 {
            let hours = secs / 3600;
            let mins = (secs % 3600) / 60;
            format!("{} h {} min", hours, mins)
        } else if secs >= 60 {
            let mins = secs / 60;
            let rem = secs % 60;
            format!("{} min {} s", mins, rem)
        } else {
            format!("{} s", secs)
        }
    }

    pub fn n(count: usize, singular: &str, plural: Option<&str>) -> String {
        if count > 1 {
            match plural {
                Some(p) => format!("{} {}", count, p),
                None => format!("{} {}s", count, singular),
            }
        } else {
            format!("{} {}", count, singular)
        }
    }

    #[allow(dead_code)]
    pub fn n_adj(count: usize, singular: &str, adj_s: &str, adj_p: &str) -> String {
        let base = Self::n(count, singular, None);
        format!("{} {}", base, if count > 1 { adj_p } else { adj_s })
    }

    pub fn date_local(dt: DateTime<Local>) -> String {
        const MONTHS: [&str; 12] = [
            "janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.",
            "nov.", "déc.",
        ];
        let m = MONTHS[(dt.format("%m").to_string().parse::<usize>().unwrap_or(1) - 1).min(11)];
        format!("{} {} {}", dt.format("%-d"), m, dt.format("%Y"))
    }

    pub fn datetime_local(dt: DateTime<Local>) -> String {
        format!("{} à {}", Self::date_local(dt), dt.format("%H:%M"))
    }

    pub fn when(iso: &str) -> String {
        if let Ok(dt) = DateTime::parse_from_rfc3339(iso) {
            return Self::datetime_local(dt.with_timezone(&Local));
        }
        if let Ok(dt) = chrono::NaiveDateTime::parse_from_str(
            iso.split('.').next().unwrap_or(iso),
            "%Y-%m-%dT%H:%M:%S",
        ) {
            if let Some(loc) = Local.from_local_datetime(&dt).single() {
                return Self::datetime_local(loc);
            }
        }
        iso.to_string()
    }
}

pub fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(c),
        }
    }
    out
}

/// Dossiers persistants : %LOCALAPPDATA%\OptiTech (ou OPTITECH_DATA pour les tests isolés).
pub struct Paths;

static DATA_DIR: OnceLock<PathBuf> = OnceLock::new();
static LOGS_DIR: OnceLock<PathBuf> = OnceLock::new();

impl Paths {
    pub fn local_app_data() -> PathBuf {
        if let Ok(v) = std::env::var("LOCALAPPDATA") {
            if !v.trim().is_empty() {
                return PathBuf::from(v);
            }
        }
        if let Ok(v) = std::env::var("HOME") {
            return PathBuf::from(v).join(".local").join("share");
        }
        std::env::temp_dir()
    }

    pub fn app_data_roaming() -> PathBuf {
        if let Ok(v) = std::env::var("APPDATA") {
            if !v.trim().is_empty() {
                return PathBuf::from(v);
            }
        }
        Self::local_app_data()
    }

    pub fn program_data() -> PathBuf {
        if let Ok(v) = std::env::var("ProgramData") {
            if !v.trim().is_empty() {
                return PathBuf::from(v);
            }
        }
        PathBuf::from(r"C:\ProgramData")
    }

    pub fn windows_dir() -> PathBuf {
        if let Ok(v) = std::env::var("WINDIR") {
            if !v.trim().is_empty() {
                return PathBuf::from(v);
            }
        }
        PathBuf::from(r"C:\Windows")
    }

    pub fn system32_dir() -> PathBuf {
        Self::windows_dir().join("System32")
    }

    pub fn user_profile() -> PathBuf {
        if let Ok(v) = std::env::var("USERPROFILE") {
            if !v.trim().is_empty() {
                return PathBuf::from(v);
            }
        }
        if let Ok(v) = std::env::var("HOME") {
            return PathBuf::from(v);
        }
        std::env::temp_dir()
    }

    pub fn system_drive() -> String {
        std::env::var("SystemDrive").unwrap_or_else(|_| "C:".to_string())
    }

    pub fn data() -> PathBuf {
        DATA_DIR
            .get_or_init(|| {
                if let Ok(forced) = std::env::var("OPTITECH_DATA") {
                    if !forced.trim().is_empty() {
                        let p = PathBuf::from(forced);
                        let _ = fs::create_dir_all(&p);
                        return p;
                    }
                }
                let local = Self::local_app_data();
                let legacy = local.join("OptiWin");
                let target = local.join("OptiTech");
                Self::migrate_legacy(&legacy, &target);
                let _ = fs::create_dir_all(&target);
                target
            })
            .clone()
    }

    pub fn logs() -> PathBuf {
        LOGS_DIR
            .get_or_init(|| {
                let p = Self::data().join("logs");
                let _ = fs::create_dir_all(&p);
                p
            })
            .clone()
    }

    pub fn exe() -> PathBuf {
        std::env::current_exe().unwrap_or_else(|_| PathBuf::from("OptiTech.exe"))
    }

    /// Migre %LOCALAPPDATA%\OptiWin -> %LOCALAPPDATA%\OptiTech une seule fois si OptiTech n'existe pas encore.
    pub fn migrate_legacy(old_dir: &Path, new_dir: &Path) -> bool {
        if !old_dir.exists() || new_dir.exists() {
            return false;
        }
        fs::rename(old_dir, new_dir).is_ok()
    }
}

/// Journal local quotidien (%LOCALAPPDATA%\OptiTech\logs\optitech-YYYYMMDD.log).
pub struct Logger;

static LOG_GATE: Mutex<()> = Mutex::new(());

impl Logger {
    pub fn info(msg: &str) {
        Self::write("INFO", msg);
    }

    pub fn error(msg: &str) {
        Self::write("ERR ", msg);
    }

    fn write(lvl: &str, msg: &str) {
        let _g = LOG_GATE.lock().ok();
        let now = Local::now();
        let file = Paths::logs().join(format!("optitech-{}.log", now.format("%Y%m%d")));
        if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(file) {
            let _ = writeln!(f, "{} {} {}", now.format("%H:%M:%S"), lvl, msg);
        }
    }
}

/// Informations OS détectées une seule fois au démarrage (avec override --showcase pour les captures).
pub struct OsInfo {
    pub build: i32,
    pub ubr: i32,
    pub product_name: String,
    pub display_version: String,
    pub install_date: Option<DateTime<Local>>,
    pub is_insider: bool,
}

static OS_INFO: LazyLock<OsInfo> = LazyLock::new(OsInfo::detect);
static ADMIN_OVERRIDE: AtomicBool = AtomicBool::new(false);
static REAL_ADMIN: LazyLock<bool> = LazyLock::new(detect_is_admin);

impl OsInfo {
    fn detect() -> Self {
        #[cfg(windows)]
        {
            use crate::core::reg::{Hive, Reg};
            const CV: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
            let build = Reg::get_str(Hive::LocalMachine, CV, "CurrentBuildNumber")
                .and_then(|s| s.trim().parse::<i32>().ok())
                .unwrap_or(0);
            let ubr = Reg::get_i32(Hive::LocalMachine, CV, "UBR").unwrap_or(0);
            let mut name = Reg::get_str(Hive::LocalMachine, CV, "ProductName")
                .unwrap_or_else(|| "Windows".to_string());
            if build >= 22000 {
                name = name.replace("Windows 10", "Windows 11");
            }
            let display_version = Reg::get_str(Hive::LocalMachine, CV, "DisplayVersion")
                .or_else(|| Reg::get_str(Hive::LocalMachine, CV, "ReleaseId"))
                .unwrap_or_default();
            let install_date = Reg::get_i32(Hive::LocalMachine, CV, "InstallDate").and_then(|v| {
                Utc.timestamp_opt(v as u32 as i64, 0)
                    .single()
                    .map(|u| u.with_timezone(&Local))
            });
            let is_insider = Reg::get_str(
                Hive::LocalMachine,
                r"SOFTWARE\Microsoft\WindowsSelfHost\Applicability",
                "BranchName",
            )
            .map(|s| !s.trim().is_empty())
            .unwrap_or(false);
            Self {
                build,
                ubr,
                product_name: name,
                display_version,
                install_date,
                is_insider,
            }
        }
        #[cfg(not(windows))]
        {
            Self {
                build: 26100,
                ubr: 0,
                product_name: "Windows 11 (simulation test)".to_string(),
                display_version: "24H2".to_string(),
                install_date: None,
                is_insider: false,
            }
        }
    }
}

pub struct Os;

impl Os {
    #[allow(dead_code)]
    pub fn info() -> &'static OsInfo {
        &OS_INFO
    }

    pub fn build() -> i32 {
        OS_INFO.build
    }

    pub fn ubr() -> i32 {
        OS_INFO.ubr
    }

    pub fn product_name() -> &'static str {
        &OS_INFO.product_name
    }

    pub fn display_version() -> &'static str {
        &OS_INFO.display_version
    }

    pub fn install_date() -> Option<DateTime<Local>> {
        OS_INFO.install_date
    }

    pub fn is_insider() -> bool {
        OS_INFO.is_insider
    }

    pub fn is_admin() -> bool {
        ADMIN_OVERRIDE.load(Ordering::Relaxed) || *REAL_ADMIN
    }

    pub fn showcase_admin() {
        ADMIN_OVERRIDE.store(true, Ordering::Relaxed);
    }

    pub fn machine_name() -> String {
        std::env::var("COMPUTERNAME")
            .or_else(|_| std::env::var("HOSTNAME"))
            .unwrap_or_else(|_| "PC".to_string())
    }
}

#[cfg(windows)]
fn detect_is_admin() -> bool {
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::Security::{
        GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY,
    };
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return false;
        }
        let mut elev = TOKEN_ELEVATION::default();
        let mut len = 0u32;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            Some(&mut elev as *mut _ as *mut _),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut len,
        )
        .is_ok();
        let _ = CloseHandle(token);
        ok && elev.TokenIsElevated != 0
    }
}

#[cfg(not(windows))]
fn detect_is_admin() -> bool {
    false
}

/// Jeton d'annulation coopératif léger.
#[derive(Clone, Default)]
pub struct CancelToken {
    flag: Arc<AtomicBool>,
}

impl CancelToken {
    pub fn new() -> Self {
        Self {
            flag: Arc::new(AtomicBool::new(false)),
        }
    }
    pub fn cancel(&self) {
        self.flag.store(true, Ordering::SeqCst);
    }
    pub fn is_cancelled(&self) -> bool {
        self.flag.load(Ordering::SeqCst)
    }
    pub fn check(&self) -> Result<(), String> {
        if self.is_cancelled() {
            Err("Opération annulée.".to_string())
        } else {
            Ok(())
        }
    }
    pub fn sleep_ms(&self, ms: u64) -> bool {
        let mut rem = ms;
        while rem > 0 {
            if self.is_cancelled() {
                return false;
            }
            let step = rem.min(100);
            std::thread::sleep(Duration::from_millis(step));
            rem -= step;
        }
        !self.is_cancelled()
    }
}

/// Événement émis en temps réel par un Job vers l'interface WebView2.
#[derive(Clone, Debug, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum JobEvent {
    Status { text: String },
    Detail { text: String },
    Progress { pct: f64 },
    Log { line: String },
}

pub type JobCallback = Arc<dyn Fn(JobEvent) + Send + Sync>;

/// Tâche longue : statut, détail, progression (0..100 ou -1), journal et annulation.
#[derive(Clone)]
pub struct Job {
    pub token: CancelToken,
    callback: Option<JobCallback>,
    summary: Arc<Mutex<String>>,
}

impl Default for Job {
    fn default() -> Self {
        Self::new(None)
    }
}

impl Job {
    pub fn new(callback: Option<JobCallback>) -> Self {
        Self {
            token: CancelToken::new(),
            callback,
            summary: Arc::new(Mutex::new(String::new())),
        }
    }

    pub fn emit(&self, ev: JobEvent) {
        if let Some(cb) = &self.callback {
            cb(ev);
        }
    }

    pub fn log(&self, line: impl Into<String>) {
        let s = line.into();
        if s.is_empty() {
            return;
        }
        Logger::info(&s);
        self.emit(JobEvent::Log { line: s });
    }

    pub fn status(&self, text: impl Into<String>) {
        let s = text.into();
        self.log(format!("› {}", s));
        self.emit(JobEvent::Status { text: s });
        self.detail("");
    }

    pub fn detail(&self, text: impl Into<String>) {
        self.emit(JobEvent::Detail { text: text.into() });
    }

    pub fn progress(&self, pct: f64) {
        self.emit(JobEvent::Progress { pct });
    }

    pub fn set_summary(&self, s: impl Into<String>) {
        if let Ok(mut g) = self.summary.lock() {
            *g = s.into();
        }
    }

    pub fn summary(&self) -> String {
        self.summary.lock().map(|g| g.clone()).unwrap_or_default()
    }

    #[allow(dead_code)]
    pub fn cancel(&self) {
        self.token.cancel();
    }

    pub fn check_cancel(&self) -> Result<(), String> {
        self.token.check()
    }
}

/// Exécution sécurisée de processus système (résolution dans System32 / WindowsApps, décodage UTF-16/UTF-8, arbre tué à l'annulation).
pub struct Proc;

impl Proc {
    /// Résout un outil système par chemin absolu (évite le détournement par un faux binaire à côté d'OptiTech.exe).
    pub fn resolve(exe: &str) -> PathBuf {
        let p = Path::new(exe);
        if p.is_absolute() || exe.contains('\\') || exe.contains('/') {
            return p.to_path_buf();
        }
        let sys = Paths::system32_dir().join(exe);
        if sys.exists() {
            return sys;
        }
        let apps = Paths::local_app_data()
            .join("Microsoft")
            .join("WindowsApps")
            .join(exe);
        if apps.exists() {
            return apps;
        }
        PathBuf::from(exe)
    }

    /// Exécute un programme avec une liste d'arguments, diffuse chaque ligne de stdout/stderr et renvoie le code de retour.
    #[allow(dead_code)]
    pub fn run_args<F>(
        exe: &str,
        args: &[&str],
        on_line: F,
        token: &CancelToken,
        cwd: Option<&Path>,
    ) -> Result<i32, String>
    where
        F: Fn(&str) + Send + Sync,
    {
        let resolved = Self::resolve(exe);
        let mut cmd = Command::new(&resolved);
        cmd.args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if let Some(d) = cwd {
            cmd.current_dir(d);
        } else {
            let sys = Paths::system32_dir();
            if sys.exists() {
                cmd.current_dir(sys);
            }
        }
        #[cfg(windows)]
        cmd.creation_flags(CREATE_NO_WINDOW);

        Self::spawn_and_pump(cmd, on_line, token)
    }

    /// Exécute un programme avec une chaîne d'arguments brute (Windows `raw_arg`) pour préserver la syntaxe exacte des outils Windows (sc, netsh, DISM, winget, bcdedit).
    pub fn run_raw<F>(
        exe: &str,
        raw_args: &str,
        on_line: F,
        token: &CancelToken,
        cwd: Option<&Path>,
    ) -> Result<i32, String>
    where
        F: Fn(&str) + Send + Sync,
    {
        let resolved = Self::resolve(exe);
        let mut cmd = Command::new(&resolved);
        #[cfg(windows)]
        {
            if !raw_args.is_empty() {
                cmd.raw_arg(raw_args);
            }
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        #[cfg(not(windows))]
        {
            for tok in split_shell_args(raw_args) {
                cmd.arg(tok);
            }
        }
        cmd.stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if let Some(d) = cwd {
            cmd.current_dir(d);
        } else {
            let sys = Paths::system32_dir();
            if sys.exists() {
                cmd.current_dir(sys);
            }
        }

        Self::spawn_and_pump(cmd, on_line, token)
    }

    fn spawn_and_pump<F>(mut cmd: Command, on_line: F, token: &CancelToken) -> Result<i32, String>
    where
        F: Fn(&str) + Send + Sync,
    {
        token.check()?;
        let mut child = cmd
            .spawn()
            .map_err(|e| format!("Impossible de lancer le programme : {}", e))?;
        let pid = child.id();
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();

        let killed = Arc::new(AtomicBool::new(false));
        let token_w = token.clone();
        let killed_w = killed.clone();
        let done_flag = Arc::new(AtomicBool::new(false));
        let done_w = done_flag.clone();

        let watcher = std::thread::spawn(move || {
            while !done_w.load(Ordering::Relaxed) {
                if token_w.is_cancelled() {
                    killed_w.store(true, Ordering::SeqCst);
                    kill_process_tree(pid);
                    break;
                }
                std::thread::sleep(Duration::from_millis(80));
            }
        });

        std::thread::scope(|s| {
            let cb = &on_line;
            let h1 = stdout.map(|out| s.spawn(move || pump_stream(out, cb)));
            let h2 = stderr.map(|err| s.spawn(move || pump_stream(err, cb)));
            let status = child.wait();
            done_flag.store(true, Ordering::SeqCst);
            if let Some(h) = h1 {
                let _ = h.join();
            }
            if let Some(h) = h2 {
                let _ = h.join();
            }
            let _ = watcher.join();

            if token.is_cancelled() || killed.load(Ordering::SeqCst) {
                return Err("Opération annulée.".to_string());
            }
            match status {
                Ok(st) => Ok(st.code().unwrap_or(-1)),
                Err(e) => Err(format!("Erreur d'attente du processus : {}", e)),
            }
        })
    }

    pub fn run_checked<F>(
        exe: &str,
        raw_args: &str,
        on_line: F,
        token: &CancelToken,
    ) -> Result<(), String>
    where
        F: Fn(&str) + Send + Sync,
    {
        let last: Mutex<Vec<String>> = Mutex::new(Vec::new());
        let code = Self::run_raw(
            exe,
            raw_args,
            |l| {
                on_line(l);
                if let Ok(mut g) = last.lock() {
                    g.push(l.to_string());
                    if g.len() > 6 {
                        g.remove(0);
                    }
                }
            },
            token,
            None,
        )?;
        if code != 0 {
            let tail = last.lock().map(|g| g.join(" ")).unwrap_or_default();
            let name = Path::new(exe)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or(exe);
            return Err(format!("{} a échoué (code {}) : {}", name, code, tail));
        }
        Ok(())
    }

    pub fn capture(exe: &str, raw_args: &str, token: &CancelToken) -> String {
        let out = Mutex::new(String::new());
        let _ = Self::run_raw(
            exe,
            raw_args,
            |l| {
                if let Ok(mut g) = out.lock() {
                    g.push_str(l);
                    g.push('\n');
                }
            },
            token,
            None,
        );
        out.into_inner().unwrap_or_default()
    }
}

fn kill_process_tree(pid: u32) {
    #[cfg(windows)]
    {
        let mut cmd = Command::new(Proc::resolve("taskkill.exe"));
        cmd.args(["/T", "/F", "/PID", &pid.to_string()])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW);
        let _ = cmd.status();
    }
    #[cfg(not(windows))]
    {
        let _ = Command::new("kill").args(["-9", &pid.to_string()]).status();
    }
}

fn pump_stream<R: std::io::Read, F: Fn(&str)>(mut reader: R, on_line: &F) {
    let mut buf = [0u8; 8192];
    let mut line_bytes: Vec<u8> = Vec::with_capacity(256);
    let mut mode_utf16: Option<bool> = None;

    while let Ok(n) = reader.read(&mut buf) {
        if n == 0 {
            break;
        }
        let chunk = &buf[..n];
        let is_u16 = *mode_utf16.get_or_insert_with(|| looks_utf16(chunk));
        if is_u16 {
            // Décode UTF-16LE (ex. sfc.exe redirigé)
            let mut u16s = Vec::with_capacity(n / 2);
            let mut i = 0;
            while i + 1 < n {
                u16s.push(u16::from_le_bytes([chunk[i], chunk[i + 1]]));
                i += 2;
            }
            let s = String::from_utf16_lossy(&u16s);
            for part in s.split(['\r', '\n']) {
                let clean = part.trim_matches(['\0', '\u{FEFF}']);
                if !clean.is_empty() {
                    on_line(clean);
                }
            }
        } else {
            for &b in chunk {
                if b == b'\r' || b == b'\n' {
                    if !line_bytes.is_empty() {
                        let s = decode_console_bytes(&line_bytes);
                        let clean = s.trim_matches(['\0', '\u{FEFF}']);
                        if !clean.is_empty() {
                            on_line(clean);
                        }
                        line_bytes.clear();
                    }
                } else {
                    line_bytes.push(b);
                }
            }
        }
    }
    if !line_bytes.is_empty() {
        let s = decode_console_bytes(&line_bytes);
        let clean = s.trim_matches(['\0', '\u{FEFF}']);
        if !clean.is_empty() {
            on_line(clean);
        }
    }
}

fn looks_utf16(b: &[u8]) -> bool {
    if b.len() <= 8 {
        return false;
    }
    let zeros = b.iter().skip(1).step_by(2).filter(|&&x| x == 0).count();
    zeros > b.len() / 4
}

fn decode_console_bytes(bytes: &[u8]) -> String {
    if let Ok(s) = std::str::from_utf8(bytes) {
        return s.to_string();
    }
    // Repli CP850/CP1252 courant pour les outils console Windows en français
    bytes
        .iter()
        .map(|&b| match b {
            0x82 => 'é',
            0x85 => 'à',
            0x88 => 'ê',
            0x8A => 'è',
            0x87 => 'ç',
            0x93 => 'ô',
            0x97 => 'ù',
            0x83 => 'â',
            0x8C => 'î',
            0x96 => 'û',
            0x90 => 'É',
            0xB5 => 'Á',
            0xD4 => 'È',
            0xE0..=0xFF => b as char,
            0x00..=0x7F => b as char,
            _ => b as char,
        })
        .collect()
}

#[cfg(not(windows))]
fn split_shell_args(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_q = false;
    for ch in s.chars() {
        match ch {
            '"' => in_q = !in_q,
            ' ' | '\t' if !in_q => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            _ => cur.push(ch),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// Exécution encodée PowerShell (UTF-16LE Base64, jamais écrite sur disque).
pub struct Ps;

impl Ps {
    pub fn quote(s: &str) -> String {
        format!("'{}'", s.replace('\'', "''"))
    }

    pub fn run(script: &str, token: &CancelToken) -> (String, String) {
        #[cfg(not(windows))]
        {
            let _ = (script, token);
            return (String::new(), "PowerShell Windows requis.".to_string());
        }
        #[cfg(windows)]
        {
            use base64::Engine;
            let full = format!(
                "$ProgressPreference='SilentlyContinue';[Console]::OutputEncoding=[Text.Encoding]::UTF8;{}",
                script
            );
            let utf16_bytes: Vec<u8> = full
                .encode_utf16()
                .flat_map(|u| u.to_le_bytes())
                .collect();
            let b64 = base64::engine::general_purpose::STANDARD.encode(utf16_bytes);
            let ps_exe = Paths::system32_dir()
                .join("WindowsPowerShell")
                .join("v1.0")
                .join("powershell.exe");
            let mut cmd = Command::new(ps_exe);
            cmd.args([
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-OutputFormat",
                "Text",
                "-EncodedCommand",
                &b64,
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .creation_flags(CREATE_NO_WINDOW);

            if token.is_cancelled() {
                return (String::new(), "Opération annulée.".to_string());
            }
            let Ok(mut child) = cmd.spawn() else {
                return (String::new(), "Impossible de lancer PowerShell.".to_string());
            };
            let pid = child.id();
            let stdout = child.stdout.take();
            let stderr = child.stderr.take();
            let done = Arc::new(AtomicBool::new(false));
            let done_w = done.clone();
            let tok_w = token.clone();
            let watcher = std::thread::spawn(move || {
                while !done_w.load(Ordering::Relaxed) {
                    if tok_w.is_cancelled() {
                        kill_process_tree(pid);
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(80));
                }
            });

            let mut out_s = String::new();
            let mut err_s = String::new();
            std::thread::scope(|s| {
                let t1 = stdout.map(|mut o| {
                    s.spawn(move || {
                        let mut v = Vec::new();
                        let _ = std::io::Read::read_to_end(&mut o, &mut v);
                        String::from_utf8_lossy(&v).into_owned()
                    })
                });
                let t2 = stderr.map(|mut e| {
                    s.spawn(move || {
                        let mut v = Vec::new();
                        let _ = std::io::Read::read_to_end(&mut e, &mut v);
                        String::from_utf8_lossy(&v).into_owned()
                    })
                });
                let _ = child.wait();
                done.store(true, Ordering::SeqCst);
                if let Some(h) = t1 {
                    out_s = h.join().unwrap_or_default();
                }
                if let Some(h) = t2 {
                    err_s = h.join().unwrap_or_default();
                }
            });
            let _ = watcher.join();
            (out_s.trim().to_string(), err_s.trim().to_string())
        }
    }

    pub fn run_quick(script: &str) -> String {
        Self::run(script, &CancelToken::new()).0
    }
}

/// Entrée d'historique compatible avec le state.json C# existant (PascalCase).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HistoryEntry {
    #[serde(rename = "When", default)]
    pub when: String,
    #[serde(rename = "Id", default)]
    pub id: String,
    #[serde(rename = "Title", default)]
    pub title: String,
    #[serde(rename = "Action", default)]
    pub action: String,
}

/// État persistant : 100 % rétrocompatible avec OptiTech 26.11–26.12.1 (state.json).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct AppState {
    #[serde(rename = "Backups", default)]
    pub backups: HashMap<String, Vec<HashMap<String, String>>>,
    #[serde(rename = "History", default)]
    pub history: Vec<HistoryEntry>,
    #[serde(rename = "Settings", default)]
    pub settings: HashMap<String, String>,
    #[serde(rename = "Metrics", default)]
    pub metrics: Vec<MetricSnapshot>,
}

struct StoreInner {
    path: PathBuf,
    state: AppState,
    batch_depth: usize,
    batch_dirty: bool,
}

static STORE: LazyLock<Mutex<StoreInner>> = LazyLock::new(|| {
    let path = Paths::data().join("state.json");
    let state = load_state_file(&path);
    Mutex::new(StoreInner {
        path,
        state,
        batch_depth: 0,
        batch_dirty: false,
    })
});

fn load_state_file(path: &Path) -> AppState {
    if !path.exists() {
        return AppState::default();
    }
    match fs::read_to_string(path) {
        Ok(txt) => match serde_json::from_str::<AppState>(&txt) {
            Ok(st) => st,
            Err(e) => {
                Logger::error(&format!("state.json illisible : {}", e));
                let bak = path.with_extension(format!("json.corrompu-{}", Utc::now().timestamp()));
                let _ = fs::copy(path, bak);
                AppState::default()
            }
        },
        Err(e) => {
            Logger::error(&format!("Lecture state.json impossible : {}", e));
            AppState::default()
        }
    }
}

impl StoreInner {
    fn save(&mut self) {
        if self.batch_depth > 0 {
            self.batch_dirty = true;
            return;
        }
        self.flush();
    }

    fn flush(&mut self) {
        if let Some(parent) = self.path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let tmp = self.path.with_extension("json.tmp");
        match serde_json::to_string(&self.state) {
            Ok(json) => {
                if let Err(e) = fs::write(&tmp, json.as_bytes()) {
                    Logger::error(&format!("Écriture state.json.tmp impossible : {}", e));
                    return;
                }
                // Sur Windows, rename échoue si la cible existe : on utilise remove+rename en repli.
                if fs::rename(&tmp, &self.path).is_err() {
                    let _ = fs::remove_file(&self.path);
                    if let Err(e) = fs::rename(&tmp, &self.path) {
                        Logger::error(&format!("Remplacement state.json impossible : {}", e));
                        return;
                    }
                }
                self.batch_dirty = false;
            }
            Err(e) => Logger::error(&format!("Sérialisation state.json impossible : {}", e)),
        }
    }
}

pub struct Store;

impl Store {
    pub fn begin_batch() {
        if let Ok(mut g) = STORE.lock() {
            g.batch_depth += 1;
        }
    }

    pub fn end_batch() {
        if let Ok(mut g) = STORE.lock() {
            if g.batch_depth > 0 {
                g.batch_depth -= 1;
            }
            if g.batch_depth == 0 && g.batch_dirty {
                g.flush();
            }
        }
    }

    pub fn has_backup(id: &str) -> bool {
        STORE
            .lock()
            .map(|g| g.state.backups.contains_key(id))
            .unwrap_or(false)
    }

    pub fn get_backup(id: &str) -> Option<Vec<HashMap<String, String>>> {
        STORE
            .lock()
            .ok()
            .and_then(|g| g.state.backups.get(id).cloned())
    }

    pub fn set_backup(id: &str, v: Vec<HashMap<String, String>>) {
        if let Ok(mut g) = STORE.lock() {
            g.state.backups.insert(id.to_string(), v);
            g.save();
        }
    }

    pub fn remove_backup(id: &str) {
        if let Ok(mut g) = STORE.lock() {
            if g.state.backups.remove(id).is_some() {
                g.save();
            }
        }
    }

    pub fn backup_ids() -> Vec<String> {
        STORE
            .lock()
            .map(|g| g.state.backups.keys().cloned().collect())
            .unwrap_or_default()
    }

    pub fn add_history(id: &str, title: &str, action: &str) {
        if let Ok(mut g) = STORE.lock() {
            g.state.history.push(HistoryEntry {
                when: Local::now().to_rfc3339(),
                id: id.to_string(),
                title: title.to_string(),
                action: action.to_string(),
            });
            if g.state.history.len() > 1000 {
                let excess = g.state.history.len() - 1000;
                g.state.history.drain(0..excess);
            }
            g.save();
        }
    }

    pub fn history() -> Vec<HistoryEntry> {
        STORE
            .lock()
            .map(|g| g.state.history.clone())
            .unwrap_or_default()
    }

    pub fn add_metric(m: MetricSnapshot) {
        if let Ok(mut g) = STORE.lock() {
            g.state.metrics.push(m);
            if g.state.metrics.len() > 50 {
                let excess = g.state.metrics.len() - 50;
                g.state.metrics.drain(0..excess);
            }
            g.save();
        }
    }

    pub fn metrics() -> Vec<MetricSnapshot> {
        STORE
            .lock()
            .map(|g| g.state.metrics.clone())
            .unwrap_or_default()
    }

    pub fn clear_metrics() {
        if let Ok(mut g) = STORE.lock() {
            g.state.metrics.clear();
            g.save();
        }
    }

    pub fn setting(k: &str) -> Option<String> {
        STORE
            .lock()
            .ok()
            .and_then(|g| g.state.settings.get(k).cloned())
    }

    #[allow(dead_code)]
    pub fn setting_or(k: &str, def: &str) -> String {
        Self::setting(k).unwrap_or_else(|| def.to_string())
    }

    pub fn set_setting(k: &str, v: Option<&str>) {
        if let Ok(mut g) = STORE.lock() {
            match v {
                Some(val) => {
                    g.state.settings.insert(k.to_string(), val.to_string());
                }
                None => {
                    g.state.settings.remove(k);
                }
            }
            g.save();
        }
    }
}

/// Appels Win32 natifs (broadcast WM_SETTINGCHANGE, GetTickCount64, ouverture URL/fichier).
pub struct Native;

impl Native {
    pub fn broadcast_setting_change() {
        #[cfg(windows)]
        {
            use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
            use windows::Win32::UI::WindowsAndMessaging::{
                SendMessageTimeoutW, HWND_BROADCAST, SMTO_ABORTIFHUNG, WM_SETTINGCHANGE,
            };
            for msg in ["ImmersiveColorSet", "Environment"] {
                let wide: Vec<u16> = msg.encode_utf16().chain(std::iter::once(0)).collect();
                let mut res = 0usize;
                unsafe {
                    let _ = SendMessageTimeoutW(
                        HWND(HWND_BROADCAST.0),
                        WM_SETTINGCHANGE,
                        WPARAM(0),
                        LPARAM(wide.as_ptr() as isize),
                        SMTO_ABORTIFHUNG,
                        500,
                        Some(&mut res),
                    );
                }
            }
        }
    }

    pub fn uptime_ms() -> u64 {
        #[cfg(windows)]
        {
            use windows::Win32::System::SystemInformation::GetTickCount64;
            unsafe { GetTickCount64() }
        }
        #[cfg(not(windows))]
        {
            3_600_000
        }
    }

    pub fn open_shell(target: &str) -> Result<(), String> {
        #[cfg(windows)]
        {
            use windows::core::PCWSTR;
            use windows::Win32::UI::Shell::ShellExecuteW;
            use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
            let op: Vec<u16> = "open\0".encode_utf16().collect();
            let file: Vec<u16> = target.encode_utf16().chain(std::iter::once(0)).collect();
            let ret = unsafe {
                ShellExecuteW(
                    None,
                    PCWSTR(op.as_ptr()),
                    PCWSTR(file.as_ptr()),
                    PCWSTR::null(),
                    PCWSTR::null(),
                    SW_SHOWNORMAL,
                )
            };
            if (ret.0 as isize) <= 32 {
                return Err(format!("Impossible d'ouvrir {}", target));
            }
            Ok(())
        }
        #[cfg(not(windows))]
        {
            let _ = target;
            Ok(())
        }
    }

    pub fn launch_exe(path: &Path, args: Option<&str>, runas: bool) -> Result<(), String> {
        #[cfg(windows)]
        {
            use windows::core::PCWSTR;
            use windows::Win32::UI::Shell::ShellExecuteW;
            use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
            let verb_str = if runas { "runas\0" } else { "open\0" };
            let verb: Vec<u16> = verb_str.encode_utf16().collect();
            let file: Vec<u16> = path
                .to_string_lossy()
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect();
            let params: Vec<u16> = args
                .unwrap_or("")
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect();
            let dir_str = path
                .parent()
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default();
            let dir: Vec<u16> = dir_str.encode_utf16().chain(std::iter::once(0)).collect();
            let ret = unsafe {
                ShellExecuteW(
                    None,
                    PCWSTR(verb.as_ptr()),
                    PCWSTR(file.as_ptr()),
                    if args.is_some() {
                        PCWSTR(params.as_ptr())
                    } else {
                        PCWSTR::null()
                    },
                    if !dir_str.is_empty() {
                        PCWSTR(dir.as_ptr())
                    } else {
                        PCWSTR::null()
                    },
                    SW_SHOWNORMAL,
                )
            };
            if (ret.0 as isize) <= 32 {
                return Err(format!("Impossible de lancer {}", path.display()));
            }
            Ok(())
        }
        #[cfg(not(windows))]
        {
            let _ = (path, args, runas);
            Ok(())
        }
    }

    pub fn reveal_in_explorer(path: &Path) {
        if !path.exists() {
            return;
        }
        #[cfg(windows)]
        {
            let mut cmd = Command::new("explorer.exe");
            cmd.raw_arg(format!("/select,\"{}\"", path.display()));
            let _ = cmd.spawn();
        }
    }
}

/// Compteur séquentiel léger pour identifiants uniques sans crate uuid.
static SEQ: AtomicU32 = AtomicU32::new(1);

pub fn unique_suffix() -> String {
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let ts = Utc::now().timestamp_nanos_opt().unwrap_or(0) as u64;
    format!("{:x}-{:x}-{}", std::process::id(), ts & 0xFFFF_FFFF, n)
}

/// Lecture d'un flux ligne par ligne avec troncature sécurisée.
#[allow(dead_code)]
pub fn read_lines_vec<R: std::io::Read>(r: R) -> Vec<String> {
    BufReader::new(r)
        .lines()
        .map_while(Result::ok)
        .collect()
}
