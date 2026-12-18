#[cfg(not(windows))]
use std::collections::HashMap;
#[cfg(not(windows))]
use std::sync::{LazyLock, Mutex};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Hive {
    CurrentUser,
    LocalMachine,
}

impl Hive {
    pub fn short_name(self) -> &'static str {
        match self {
            Hive::CurrentUser => "HKCU",
            Hive::LocalMachine => "HKLM",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RegValue {
    DWord(i32),
    QWord(i64),
    String(String),
    ExpandString(String),
    Binary(Vec<u8>),
    MultiString(Vec<String>),
}

impl RegValue {
    pub fn kind_name(&self) -> &'static str {
        match self {
            RegValue::DWord(_) => "DWord",
            RegValue::QWord(_) => "QWord",
            RegValue::String(_) => "String",
            RegValue::ExpandString(_) => "ExpandString",
            RegValue::Binary(_) => "Binary",
            RegValue::MultiString(_) => "MultiString",
        }
    }

    pub fn encode(&self) -> String {
        match self {
            RegValue::DWord(v) => v.to_string(),
            RegValue::QWord(v) => v.to_string(),
            RegValue::String(s) | RegValue::ExpandString(s) => s.clone(),
            RegValue::Binary(b) => b
                .iter()
                .map(|x| format!("{:02X}", x))
                .collect::<Vec<_>>()
                .join("-"),
            RegValue::MultiString(v) => v.join("\0"),
        }
    }

    pub fn decode(kind: &str, data: &str) -> Result<Self, String> {
        match kind {
            "DWord" => data
                .parse::<i32>()
                .or_else(|_| data.parse::<u32>().map(|u| u as i32))
                .map(RegValue::DWord)
                .map_err(|e| format!("DWord invalide : {}", e)),
            "QWord" => data
                .parse::<i64>()
                .or_else(|_| data.parse::<u64>().map(|u| u as i64))
                .map(RegValue::QWord)
                .map_err(|e| format!("QWord invalide : {}", e)),
            "Binary" => {
                if data.is_empty() {
                    return Ok(RegValue::Binary(Vec::new()));
                }
                let mut bytes = Vec::new();
                for part in data.split('-') {
                    bytes.push(
                        u8::from_str_radix(part, 16)
                            .map_err(|e| format!("Octet binaire invalide : {}", e))?,
                    );
                }
                Ok(RegValue::Binary(bytes))
            }
            "MultiString" => Ok(RegValue::MultiString(
                data.split('\0').map(|s| s.to_string()).collect(),
            )),
            "ExpandString" => Ok(RegValue::ExpandString(data.to_string())),
            _ => Ok(RegValue::String(data.to_string())),
        }
    }

    pub fn display_short(&self) -> String {
        match self {
            RegValue::DWord(v) => v.to_string(),
            RegValue::QWord(v) => v.to_string(),
            RegValue::String(s) | RegValue::ExpandString(s) => s.clone(),
            RegValue::Binary(_) => self.encode(),
            RegValue::MultiString(v) => v.join(", "),
        }
    }
}

#[derive(Debug)]
pub enum RegError {
    AccessDenied(String),
    Other(String),
}

impl std::fmt::Display for RegError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RegError::AccessDenied(m) | RegError::Other(m) => f.write_str(m),
        }
    }
}

impl From<RegError> for String {
    fn from(e: RegError) -> Self {
        e.to_string()
    }
}

/// Wrapper registre Windows 64 bits (KEY_WOW64_64KEY), avec simulation mémoire sous Linux pour `cargo test`.
pub struct Reg;

#[cfg(not(windows))]
static MOCK_REG: LazyLock<Mutex<HashMap<(Hive, String), HashMap<String, RegValue>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

#[cfg(not(windows))]
fn norm_key(k: &str) -> String {
    k.trim_matches('\\').to_ascii_lowercase()
}

