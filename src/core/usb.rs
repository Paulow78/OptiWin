use chrono::Local;
use regex::Regex;
use serde::{Deserialize, Serialize};
use sha1::Sha1;
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};
use url::Url;

use crate::core::apps::AppsCatalog;
use crate::core::common::{
    unique_suffix, xml_escape, CancelToken, Fmt, Job, Os, Paths, Proc, Ps, Store,
};
#[cfg(windows)]
use crate::core::common::Logger;
use crate::core::github_tools::GitHubTools;
use crate::core::sysinfo::{Insight, SysInfo};
use crate::core::tools::Tools;

// ─────────────────────────── Disks (USB/SD whitelist) ───────────────────────────

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct UsbDisk {
    pub index: i32,
    pub model: String,
    pub pnp: String,
    pub bus: String,
    pub size: i64,
    pub sector_size: i32,
    pub is_external_drive: bool,
    pub letters: Vec<String>,
    pub device: String,
    pub display: String,
}

pub struct Disks;

impl Disks {
    pub fn disk_number_of(letter: char) -> i32 {
        #[cfg(not(windows))]
        {
            let _ = letter;
            -1
        }
        #[cfg(windows)]
        {
            use windows::core::PCWSTR;
            use windows::Win32::Foundation::CloseHandle;
            use windows::Win32::Storage::FileSystem::{
                CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE,
                OPEN_EXISTING,
            };
            use windows::Win32::System::Ioctl::{
                IOCTL_STORAGE_GET_DEVICE_NUMBER, STORAGE_DEVICE_NUMBER,
            };
            use windows::Win32::System::IO::DeviceIoControl;

            let name: Vec<u16> = format!("\\\\.\\{}:", letter)
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect();
            let Ok(h) = (unsafe {
                CreateFileW(
                    PCWSTR(name.as_ptr()),
                    0,
                    FILE_SHARE_READ | FILE_SHARE_WRITE,
                    None,
                    OPEN_EXISTING,
                    FILE_FLAGS_AND_ATTRIBUTES(0),
                    None,
                )
            }) else {
                return -1;
            };
            let mut sdn = STORAGE_DEVICE_NUMBER::default();
            let mut ret = 0u32;
            let ok = unsafe {
                DeviceIoControl(
                    h,
                    IOCTL_STORAGE_GET_DEVICE_NUMBER,
                    None,
                    0,
                    Some(&mut sdn as *mut _ as *mut _),
                    std::mem::size_of::<STORAGE_DEVICE_NUMBER>() as u32,
                    Some(&mut ret),
                    None,
                )
            }
            .is_ok();
            unsafe {
                let _ = CloseHandle(h);
            }
            if ok {
                sdn.DeviceNumber as i32
            } else {
                -1
            }
        }
    }

    fn protected_disks() -> HashSet<i32> {
        let mut set = HashSet::new();
        let paths = [
            Some(Paths::system_drive()),
            Some(Paths::windows_dir().to_string_lossy().into_owned()),
            std::env::var("ProgramFiles").ok(),
            Some(Paths::exe().to_string_lossy().into_owned()),
        ];
        for p in paths.into_iter().flatten() {
            if let Some(ch) = p.chars().next() {
                let n = Self::disk_number_of(ch);
                if n >= 0 {
                    set.insert(n);
                }
            }
        }
        set
    }

    pub fn list(include_external: bool) -> Vec<UsbDisk> {
        #[cfg(not(windows))]
        {
            let _ = include_external;
            Vec::new()
        }
        #[cfg(windows)]
        {
            let prot = Self::protected_disks();
            if prot.is_empty() {
                Logger::error("Disque système non identifié : liste USB vide par sécurité.");
                return Vec::new();
            }
            let script = "$msft = @{}; Get-Disk -ErrorAction SilentlyContinue | ForEach-Object { $msft[[int]$_.Number] = $_ }; \
                $l = @(Get-CimInstance Win32_DiskDrive -ErrorAction SilentlyContinue | ForEach-Object { \
                  $d=$_; $idx=[int]$d.Index; $m=$msft[$idx]; \
                  $parts = @(Get-Partition -DiskNumber $idx -ErrorAction SilentlyContinue | Where-Object { $_.DriveLetter } | ForEach-Object { ([string]$_.DriveLetter) + ':' }); \
                  [pscustomobject]@{ Index=$idx; Model=$d.Model; Size=$d.Size; Iface=$d.InterfaceType; Media=$d.MediaType; Pnp=$d.PNPDeviceID; Sector=$d.BytesPerSector; \
                    Bus=if($m){[string]$m.BusType}else{''}; IsBoot=if($m){[bool]$m.IsBoot}else{$false}; IsSystem=if($m){[bool]$m.IsSystem}else{$false}; Letters=$parts } }); \
                ConvertTo-Json -Compress -InputObject $l";
            let out = Ps::run_quick(script);
            let Ok(root) = serde_json::from_str::<serde_json::Value>(&out) else {
                return Vec::new();
            };
            let arr: Vec<&serde_json::Value> = match &root {
                serde_json::Value::Array(a) => a.iter().collect(),
                serde_json::Value::Object(_) => vec![&root],
                _ => Vec::new(),
            };
            let mut res = Vec::new();
            for item in arr {
                let idx = item.get("Index").and_then(|v| v.as_i64()).unwrap_or(-1) as i32;
                let size = item.get("Size").and_then(|v| v.as_i64()).unwrap_or(0);
                if idx < 0 || size <= 0 || prot.contains(&idx) {
                    continue;
                }
                if item.get("IsBoot").and_then(|v| v.as_bool()).unwrap_or(false)
                    || item.get("IsSystem").and_then(|v| v.as_bool()).unwrap_or(false)
                {
                    continue;
                }
                let iface = item.get("Iface").and_then(|v| v.as_str()).unwrap_or("");
                let media = item.get("Media").and_then(|v| v.as_str()).unwrap_or("");
                let bus = item.get("Bus").and_then(|v| v.as_str()).unwrap_or("");
                let removable = media.to_ascii_lowercase().contains("removable");
                let is_usb_bus = matches!(bus, "USB" | "SD" | "MMC" | "7" | "12" | "13")
                    || iface.eq_ignore_ascii_case("USB");
                if !(is_usb_bus || (bus.is_empty() && removable)) {
                    continue;
                }
                let is_ext = !removable;
                if is_ext && !include_external {
                    continue;
                }
                let letters: Vec<String> = item
                    .get("Letters")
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
                if letters
                    .iter()
                    .any(|l| Path::new(&format!("{}\\Windows\\System32\\ntoskrnl.exe", l)).exists())
                {
                    continue;
                }
                if letters.iter().any(|l| {
                    l.chars()
                        .next()
                        .map(|c| prot.contains(&Self::disk_number_of(c)))
                        .unwrap_or(false)
                }) {
                    continue;
                }
                let model = item
                    .get("Model")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Disque USB")
                    .trim()
                    .to_string();
                let pnp = item.get("Pnp").and_then(|v| v.as_str()).unwrap_or("").to_string();
                let sector = item.get("Sector").and_then(|v| v.as_i64()).unwrap_or(512).max(512) as i32;
                let bus_label = if bus == "SD" || bus == "12" {
                    "SD"
                } else if bus == "MMC" || bus == "13" {
                    "MMC"
                } else {
                    "USB"
                }
                .to_string();
                let l_txt = if letters.is_empty() {
                    String::new()
                } else {
                    format!(" ({})", letters.join(", "))
                };
                let display = format!(
                    "{}{} — {}{}",
                    model,
                    l_txt,
                    Fmt::size(size),
                    if is_ext { " — disque externe" } else { "" }
                );
                res.push(UsbDisk {
                    index: idx,
                    model,
                    pnp,
                    bus: bus_label,
                    size,
                    sector_size: sector,
                    is_external_drive: is_ext,
                    letters,
                    device: format!(r"\\.\PhysicalDrive{}", idx),
                    display,
                });
            }
            res.sort_by(|a, b| {
                a.is_external_drive
                    .cmp(&b.is_external_drive)
                    .then_with(|| a.index.cmp(&b.index))
            });
            res
        }
    }

    pub fn revalidate(d: &UsbDisk) -> Result<(), String> {
        let now = Self::list(true).into_iter().find(|x| x.index == d.index);
        match now {
            Some(x) if x.size == d.size && x.pnp.eq_ignore_ascii_case(&d.pnp) => Ok(()),
            _ => Err("Le périphérique a changé depuis sa sélection. Rien n'a été effacé. Actualisez la liste et recommencez.".to_string()),
        }
    }

    pub fn free_letter() -> Result<String, String> {
        let used: HashSet<char> = SysInfo::list_ready_drives()
            .into_iter()
            .filter_map(|(r, _, _, _)| r.chars().next().map(|c| c.to_ascii_uppercase()))
            .collect();
        for c in ('H'..='Z').rev() {
            if !used.contains(&c) {
                return Ok(c.to_string());
            }
        }
        Err("Aucune lettre de lecteur libre.".to_string())
    }

    pub fn diskpart_script(index: i32, gpt: bool, disk_size: i64, letter: &str, label: &str) -> String {
        let size = if disk_size > 32_000i64 * 1000 * 1000 {
            " size=32000"
        } else {
            ""
        };
        let active = if gpt { "" } else { "active\r\n" };
        format!(
            "select disk {}\r\nclean\r\nconvert {}\r\ncreate partition primary{}\r\nselect partition 1\r\n{}format fs=fat32 quick label=\"{}\"\r\nassign letter={}\r\nexit\r\n",
            index,
            if gpt { "gpt" } else { "mbr" },
            size,
            active,
            label,
            letter
        )
    }

    pub fn wipe_script(index: i32) -> String {
        format!("select disk {}\r\nclean\r\nexit\r\n", index)
    }

