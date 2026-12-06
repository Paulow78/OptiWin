using System;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using Microsoft.Win32;

namespace OptiTech
{
    public sealed class WallpaperPalette
    {
        public string SourceLabel = "Nébuleuse sombre";
        public string WallpaperPath;
        public bool FromWallpaper;
        public Color Accent, Secondary, GlowA, GlowB, GlowC, GlowD, TintBase;
    }

    /// <summary>
    /// Glassmorphisme adaptatif au fond d'écran du PC : lit le fond d'écran Windows actif,
    /// extrait une palette harmonieuse à 4 quadrants en quelques millisecondes et fournit
    /// un arrière-plan léger mis en cache GPU.
    /// </summary>
    public static class WallpaperTheme
    {
        [DllImport("user32.dll", CharSet = CharSet.Unicode)]
        static extern bool SystemParametersInfo(int uiAction, int uiParam, StringBuilder pvParam, int fWinIni);

        const int SPI_GETDESKWALLPAPER = 0x0073;

        static string cachedPath;
        static DateTime cachedWrite;
        static WallpaperPalette cachedDark, cachedLight;
        static BitmapSource cachedBackdrop;

        public static string Mode
        {
            get { return Store.Setting("ui.glass.mode") ?? "wallpaper"; }
            set { Store.SetSetting("ui.glass.mode", value); Invalidate(); }
        }

        public static void Invalidate()
        {
            cachedPath = null;
            cachedDark = null;
            cachedLight = null;
            cachedBackdrop = null;
        }

