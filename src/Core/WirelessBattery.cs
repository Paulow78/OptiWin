using System;
using System.Collections.Generic;
using System.Linq;
using System.Runtime.InteropServices;
using System.Text;

namespace OptiTech
{
    public sealed class WirelessDeviceBattery
    {
        public string Name { get; set; }
        public string Kind { get; set; }
        public int Percent { get; set; }
        public string Source { get; set; }
        public string Detail { get; set; }
        public string PercentText { get { return Percent >= 0 ? Percent + " %" : Detail; } }
        public string Level { get { return WirelessBattery.LevelForPercent(Percent); } }
    }

    /// <summary>
    /// Moniteur natif de batterie des périphériques sans fil (inspiré de Wireless-Device-Battery-Monitor) :
    /// interroge directement les API Windows (cfgmgr32 DEVPKEY_Bluetooth_Battery + XInput pour manettes Xbox),
    /// sans aucun logiciel constructeur ni processus résident.
    /// </summary>
    public static class WirelessBattery
    {
        [StructLayout(LayoutKind.Sequential)]
        struct DEVPROPKEY
        {
            public Guid fmtid;
            public uint pid;
        }

        [StructLayout(LayoutKind.Sequential)]
        struct XINPUT_BATTERY_INFORMATION
        {
            public byte BatteryType;
            public byte BatteryLevel;
        }

        const uint CM_GETIDLIST_FILTER_PRESENT = 0x00000100;
        const uint CR_SUCCESS = 0;

        static readonly DEVPROPKEY DEVPKEY_Bluetooth_Battery = new DEVPROPKEY { fmtid = new Guid("104EA319-6EE2-4701-BD47-8DDBF425BBE5"), pid = 2 };
        static readonly DEVPROPKEY DEVPKEY_Device_FriendlyName = new DEVPROPKEY { fmtid = new Guid("A45C254E-DF1C-4EFD-8020-67D146A850E0"), pid = 14 };
        static readonly DEVPROPKEY DEVPKEY_NAME = new DEVPROPKEY { fmtid = new Guid("B725F130-47EF-101A-A5F1-02608C9EEBAC"), pid = 10 };

        [DllImport("cfgmgr32.dll", CharSet = CharSet.Unicode)]
        static extern uint CM_Get_Device_ID_List_SizeW(out uint pulLen, string pszFilter, uint ulFlags);

        [DllImport("cfgmgr32.dll", CharSet = CharSet.Unicode)]
        static extern uint CM_Get_Device_ID_ListW(string pszFilter, char[] buffer, uint bufferLen, uint ulFlags);

        [DllImport("cfgmgr32.dll", CharSet = CharSet.Unicode)]
        static extern uint CM_Locate_DevNodeW(out uint pdnDevInst, string pDeviceID, uint ulFlags);

        [DllImport("cfgmgr32.dll", CharSet = CharSet.Unicode)]
        static extern uint CM_Get_DevNode_PropertyW(uint dnDevInst, ref DEVPROPKEY propertyKey, out uint propertyType, byte[] propertyBuffer, ref uint propertyBufferSize, uint ulFlags);

        [DllImport("xinput1_4.dll")]
        static extern uint XInputGetBatteryInformation(uint dwUserIndex, byte devType, out XINPUT_BATTERY_INFORMATION pBatteryInformation);

        public static string LevelForPercent(int pct)
        {
            if (pct < 0) return "info";
            if (pct <= 15) return "bad";
            if (pct <= 30) return "warn";
            return "ok";
        }

        public static int XInputLevelToPercent(byte level)
        {
            switch (level)
            {
                case 0: return 5;   // Empty
                case 1: return 25;  // Low
                case 2: return 65;  // Medium
                case 3: return 100; // Full
                default: return -1;
            }
        }

        public static string GuessKind(string name)
        {
            var n = (name ?? "").ToLowerInvariant();
            if (n.Contains("mouse") || n.Contains("souris") || n.Contains("mx master") || n.Contains("g pro") || n.Contains("viper") || n.Contains("deathadder") || n.Contains("basilisk"))
                return "Souris";
            if (n.Contains("keyboard") || n.Contains("clavier") || n.Contains("keychron") || n.Contains("mx keys"))
                return "Clavier";
            if (n.Contains("controller") || n.Contains("gamepad") || n.Contains("manette") || n.Contains("xbox") || n.Contains("dualsense") || n.Contains("dualshock") || n.Contains("pro controller"))
                return "Manette";
            if (n.Contains("airpods") || n.Contains("buds") || n.Contains("headset") || n.Contains("casque") || n.Contains("wh-1000") || n.Contains("wf-1000") || n.Contains("bose") || n.Contains("jbl") || n.Contains("sony") || n.Contains("audio") || n.Contains("arctis") || n.Contains("hyperx"))
                return "Audio";
            if (n.Contains("pen") || n.Contains("stylet") || n.Contains("stylus"))
                return "Stylet";
            return "Bluetooth";
        }