    pub fn run_diskpart(script: &str, job: &Job) -> Result<(), String> {
        let path = std::env::temp_dir().join(format!("optitech-dp-{}.txt", unique_suffix()));
        fs::write(&path, script.as_bytes()).map_err(|e| e.to_string())?;
        let mut last = String::new();
        for _ in 0..3 {
            match Proc::run_checked(
                "diskpart.exe",
                &format!("/s \"{}\"", path.display()),
                |l| job.log(l),
                &job.token,
            ) {
                Ok(()) => {
                    let _ = fs::remove_file(&path);
                    return Ok(());
                }
                Err(e) => {
                    if job.token.is_cancelled() {
                        let _ = fs::remove_file(&path);
                        return Err(e);
                    }
                    last = e;
                    job.log("Nouvel essai de préparation du disque...");
                    std::thread::sleep(Duration::from_millis(2500));
                }
            }
        }
        let _ = fs::remove_file(&path);
        Err(format!(
            "Préparation du disque impossible. La clé est peut-être protégée en écriture. {}",
            last
        ))
    }
}

// ─────────────────────────── ISO Probe / Mount / RawImage / IsoBuilder ───────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum IsoKind {
    Unknown,
    Windows,
    Hybrid,
}

#[derive(Clone, Debug, Serialize)]
pub struct IsoInfo {
    pub path: String,
    pub label: String,
    pub size: i64,
    pub has_udf: bool,
    pub has_el_torito: bool,
    pub has_iso9660: bool,
    pub has_mbr_code: bool,
    pub kind: IsoKind,
    pub description: String,
}

pub struct IsoProbe;

impl IsoProbe {
    const SECTOR: usize = 2048;

    pub fn inspect(path: &Path) -> Result<IsoInfo, String> {
        let size = fs::metadata(path).map_err(|e| e.to_string())?.len() as i64;
        let mut f = File::open(path).map_err(|e| e.to_string())?;
        let mut head = [0u8; 512];
        let _ = f.read(&mut head);
        let has_mbr_code =
            head[510] == 0x55 && head[511] == 0xAA && head[..440].iter().any(|&b| b != 0);

        let mut has_iso9660 = false;
        let mut has_el_torito = false;
        let mut has_udf = false;
        let mut label = String::new();
        let mut buf = [0u8; Self::SECTOR];

        for s in 16..40u64 {
            use std::io::Seek;
            if f.seek(std::io::SeekFrom::Start(s * Self::SECTOR as u64))
                .is_err()
            {
                break;
            }
            if f.read_exact(&mut buf).is_err() {
                break;
            }
            let id = &buf[1..6];
            if id == b"CD001" {
                has_iso9660 = true;
                if buf[0] == 1 && label.is_empty() {
                    label = String::from_utf8_lossy(&buf[40..72])
                        .trim_matches(|c: char| c.is_whitespace() || c == '\0')
                        .to_string();
                }
                if buf[0] == 0 && &buf[7..16] == b"EL TORITO" {
                    has_el_torito = true;
                }
            }
            if id == b"NSR02" || id == b"NSR03" {
                has_udf = true;
            }
        }
        let kind = if has_mbr_code {
            IsoKind::Hybrid
        } else if has_udf {
            IsoKind::Windows
        } else {
            IsoKind::Unknown
        };
        let mut desc = match kind {
            IsoKind::Windows => "Image Windows probable",
            IsoKind::Hybrid => "Image hybride (Linux ou outil de secours)",
            IsoKind::Unknown => "Type d'image non reconnu",
        }
        .to_string();
        if !label.is_empty() {
            desc.push_str(&format!(" — « {} »", label));
        }
        desc.push_str(&format!(" — {}", Fmt::size(size)));

        Ok(IsoInfo {
            path: path.to_string_lossy().into_owned(),
            label,
            size,
            has_udf,
            has_el_torito,
            has_iso9660,
            has_mbr_code,
            kind,
            description: desc,
        })
    }
}

pub struct MountedIso {
    iso: String,
    was_attached: bool,
    pub root: PathBuf,
}

impl MountedIso {
    pub fn mount(iso: &str, job: &Job) -> Result<Self, String> {
        job.status("Montage de l'image");
        let (attached, _) = Ps::run(
            &format!("(Get-DiskImage -ImagePath {}).Attached", Ps::quote(iso)),
            &job.token,
        );
        let was_attached = attached.trim().eq_ignore_ascii_case("True");
        let cmd = if was_attached {
            format!(
                "$i = Get-DiskImage -ImagePath {}; ($i | Get-Volume).DriveLetter",
                Ps::quote(iso)
            )
        } else {
            format!(
                "$i = Mount-DiskImage -ImagePath {} -StorageType ISO -PassThru -ErrorAction Stop; Start-Sleep -Milliseconds 800; ($i | Get-Volume).DriveLetter",
                Ps::quote(iso)
            )
        };
        let (o, err) = Ps::run(&cmd, &job.token);
        let letter = o
            .lines()
            .map(|l| l.trim())
            .filter(|l| !l.is_empty())
            .last()
            .and_then(|l| l.chars().next())
            .filter(|c| c.is_ascii_alphabetic())
            .ok_or_else(|| format!("Impossible de monter l'image. {}", err))?;
        Ok(Self {
            iso: iso.to_string(),
            was_attached,
            root: PathBuf::from(format!("{}:\\", letter)),
        })
    }
}

impl Drop for MountedIso {
    fn drop(&mut self) {
        if !self.was_attached {
            let _ = Ps::run_quick(&format!(
                "Dismount-DiskImage -ImagePath {} | Out-Null",
                Ps::quote(&self.iso)
            ));
        }
    }
}

pub struct RawImage;

impl RawImage {
    pub fn write(src: &Path, device: &str, job: &Job, verify: bool) -> Result<(), String> {
        #[cfg(not(windows))]
        {
            let _ = (src, device, job, verify);
            Err("Écriture brute réservée à Windows.".to_string())
        }
        #[cfg(windows)]
        {
            use windows::core::PCWSTR;
            use windows::Win32::Foundation::CloseHandle;
            use windows::Win32::Storage::FileSystem::{
                CreateFileW, FlushFileBuffers, ReadFile, SetFilePointerEx, WriteFile,
                FILE_BEGIN, FILE_FLAGS_AND_ATTRIBUTES, FILE_FLAG_NO_BUFFERING,
                FILE_FLAG_WRITE_THROUGH, FILE_GENERIC_READ, FILE_GENERIC_WRITE, FILE_SHARE_READ,
                FILE_SHARE_WRITE, OPEN_EXISTING,
            };
            use windows::Win32::System::Memory::{
                VirtualAlloc, VirtualFree, MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_READWRITE,
            };

            const CHUNK: usize = 1 << 20;
            const ALIGN: usize = 4096;
            let len = fs::metadata(src).map_err(|e| e.to_string())?.len() as i64;
            let mem = unsafe {
                VirtualAlloc(None, CHUNK, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE)
            };
            if mem.is_null() {
                return Err("Allocation mémoire impossible.".to_string());
            }
            struct MemGuard(*mut core::ffi::c_void);
            impl Drop for MemGuard {
                fn drop(&mut self) {
                    unsafe {
                        let _ = VirtualFree(self.0, 0, MEM_RELEASE);
                    }
                }
            }
            let _mg = MemGuard(mem);

            let dev_w: Vec<u16> = device.encode_utf16().chain(std::iter::once(0)).collect();
            let h = unsafe {
                CreateFileW(
                    PCWSTR(dev_w.as_ptr()),
                    (FILE_GENERIC_READ | FILE_GENERIC_WRITE).0,
                    FILE_SHARE_READ | FILE_SHARE_WRITE,
                    None,
                    OPEN_EXISTING,
                    FILE_FLAGS_AND_ATTRIBUTES(FILE_FLAG_NO_BUFFERING.0 | FILE_FLAG_WRITE_THROUGH.0),
                    None,
                )
            }
            .map_err(|e| format!("Accès au périphérique refusé ({}).", e))?;

            struct HGuard(windows::Win32::Foundation::HANDLE);
            impl Drop for HGuard {
                fn drop(&mut self) {
                    unsafe {
                        let _ = CloseHandle(self.0);
                    }
                }
            }
            let hg = HGuard(h);

            let mut f = File::open(src).map_err(|e| e.to_string())?;
            let mut sha_w = Sha256::new();
            let mut written = 0i64;
            let started = Instant::now();
            let buf_slice = unsafe { std::slice::from_raw_parts_mut(mem as *mut u8, CHUNK) };

            job.status("Écriture de l'image");
            while written < len {
                job.check_cancel()?;
                let mut n = 0usize;
                while n < CHUNK {
                    let r = f.read(&mut buf_slice[n..]).map_err(|e| e.to_string())?;
                    if r == 0 {
                        break;
                    }
                    n += r;
                }
                if n == 0 {
                    break;
                }
                sha_w.update(&buf_slice[..n]);
                let rounded = (n + ALIGN - 1) / ALIGN * ALIGN;
                if rounded > n {
                    buf_slice[n..rounded].fill(0);
                }
                let mut done = 0u32;
                unsafe { WriteFile(hg.0, Some(&buf_slice[..rounded]), Some(&mut done), None) }
                    .map_err(|e| {
                        format!(
                            "Échec d'écriture à {} ({}). La clé est peut-être défectueuse ou protégée.",
                            Fmt::size(written),
                            e
                        )
                    })?;
                if done as usize != rounded {
                    return Err(format!("Écriture incomplète à {}.", Fmt::size(written)));
                }
                written += n as i64;
                report_speed(job, written, len, started, if verify { 0.7 } else { 1.0 }, 0.0);
            }
            let expected = sha_w.finalize();
            unsafe {
                let _ = FlushFileBuffers(hg.0);
            }
            if !verify {
                return Ok(());
            }

            job.status("Relecture et vérification");
            let mut pos = 0i64;
            unsafe { SetFilePointerEx(hg.0, 0, Some(&mut pos), FILE_BEGIN) }
                .map_err(|_| "Relecture impossible.".to_string())?;
            let started = Instant::now();
            let mut sha_r = Sha256::new();
            let mut read = 0i64;
            while read < len {
                job.check_cancel()?;
                let rem = (len - read) as usize;
                let want = CHUNK.min((rem + ALIGN - 1) / ALIGN * ALIGN);
                let mut done = 0u32;
                unsafe { ReadFile(hg.0, Some(&mut buf_slice[..want]), Some(&mut done), None) }
                    .map_err(|e| format!("Échec de relecture à {} ({}).", Fmt::size(read), e))?;
                if done == 0 {
                    return Err(format!("Relecture interrompue à {}.", Fmt::size(read)));
                }
                let useful = (done as usize).min(rem);
                sha_r.update(&buf_slice[..useful]);
                read += useful as i64;
                report_speed(job, read, len, started, 0.3, 0.7);
            }
            if sha_r.finalize() != expected {
                return Err("La vérification a échoué : ce qui a été relu diffère de l'image. La clé USB n'est pas fiable.".to_string());
            }
            job.log("Vérification réussie : les données relues sont identiques à l'image.");
            Ok(())
        }
    }

