#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![cfg_attr(not(windows), allow(dead_code))]

mod core;
mod gui;
mod ipc;
mod selftest;

use std::env;
use std::fs;

use crate::core::cleaner::Cleaner;
use crate::core::common::{Fmt, Job, Native, Os, Paths, Store};
use crate::core::updater::Updater;

fn main() {
    crate::core::perf::Perf::start();
    let args: Vec<String> = env::args().skip(1).collect();
    let has = |flag: &str| args.iter().any(|a| a.eq_ignore_ascii_case(flag));
    let val = |flag: &str| -> Option<String> {
        args.iter()
            .position(|a| a.eq_ignore_ascii_case(flag))
            .and_then(|i| args.get(i + 1).cloned())
    };

    // Isoler les données avant tout accès à Paths/Store lors des auto-tests ou captures.
    if has("--selftest") || has("--screenshot") {
        let isolated = env::temp_dir().join(format!("OptiTech-selftest-{}", std::process::id()));
        env::set_var("OPTITECH_DATA", &isolated);
    }

    if has("--selftest") {
        attach_parent_console();
        let log_path = val("--log");
        let code = selftest::run(log_path.as_deref());
        let _ = fs::remove_dir_all(Paths::data());
        std::process::exit(code);
    }

    if has("--maintenance") {
        let job = Job::default();
        let freed = Cleaner::maintenance(&job);
        Store::add_history(
            "maintenance",
            "Entretien automatique",
            &format!("{} libérés", Fmt::size(freed)),
        );
        std::process::exit(0);
    }

    let screenshot_dir = val("--screenshot");
    let limited = has("--limited") || screenshot_dir.is_some();

    // Demande d'élévation UAC automatique sauf en mode limité/captures/déjà élevé.
    if !limited && !has("--elevated") && !Os::is_admin() {
        if Native::launch_exe(&Paths::exe(), Some("--elevated"), true).is_ok() {
            std::process::exit(0);
        }
    }

    // Une seule instance à la fois (mutex Windows nommé).
    let _mutex_guard = if screenshot_dir.is_none() {
        match acquire_single_instance(has("--elevated") || Os::is_admin(), has("--after-update")) {
            Some(g) => Some(g),
            None => {
                activate_existing_window();
                std::process::exit(0);
            }
        }
    } else {
        None
    };

    if screenshot_dir.is_none() {
        Updater::cleanup_old();
    }
    if screenshot_dir.is_some() && has("--showcase") {
        Os::showcase_admin();
    }

    crate::core::cached::warm_boot();
    let code = gui::run(screenshot_dir, val("--theme"), has("--after-update"));
    if has("--screenshot") {
        let _ = fs::remove_dir_all(Paths::data());
    }
    std::process::exit(code);
}

#[cfg(windows)]
fn attach_parent_console() {
    use windows::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};
    unsafe {
        let _ = AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

#[cfg(not(windows))]
fn attach_parent_console() {}

#[cfg(windows)]
struct MutexGuard(windows::Win32::Foundation::HANDLE);

#[cfg(windows)]
impl Drop for MutexGuard {
    fn drop(&mut self) {
        use windows::Win32::Foundation::CloseHandle;
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

#[cfg(not(windows))]
struct MutexGuard;

#[cfg(windows)]
fn acquire_single_instance(admin: bool, after_update: bool) -> Option<MutexGuard> {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS, WAIT_OBJECT_0};
    use windows::Win32::System::Threading::{CreateMutexW, WaitForSingleObject};

    let name = format!("Local\\OptiTech-{}", if admin { "admin" } else { "user" });
    let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
    let h = unsafe { CreateMutexW(None, true, PCWSTR(wide.as_ptr())) }.ok()?;
    let already = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
    if already {
        if after_update {
            let w = unsafe { WaitForSingleObject(h, 15_000) };
            if w == WAIT_OBJECT_0 {
                return Some(MutexGuard(h));
            }
        }
        drop(MutexGuard(h));
        return None;
    }
    Some(MutexGuard(h))
}

#[cfg(not(windows))]
fn acquire_single_instance(_admin: bool, _after_update: bool) -> Option<MutexGuard> {
    Some(MutexGuard)
}

#[cfg(windows)]
fn activate_existing_window() {
    use windows::core::PCWSTR;
    use windows::Win32::UI::WindowsAndMessaging::{
        FindWindowW, IsIconic, SetForegroundWindow, ShowWindow, SW_RESTORE,
    };
    let title: Vec<u16> = format!("OptiTech {}", crate::core::common::APP_VERSION)
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    if let Ok(hwnd) = unsafe { FindWindowW(PCWSTR::null(), PCWSTR(title.as_ptr())) } {
        if !hwnd.0.is_null() {
            unsafe {
                if IsIconic(hwnd).as_bool() {
                    let _ = ShowWindow(hwnd, SW_RESTORE);
                }
                let _ = SetForegroundWindow(hwnd);
            }
        }
    }
}

#[cfg(not(windows))]
fn activate_existing_window() {}