#[cfg(windows)]
mod win_impl {
    use super::{Hive, RegError, RegValue};
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{
        ERROR_ACCESS_DENIED, ERROR_FILE_NOT_FOUND, ERROR_MORE_DATA, ERROR_NO_MORE_ITEMS,
        ERROR_SUCCESS, WIN32_ERROR,
    };
    use windows::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegDeleteKeyExW, RegDeleteValueW, RegEnumKeyExW,
        RegEnumValueW, RegOpenKeyExW, RegQueryInfoKeyW, RegQueryValueExW, RegSetValueExW, HKEY,
        HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_ENUMERATE_SUB_KEYS, KEY_QUERY_VALUE, KEY_READ,
        KEY_SET_VALUE, KEY_WOW64_64KEY, KEY_WRITE, REG_BINARY, REG_DWORD, REG_EXPAND_SZ,
        REG_MULTI_SZ, REG_OPTION_NON_VOLATILE, REG_QWORD, REG_SZ, REG_VALUE_TYPE,
    };

    struct OwnedKey(HKEY);
    impl Drop for OwnedKey {
        fn drop(&mut self) {
            unsafe {
                let _ = RegCloseKey(self.0);
            }
        }
    }

    fn base_hkey(h: Hive) -> HKEY {
        match h {
            Hive::CurrentUser => HKEY_CURRENT_USER,
            Hive::LocalMachine => HKEY_LOCAL_MACHINE,
        }
    }

    fn to_wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn map_err(code: WIN32_ERROR, ctx: &str) -> RegError {
        if code == ERROR_ACCESS_DENIED {
            RegError::AccessDenied(format!("Accès refusé ({})", ctx))
        } else {
            RegError::Other(format!("Erreur registre {:?} ({})", code.0, ctx))
        }
    }

    pub fn key_exists(hive: Hive, key: &str) -> bool {
        let w = to_wide(key);
        let mut h = HKEY::default();
        let rc = unsafe {
            RegOpenKeyExW(
                base_hkey(hive),
                PCWSTR(w.as_ptr()),
                Some(0),
                KEY_READ | KEY_WOW64_64KEY,
                &mut h,
            )
        };
        if rc == ERROR_SUCCESS {
            let _owned = OwnedKey(h);
            true
        } else {
            false
        }
    }

    pub fn get(hive: Hive, key: &str, name: &str) -> Option<RegValue> {
        let wk = to_wide(key);
        let mut h = HKEY::default();
        let rc = unsafe {
            RegOpenKeyExW(
                base_hkey(hive),
                PCWSTR(wk.as_ptr()),
                Some(0),
                KEY_QUERY_VALUE | KEY_WOW64_64KEY,
                &mut h,
            )
        };
        if rc != ERROR_SUCCESS {
            return None;
        }
        let owned = OwnedKey(h);
        let wn = to_wide(name);
        let mut ty = REG_VALUE_TYPE::default();
        let mut size = 0u32;
        let rc = unsafe {
            RegQueryValueExW(
                owned.0,
                PCWSTR(wn.as_ptr()),
                None,
                Some(&mut ty),
                None,
                Some(&mut size),
            )
        };
        if rc != ERROR_SUCCESS && rc != ERROR_MORE_DATA {
            return None;
        }
        let mut buf = vec![0u8; size as usize];
        let rc = unsafe {
            RegQueryValueExW(
                owned.0,
                PCWSTR(wn.as_ptr()),
                None,
                Some(&mut ty),
                Some(buf.as_mut_ptr()),
                Some(&mut size),
            )
        };
        if rc != ERROR_SUCCESS {
            return None;
        }
        buf.truncate(size as usize);
        match ty {
            REG_DWORD if buf.len() >= 4 => Some(RegValue::DWord(i32::from_le_bytes([
                buf[0], buf[1], buf[2], buf[3],
            ]))),
            REG_QWORD if buf.len() >= 8 => Some(RegValue::QWord(i64::from_le_bytes([
                buf[0], buf[1], buf[2], buf[3], buf[4], buf[5], buf[6], buf[7],
            ]))),
            REG_SZ => Some(RegValue::String(decode_wide_sz(&buf))),
            REG_EXPAND_SZ => Some(RegValue::ExpandString(decode_wide_sz(&buf))),
            REG_MULTI_SZ => {
                let u16s: Vec<u16> = buf
                    .chunks_exact(2)
                    .map(|c| u16::from_le_bytes([c[0], c[1]]))
                    .collect();
                let mut parts = Vec::new();
                for slice in u16s.split(|&x| x == 0) {
                    if !slice.is_empty() {
                        parts.push(String::from_utf16_lossy(slice));
                    }
                }
                Some(RegValue::MultiString(parts))
            }
            REG_BINARY => Some(RegValue::Binary(buf)),
            _ => Some(RegValue::Binary(buf)),
        }
    }

    fn decode_wide_sz(buf: &[u8]) -> String {
        let mut u16s: Vec<u16> = buf
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        while u16s.last() == Some(&0) {
            u16s.pop();
        }
        String::from_utf16_lossy(&u16s)
    }

    pub fn set(hive: Hive, key: &str, name: &str, val: &RegValue) -> Result<(), RegError> {
        let wk = to_wide(key);
        let mut h = HKEY::default();
        let rc = unsafe {
            RegCreateKeyExW(
                base_hkey(hive),
                PCWSTR(wk.as_ptr()),
                Some(0),
                PCWSTR::null(),
                REG_OPTION_NON_VOLATILE,
                KEY_SET_VALUE | KEY_WOW64_64KEY,
                None,
                &mut h,
                None,
            )
        };
        if rc != ERROR_SUCCESS {
            return Err(map_err(rc, key));
        }
        let owned = OwnedKey(h);
        let wn = to_wide(name);
        let (ty, data): (REG_VALUE_TYPE, Vec<u8>) = match val {
            RegValue::DWord(v) => (REG_DWORD, v.to_le_bytes().to_vec()),
            RegValue::QWord(v) => (REG_QWORD, v.to_le_bytes().to_vec()),
            RegValue::String(s) => (
                REG_SZ,
                s.encode_utf16()
                    .chain(std::iter::once(0))
                    .flat_map(|u| u.to_le_bytes())
                    .collect(),
            ),
            RegValue::ExpandString(s) => (
                REG_EXPAND_SZ,
                s.encode_utf16()
                    .chain(std::iter::once(0))
                    .flat_map(|u| u.to_le_bytes())
                    .collect(),
            ),
            RegValue::Binary(b) => (REG_BINARY, b.clone()),
            RegValue::MultiString(list) => {
                let mut v = Vec::new();
                for s in list {
                    for u in s.encode_utf16().chain(std::iter::once(0)) {
                        v.extend_from_slice(&u.to_le_bytes());
                    }
                }
                v.extend_from_slice(&[0u8, 0u8]);
                (REG_MULTI_SZ, v)
            }
        };
        let rc = unsafe { RegSetValueExW(owned.0, PCWSTR(wn.as_ptr()), Some(0), ty, Some(&data)) };
        if rc != ERROR_SUCCESS {
            return Err(map_err(rc, name));
        }
        Ok(())
    }

    pub fn delete_value(hive: Hive, key: &str, name: &str) -> Result<(), RegError> {
        let wk = to_wide(key);
        let mut h = HKEY::default();
        let rc = unsafe {
            RegOpenKeyExW(
                base_hkey(hive),
                PCWSTR(wk.as_ptr()),
                Some(0),
                KEY_SET_VALUE | KEY_WOW64_64KEY,
                &mut h,
            )
        };
        if rc == ERROR_FILE_NOT_FOUND {
            return Ok(());
        }
        if rc != ERROR_SUCCESS {
            return Err(map_err(rc, key));
        }
        let owned = OwnedKey(h);
        let wn = to_wide(name);
        let rc = unsafe { RegDeleteValueW(owned.0, PCWSTR(wn.as_ptr())) };
        if rc == ERROR_SUCCESS || rc == ERROR_FILE_NOT_FOUND {
            Ok(())
        } else {
            Err(map_err(rc, name))
        }
    }

    pub fn is_key_empty(hive: Hive, key: &str) -> bool {
        let wk = to_wide(key);
        let mut h = HKEY::default();
        let rc = unsafe {
            RegOpenKeyExW(
                base_hkey(hive),
                PCWSTR(wk.as_ptr()),
                Some(0),
                KEY_QUERY_VALUE | KEY_WOW64_64KEY,
                &mut h,
            )
        };
        if rc != ERROR_SUCCESS {
            return true;
        }
        let owned = OwnedKey(h);
        let mut subkeys = 0u32;
        let mut values = 0u32;
        let rc = unsafe {
            RegQueryInfoKeyW(
                owned.0,
                None,
                None,
                None,
                Some(&mut subkeys),
                None,
                None,
                Some(&mut values),
                None,
                None,
                None,
                None,
            )
        };
        rc == ERROR_SUCCESS && subkeys == 0 && values == 0
    }

    pub fn delete_empty_key(hive: Hive, key: &str) -> Result<(), RegError> {
        let wk = to_wide(key);
        let rc = unsafe {
            RegDeleteKeyExW(base_hkey(hive), PCWSTR(wk.as_ptr()), KEY_WOW64_64KEY.0, Some(0))
        };
        if rc == ERROR_SUCCESS || rc == ERROR_FILE_NOT_FOUND {
            Ok(())
        } else {
            Err(map_err(rc, key))
        }
    }

    pub fn enum_value_names(hive: Hive, key: &str) -> Vec<String> {
        let wk = to_wide(key);
        let mut h = HKEY::default();
        let rc = unsafe {
            RegOpenKeyExW(
                base_hkey(hive),
                PCWSTR(wk.as_ptr()),
                Some(0),
                KEY_QUERY_VALUE | KEY_WOW64_64KEY,
                &mut h,
            )
        };
        if rc != ERROR_SUCCESS {
            return Vec::new();
        }
        let owned = OwnedKey(h);
        let mut out = Vec::new();
        let mut idx = 0u32;
        let mut buf = vec![0u16; 16384];
        loop {
            let mut len = buf.len() as u32;
            let rc = unsafe {
                RegEnumValueW(
                    owned.0,
                    idx,
                    Some(windows::core::PWSTR(buf.as_mut_ptr())),
                    &mut len,
                    None,
                    None,
                    None,
                    None,
                )
            };
            if rc == ERROR_NO_MORE_ITEMS {
                break;
            }
            if rc != ERROR_SUCCESS {
                break;
            }
            out.push(String::from_utf16_lossy(&buf[..len as usize]));
            idx += 1;
        }
        out
    }

    pub fn enum_subkeys(hive: Hive, key: &str) -> Vec<String> {
        let wk = to_wide(key);
        let mut h = HKEY::default();
        let rc = unsafe {
            RegOpenKeyExW(
                base_hkey(hive),
                PCWSTR(wk.as_ptr()),
                Some(0),
                KEY_ENUMERATE_SUB_KEYS | KEY_WOW64_64KEY,
                &mut h,
            )
        };
        if rc != ERROR_SUCCESS {
            return Vec::new();
        }
        let owned = OwnedKey(h);
        let mut out = Vec::new();
        let mut idx = 0u32;
        let mut buf = vec![0u16; 512];
        loop {
            let mut len = buf.len() as u32;
            let rc = unsafe {
                RegEnumKeyExW(
                    owned.0,
                    idx,
                    Some(windows::core::PWSTR(buf.as_mut_ptr())),
                    &mut len,
                    None,
                    None,
                    None,
                    None,
                )
            };
            if rc == ERROR_NO_MORE_ITEMS || rc != ERROR_SUCCESS {
                break;
            }
            out.push(String::from_utf16_lossy(&buf[..len as usize]));
            idx += 1;
        }
        out
    }

    pub fn delete_tree(hive: Hive, key: &str) {
        for sub in enum_subkeys(hive, key) {
            delete_tree(hive, &format!("{}\\{}", key, sub));
        }
        let _ = delete_empty_key(hive, key);
    }

    #[allow(dead_code)]
    pub fn open_write_test(hive: Hive, key: &str) -> Result<(), RegError> {
        let wk = to_wide(key);
        let mut h = HKEY::default();
        let rc = unsafe {
            RegCreateKeyExW(
                base_hkey(hive),
                PCWSTR(wk.as_ptr()),
                Some(0),
                PCWSTR::null(),
                REG_OPTION_NON_VOLATILE,
                KEY_WRITE | KEY_WOW64_64KEY,
                None,
                &mut h,
                None,
            )
        };
        if rc == ERROR_SUCCESS {
            let _owned = OwnedKey(h);
            Ok(())
        } else {
            Err(map_err(rc, key))
        }
    }
}