    pub fn refresh_disk(device: &str) {
        #[cfg(windows)]
        {
            use windows::core::PCWSTR;
            use windows::Win32::Foundation::CloseHandle;
            use windows::Win32::Storage::FileSystem::{
                CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_GENERIC_READ, FILE_GENERIC_WRITE,
                FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
            };
            use windows::Win32::System::Ioctl::IOCTL_DISK_UPDATE_PROPERTIES;
            use windows::Win32::System::IO::DeviceIoControl;
            let w: Vec<u16> = device.encode_utf16().chain(std::iter::once(0)).collect();
            if let Ok(h) = unsafe {
                CreateFileW(
                    PCWSTR(w.as_ptr()),
                    (FILE_GENERIC_READ | FILE_GENERIC_WRITE).0,
                    FILE_SHARE_READ | FILE_SHARE_WRITE,
                    None,
                    OPEN_EXISTING,
                    FILE_FLAGS_AND_ATTRIBUTES(0),
                    None,
                )
            } {
                let mut ret = 0u32;
                unsafe {
                    let _ = DeviceIoControl(
                        h,
                        IOCTL_DISK_UPDATE_PROPERTIES,
                        None,
                        0,
                        None,
                        0,
                        Some(&mut ret),
                        None,
                    );
                    let _ = CloseHandle(h);
                }
            }
        }
        #[cfg(not(windows))]
        {
            let _ = device;
        }
    }

    pub fn flush_volume(letter: &str) {
        #[cfg(windows)]
        {
            use windows::core::PCWSTR;
            use windows::Win32::Foundation::CloseHandle;
            use windows::Win32::Storage::FileSystem::{
                CreateFileW, FlushFileBuffers, FILE_FLAGS_AND_ATTRIBUTES, FILE_GENERIC_READ,
                FILE_GENERIC_WRITE, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
            };
            let ch = letter.trim_end_matches([':', '\\']);
            let w: Vec<u16> = format!("\\\\.\\{}:", ch)
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect();
            if let Ok(h) = unsafe {
                CreateFileW(
                    PCWSTR(w.as_ptr()),
                    (FILE_GENERIC_READ | FILE_GENERIC_WRITE).0,
                    FILE_SHARE_READ | FILE_SHARE_WRITE,
                    None,
                    OPEN_EXISTING,
                    FILE_FLAGS_AND_ATTRIBUTES(0),
                    None,
                )
            } {
                unsafe {
                    let _ = FlushFileBuffers(h);
                    let _ = CloseHandle(h);
                }
            }
        }
        #[cfg(not(windows))]
        {
            let _ = letter;
        }
    }
}

fn report_speed(job: &Job, done: i64, total: i64, start: Instant, weight: f64, offset: f64) {
    job.progress((offset + weight * (done as f64) / (total.max(1) as f64)) * 100.0);
    let sec = start.elapsed().as_secs_f64();
    if sec > 0.5 {
        let speed = done as f64 / sec;
        let rem = Duration::from_secs_f64(((total - done).max(0) as f64) / speed.max(1.0));
        job.detail(format!("{}/s — reste {}", Fmt::size(speed as i64), Fmt::span(rem)));
    }
}

/// Création d'ISO UDF bootable BIOS+UEFI via IMAPI2 (intégré à Windows, sans oscdimg ni ADK).
pub struct IsoBuilder;

impl IsoBuilder {
    pub fn safe_label(s: &str) -> String {
        let clean: String = s
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
            .take(32)
            .collect();
        if clean.is_empty() {
            "OPTITECH".to_string()
        } else {
            clean
        }
    }

    pub fn create(
        src_dir: &Path,
        iso_path: &Path,
        label: &str,
        no_prompt: bool,
        job: &Job,
    ) -> Result<(), String> {
        job.status("Création de l'image ISO (IMAPI2)");
        job.progress(-1.0);
        let safe_lbl = Self::safe_label(label);
        let script = format!(
            r#"$ErrorActionPreference='Stop'
$src = {src}
$out = {out}
$lbl = {lbl}
$noPrompt = {np}
Add-Type -TypeDefinition @"
using System;
using System.IO;
using System.Runtime.InteropServices;
using System.Runtime.InteropServices.ComTypes;
public static class OptiImapi {{
    [DllImport("shlwapi", CharSet=CharSet.Unicode, PreserveSig=false)]
    public static extern void SHCreateStreamOnFileEx(string file, uint mode, uint attrs, bool create, IStream tmpl, out IStream s);
    public static void Save(object comStream, string dest) {{
        var s = (IStream)comStream;
        var buf = new byte[1<<20];
        var read = Marshal.AllocHGlobal(4);
        try {{
            Directory.CreateDirectory(Path.GetDirectoryName(dest));
            using (var o = File.Create(dest)) {{
                while (true) {{
                    s.Read(buf, buf.Length, read);
                    int n = Marshal.ReadInt32(read);
                    if (n <= 0) break;
                    o.Write(buf, 0, n);
                }}
            }}
        }} finally {{ Marshal.FreeHGlobal(read); }}
    }}
    public static object Open(string p) {{ IStream s; SHCreateStreamOnFileEx(p, 0x20, 0, false, null, out s); return new UnknownWrapper(s); }}
}}
"@
$fs = New-Object -ComObject IMAPI2FS.MsftFileSystemImage
$fs.FileSystemsToCreate = 4
$fs.UDFRevision = 0x102
$fs.FreeMediaBlocks = 0
$fs.VolumeName = $lbl
$opts = @()
$bios = Join-Path $src 'boot\etfsboot.com'
$uefi = Join-Path $src $(if ($noPrompt) {{ 'efi\microsoft\boot\efisys_noprompt.bin' }} else {{ 'efi\microsoft\boot\efisys.bin' }})
if (-not (Test-Path $uefi)) {{ $uefi = Join-Path $src 'efi\microsoft\boot\efisys.bin' }}
if (Test-Path $bios) {{
    $b = New-Object -ComObject IMAPI2FS.BootOptions
    $b.AssignBootImage([OptiImapi]::Open($bios)); $b.PlatformId = 0; $b.Emulation = 0; $b.Manufacturer = 'OptiTech'
    $opts += $b
}}
if (Test-Path $uefi) {{
    $u = New-Object -ComObject IMAPI2FS.BootOptions
    $u.AssignBootImage([OptiImapi]::Open($uefi)); $u.PlatformId = 0xEF; $u.Emulation = 0; $u.Manufacturer = 'OptiTech'
    $opts += $u
}}
if ($opts.Count -eq 1) {{ $fs.BootImageOptions = $opts[0] }}
elseif ($opts.Count -gt 1) {{ try {{ $fs.BootImageOptionsArray = $opts }} catch {{ $fs.BootImageOptions = $opts[0] }} }}
$skip = @('System Volume Information','$RECYCLE.BIN','RECYCLER')
foreach ($d in Get-ChildItem -LiteralPath $src -Directory) {{ if ($skip -notcontains $d.Name) {{ $fs.Root.AddTree($d.FullName, $true) }} }}
foreach ($f in Get-ChildItem -LiteralPath $src -File) {{ $fs.Root.AddFile($f.Name, [OptiImapi]::Open($f.FullName)) }}
$res = $fs.CreateResultImage()
[OptiImapi]::Save($res.ImageStream, $out)
'OK'"#,
            src = Ps::quote(&src_dir.to_string_lossy()),
            out = Ps::quote(&iso_path.to_string_lossy()),
            lbl = Ps::quote(&safe_lbl),
            np = if no_prompt { "$true" } else { "$false" }
        );
        let (out, err) = Ps::run(&script, &job.token);
        if !out.contains("OK") || !iso_path.is_file() {
            let _ = fs::remove_file(iso_path);
            return Err(format!("Création de l'ISO échouée : {}", err));
        }
        let sz = fs::metadata(iso_path).map(|m| m.len() as i64).unwrap_or(0);
        job.progress(100.0);
        job.log(format!("ISO créée : {} ({})", iso_path.display(), Fmt::size(sz)));
        Ok(())
    }
}

pub struct Hashing;

impl Hashing {
    pub fn sha256(path: &Path, job: Option<&Job>) -> Result<String, String> {
        let len = fs::metadata(path).map_err(|e| e.to_string())?.len().max(1);
        let mut f = File::open(path).map_err(|e| e.to_string())?;
        let mut sha = Sha256::new();
        let mut buf = vec![0u8; 1 << 20];
        let mut done = 0u64;
        loop {
            if let Some(j) = job {
                j.check_cancel()?;
            }
            let n = f.read(&mut buf).map_err(|e| e.to_string())?;
            if n == 0 {
                break;
            }
            sha.update(&buf[..n]);
            done += n as u64;
            if let Some(j) = job {
                j.progress(100.0 * done as f64 / len as f64);
            }
        }
        Ok(hex::encode_upper(sha.finalize()))
    }

    pub fn sha1(path: &Path, job: &Job) -> Result<String, String> {
        let len = fs::metadata(path).map_err(|e| e.to_string())?.len().max(1);
        let mut f = File::open(path).map_err(|e| e.to_string())?;
        let mut sha = Sha1::new();
        let mut buf = vec![0u8; 1 << 20];
        let mut done = 0u64;
        loop {
            job.check_cancel()?;
            let n = f.read(&mut buf).map_err(|e| e.to_string())?;
            if n == 0 {
                break;
            }
            sha.update(&buf[..n]);
            done += n as u64;
            job.progress(100.0 * done as f64 / len as f64);
        }
        Ok(hex::encode(sha.finalize()))
    }
}

// ─────────────────────────── Unattend XML ───────────────────────────

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct UnattendOptions {
    pub bypass_hardware: bool,
    pub bypass_online_account: bool,
    pub local_account: String,
    pub no_bitlocker: bool,
    pub skip_privacy: bool,
    pub use_current_locale: bool,
}

