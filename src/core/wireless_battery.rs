use serde::Serialize;
use std::collections::HashSet;

#[derive(Clone, Debug, Serialize)]
pub struct WirelessDeviceBattery {
    pub name: String,
    pub kind: String,
    pub percent: i32,
    pub source: String,
    pub detail: String,
    pub percent_text: String,
    pub level: String,
}

/// Moniteur natif de batterie des périphériques sans fil (inspiré de Wireless-Device-Battery-Monitor) :
/// interroge directement cfgmgr32 (`DEVPKEY_Bluetooth_Battery`) et XInput pour manettes Xbox.
pub struct WirelessBattery;

impl WirelessBattery {
    pub fn level_for_percent(pct: i32) -> &'static str {
        if pct < 0 {
            "info"
        } else if pct <= 15 {
            "bad"
        } else if pct <= 30 {
            "warn"
        } else {
            "ok"
        }
    }

    pub fn xinput_level_to_percent(level: u8) -> i32 {
        match level {
            0 => 5,
            1 => 25,
            2 => 65,
            3 => 100,
            _ => -1,
        }
    }

    pub fn guess_kind(name: &str) -> &'static str {
        let n = name.to_lowercase();
        if n.contains("mouse")
            || n.contains("souris")
            || n.contains("mx master")
            || n.contains("g pro")
            || n.contains("viper")
            || n.contains("deathadder")
            || n.contains("basilisk")
        {
            return "Souris";
        }
        if n.contains("keyboard")
            || n.contains("clavier")
            || n.contains("keychron")
            || n.contains("mx keys")
        {
            return "Clavier";
        }
        if n.contains("controller")
            || n.contains("gamepad")
            || n.contains("manette")
            || n.contains("xbox")
            || n.contains("dualsense")
            || n.contains("dualshock")
            || n.contains("pro controller")
        {
            return "Manette";
        }
        if n.contains("airpods")
            || n.contains("buds")
            || n.contains("headset")
            || n.contains("casque")
            || n.contains("wh-1000")
            || n.contains("wf-1000")
            || n.contains("bose")
            || n.contains("jbl")
            || n.contains("sony")
            || n.contains("audio")
            || n.contains("arctis")
            || n.contains("hyperx")
        {
            return "Audio";
        }
        if n.contains("pen") || n.contains("stylet") || n.contains("stylus") {
            return "Stylet";
        }
        "Bluetooth"
    }

    pub fn clean_device_name(raw: &str) -> String {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return "Périphérique sans fil".to_string();
        }
        let mut s = trimmed.to_string();
        for suffix in [
            " Hands-Free AG Audio",
            " Hands-Free",
            " Avrcp Transport",
            " Stereo",
        ] {
            if s.to_lowercase().ends_with(&suffix.to_lowercase()) {
                let keep = s.len().saturating_sub(suffix.len());
                s = s[..keep].trim().to_string();
            }
        }
        if s.is_empty() {
            trimmed.to_string()
        } else {
            s
        }
    }

    pub fn read_all() -> Vec<WirelessDeviceBattery> {
        let mut res: Vec<WirelessDeviceBattery> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();

        #[cfg(windows)]
        {
            win_impl::read_bluetooth(&mut res, &mut seen);
            win_impl::read_xinput(&mut res, &mut seen);
        }
        #[cfg(not(windows))]
        {
            let _ = &mut seen;
        }

        res.sort_by(|a, b| {
            a.percent
                .cmp(&b.percent)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        res
    }
}

#[cfg(windows)]
mod win_impl {
    use super::{WirelessBattery, WirelessDeviceBattery};
    use std::collections::HashSet;
    use windows::core::{GUID, PCWSTR};
    use windows::Win32::Devices::DeviceAndDriverInstallation::{
        CM_Get_DevNode_PropertyW, CM_Get_Device_ID_ListW, CM_Get_Device_ID_List_SizeW,
        CM_Locate_DevNodeW, CM_GETIDLIST_FILTER_PRESENT, CM_LOCATE_DEVNODE_NORMAL, CR_SUCCESS,
    };
    use windows::Win32::Devices::Properties::DEVPROPTYPE;
    use windows::Win32::Foundation::DEVPROPKEY;
    use windows::Win32::UI::Input::XboxController::{
        XInputGetBatteryInformation, BATTERY_DEVTYPE_GAMEPAD, XINPUT_BATTERY_INFORMATION,
    };

    const DEVPKEY_BLUETOOTH_BATTERY: DEVPROPKEY = DEVPROPKEY {
        fmtid: GUID::from_u128(0x104EA319_6EE2_4701_BD47_8DDBF425BBE5),
        pid: 2,
    };
    const DEVPKEY_DEVICE_FRIENDLY_NAME: DEVPROPKEY = DEVPROPKEY {
        fmtid: GUID::from_u128(0xA45C254E_DF1C_4EFD_8020_67D146A850E0),
        pid: 14,
    };
    const DEVPKEY_NAME: DEVPROPKEY = DEVPROPKEY {
        fmtid: GUID::from_u128(0xB725F130_47EF_101A_A5F1_02608C9EEBAC),
        pid: 10,
    };

    pub fn read_bluetooth(acc: &mut Vec<WirelessDeviceBattery>, seen: &mut HashSet<String>) {
        let mut len = 0u32;
        if unsafe {
            CM_Get_Device_ID_List_SizeW(&mut len, PCWSTR::null(), CM_GETIDLIST_FILTER_PRESENT)
        } != CR_SUCCESS
            || len <= 1
        {
            return;
        }
        let mut buf = vec![0u16; len as usize];
        if unsafe {
            CM_Get_Device_ID_ListW(PCWSTR::null(), &mut buf, CM_GETIDLIST_FILTER_PRESENT)
        } != CR_SUCCESS
        {
            return;
        }
        for slice in buf.split(|&c| c == 0) {
            if slice.is_empty() {
                continue;
            }
            let id = String::from_utf16_lossy(slice);
            let up = id.to_ascii_uppercase();
            if !up.starts_with("BTHENUM\\") && !up.starts_with("BTHLE\\") {
                continue;
            }
            let wid: Vec<u16> = id.encode_utf16().chain(std::iter::once(0)).collect();
            let mut dev_inst = 0u32;
            if unsafe {
                CM_Locate_DevNodeW(&mut dev_inst, PCWSTR(wid.as_ptr()), CM_LOCATE_DEVNODE_NORMAL)
            } != CR_SUCCESS
            {
                continue;
            }
            let pct = read_byte_prop(dev_inst, &DEVPKEY_BLUETOOTH_BATTERY);
            if !(0..=100).contains(&pct) {
                continue;
            }
            let raw_name = read_str_prop(dev_inst, &DEVPKEY_DEVICE_FRIENDLY_NAME)
                .filter(|s| !s.trim().is_empty())
                .or_else(|| read_str_prop(dev_inst, &DEVPKEY_NAME))
                .unwrap_or_else(|| "Périphérique Bluetooth".to_string());
            let name = WirelessBattery::clean_device_name(&raw_name);
            let dedup = format!("{}|{}", name.to_lowercase(), pct);
            if !seen.insert(dedup) {
                continue;
            }
            let kind = WirelessBattery::guess_kind(&name).to_string();
            acc.push(WirelessDeviceBattery {
                detail: format!("{} · Bluetooth", kind),
                percent_text: format!("{} %", pct),
                level: WirelessBattery::level_for_percent(pct).to_string(),
                name,
                kind,
                percent: pct,
                source: "Bluetooth".to_string(),
            });
        }
    }

    pub fn read_xinput(acc: &mut Vec<WirelessDeviceBattery>, seen: &mut HashSet<String>) {
        for i in 0..4u32 {
            let mut info = XINPUT_BATTERY_INFORMATION::default();
            let rc = unsafe {
                XInputGetBatteryInformation(i, BATTERY_DEVTYPE_GAMEPAD, &mut info)
            };
            if rc != 0 {
                continue;
            }
            let btype = info.BatteryType.0;
            if btype == 0 || btype == 0xFF || btype == 1 {
                continue;
            }
            let pct = WirelessBattery::xinput_level_to_percent(info.BatteryLevel.0);
            if pct < 0 {
                continue;
            }
            let name = format!("Manette Xbox #{}", i + 1);
            if !seen.insert(name.to_lowercase()) {
                continue;
            }
            let type_label = match btype {
                2 => "Piles alcalines",
                3 => "Batterie NiMH",
                _ => "Sans fil",
            };
            acc.push(WirelessDeviceBattery {
                detail: format!("Manette · {}", type_label),
                percent_text: format!("{} %", pct),
                level: WirelessBattery::level_for_percent(pct).to_string(),
                name,
                kind: "Manette".to_string(),
                percent: pct,
                source: "XInput".to_string(),
            });
        }
    }

    fn read_byte_prop(dev_inst: u32, key: &DEVPROPKEY) -> i32 {
        let mut prop_type = DEVPROPTYPE::default();
        let mut data = [0u8; 4];
        let mut size = data.len() as u32;
        if unsafe {
            CM_Get_DevNode_PropertyW(
                dev_inst,
                key,
                &mut prop_type,
                Some(data.as_mut_ptr()),
                &mut size,
                0,
            )
        } != CR_SUCCESS
            || size < 1
        {
            return -1;
        }
        data[0] as i32
    }

    fn read_str_prop(dev_inst: u32, key: &DEVPROPKEY) -> Option<String> {
        let mut prop_type = DEVPROPTYPE::default();
        let mut data = vec![0u8; 512];
        let mut size = data.len() as u32;
        if unsafe {
            CM_Get_DevNode_PropertyW(
                dev_inst,
                key,
                &mut prop_type,
                Some(data.as_mut_ptr()),
                &mut size,
                0,
            )
        } != CR_SUCCESS
            || size < 2
        {
            return None;
        }
        data.truncate(size as usize);
        let u16s: Vec<u16> = data
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        let s = String::from_utf16_lossy(&u16s)
            .trim_end_matches('\0')
            .trim()
            .to_string();
        if s.is_empty() {
            None
        } else {
            Some(s)
        }
    }
}