impl Reg {
    pub fn key_exists(hive: Hive, key: &str) -> bool {
        #[cfg(windows)]
        {
            win_impl::key_exists(hive, key)
        }
        #[cfg(not(windows))]
        {
            let nk = norm_key(key);
            MOCK_REG
                .lock()
                .map(|m| m.contains_key(&(hive, nk)))
                .unwrap_or(false)
        }
    }

    pub fn get(hive: Hive, key: &str, name: &str) -> Option<RegValue> {
        #[cfg(windows)]
        {
            win_impl::get(hive, key, name)
        }
        #[cfg(not(windows))]
        {
            let nk = norm_key(key);
            MOCK_REG
                .lock()
                .ok()
                .and_then(|m| m.get(&(hive, nk)).and_then(|v| v.get(&name.to_ascii_lowercase()).cloned()))
        }
    }

    pub fn get_i32(hive: Hive, key: &str, name: &str) -> Option<i32> {
        match Self::get(hive, key, name) {
            Some(RegValue::DWord(v)) => Some(v),
            _ => None,
        }
    }

    pub fn get_str(hive: Hive, key: &str, name: &str) -> Option<String> {
        match Self::get(hive, key, name) {
            Some(RegValue::String(s)) | Some(RegValue::ExpandString(s)) => Some(s),
            Some(RegValue::DWord(v)) => Some(v.to_string()),
            Some(RegValue::QWord(v)) => Some(v.to_string()),
            _ => None,
        }
    }