        public static string CurrentWallpaperPath()
        {
            try
            {
                var sb = new StringBuilder(512);
                if (SystemParametersInfo(SPI_GETDESKWALLPAPER, sb.Capacity, sb, 0))
                {
                    var p = sb.ToString().Trim();
                    if (p.Length > 0 && File.Exists(p)) return p;
                }
            }
            catch { }
            try
            {
                var p = Reg.GetStr(RegistryHive.CurrentUser, @"Control Panel\Desktop", "WallPaper");
                if (!string.IsNullOrEmpty(p) && File.Exists(p)) return p;
            }
            catch { }
            try
            {
                var tc = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData), @"Microsoft\Windows\Themes\TranscodedWallpaper");
                if (File.Exists(tc)) return tc;
            }
            catch { }
            return null;
        }

        public static Color? WindowsAccentColor()
        {
            var dwm = Reg.GetInt(RegistryHive.CurrentUser, @"Software\Microsoft\Windows\DWM", "AccentColor");
            if (!dwm.HasValue) return null;
            var v = unchecked((uint)dwm.Value);
            // Format ABGR dans le registre DWM
            byte r = (byte)(v & 0xFF);
            byte g = (byte)((v >> 8) & 0xFF);
            byte b = (byte)((v >> 16) & 0xFF);
            return Color.FromRgb(r, g, b);
        }

        public static WallpaperPalette Resolve(bool dark)
        {
            var mode = Mode;
            if (mode != "wallpaper") return PresetPalette(mode, dark);

            var path = CurrentWallpaperPath();
            if (path == null) return FallbackWithAccent(dark);
            DateTime write = DateTime.MinValue;
            try { write = File.GetLastWriteTimeUtc(path); } catch { }
            if (string.Equals(path, cachedPath, StringComparison.OrdinalIgnoreCase) && write == cachedWrite)
            {
                var hit = dark ? cachedDark : cachedLight;
                if (hit != null) return hit;
            }

            try
            {
                var bmp = LoadScaled(path, 64);
                if (bmp == null) return FallbackWithAccent(dark);
                var fmt = new FormatConvertedBitmap(bmp, PixelFormats.Bgra32, null, 0);
                int w = fmt.PixelWidth, h = fmt.PixelHeight;
                var px = new byte[w * h * 4];
                fmt.CopyPixels(px, w * 4, 0);
                var pDark = ExtractPalette(px, w, h, true);
                var pLight = ExtractPalette(px, w, h, false);
                pDark.WallpaperPath = pLight.WallpaperPath = path;
                pDark.FromWallpaper = pLight.FromWallpaper = true;
                var name = Path.GetFileName(path);
                pDark.SourceLabel = pLight.SourceLabel = "Fond d'écran (" + (name.Length > 28 ? name.Substring(0, 25) + "…" : name) + ")";
                cachedPath = path; cachedWrite = write;
                cachedDark = pDark; cachedLight = pLight;
                return dark ? pDark : pLight;
            }
            catch (Exception e)
            {
                Logger.Info("Lecture palette fond d'écran : " + e.Message);
                return FallbackWithAccent(dark);
            }
        }

        /// <summary>Miniature gelée (320 px) du fond d'écran pour le verre flouté mis en cache GPU une seule fois.</summary>
        public static BitmapSource LoadBackdropImage()
        {
            if (Mode != "wallpaper" || Ui.Lightweight) return null;
            var path = CurrentWallpaperPath();
            if (path == null) return null;
            DateTime write = DateTime.MinValue;
            try { write = File.GetLastWriteTimeUtc(path); } catch { }
            if (cachedBackdrop != null && string.Equals(path, cachedPath, StringComparison.OrdinalIgnoreCase) && write == cachedWrite)
                return cachedBackdrop;
            try
            {
                cachedBackdrop = LoadScaled(path, 320);
                return cachedBackdrop;
            }
            catch { return null; }
        }

        static BitmapSource LoadScaled(string path, int width)
        {
            using (var fs = new FileStream(path, FileMode.Open, FileAccess.Read, FileShare.ReadWrite))
            {
                var bi = new BitmapImage();
                bi.BeginInit();
                bi.CacheOption = BitmapCacheOption.OnLoad;
                bi.DecodePixelWidth = width;
                bi.StreamSource = fs;
                bi.EndInit();
                bi.Freeze();
                return bi;
            }
        }

        /// <summary>Extrait 4 couleurs harmonieuses des quadrants d'une image BGRA32 (fonction pure testable).</summary>
        public static WallpaperPalette ExtractPalette(byte[] bgra, int w, int h, bool dark)
        {
            if (bgra == null || w < 2 || h < 2 || bgra.Length < w * h * 4) return PresetPalette("nebula", dark);
            int mx = w / 2, my = h / 2;
            var q1 = QuadrantColor(bgra, w, 0, 0, mx, my);
            var q2 = QuadrantColor(bgra, w, mx, 0, w, my);
            var q3 = QuadrantColor(bgra, w, 0, my, mx, h);
            var q4 = QuadrantColor(bgra, w, mx, my, w, h);

            // Choisit comme accent le quadrant le plus vibrant, recadré pour rester parfaitement lisible.
            var quads = new[] { q1, q2, q3, q4 };
            Color best = q1;
            double bestScore = -1;
            for (int i = 0; i < quads.Length; i++)
            {
                double hue, sat, val;
                RgbToHsv(quads[i], out hue, out sat, out val);
                var score = sat * 0.75 + val * 0.25;
                if (score > bestScore) { bestScore = score; best = quads[i]; }
            }

            double ah, asat, aval;
            RgbToHsv(best, out ah, out asat, out aval);
            var hasColor = asat >= 0.14;
            if (!hasColor)
            {
                var win = WindowsAccentColor();
                if (win.HasValue) RgbToHsv(win.Value, out ah, out asat, out aval);
                else { ah = 168; asat = 0.72; }
            }

            // Les teintes bleu profond / indigo (210°-290°) ont une luminance perçue plus faible : on éclaircit leur valeur en mode sombre pour garder un contraste impeccable.
            var coolBand = ah >= 205 && ah <= 295;
            var darkSat = coolBand ? Math.Max(0.46, Math.Min(0.66, asat)) : Math.Max(0.56, Math.Min(0.80, asat + 0.12));
            var darkVal = coolBand ? 0.99 : 0.94;
            var accent = dark ? HsvToRgb(ah, darkSat, darkVal)
                              : HsvToRgb(ah, Math.Max(0.66, Math.Min(0.90, asat + 0.16)), 0.54);
            var secHue = (ah + 34) % 360.0;
            var secCool = secHue >= 205 && secHue <= 295;
            var sec = dark ? HsvToRgb(secHue, secCool ? Math.Max(0.46, Math.Min(0.66, asat)) : Math.Max(0.56, Math.Min(0.80, asat + 0.08)), secCool ? 0.99 : 0.96)
                           : HsvToRgb((ah + 32) % 360.0, Math.Max(0.65, Math.Min(0.88, asat + 0.1)), 0.62);

            return new WallpaperPalette
            {
                Accent = accent,
                Secondary = sec,
                GlowA = TuneHalo(q1, ah, dark),
                GlowB = TuneHalo(q4, (ah + 70) % 360.0, dark),
                GlowC = TuneHalo(q2, (ah + 35) % 360.0, dark),
                GlowD = TuneHalo(q3, (ah + 145) % 360.0, dark),
                TintBase = dark ? HsvToRgb(ah, 0.34, 0.06) : HsvToRgb(ah, 0.08, 0.94),
            };
        }

        static Color TuneHalo(Color raw, double fallbackHue, bool dark)
        {
            double h, s, v;
            RgbToHsv(raw, out h, out s, out v);
            if (s < 0.12) { h = fallbackHue; s = 0.55; }
            return dark ? HsvToRgb(h, Math.Max(0.45, Math.Min(0.88, s + 0.18)), Math.Max(0.58, Math.Min(0.92, v + 0.22)))
                        : HsvToRgb(h, Math.Max(0.35, Math.Min(0.75, s + 0.10)), Math.Max(0.62, Math.Min(0.88, v + 0.15)));
        }

        static Color QuadrantColor(byte[] bgra, int stridePx, int x0, int y0, int x1, int y1)
        {
            double sr = 0, sg = 0, sb = 0, sw = 0;
            for (int y = y0; y < y1; y++)
            {
                for (int x = x0; x < x1; x++)
                {
                    int idx = (y * stridePx + x) * 4;
                    byte b = bgra[idx], g = bgra[idx + 1], r = bgra[idx + 2];
                    int max = Math.Max(r, Math.Max(g, b));
                    int min = Math.Min(r, Math.Min(g, b));
                    double sat = max == 0 ? 0 : (double)(max - min) / max;
                    double lum = max / 255.0;
                    // Pondère les pixels colorés et évite que le noir/blanc pur n'écrase la teinte.
                    double w = 0.15 + sat * sat * 2.5 * (lum > 0.08 && lum < 0.96 ? 1.0 : 0.3);
                    sr += r * w; sg += g * w; sb += b * w; sw += w;
                }
            }
            if (sw <= 0) return Color.FromRgb(72, 160, 220);
            return Color.FromRgb((byte)Clamp(sr / sw), (byte)Clamp(sg / sw), (byte)Clamp(sb / sw));
        }

        static WallpaperPalette FallbackWithAccent(bool dark)
        {
            var win = WindowsAccentColor();
            if (!win.HasValue) return PresetPalette("nebula", dark);
            double h, s, v;
            RgbToHsv(win.Value, out h, out s, out v);
            if (s < 0.18) return PresetPalette("nebula", dark);
            return new WallpaperPalette
            {
                SourceLabel = "Couleur d'accent Windows",
                Accent = dark ? HsvToRgb(h, Math.Max(0.60, Math.Min(0.85, s)), 0.92) : HsvToRgb(h, Math.Max(0.70, Math.Min(0.92, s)), 0.54),
                Secondary = dark ? HsvToRgb((h + 36) % 360.0, 0.72, 0.96) : HsvToRgb((h + 34) % 360.0, 0.72, 0.62),
                GlowA = HsvToRgb(h, 0.74, 0.88),
                GlowB = HsvToRgb((h + 68) % 360.0, 0.70, 0.85),
                GlowC = HsvToRgb((h + 30) % 360.0, 0.72, 0.90),
                GlowD = HsvToRgb((h + 150) % 360.0, 0.65, 0.84),
                TintBase = dark ? HsvToRgb(h, 0.34, 0.05) : HsvToRgb(h, 0.07, 0.94),
            };
        }

        public static WallpaperPalette PresetPalette(string mode, bool dark)
        {
            switch (mode)
            {
                case "emerald":
                    return new WallpaperPalette
                    {
                        SourceLabel = "Préréglage Émeraude",
                        Accent = Hex(dark ? "#3CE8B5" : "#008568"),
                        Secondary = Hex(dark ? "#22D3EE" : "#0891B2"),
                        GlowA = Hex("#3CE8B5"), GlowB = Hex("#14B8A6"), GlowC = Hex("#0EA5E9"), GlowD = Hex("#2DD4BF"),
                        TintBase = Hex(dark ? "#040A09" : "#E6F2F0")
                    };
                case "sapphire":
                    return new WallpaperPalette
                    {
                        SourceLabel = "Préréglage Saphir",
                        Accent = Hex(dark ? "#5CA4FF" : "#1D63D8"),
                        Secondary = Hex(dark ? "#7C7CFF" : "#4F46E5"),
                        GlowA = Hex("#3B82F6"), GlowB = Hex("#6366F1"), GlowC = Hex("#06B6D4"), GlowD = Hex("#818CF8"),
                        TintBase = Hex(dark ? "#04070F" : "#E6ECF8")
                    };
                case "amethyst":
                    return new WallpaperPalette
                    {
                        SourceLabel = "Préréglage Améthyste",
                        Accent = Hex(dark ? "#C084FC" : "#7E3AF2"),
                        Secondary = Hex(dark ? "#F472B6" : "#DB2777"),
                        GlowA = Hex("#A855F7"), GlowB = Hex("#EC4899"), GlowC = Hex("#6366F1"), GlowD = Hex("#C084FC"),
                        TintBase = Hex(dark ? "#08050F" : "#EFEAF8")
                    };
                default:
                    return new WallpaperPalette
                    {
                        SourceLabel = "Préréglage Nébuleuse sombre",
                        Accent = Hex(dark ? "#48E8C7" : "#008770"),
                        Secondary = Hex(dark ? "#4B93FF" : "#256CE0"),
                        GlowA = Hex("#48E8C7"), GlowB = Hex("#8F64FF"), GlowC = Hex("#4B93FF"), GlowD = Hex("#E855B5"),
                        TintBase = Hex(dark ? "#04060C" : "#E5EBF7")
                    };
            }
        }

        static Color Hex(string s) { return (Color)ColorConverter.ConvertFromString(s); }
        static int Clamp(double v) { return Math.Max(0, Math.Min(255, (int)Math.Round(v))); }

        public static void RgbToHsv(Color c, out double h, out double s, out double v)
        {
            double r = c.R / 255.0, g = c.G / 255.0, b = c.B / 255.0;
            double max = Math.Max(r, Math.Max(g, b)), min = Math.Min(r, Math.Min(g, b));
            double d = max - min;
            h = 0;
            if (d > 1e-6)
            {
                if (max == r) h = 60.0 * (((g - b) / d) % 6.0);
                else if (max == g) h = 60.0 * (((b - r) / d) + 2.0);
                else h = 60.0 * (((r - g) / d) + 4.0);
                if (h < 0) h += 360.0;
            }
            s = max <= 1e-6 ? 0 : d / max;
            v = max;
        }

        public static Color HsvToRgb(double h, double s, double v)
        {
            h = ((h % 360.0) + 360.0) % 360.0;
            double c = v * s, x = c * (1.0 - Math.Abs(((h / 60.0) % 2.0) - 1.0)), m = v - c;
            double r = 0, g = 0, b = 0;
            if (h < 60) { r = c; g = x; }
            else if (h < 120) { r = x; g = c; }
            else if (h < 180) { g = c; b = x; }
            else if (h < 240) { g = x; b = c; }
            else if (h < 300) { r = x; b = c; }
            else { r = c; b = x; }
            return Color.FromRgb((byte)Clamp((r + m) * 255.0), (byte)Clamp((g + m) * 255.0), (byte)Clamp((b + m) * 255.0));
        }
    }
}