impl UnattendOptions {
    pub fn is_empty(&self) -> bool {
        !self.bypass_hardware
            && !self.bypass_online_account
            && !self.no_bitlocker
            && !self.skip_privacy
            && self.local_account.trim().is_empty()
    }
}

pub struct Unattend;

impl Unattend {
    const NS: &'static str = "urn:schemas-microsoft-com:unattend";
    const KEY: &'static str = "31bf3856ad364e35";

    pub fn is_valid_account_name(n: &str) -> bool {
        let trimmed = n.trim();
        if trimmed.is_empty() || trimmed.len() > 20 || trimmed.ends_with('.') {
            return false;
        }
        !trimmed.chars().any(|c| "/\\[]:;|=,+*?<>\"%@".contains(c))
    }

    fn comp(name: &str, arch: &str, inner: &str) -> String {
        format!(
            "    <component name=\"{}\" processorArchitecture=\"{}\" publicKeyToken=\"{}\" language=\"neutral\" versionScope=\"nonSxS\">\n{}    </component>\n",
            name, arch, Self::KEY, inner
        )
    }

    fn run_list(element: &str, item: &str, cmds: &[String]) -> String {
        let mut b = format!("      <{}>\n", element);
        for (i, c) in cmds.iter().enumerate() {
            b.push_str(&format!(
                "        <{} wcm:action=\"add\"><Order>{}</Order><Path>{}</Path></{}>\n",
                item,
                i + 1,
                xml_escape(c),
                item
            ));
        }
        b.push_str(&format!("      </{}>\n", element));
        b
    }

    /// Génère autounattend.xml sans AUCUNE section de partitionnement (l'installateur demande toujours le disque).
    pub fn build(o: &UnattendOptions, arch: &str) -> Result<String, String> {
        let mut x = format!(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<unattend xmlns=\"{}\" xmlns:wcm=\"http://schemas.microsoft.com/WMIConfig/2002/State\">\n",
            Self::NS
        );

        if o.bypass_hardware {
            let cmds: Vec<String> = [
                "BypassTPMCheck",
                "BypassSecureBootCheck",
                "BypassRAMCheck",
                "BypassCPUCheck",
                "BypassStorageCheck",
            ]
            .iter()
            .map(|v| format!(r"reg add HKLM\SYSTEM\Setup\LabConfig /v {} /t REG_DWORD /d 1 /f", v))
            .collect();
            x.push_str("  <settings pass=\"windowsPE\">\n");
            x.push_str(&Self::comp(
                "Microsoft-Windows-Setup",
                arch,
                &Self::run_list("RunSynchronous", "RunSynchronousCommand", &cmds),
            ));
            x.push_str("  </settings>\n");
        }

        let mut special = Vec::new();
        if o.no_bitlocker {
            special.push(r"reg add HKLM\SYSTEM\CurrentControlSet\Control\BitLocker /v PreventDeviceEncryption /t REG_DWORD /d 1 /f".to_string());
        }
        if o.bypass_online_account {
            special.push(r"reg add HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\OOBE /v BypassNRO /t REG_DWORD /d 1 /f".to_string());
        }
        if !special.is_empty() {
            x.push_str("  <settings pass=\"specialize\">\n");
            x.push_str(&Self::comp(
                "Microsoft-Windows-Deployment",
                arch,
                &Self::run_list("RunSynchronous", "RunSynchronousCommand", &special),
            ));
            x.push_str("  </settings>\n");
        }

        let has_account = !o.local_account.trim().is_empty();
        if o.bypass_online_account || o.skip_privacy || has_account || o.use_current_locale {
            x.push_str("  <settings pass=\"oobeSystem\">\n");
            if o.use_current_locale {
                let loc = "fr-FR";
                x.push_str(&Self::comp(
                    "Microsoft-Windows-International-Core",
                    arch,
                    &format!(
                        "      <InputLocale>{0}</InputLocale>\n      <SystemLocale>{0}</SystemLocale>\n      <UILanguage>{0}</UILanguage>\n      <UserLocale>{0}</UserLocale>\n",
                        loc
                    ),
                ));
            }
            let mut shell = String::from("      <OOBE>\n");
            if o.bypass_online_account || has_account {
                shell.push_str("        <HideOnlineAccountScreens>true</HideOnlineAccountScreens>\n");
            }
            if o.skip_privacy {
                shell.push_str("        <ProtectYourPC>3</ProtectYourPC>\n");
            }
            shell.push_str("      </OOBE>\n");
            if has_account {
                if !Self::is_valid_account_name(&o.local_account) {
                    return Err("Nom de compte invalide.".to_string());
                }
                let n = xml_escape(o.local_account.trim());
                shell.push_str(&format!(
                    "      <UserAccounts>\n        <LocalAccounts>\n          <LocalAccount wcm:action=\"add\">\n\
                     \x20           <Name>{0}</Name>\n            <DisplayName>{0}</DisplayName>\n            <Group>Administrators</Group>\n\
                     \x20           <Password><Value></Value><PlainText>true</PlainText></Password>\n\
                     \x20         </LocalAccount>\n        </LocalAccounts>\n      </UserAccounts>\n",
                    n
                ));
            }
            x.push_str(&Self::comp("Microsoft-Windows-Shell-Setup", arch, &shell));
            x.push_str("  </settings>\n");
        }
        x.push_str("</unattend>\n");
        Ok(x)
    }

    pub fn arch_of(iso_root: &Path) -> &'static str {
        if iso_root.join(r"efi\boot\bootaa64.efi").is_file() {
            "arm64"
        } else if iso_root.join(r"efi\boot\bootx64.efi").is_file() {
            "amd64"
        } else if iso_root.join(r"efi\boot\bootia32.efi").is_file() {
            "x86"
        } else {
            "amd64"
        }
    }
}

// ─────────────────────────── BootableWriter & ImageCustomizer ───────────────────────────

#[derive(Clone, Debug, Deserialize)]
pub struct FlashOptions {
    pub image: String,
    pub disk: UsbDisk,
    pub mode: String, // "mbr" | "gpt" | "raw"
    pub verify: bool,
    pub copy_optitech: bool,
    pub unattend: UnattendOptions,
}

pub struct BootableWriter;

impl BootableWriter {
    const FAT32_MAX_FILE: i64 = 0xFFFF_FFFF;
    const FAT32_MAX_PART: i64 = 32_000i64 * 1000 * 1000;
    const SPLIT_CHUNK_MB: i64 = 3800;

    pub fn run(o: &FlashOptions, job: &Job) -> Result<(), String> {
        if !Os::is_admin() {
            return Err("Droits administrateur requis.".to_string());
        }
        if o.mode == "raw" {
            Self::flash_raw(o, job)
        } else {
            Self::flash_windows(o, job)
        }
    }

    fn flash_raw(o: &FlashOptions, job: &Job) -> Result<(), String> {
        let img = Path::new(&o.image);
        let len = fs::metadata(img).map_err(|e| e.to_string())?.len() as i64;
        if len > o.disk.size {
            return Err(format!(
                "L'image ({}) dépasse la capacité de la clé ({}).",
                Fmt::size(len),
                Fmt::size(o.disk.size)
            ));
        }
        job.status("Vérification du périphérique");
        Disks::revalidate(&o.disk)?;
        job.status("Effacement de la table de partitions");
        Disks::run_diskpart(&Disks::wipe_script(o.disk.index), job)?;
        RawImage::write(img, &o.disk.device, job, o.verify)?;
        RawImage::refresh_disk(&o.disk.device);
        job.set_summary("Clé prête. Démarrez dessus depuis le menu de démarrage du PC.");
        Ok(())
    }