    pub fn get_bytes(hive: Hive, key: &str, name: &str) -> Option<Vec<u8>> {
        match Self::get(hive, key, name) {
            Some(RegValue::Binary(b)) => Some(b),
            _ => None,
        }
    }

    pub fn set(hive: Hive, key: &str, name: &str, val: &RegValue) -> Result<(), RegError> {
        #[cfg(windows)]
        {
            win_impl::set(hive, key, name, val)
        }
        #[cfg(not(windows))]
        {
            let mut cur = norm_key(key);
            if let Ok(mut m) = MOCK_REG.lock() {
                // Créer aussi les ancêtres dans le mock pour refléter le comportement Windows
                let mut chain = vec![cur.clone()];
                while let Some(i) = cur.rfind('\\') {
                    cur = cur[..i].to_string();
                    chain.push(cur.clone());
                }
                for k in chain {
                    m.entry((hive, k)).or_default();
                }
                let entry = m.entry((hive, norm_key(key))).or_default();
                entry.insert(name.to_ascii_lowercase(), val.clone());
            }
            Ok(())
        }
    }

    pub fn delete_value(hive: Hive, key: &str, name: &str) -> Result<(), RegError> {
        #[cfg(windows)]
        {
            win_impl::delete_value(hive, key, name)
        }
        #[cfg(not(windows))]
        {
            if let Ok(mut m) = MOCK_REG.lock() {
                if let Some(map) = m.get_mut(&(hive, norm_key(key))) {
                    map.remove(&name.to_ascii_lowercase());
                }
            }
            Ok(())
        }
    }