        /// <summary>Lit tous les périphériques sans fil exposant leur batterie (Bluetooth, BLE et manettes XInput).</summary>
        public static List<WirelessDeviceBattery> ReadAll()
        {
            var res = new List<WirelessDeviceBattery>();
            var seen = new HashSet<string>(StringComparer.OrdinalIgnoreCase);

            // 1. Périphériques Bluetooth & BLE via cfgmgr32 (DEVPKEY_Bluetooth_Battery)
            try
            {
                ReadBluetoothDevices(res, seen);
            }
            catch (Exception e) { Logger.Info("Lecture batterie Bluetooth : " + e.Message); }

            // 2. Manettes Xbox / XInput (ports 0..3)
            try
            {
                ReadXInputDevices(res, seen);
            }
            catch (Exception e) { Logger.Info("Lecture batterie XInput : " + e.Message); }

            return res.OrderBy(d => d.Percent).ThenBy(d => d.Name, StringComparer.CurrentCultureIgnoreCase).ToList();
        }

        static void ReadBluetoothDevices(List<WirelessDeviceBattery> acc, HashSet<string> seen)
        {
            uint len;
            if (CM_Get_Device_ID_List_SizeW(out len, null, CM_GETIDLIST_FILTER_PRESENT) != CR_SUCCESS || len <= 1) return;
            var buf = new char[len];
            if (CM_Get_Device_ID_ListW(null, buf, len, CM_GETIDLIST_FILTER_PRESENT) != CR_SUCCESS) return;

            var all = new string(buf).Split(new[] { '\0' }, StringSplitOptions.RemoveEmptyEntries);
            foreach (var id in all)
            {
                if (!id.StartsWith("BTHENUM\\", StringComparison.OrdinalIgnoreCase) && !id.StartsWith("BTHLE\\", StringComparison.OrdinalIgnoreCase)) continue;
                uint devInst;
                if (CM_Locate_DevNodeW(out devInst, id, 0) != CR_SUCCESS) continue;

                var pct = ReadByteProp(devInst, DEVPKEY_Bluetooth_Battery);
                if (pct < 0 || pct > 100) continue;

                var name = ReadStringProp(devInst, DEVPKEY_Device_FriendlyName);
                if (string.IsNullOrWhiteSpace(name)) name = ReadStringProp(devInst, DEVPKEY_NAME);
                if (string.IsNullOrWhiteSpace(name)) name = "Périphérique Bluetooth";
                name = CleanDeviceName(name);

                var dedupKey = name + "|" + pct;
                if (!seen.Add(dedupKey)) continue;
                var kind = GuessKind(name);
                acc.Add(new WirelessDeviceBattery
                {
                    Name = name,
                    Kind = kind,
                    Percent = pct,
                    Source = "Bluetooth",
                    Detail = kind + " · Bluetooth"
                });
            }
        }

        static void ReadXInputDevices(List<WirelessDeviceBattery> acc, HashSet<string> seen)
        {
            for (uint i = 0; i < 4; i++)
            {
                XINPUT_BATTERY_INFORMATION info;
                if (XInputGetBatteryInformation(i, 0, out info) != 0) continue;
                if (info.BatteryType == 0 || info.BatteryType == 0xFF) continue; // Disconnected / Unknown
                if (info.BatteryType == 1) continue; // Wired
                var pct = XInputLevelToPercent(info.BatteryLevel);
                if (pct < 0) continue;
                var name = "Manette Xbox #" + (i + 1);
                if (!seen.Add(name)) continue;
                var typeLabel = info.BatteryType == 2 ? "Piles alcalines" : info.BatteryType == 3 ? "Batterie NiMH" : "Sans fil";
                acc.Add(new WirelessDeviceBattery
                {
                    Name = name,
                    Kind = "Manette",
                    Percent = pct,
                    Source = "XInput",
                    Detail = "Manette · " + typeLabel
                });
            }
        }

        public static string CleanDeviceName(string raw)
        {
            if (string.IsNullOrWhiteSpace(raw)) return "Périphérique sans fil";
            var s = raw.Trim();
            foreach (var suffix in new[] { " Hands-Free AG Audio", " Hands-Free", " Avrcp Transport", " Stereo" })
                if (s.EndsWith(suffix, StringComparison.OrdinalIgnoreCase)) s = s.Substring(0, s.Length - suffix.Length).Trim();
            return s.Length > 0 ? s : raw.Trim();
        }

        static int ReadByteProp(uint devInst, DEVPROPKEY key)
        {
            uint type = 0, size = 4;
            var data = new byte[4];
            if (CM_Get_DevNode_PropertyW(devInst, ref key, out type, data, ref size, 0) != CR_SUCCESS || size < 1) return -1;
            return data[0];
        }

        static string ReadStringProp(uint devInst, DEVPROPKEY key)
        {
            uint type = 0, size = 512;
            var data = new byte[size];
            if (CM_Get_DevNode_PropertyW(devInst, ref key, out type, data, ref size, 0) != CR_SUCCESS || size < 2) return null;
            return Encoding.Unicode.GetString(data, 0, (int)size).TrimEnd('\0').Trim();
        }
    }
}