    fn flash_windows(o: &FlashOptions, job: &Job) -> Result<(), String> {
        let iso = MountedIso::mount(&o.image, job)?;
        let src = &iso.root;
        let wim = src.join(r"sources\install.wim");
        let esd = src.join(r"sources\install.esd");
        let swm = src.join(r"sources\install.swm");
        if !src.join(r"sources\boot.wim").is_file()
            || !(wim.is_file() || esd.is_file() || swm.is_file())
        {
            return Err("Ce n'est pas une image d'installation de Windows. Pour Linux ou un outil de secours, choisissez le mode « Image brute ».".to_string());
        }

        let files = collect_all_files(src);
        let total: i64 = files.iter().map(|(_, sz)| *sz).sum();
        let big_wim = wim.is_file()
            && fs::metadata(&wim).map(|m| m.len() as i64).unwrap_or(0) > Self::FAT32_MAX_FILE;
        for (p, sz) in &files {
            if *sz > Self::FAT32_MAX_FILE && !(big_wim && p == &wim) {
                let name = p.file_name().and_then(|s| s.to_str()).unwrap_or("fichier");
                return Err(format!(
                    "{} dépasse 4 Go et ne peut pas être découpé. Créez d'abord une version plus légère, avec une seule édition, dans l'onglet « ISO personnalisée ». Rien n'a été effacé.",
                    name
                ));
            }
        }

        let capacity = o.disk.size.min(Self::FAT32_MAX_PART);
        let needed = total + (total / 20) + if o.copy_optitech { 8 << 20 } else { 0 };
        if needed > capacity {
            return Err(format!(
                "Espace insuffisant : {} nécessaires, {} utilisables sur la clé.",
                Fmt::size(needed),
                Fmt::size(capacity)
            ));
        }

        job.status("Vérification du périphérique");
        Disks::revalidate(&o.disk)?;

        let gpt = o.mode == "gpt";
        let letter = Disks::free_letter()?;
        job.status(format!(
            "Partitionnement et formatage ({}, FAT32)",
            if gpt { "GPT" } else { "MBR" }
        ));
        Disks::run_diskpart(
            &Disks::diskpart_script(o.disk.index, gpt, o.disk.size, &letter, "OPTITECHUSB"),
            job,
        )?;
        let dst = PathBuf::from(format!("{}:\\", letter));
        wait_volume_ready(&dst, job)?;

        let mut done = 0i64;
        let start = Instant::now();
        job.status("Copie des fichiers de Windows");
        for (f, _) in &files {
            job.check_cancel()?;
            if big_wim && f == &wim {
                continue;
            }
            let rel = f.strip_prefix(src).unwrap_or(f);
            let target = dst.join(rel);
            if let Some(p) = target.parent() {
                let _ = fs::create_dir_all(p);
            }
            copy_file_progress(f, &target, job, &mut |n| {
                done += n;
                report_speed(job, done, total, start, 0.97, 0.0);
            })?;
        }

        if big_wim {
            job.status("Découpage de install.wim (fichier de plus de 4 Go)");
            let code = Tools::tracked(
                job,
                "DISM.exe",
                &format!(
                    "/Split-Image /ImageFile:\"{}\" /SWMFile:\"{}\" /FileSize:{}",
                    wim.display(),
                    dst.join(r"sources\install.swm").display(),
                    Self::SPLIT_CHUNK_MB
                ),
            )?;
            if code != 0 {
                return Err(format!(
                    "Le découpage de install.wim a échoué (code {}). Voir le journal.",
                    code
                ));
            }
        }

        if !o.unattend.is_empty() {
            let arch = Unattend::arch_of(&dst);
            let xml = Unattend::build(&o.unattend, arch)?;
            fs::write(dst.join("autounattend.xml"), xml.as_bytes()).map_err(|e| e.to_string())?;
            job.log(format!(
                "autounattend.xml ajouté ({}). L'installateur demandera toujours sur quel disque installer.",
                arch
            ));
        }

        if o.copy_optitech {
            let opt_dir = dst.join("OptiTech");
            let _ = fs::create_dir_all(&opt_dir);
            let _ = fs::copy(Paths::exe(), opt_dir.join("OptiTech.exe"));
            RescueKit::write_to(&opt_dir.join("Secours"))?;
            job.log("OptiTech et le kit de secours copiés sur la clé (mode d'emploi : OptiTech\\Secours\\LISEZMOI.txt).");
        }

        if !gpt {
            let bootsect = src.join(r"boot\bootsect.exe");
            if bootsect.is_file() {
                job.status("Écriture du secteur de démarrage BIOS");
                let _ = Proc::run_raw(
                    &bootsect.to_string_lossy(),
                    &format!("/nt60 {}: /mbr /force", letter),
                    |l| job.log(l),
                    &job.token,
                    None,
                );
            } else {
                job.log("bootsect.exe absent de l'image : la clé démarrera seulement en UEFI.");
            }
        }

        job.status("Écriture des derniers tampons sur la clé");
        job.progress(98.0);
        RawImage::flush_volume(&letter);

        if o.verify {
            job.status("Vérification de la copie");
            let mut missing = 0usize;
            for (f, sz) in &files {
                if big_wim && f == &wim {
                    continue;
                }
                let rel = f.strip_prefix(src).unwrap_or(f);
                let target = dst.join(rel);
                if fs::metadata(&target).map(|m| m.len() as i64).unwrap_or(-1) != *sz {
                    missing += 1;
                }
            }
            if missing > 0 {
                return Err(format!(
                    "{} fichier(s) incomplet(s) sur la clé. Essayez une autre clé ou un autre port USB.",
                    missing
                ));
            }
            for rel in [
                "bootmgr",
                r"efi\boot\bootx64.efi",
                r"efi\boot\bootaa64.efi",
                r"sources\boot.wim",
            ] {
                let a = src.join(rel);
                let b = dst.join(rel);
                if !a.is_file() {
                    continue;
                }
                job.check_cancel()?;
                if !b.is_file() || Hashing::sha256(&a, None)? != Hashing::sha256(&b, None)? {
                    return Err(format!(
                        "Le fichier {} est corrompu sur la clé. Cette clé n'est pas fiable.",
                        rel
                    ));
                }
            }
            job.log("Vérification réussie : tailles conformes et fichiers de démarrage identiques.");
        }

        job.progress(100.0);
        job.set_summary(format!(
            "Clé {}: prête ({}). Retirez-la en passant par « Retirer le périphérique en toute sécurité ».",
            letter,
            if gpt { "démarre en UEFI" } else { "démarre en UEFI et en BIOS" }
        ));
        Ok(())
    }
}

fn wait_volume_ready(root: &Path, job: &Job) -> Result<(), String> {
    for _ in 0..40 {
        job.check_cancel()?;
        if root.exists() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    Err(format!("Le volume formaté n'apparaît pas : {}", root.display()))
}

fn collect_all_files(root: &Path) -> Vec<(PathBuf, i64)> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(entries) = fs::read_dir(&d) else {
            continue;
        };
        for e in entries.flatten() {
            let p = e.path();
            if let Ok(m) = e.metadata() {
                if m.is_dir() {
                    stack.push(p);
                } else if m.is_file() {
                    out.push((p, m.len() as i64));
                }
            }
        }
    }
    out
}