    pub fn is_key_empty(hive: Hive, key: &str) -> bool {
        #[cfg(windows)]
        {
            win_impl::is_key_empty(hive, key)
        }
        #[cfg(not(windows))]
        {
            let nk = norm_key(key);
            let prefix = format!("{}\\", nk);
            MOCK_REG
                .lock()
                .map(|m| {
                    let has_vals = m.get(&(hive, nk.clone())).map(|v| !v.is_empty()).unwrap_or(false);
                    let has_subs = m.keys().any(|(h, k)| *h == hive && k.starts_with(&prefix));
                    !has_vals && !has_subs
                })
                .unwrap_or(true)
        }
    }

    pub fn delete_empty_key(hive: Hive, key: &str) -> Result<(), RegError> {
        #[cfg(windows)]
        {
            win_impl::delete_empty_key(hive, key)
        }
        #[cfg(not(windows))]
        {
            if Self::is_key_empty(hive, key) {
                if let Ok(mut m) = MOCK_REG.lock() {
                    m.remove(&(hive, norm_key(key)));
                }
            }
            Ok(())
        }
    }

    pub fn enum_value_names(hive: Hive, key: &str) -> Vec<String> {
        #[cfg(windows)]
        {
            win_impl::enum_value_names(hive, key)
        }
        #[cfg(not(windows))]
        {
            MOCK_REG
                .lock()
                .ok()
                .and_then(|m| m.get(&(hive, norm_key(key))).map(|v| v.keys().cloned().collect()))
                .unwrap_or_default()
        }
    }

    pub fn enum_subkeys(hive: Hive, key: &str) -> Vec<String> {
        #[cfg(windows)]
        {
            win_impl::enum_subkeys(hive, key)
        }
        #[cfg(not(windows))]
        {
            let prefix = format!("{}\\", norm_key(key));
            MOCK_REG
                .lock()
                .map(|m| {
                    m.keys()
                        .filter_map(|(h, k)| {
                            if *h == hive && k.starts_with(&prefix) {
                                let rest = &k[prefix.len()..];
                                if !rest.contains('\\') {
                                    return Some(rest.to_string());
                                }
                            }
                            None
                        })
                        .collect()
                })
                .unwrap_or_default()
        }
    }

    pub fn delete_tree(hive: Hive, key: &str) {
        #[cfg(windows)]
        {
            win_impl::delete_tree(hive, key);
        }
        #[cfg(not(windows))]
        {
            let nk = norm_key(key);
            let prefix = format!("{}\\", nk);
            if let Ok(mut m) = MOCK_REG.lock() {
                m.retain(|(h, k), _| !(*h == hive && (*k == nk || k.starts_with(&prefix))));
            }
        }
    }

    pub fn parent_key(path: &str) -> &str {
        match path.rfind('\\') {
            Some(i) => &path[..i],
            None => "",
        }
    }

    /// Supprime uniquement les clés vides depuis `from` jusqu'à `up_to` (non inclus).
    pub fn prune_empty_keys(hive: Hive, from: &str, up_to: &str) {
        let mut cur = from.to_string();
        while !cur.is_empty() && !cur.eq_ignore_ascii_case(up_to) {
            if !Self::is_key_empty(hive, &cur) {
                return;
            }
            if Self::delete_empty_key(hive, &cur).is_err() {
                return;
            }
            cur = Self::parent_key(&cur).to_string();
        }
    }
}