fn copy_file_progress<F: FnMut(i64)>(
    from: &Path,
    to: &Path,
    job: &Job,
    on_bytes: &mut F,
) -> Result<(), String> {
    let mut i = File::open(from).map_err(|e| e.to_string())?;
    let mut o = File::create(to).map_err(|e| e.to_string())?;
    let mut buf = vec![0u8; 4 << 20];
    loop {
        job.check_cancel()?;
        let n = i.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        o.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        on_bytes(n as i64);
    }
    Ok(())
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WimEdition {
    pub index: i32,
    pub name: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct CustomIsoOptions {
    pub source_iso: String,
    pub out_iso: String,
    pub work_dir: String,
    pub edition_index: i32,
    pub remove_bloat: bool,
    pub inject_drivers: bool,
    pub copy_optitech: bool,
    pub unattend: UnattendOptions,
}

pub struct ImageCustomizer;

impl ImageCustomizer {
    pub fn parse_editions(text: &str) -> Vec<WimEdition> {
        let mut res = Vec::new();
        let mut idx = 0i32;
        for l in text.lines() {
            let line = l.trim();
            if let Some(rest) = line.strip_prefix("Index :") {
                idx = rest.trim().parse().unwrap_or(0);
            } else if let Some(rest) = line.strip_prefix("Name :") {
                if idx > 0 {
                    res.push(WimEdition {
                        index: idx,
                        name: rest.trim().to_string(),
                    });
                }
            }
        }
        res
    }

    pub fn read_editions(iso: &str, job: &Job) -> Result<Vec<WimEdition>, String> {
        let m = MountedIso::mount(iso, job)?;
        let wim = m.root.join(r"sources\install.wim");
        let esd = m.root.join(r"sources\install.esd");
        let img = if wim.is_file() {
            wim
        } else if esd.is_file() {
            esd
        } else {
            return Err("Aucune image d'installation trouvée dans cet ISO.".to_string());
        };
        let out = Mutex::new(String::new());
        Proc::run_checked(
            "DISM.exe",
            &format!("/English /Get-WimInfo /WimFile:\"{}\"", img.display()),
            |l| {
                if let Ok(mut g) = out.lock() {
                    g.push_str(l);
                    g.push('\n');
                }
            },
            &job.token,
        )?;
        Ok(Self::parse_editions(&out.into_inner().unwrap_or_default()))
    }

    pub fn run(o: &CustomIsoOptions, job: &Job) -> Result<(), String> {
        if !Os::is_admin() {
            return Err("Droits administrateur requis.".to_string());
        }
        let work = Path::new(&o.work_dir).join(format!(
            "OptiTech-Image-{}",
            Local::now().format("%Y%m%d%H%M%S")
        ));
        let iso_dir = work.join("iso");
        let mnt = work.join("mnt");
        let drivers = work.join("drivers");
        let iso_len = fs::metadata(&o.source_iso).map_err(|e| e.to_string())?.len() as i64;
        if let Some((free, _)) = SysInfo::disk_space(&o.work_dir) {
            let need = iso_len * 2 + (15i64 << 30);
            if free < need {
                return Err(format!(
                    "Espace insuffisant dans le dossier de travail : {} nécessaires, {} disponibles.",
                    Fmt::size(need),
                    Fmt::size(free)
                ));
            }
        }
        fs::create_dir_all(&iso_dir).map_err(|e| e.to_string())?;
        fs::create_dir_all(&mnt).map_err(|e| e.to_string())?;

        let mut mounted = false;
        let res = (|| -> Result<(), String> {
            {
                let m = MountedIso::mount(&o.source_iso, job)?;
                job.status("Copie du contenu de l'image");
                let files = collect_all_files(&m.root);
                let total: i64 = files.iter().map(|(_, s)| *s).sum();
                let mut done = 0i64;
                for (f, sz) in files {
                    job.check_cancel()?;
                    let rel = f.strip_prefix(&m.root).unwrap_or(&f);
                    let to = iso_dir.join(rel);
                    if let Some(p) = to.parent() {
                        let _ = fs::create_dir_all(p);
                    }
                    fs::copy(&f, &to).map_err(|e| e.to_string())?;
                    if let Ok(meta) = fs::metadata(&to) {
                        let mut perms = meta.permissions();
                        if perms.readonly() {
                            perms.set_readonly(false);
                            let _ = fs::set_permissions(&to, perms);
                        }
                    }
                    done += sz;
                    job.progress(100.0 * done as f64 / total.max(1) as f64);
                }
            }

            let src_wim = iso_dir.join(r"sources\install.wim");
            let src_img = if src_wim.is_file() {
                src_wim
            } else {
                iso_dir.join(r"sources\install.esd")
            };
            let wim = work.join("install.wim");
            job.status("Extraction de l'édition choisie");
            dism_check(
                Tools::tracked(
                    job,
                    "DISM.exe",
                    &format!(
                        "/Export-Image /SourceImageFile:\"{}\" /SourceIndex:{} /DestinationImageFile:\"{}\" /Compress:max",
                        src_img.display(),
                        o.edition_index,
                        wim.display()
                    ),
                )?,
                "extraction",
            )?;
            let _ = fs::remove_file(&src_img);

            if o.remove_bloat || o.inject_drivers {
                job.status("Montage de l'image Windows");
                dism_check(
                    Tools::tracked(
                        job,
                        "DISM.exe",
                        &format!(
                            "/Mount-Image /ImageFile:\"{}\" /Index:1 /MountDir:\"{}\"",
                            wim.display(),
                            mnt.display()
                        ),
                    )?,
                    "montage",
                )?;
                mounted = true;

                if o.remove_bloat {
                    job.status("Retrait des applications préinstallées");
                    let out = Proc::capture(
                        "DISM.exe",
                        &format!("/English /Image:\"{}\" /Get-ProvisionedAppxPackages", mnt.display()),
                        &job.token,
                    );
                    let prefixes = AppsCatalog::bloat_prefixes_for_image();
                    for l in out.lines() {
                        if let Some(pkg) = l.trim().strip_prefix("PackageName :") {
                            let pkg = pkg.trim();
                            if prefixes
                                .iter()
                                .any(|p| pkg.to_ascii_lowercase().starts_with(&p.to_ascii_lowercase()))
                            {
                                job.check_cancel()?;
                                job.log(format!("Retrait : {}", pkg));
                                let _ = Proc::run_raw(
                                    "DISM.exe",
                                    &format!(
                                        "/Image:\"{}\" /Remove-ProvisionedAppxPackage /PackageName:{}",
                                        mnt.display(),
                                        pkg
                                    ),
                                    |_| {},
                                    &job.token,
                                    None,
                                );
                            }
                        }
                    }
                }
                if o.inject_drivers {
                    job.status("Export des pilotes de ce PC");
                    let _ = fs::create_dir_all(&drivers);
                    dism_check(
                        Tools::tracked(
                            job,
                            "DISM.exe",
                            &format!("/Online /Export-Driver /Destination:\"{}\"", drivers.display()),
                        )?,
                        "export des pilotes",
                    )?;
                    job.status("Intégration des pilotes");
                    let _ = Tools::tracked(
                        job,
                        "DISM.exe",
                        &format!("/Image:\"{}\" /Add-Driver /Driver:\"{}\" /Recurse", mnt.display(), drivers.display()),
                    )?;
                }

                job.status("Enregistrement de l'image modifiée");
                dism_check(
                    Tools::tracked(
                        job,
                        "DISM.exe",
                        &format!("/Unmount-Image /MountDir:\"{}\" /Commit", mnt.display()),
                    )?,
                    "enregistrement",
                )?;
                mounted = false;
            }

            job.status("Compression finale");
            let final_wim = iso_dir.join(r"sources\install.wim");
            dism_check(
                Tools::tracked(
                    job,
                    "DISM.exe",
                    &format!(
                        "/Export-Image /SourceImageFile:\"{}\" /SourceIndex:1 /DestinationImageFile:\"{}\" /Compress:max",
                        wim.display(),
                        final_wim.display()
                    ),
                )?,
                "compression",
            )?;

            if !o.unattend.is_empty() {
                let xml = Unattend::build(&o.unattend, Unattend::arch_of(&iso_dir))?;
                fs::write(iso_dir.join("autounattend.xml"), xml.as_bytes())
                    .map_err(|e| e.to_string())?;
            }
            if o.copy_optitech {
                let opt_dir = iso_dir.join("OptiTech");
                let _ = fs::create_dir_all(&opt_dir);
                let _ = fs::copy(Paths::exe(), opt_dir.join("OptiTech.exe"));
                RescueKit::write_to(&opt_dir.join("Secours"))?;
            }

            let out_iso = Path::new(&o.out_iso);
            IsoBuilder::create(&iso_dir, out_iso, "WINDOWS_OPTITECH", false, job)?;
            let sz = fs::metadata(out_iso).map(|m| m.len() as i64).unwrap_or(0);
            job.set_summary(format!("ISO personnalisée créée : {} ({}).", o.out_iso, Fmt::size(sz)));
            Ok(())
        })();

        if mounted {
            job.log("Abandon des modifications de l'image montée...");
            let _ = Proc::run_raw(
                "DISM.exe",
                &format!("/Unmount-Image /MountDir:\"{}\" /Discard", mnt.display()),
                |l| job.log(l),
                &CancelToken::new(),
                None,
            );
            let _ = Proc::run_raw("DISM.exe", "/Cleanup-Wim", |_| {}, &CancelToken::new(), None);
        }
        let _ = fs::remove_dir_all(&work);
        res
    }
}

fn dism_check(code: i32, step: &str) -> Result<(), String> {
    if code != 0 {
        return Err(format!(
            "Étape « {} » en échec (DISM, code {}). Voir le journal.",
            step, code
        ));
    }
    Ok(())
}

// ─────────────────────────── Multiboot (Ventoy) & RescueKit ───────────────────────────

pub struct Multiboot;

impl Multiboot {
    const PACKAGE_ID: &'static str = "Ventoy.Ventoy";

    pub fn install_args(disk: i32, gpt: bool) -> String {
        format!("VTOYCLI /I /PhyDrive:{}{}", disk, if gpt { " /GPT" } else { "" })
    }

    pub fn find_ventoy() -> Option<PathBuf> {
        let local = Paths::local_app_data();
        let pf = std::env::var("ProgramFiles").unwrap_or_else(|_| r"C:\Program Files".to_string());
        for root in [
            local.join(r"Microsoft\WinGet\Packages"),
            PathBuf::from(pf).join(r"WinGet\Packages"),
        ] {
            if let Ok(entries) = fs::read_dir(&root) {
                for e in entries.flatten() {
                    if e.file_name().to_string_lossy().starts_with(Self::PACKAGE_ID) {
                        for (p, _) in collect_all_files(&e.path()) {
                            if p.file_name()
                                .and_then(|s| s.to_str())
                                .map(|n| n.eq_ignore_ascii_case("Ventoy2Disk.exe"))
                                .unwrap_or(false)
                            {
                                return Some(p);
                            }
                        }
                    }
                }
            }
        }
        None
    }

    pub fn ensure_ventoy(job: &Job) -> Result<PathBuf, String> {
        if let Some(p) = Self::find_ventoy() {
            return Ok(p);
        }
        if !AppsCatalog::winget_available() {
            return Err("winget est indisponible : impossible de récupérer Ventoy.".to_string());
        }
        job.status("Récupération de Ventoy via winget");
        let code = AppsCatalog::install_by_id(Self::PACKAGE_ID, "Ventoy", job)?;
        let exe = Self::find_ventoy().ok_or_else(|| {
            format!("Ventoy n'a pas pu être installé (winget, code {}).", code)
        })?;
        Store::add_history(
            &format!("soft:{}", Self::PACKAGE_ID),
            "Logiciel : Ventoy",
            "Installé",
        );
        Ok(exe)
    }

    pub fn existing_keys() -> Vec<String> {
        #[cfg(not(windows))]
        {
            Vec::new()
        }
        #[cfg(windows)]
        {
            let out = Ps::run_quick(
                "@(Get-Volume -ErrorAction SilentlyContinue | Where-Object { $_.FileSystemLabel -eq 'Ventoy' -and $_.DriveLetter } | ForEach-Object { ([string]$_.DriveLetter) + ':\\' }) | ConvertTo-Json -Compress",
            );
            match serde_json::from_str::<serde_json::Value>(&out) {
                Ok(serde_json::Value::Array(a)) => a
                    .into_iter()
                    .filter_map(|v| v.as_str().map(|s| s.to_string()))
                    .collect(),
                Ok(serde_json::Value::String(s)) if !s.is_empty() => vec![s],
                _ => Vec::new(),
            }
        }
    }

    pub fn install(disk: &UsbDisk, gpt: bool, ventoy_exe: &Path, job: &Job) -> Result<String, String> {
        if !Os::is_admin() {
            return Err("Droits administrateur requis.".to_string());
        }
        job.status("Vérification du périphérique");
        Disks::revalidate(disk)?;
        let dir = ventoy_exe
            .parent()
            .ok_or_else(|| "Dossier Ventoy introuvable.".to_string())?;
        let done_f = dir.join("cli_done.txt");
        let pct_f = dir.join("cli_percent.txt");
        let _ = fs::remove_file(&done_f);
        let _ = fs::remove_file(&pct_f);

        job.status("Installation de Ventoy sur la clé");
        job.progress(0.0);
        let mut cmd = std::process::Command::new(ventoy_exe);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.raw_arg(Self::install_args(disk.index, gpt))
                .creation_flags(crate::core::common::CREATE_NO_WINDOW);
        }
        #[cfg(not(windows))]
        let _ = gpt;
        cmd.current_dir(dir);
        let mut child = cmd.spawn().map_err(|e| format!("Lancement Ventoy : {}", e))?;
        let limit = Instant::now() + Duration::from_secs(900);
        while !done_f.exists() {
            if Instant::now() > limit {
                return Err(format!("Ventoy ne répond plus. Voir {}", dir.join("cli_log.txt").display()));
            }
            if child.try_wait().ok().flatten().is_some() {
                std::thread::sleep(Duration::from_millis(1500));
                if !done_f.exists() {
                    return Err(format!("Ventoy s'est arrêté sans résultat. Voir {}", dir.join("cli_log.txt").display()));
                }
                break;
            }
            if let Ok(t) = fs::read_to_string(&pct_f) {
                if let Ok(v) = t.trim().parse::<f64>() {
                    job.progress(v.min(100.0));
                }
            }
            std::thread::sleep(Duration::from_millis(500));
        }
        std::thread::sleep(Duration::from_millis(300));
        if fs::read_to_string(&done_f).unwrap_or_default().trim() != "0" {
            return Err(format!("Ventoy a signalé un échec. Voir {}", dir.join("cli_log.txt").display()));
        }
        job.log("Ventoy installé sur la clé.");
        for _ in 0..40 {
            for k in Self::existing_keys() {
                if k.chars()
                    .next()
                    .map(|c| Disks::disk_number_of(c) == disk.index)
                    .unwrap_or(false)
                {
                    return Ok(k);
                }
            }
            std::thread::sleep(Duration::from_millis(500));
        }
        Err("Le volume Ventoy n'apparaît pas. Débranchez et rebranchez la clé, puis copiez-y vos images.".to_string())
    }

    pub fn copy_images(
        root: &Path,
        images: &[String],
        job: &Job,
        free_override: Option<i64>,
    ) -> Result<(), String> {
        let mut total = 0i64;
        for p in images {
            total += fs::metadata(p).map_err(|e| e.to_string())?.len() as i64;
        }
        let free = free_override
            .or_else(|| SysInfo::disk_space(&root.to_string_lossy()).map(|(f, _)| f))
            .unwrap_or(i64::MAX);
        if total > free {
            return Err(format!(
                "Espace insuffisant sur la clé : {} nécessaires, {} libres.",
                Fmt::size(total),
                Fmt::size(free)
            ));
        }
        let mut done = 0i64;
        let start = Instant::now();
        for src_s in images {
            job.check_cancel()?;
            let src = Path::new(src_s);
            let name = src.file_name().and_then(|s| s.to_str()).unwrap_or("image.iso");
            job.status(format!("Copie de {}", name));
            let dst = root.join(name);
            let res = copy_file_progress(src, &dst, job, &mut |n| {
                done += n;
                report_speed(job, done, total, start, 1.0, 0.0);
            });
            if res.is_err() {
                let _ = fs::remove_file(&dst);
                return res;
            }
            if fs::metadata(&dst).map(|m| m.len()).unwrap_or(0)
                != fs::metadata(src).map(|m| m.len()).unwrap_or(1)
            {
                return Err(format!(
                    "{} est incomplète sur la clé. Essayez un autre port USB.",
                    name
                ));
            }
        }
        Ok(())
    }
}

pub struct RescueKit;

impl RescueKit {
    const SCRIPT_RAW: &'static str = include_str!("../../assets/secours.cmd");
    const README_RAW: &'static str = include_str!("../../assets/LISEZMOI-SECOURS.txt");

    fn crlf(s: &str) -> String {
        s.replace("\r\n", "\n").replace('\n', "\r\n")
    }

    pub fn script_text() -> String {
        Self::crlf(Self::SCRIPT_RAW)
    }

    pub fn readme_text() -> String {
        Self::crlf(Self::README_RAW)
    }

    pub fn write_to(folder: &Path) -> Result<(), String> {
        fs::create_dir_all(folder).map_err(|e| e.to_string())?;
        fs::write(folder.join("secours.cmd"), Self::script_text().as_bytes())
            .map_err(|e| e.to_string())?;
        let mut readme = vec![0xEF, 0xBB, 0xBF];
        readme.extend_from_slice(Self::readme_text().as_bytes());
        fs::write(folder.join("LISEZMOI.txt"), readme).map_err(|e| e.to_string())?;
        Ok(())
    }
}

// ─────────────────────────── WinDownload (Microsoft ESD Catalog) ───────────────────────────

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WinProduct {
    pub id: String,
    pub name: String,
    pub cab_url: String,
    pub iso_label: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EsdFile {
    pub file_name: String,
    pub language_code: String,
    pub language: String,
    pub edition: String,
    pub arch: String,
    pub sha1: String,
    pub url: String,
    pub size: i64,
    pub build: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct LanguageChoice {
    pub code: String,
    pub name: String,
}

static BUILD_RX: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(\d+\.\d+)").unwrap());
static SHA1_RX: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[0-9a-f]{40}$").unwrap());
static HOME_PRO_RX: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\b(Home|Pro)$").unwrap());

pub struct WinDownload;

impl WinDownload {
    const MAX_CATALOG_BYTES: u64 = 16 << 20;

    pub fn products() -> Vec<WinProduct> {
        vec![
            WinProduct {
                id: "win11".into(),
                name: "Windows 11".into(),
                cab_url: "https://go.microsoft.com/fwlink/?LinkId=2156292".into(),
                iso_label: "Windows11".into(),
            },
            WinProduct {
                id: "win10".into(),
                name: "Windows 10".into(),
                cab_url: "https://go.microsoft.com/fwlink/?LinkId=841361".into(),
                iso_label: "Windows10".into(),
            },
        ]
    }

    pub fn is_trusted_host(url_str: &str) -> bool {
        let Ok(u) = Url::parse(url_str) else {
            return false;
        };
        if u.scheme() != "https" && u.scheme() != "http" {
            return false;
        }
        let Some(h) = u.host_str().map(|s| s.to_ascii_lowercase()) else {
            return false;
        };
        h == "microsoft.com" || h.ends_with(".microsoft.com") || h.ends_with(".windowsupdate.com")
    }

    pub fn is_catalog_source(url_str: &str) -> bool {
        Url::parse(url_str).map(|u| u.scheme() == "https").unwrap_or(false)
            && Self::is_trusted_host(url_str)
    }

    pub fn space_needed(f: &EsdFile) -> i64 {
        f.size * 4 + (2i64 << 30)
    }

    pub fn parse_catalog(xml: &str) -> Vec<EsdFile> {
        let mut res = Vec::new();
        let Ok(doc) = roxmltree::Document::parse(xml) else {
            return res;
        };
        for node in doc.descendants().filter(|n| n.has_tag_name("File")) {
            let t = |tag: &str| {
                node.children()
                    .find(|c| c.has_tag_name(tag))
                    .and_then(|c| c.text())
                    .unwrap_or("")
                    .trim()
                    .to_string()
            };
            let url = t("FilePath");
            if !url.to_ascii_lowercase().ends_with(".esd") || !Self::is_trusted_host(&url) {
                continue;
            }
            let size = t("Size").parse::<i64>().unwrap_or(0);
            let raw_name = t("FileName");
            let fname = Path::new(&raw_name)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or(&raw_name)
                .to_string();
            let build = BUILD_RX
                .captures(&fname)
                .map(|c| c[1].to_string())
                .unwrap_or_else(|| "?".to_string());
            res.push(EsdFile {
                file_name: fname,
                language_code: t("LanguageCode").to_ascii_lowercase(),
                language: t("Language"),
                edition: t("Edition"),
                arch: t("Architecture"),
                sha1: t("Sha1").to_ascii_lowercase(),
                url,
                size,
                build,
            });
        }
        res
    }

    pub fn languages(files: &[EsdFile]) -> Vec<LanguageChoice> {
        let mut map: HashMap<String, String> = HashMap::new();
        for f in files {
            map.entry(f.language_code.clone())
                .or_insert_with(|| format!("{} ({})", f.language, f.language_code));
        }
        let mut out: Vec<LanguageChoice> = map
            .into_iter()
            .map(|(code, name)| LanguageChoice { code, name })
            .collect();
        out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        out
    }

    #[allow(dead_code)]
    pub fn architectures(files: &[EsdFile], lang: &str) -> Vec<String> {
        let mut seen = HashSet::new();
        let mut out: Vec<String> = files
            .iter()
            .filter(|f| f.language_code == lang && seen.insert(f.arch.to_ascii_lowercase()))
            .map(|f| f.arch.clone())
            .collect();
        out.sort_by_key(|a| if a.eq_ignore_ascii_case("x64") { 0 } else { 1 });
        out
    }

    pub fn choose<'a>(files: &'a [EsdFile], lang: &str, arch: &str) -> Option<&'a EsdFile> {
        let cands: Vec<&EsdFile> = files
            .iter()
            .filter(|f| f.language_code == lang && f.arch.eq_ignore_ascii_case(arch))
            .collect();
        cands
            .iter()
            .copied()
            .find(|f| f.edition.eq_ignore_ascii_case("Professional"))
            .or_else(|| cands.first().copied())
    }

    pub fn editions_to_keep(images: &[WimEdition], home_pro_only: bool) -> Vec<i32> {
        let mut eds: Vec<&WimEdition> = images
            .iter()
            .filter(|i| {
                let low = i.name.to_ascii_lowercase();
                i.index >= 4 && !low.contains("setup") && !low.contains("windows pe")
            })
            .collect();
        if home_pro_only {
            let sel: Vec<&WimEdition> = eds
                .iter()
                .copied()
                .filter(|e| HOME_PRO_RX.is_match(&e.name))
                .collect();
            if !sel.is_empty() {
                eds = sel;
            }
        }
        eds.into_iter().map(|e| e.index).collect()
    }

    pub fn fetch_catalog(p: &WinProduct, job: &Job) -> Result<Vec<EsdFile>, String> {
        let dir = std::env::temp_dir().join(format!("OptiTech-cat-{}", unique_suffix()));
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let res = (|| {
            let cab = dir.join("products.cab");
            job.status("Lecture du catalogue de Microsoft");
            let resp = GitHubTools::http_agent()
                .get(&p.cab_url)
                .call()
                .map_err(|e| format!("Lecture catalogue échouée : {}", e))?;
            let final_url = resp.get_url().to_string();
            if !Self::is_catalog_source(&final_url) {
                return Err(format!(
                    "Le catalogue doit venir d'un serveur de Microsoft en HTTPS. Reçu : {}",
                    final_url
                ));
            }
            let mut src = resp.into_reader();
            let mut dst = File::create(&cab).map_err(|e| e.to_string())?;
            let mut buf = [0u8; 65_536];
            let mut total = 0u64;
            loop {
                job.check_cancel()?;
                let n = src.read(&mut buf).map_err(|e| e.to_string())?;
                if n == 0 {
                    break;
                }
                total += n as u64;
                if total > Self::MAX_CATALOG_BYTES {
                    return Err("Ce fichier est trop gros pour être le catalogue de Microsoft.".into());
                }
                dst.write_all(&buf[..n]).map_err(|e| e.to_string())?;
            }
            let xml_path = dir.join("products.xml");
            Proc::run_checked(
                "expand.exe",
                &format!("\"{}\" -F:products.xml \"{}\"", cab.display(), xml_path.display()),
                |_| {},
                &job.token,
            )?;
            let xml = fs::read_to_string(&xml_path).map_err(|_| {
                "Le catalogue ne contient pas la liste attendue.".to_string()
            })?;
            let list = Self::parse_catalog(&xml);
            if list.is_empty() {
                return Err("Le catalogue de Microsoft ne contient aucune image.".into());
            }
            job.log(format!("{} images répertoriées, build {}.", list.len(), list[0].build));
            Ok(list)
        })();
        let _ = fs::remove_dir_all(&dir);
        res
    }

    pub fn download_with_trust<F: Fn(&str) -> bool>(
        url: &str,
        dest: &Path,
        size: i64,
        sha1: &str,
        job: &Job,
        trust: F,
    ) -> Result<(), String> {
        if !trust(url) {
            return Err("Adresse refusée : hôte non autorisé.".to_string());
        }
        let part = PathBuf::from(format!("{}.part", dest.display()));
        let mut failures = 0usize;
        loop {
            job.check_cancel()?;
            let before = fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
            match Self::fetch_part(url, &part, size, job) {
                Ok(()) => break,
                Err(e) => {
                    if job.token.is_cancelled() {
                        return Err(e);
                    }
                    let after = fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
                    failures = if after > before { 1 } else { failures + 1 };
                    if failures > 5 {
                        return Err(format!(
                            "Téléchargement interrompu : {} Relancez-le : il reprendra où il s'est arrêté.",
                            e
                        ));
                    }
                    job.log(format!(
                        "Connexion interrompue ({}), nouvelle tentative {} sur 5.",
                        e, failures
                    ));
                    job.token.sleep_ms(((failures * 3).min(30) as u64) * 1000);
                }
            }
        }
        let got = fs::metadata(&part).map(|m| m.len() as i64).unwrap_or(0);
        if size > 0 && got != size {
            let _ = fs::remove_file(&part);
            return Err(format!("Taille inattendue : {} octets au lieu de {}.", got, size));
        }
        if !sha1.is_empty() {
            job.status("Contrôle de l'empreinte");
            job.progress(-1.0);
            let actual = Hashing::sha1(&part, job)?;
            if !actual.eq_ignore_ascii_case(sha1) {
                let _ = fs::remove_file(&part);
                return Err("L'empreinte ne correspond pas à celle du catalogue : fichier supprimé. Relancez le téléchargement.".into());
            }
            job.log("Empreinte conforme au catalogue de Microsoft.");
        }
        if dest.exists() {
            let _ = fs::remove_file(dest);
        }
        fs::rename(&part, dest).map_err(|e| e.to_string())?;
        Ok(())
    }

    fn fetch_part(url: &str, part: &Path, size: i64, job: &Job) -> Result<(), String> {
        let mut have = fs::metadata(part).map(|m| m.len() as i64).unwrap_or(0);
        if size > 0 && have == size {
            return Ok(());
        }
        if size > 0 && have > size {
            let _ = fs::remove_file(part);
            have = 0;
        }
        let mut req = GitHubTools::http_agent().get(url);
        if have > 0 {
            req = req.set("Range", &format!("bytes={}-", have));
        }
        let resp = req.call().map_err(|e| e.to_string())?;
        let resume = resp.status() == 206;
        if !resume {
            have = 0;
        }
        let cl = resp
            .header("Content-Length")
            .and_then(|s| s.parse::<i64>().ok())
            .unwrap_or(-1);
        let total = if size > 0 {
            size
        } else if cl >= 0 {
            have + cl
        } else {
            0
        };
        if let Some(p) = part.parent() {
            let _ = fs::create_dir_all(p);
        }
        let mut out = if resume {
            OpenOptions::new().create(true).append(true).open(part)
        } else {
            File::create(part)
        }
        .map_err(|e| e.to_string())?;
        let mut src = resp.into_reader();
        let mut buf = vec![0u8; 1 << 20];
        let start = Instant::now();
        let mut session = 0i64;
        let mut done = have;
        loop {
            job.check_cancel()?;
            let n = src.read(&mut buf).map_err(|e| e.to_string())?;
            if n == 0 {
                break;
            }
            out.write_all(&buf[..n]).map_err(|e| e.to_string())?;
            done += n as i64;
            session += n as i64;
            if total > 0 {
                job.progress(100.0 * done as f64 / total as f64);
                let sec = start.elapsed().as_secs_f64();
                if sec > 0.5 {
                    let speed = session as f64 / sec;
                    let rem = Duration::from_secs_f64(((total - done).max(0) as f64) / speed.max(1.0));
                    job.detail(format!(
                        "{}/s — {} sur {} — reste {}",
                        Fmt::size(speed as i64),
                        Fmt::size(done),
                        Fmt::size(total),
                        Fmt::span(rem)
                    ));
                }
            }
        }
        if total > 0 && done < total {
            return Err(format!("connexion coupée à {}", Fmt::size(done)));
        }
        Ok(())
    }

    pub fn download_and_build(
        f: &EsdFile,
        iso_out: &Path,
        label: &str,
        home_pro_only: bool,
        job: &Job,
    ) -> Result<(), String> {
        if !Os::is_admin() {
            return Err("Droits administrateur requis.".to_string());
        }
        if !SHA1_RX.is_match(&f.sha1) {
            return Err("Cette image n'a pas d'empreinte valide dans le catalogue : téléchargement refusé.".into());
        }
        let dir = iso_out
            .parent()
            .ok_or_else(|| "Dossier de destination invalide.".to_string())?;
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        if let Some((free, _)) = SysInfo::disk_space(&dir.to_string_lossy()) {
            let need = Self::space_needed(f);
            if free < need {
                return Err(format!(
                    "Espace insuffisant : {} nécessaires le temps de l'opération, {} disponibles.",
                    Fmt::size(need),
                    Fmt::size(free)
                ));
            }
        }
        let esd = dir.join(&f.file_name);
        if esd.is_file() && fs::metadata(&esd).map(|m| m.len() as i64).unwrap_or(0) == f.size {
            job.log("Image déjà téléchargée et vérifiée lors d'un essai précédent.");
        } else {
            job.status(format!("Téléchargement depuis Microsoft ({})", Fmt::size(f.size)));
            job.progress(0.0);
            Self::download_with_trust(&f.url, &esd, f.size, &f.sha1, job, Self::is_trusted_host)?;
        }

        let work = dir.join(format!("OptiTech-Media-{}", Local::now().format("%Y%m%d%H%M%S")));
        let media = work.join("media");
        fs::create_dir_all(&media).map_err(|e| e.to_string())?;

        let res = (|| -> Result<(), String> {
            let out = Proc::capture(
                "DISM.exe",
                &format!("/English /Get-WimInfo /WimFile:\"{}\"", esd.display()),
                &job.token,
            );
            let images = ImageCustomizer::parse_editions(&out);
            if images.len() < 4 {
                return Err("Cette image ne contient pas les éléments attendus.".into());
            }
            let keep = Self::editions_to_keep(&images, home_pro_only);
            if keep.is_empty() {
                return Err("Aucune édition de Windows trouvée dans cette image.".into());
            }
            job.status("Préparation du support d'installation");
            dism_check(
                Tools::tracked(
                    job,
                    "DISM.exe",
                    &format!(
                        "/Apply-Image /ImageFile:\"{}\" /Index:1 /ApplyDir:\"{}\"",
                        esd.display(),
                        media.display()
                    ),
                )?,
                "préparation",
            )?;
            let boot = media.join(r"sources\boot.wim");
            job.status("Création de l'environnement de démarrage");
            dism_check(
                Tools::tracked(
                    job,
                    "DISM.exe",
                    &format!(
                        "/Export-Image /SourceImageFile:\"{}\" /SourceIndex:2 /DestinationImageFile:\"{}\" /Compress:max",
                        esd.display(),
                        boot.display()
                    ),
                )?,
                "démarrage",
            )?;
            dism_check(
                Tools::tracked(
                    job,
                    "DISM.exe",
                    &format!(
                        "/Export-Image /SourceImageFile:\"{}\" /SourceIndex:3 /DestinationImageFile:\"{}\" /Compress:max /Bootable",
                        esd.display(),
                        boot.display()
                    ),
                )?,
                "démarrage",
            )?;
            let install = media.join(r"sources\install.wim");
            for (i, &idx) in keep.iter().enumerate() {
                let name = images
                    .iter()
                    .find(|x| x.index == idx)
                    .map(|x| x.name.as_str())
                    .unwrap_or("Windows");
                job.status(format!("Édition {} sur {} : {}", i + 1, keep.len(), name));
                dism_check(
                    Tools::tracked(
                        job,
                        "DISM.exe",
                        &format!(
                            "/Export-Image /SourceImageFile:\"{}\" /SourceIndex:{} /DestinationImageFile:\"{}\" /Compress:max",
                            esd.display(),
                            idx,
                            install.display()
                        ),
                    )?,
                    "export d'une édition",
                )?;
            }
            IsoBuilder::create(&media, iso_out, label, false, job)?;
            let _ = fs::remove_file(&esd);
            let sz = fs::metadata(iso_out).map(|m| m.len() as i64).unwrap_or(0);
            job.set_summary(format!("ISO prête : {} ({}).", iso_out.display(), Fmt::size(sz)));
            Ok(())
        })();
        let _ = fs::remove_dir_all(&work);
        res
    }
}

/// Vérifications de compatibilité pour Linux sans clé USB (Hop — Arjun-Ingole/hop).
pub fn hop_readiness() -> (Vec<Insight>, Option<String>) {
    let s = SysInfo::current();
    let (free_bytes, _) = SysInfo::system_drive_space();
    let checks = vec![
        Insight {
            level: if s.is_uefi { "ok" } else { "bad" }.into(),
            title: if s.is_uefi { "Mode UEFI détecté" } else { "BIOS hérité (Legacy)" }.into(),
            detail: if s.is_uefi {
                "Compatible avec la partition d'amorçage UEFI créée par Hop."
            } else {
                "Hop nécessite un système démarré en UEFI."
            }
            .into(),
            action_label: None,
            action_page: None,
        },
        Insight {
            level: if s.secure_boot { "warn" } else { "ok" }.into(),
            title: if s.secure_boot { "Secure Boot actif" } else { "Secure Boot inactif" }.into(),
            detail: if s.secure_boot {
                "Certaines distributions Linux demandent de désactiver Secure Boot dans le BIOS/UEFI."
            } else {
                "Aucune restriction Secure Boot pour le démarrage Linux."
            }
            .into(),
            action_label: None,
            action_page: None,
        },
        Insight {
            level: if free_bytes >= (40i64 << 30) { "ok" } else { "warn" }.into(),
            title: format!("Espace libre sur le disque système : {}", Fmt::size(free_bytes)),
            detail: if free_bytes >= (40i64 << 30) {
                "Suffisant pour réduire le volume et réserver 30 Go à Linux."
            } else {
                "Prévoyez au moins 30 à 40 Go libres avant de créer un dual-boot."
            }
            .into(),
            action_label: None,
            action_page: None,
        },
        Insight {
            level: if Os::is_admin() { "ok" } else { "warn" }.into(),
            title: if Os::is_admin() { "Droits administrateur actifs" } else { "Mode administrateur requis" }.into(),
            detail: if Os::is_admin() {
                "Prêt à lancer Hop avec accès aux partitions EFI."
            } else {
                "Passez OptiTech en administrateur pour créer la partition de démarrage."
            }
            .into(),
            action_label: None,
            action_page: None,
        },
    ];
    let existing = GitHubTools::find_portable_tool("hop", "hop.exe")
        .map(|p| p.to_string_lossy().into_owned());
    (checks, existing)
}
