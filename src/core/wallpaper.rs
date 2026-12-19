use base64::Engine;
use image::imageops::FilterType;
use serde::{Deserialize, Serialize};
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::SystemTime;

use crate::core::common::{Logger, Paths, Store};
use crate::core::reg::{Hive, Reg};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    pub fn from_hex(s: &str) -> Self {
        let h = s.trim_start_matches('#');
        if h.len() >= 6 {
            let r = u8::from_str_radix(&h[0..2], 16).unwrap_or(72);
            let g = u8::from_str_radix(&h[2..4], 16).unwrap_or(160);
            let b = u8::from_str_radix(&h[4..6], 16).unwrap_or(220);
            return Self::new(r, g, b);
        }
        Self::new(72, 160, 220)
    }

    pub fn to_hex(self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct WallpaperPaletteDto {
    pub mode: String,
    pub source_label: String,
    pub from_wallpaper: bool,
    pub accent: String,
    pub secondary: String,
    pub glow_a: String,
    pub glow_b: String,
    pub glow_c: String,
    pub glow_d: String,
    pub tint_base: String,
    pub backdrop_data_uri: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WallpaperPalette {
    pub source_label: String,
    pub wallpaper_path: Option<String>,
    pub from_wallpaper: bool,
    pub accent: Rgb,
    pub secondary: Rgb,
    pub glow_a: Rgb,
    pub glow_b: Rgb,
    pub glow_c: Rgb,
    pub glow_d: Rgb,
    pub tint_base: Rgb,
}

impl WallpaperPalette {
    pub fn to_dto(&self, mode: &str, backdrop: Option<String>) -> WallpaperPaletteDto {
        WallpaperPaletteDto {
            mode: mode.to_string(),
            source_label: self.source_label.clone(),
            from_wallpaper: self.from_wallpaper,
            accent: self.accent.to_hex(),
            secondary: self.secondary.to_hex(),
            glow_a: self.glow_a.to_hex(),
            glow_b: self.glow_b.to_hex(),
            glow_c: self.glow_c.to_hex(),
            glow_d: self.glow_d.to_hex(),
            tint_base: self.tint_base.to_hex(),
            backdrop_data_uri: backdrop,
        }
    }
}

#[derive(Default)]
struct Cache {
    path: Option<String>,
    mtime: Option<SystemTime>,
    size: u64,
    dark: Option<WallpaperPalette>,
    light: Option<WallpaperPalette>,
    backdrop: Option<String>,
}

static CACHE: LazyLock<Mutex<Cache>> = LazyLock::new(|| Mutex::new(Cache::default()));
/// Un seul décodage à la fois : le préchauffage et la première requête de l'interface
/// attendent le même résultat au lieu de décoder deux fois l'image.
static DECODE: Mutex<()> = Mutex::new(());

/// Version du format du cache disque (à incrémenter si le calcul de la palette ou du fond change).
const DISK_CACHE_VERSION: u32 = 2;

/// Palette et fond flouté mémorisés sur disque : le fond d'écran n'est redécodé que s'il change.
#[derive(Serialize, Deserialize)]
struct DiskCache {
    v: u32,
    path: String,
    mtime: u64,
    size: u64,
    dark: WallpaperPalette,
    light: WallpaperPalette,
    backdrop: Option<String>,
}

impl DiskCache {
    fn file() -> PathBuf {
        Paths::data().join("cache").join("wallpaper.json")
    }

    fn load(path: &str, mtime: u64, size: u64) -> Option<DiskCache> {
        let raw = std::fs::read(Self::file()).ok()?;
        let c: DiskCache = serde_json::from_slice(&raw).ok()?;
        (c.v == DISK_CACHE_VERSION && c.path == path && c.mtime == mtime && c.size == size).then_some(c)
    }

    fn save(&self) {
        let f = Self::file();
        if let Some(dir) = f.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(raw) = serde_json::to_vec(self) {
            let tmp = f.with_extension("json.tmp");
            if std::fs::write(&tmp, raw).is_ok() {
                let _ = std::fs::rename(&tmp, &f);
            }
        }
    }
}

fn mtime_secs(t: Option<SystemTime>) -> u64 {
    t.and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub struct WallpaperTheme;

impl WallpaperTheme {
    pub fn mode() -> String {
        Store::setting("ui.glass.mode").unwrap_or_else(|| "wallpaper".to_string())
    }

    pub fn set_mode(mode: &str) {
        let m = match mode {
            "nebula" | "emerald" | "sapphire" | "amethyst" => mode,
            _ => "wallpaper",
        };
        Store::set_setting("ui.glass.mode", Some(m));
        Self::invalidate();
    }

    pub fn invalidate() {
        if let Ok(mut c) = CACHE.lock() {
            *c = Cache::default();
        }
    }

    pub fn current_wallpaper_path() -> Option<PathBuf> {
        #[cfg(windows)]
        {
            use windows::Win32::UI::WindowsAndMessaging::{
                SystemParametersInfoW, SPI_GETDESKWALLPAPER, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
            };
            let mut buf = [0u16; 520];
            if unsafe {
                SystemParametersInfoW(
                    SPI_GETDESKWALLPAPER,
                    buf.len() as u32,
                    Some(buf.as_mut_ptr() as *mut _),
                    SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
                )
            }
            .is_ok()
            {
                let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
                let p = String::from_utf16_lossy(&buf[..len]).trim().to_string();
                if !p.is_empty() && Path::new(&p).exists() {
                    return Some(PathBuf::from(p));
                }
            }
        }
        if let Some(p) = Reg::get_str(Hive::CurrentUser, r"Control Panel\Desktop", "WallPaper") {
            let trimmed = p.trim();
            if !trimmed.is_empty() && Path::new(trimmed).exists() {
                return Some(PathBuf::from(trimmed));
            }
        }
        let tc = Paths::app_data_roaming()
            .join("Microsoft")
            .join("Windows")
            .join("Themes")
            .join("TranscodedWallpaper");
        if tc.exists() {
            return Some(tc);
        }
        None
    }

    pub fn windows_accent_color() -> Option<Rgb> {
        let dwm = Reg::get_i32(
            Hive::CurrentUser,
            r"Software\Microsoft\Windows\DWM",
            "AccentColor",
        )?;
        let v = dwm as u32;
        Some(Rgb::new(
            (v & 0xFF) as u8,
            ((v >> 8) & 0xFF) as u8,
            ((v >> 16) & 0xFF) as u8,
        ))
    }

    pub fn system_prefers_dark() -> bool {
        Reg::get_i32(
            Hive::CurrentUser,
            r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
            "AppsUseLightTheme",
        )
        .map(|v| v == 0)
        .unwrap_or(true)
    }

    /// Palette déjà calculée (mémoire), sans jamais décoder : sert à peindre la toute première
    /// image de la fenêtre avec les bonnes couleurs. None si le préchauffage n'a pas encore fini.
    pub fn peek(dark: bool, lightweight: bool) -> Option<WallpaperPaletteDto> {
        let mode = Self::mode();
        if mode != "wallpaper" {
            return Some(Self::preset_palette(&mode, dark).to_dto(&mode, None));
        }
        let Some(path) = Self::current_wallpaper_path() else {
            return Some(Self::fallback_with_accent(dark).to_dto(&mode, None));
        };
        let path_str = path.to_string_lossy().into_owned();
        let meta = std::fs::metadata(&path).ok();
        let mtime = meta.as_ref().and_then(|m| m.modified().ok());
        let size = meta.as_ref().map(|m| m.len()).unwrap_or(0);
        Self::from_memory(&path_str, mtime, size, dark, lightweight, &mode)
    }

    pub fn resolve(dark: bool, lightweight: bool) -> WallpaperPaletteDto {
        let mode = Self::mode();
        if mode != "wallpaper" {
            return Self::preset_palette(&mode, dark).to_dto(&mode, None);
        }

        let Some(path) = Self::current_wallpaper_path() else {
            return Self::fallback_with_accent(dark).to_dto(&mode, None);
        };
        let path_str = path.to_string_lossy().into_owned();
        let meta = std::fs::metadata(&path).ok();
        let mtime = meta.as_ref().and_then(|m| m.modified().ok());
        let size = meta.as_ref().map(|m| m.len()).unwrap_or(0);

        if let Some(dto) = Self::from_memory(&path_str, mtime, size, dark, lightweight, &mode) {
            return dto;
        }
        // Le premier appelant décode, les suivants attendent puis lisent le cache.
        let _guard = DECODE.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(dto) = Self::from_memory(&path_str, mtime, size, dark, lightweight, &mode) {
            return dto;
        }

        let (p_dark, p_light, backdrop) = match DiskCache::load(&path_str, mtime_secs(mtime), size) {
            Some(c) => (c.dark, c.light, c.backdrop),
            None => match Self::decode(&path) {
                Some((d, l, b)) => {
                    DiskCache {
                        v: DISK_CACHE_VERSION,
                        path: path_str.clone(),
                        mtime: mtime_secs(mtime),
                        size,
                        dark: d.clone(),
                        light: l.clone(),
                        backdrop: b.clone(),
                    }
                    .save();
                    (d, l, b)
                }
                None => return Self::fallback_with_accent(dark).to_dto(&mode, None),
            },
        };

        if let Ok(mut c) = CACHE.lock() {
            c.path = Some(path_str);
            c.mtime = mtime;
            c.size = size;
            c.dark = Some(p_dark.clone());
            c.light = Some(p_light.clone());
            c.backdrop = backdrop.clone();
        }
        let chosen = if dark { p_dark } else { p_light };
        chosen.to_dto(&mode, if lightweight { None } else { backdrop })
    }

    fn from_memory(
        path: &str,
        mtime: Option<SystemTime>,
        size: u64,
        dark: bool,
        lightweight: bool,
        mode: &str,
    ) -> Option<WallpaperPaletteDto> {
        let c = CACHE.lock().ok()?;
        if c.path.as_deref() != Some(path) || c.mtime != mtime || c.size != size {
            return None;
        }
        let pal = if dark { c.dark.as_ref() } else { c.light.as_ref() }?;
        let bd = if lightweight { None } else { c.backdrop.clone() };
        Some(pal.to_dto(mode, bd))
    }

    /// Décode le fond d'écran une fois et en tire les deux palettes et le fond flouté.
    fn decode(path: &Path) -> Option<(WallpaperPalette, WallpaperPalette, Option<String>)> {
        let img = match image::open(path) {
            Ok(img) => img,
            Err(e) => {
                Logger::info(&format!("Lecture palette fond d'écran : {}", e));
                return None;
            }
        };
        // Une seule passe sur l'image pleine résolution (moyenne par zones, très rapide),
        // palette et fond flouté sont ensuite tirés de cette vignette.
        let img = img.thumbnail(480, 480);
        let small = img.resize(64, 64, FilterType::Triangle).to_rgba8();
        let (w, h) = small.dimensions();
        let mut bgra = Vec::with_capacity((w * h * 4) as usize);
        for px in small.pixels() {
            bgra.push(px[2]);
            bgra.push(px[1]);
            bgra.push(px[0]);
            bgra.push(px[3]);
        }
        let mut p_dark = Self::extract_palette(&bgra, w as usize, h as usize, true);
        let mut p_light = Self::extract_palette(&bgra, w as usize, h as usize, false);
        let fname = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("Fond d'écran");
        let short = if fname.chars().count() > 28 {
            let prefix: String = fname.chars().take(25).collect();
            format!("{}…", prefix)
        } else {
            fname.to_string()
        };
        let label = format!("Fond d'écran ({})", short);
        let path_str = path.to_string_lossy().into_owned();
        for p in [&mut p_dark, &mut p_light] {
            p.source_label = label.clone();
            p.wallpaper_path = Some(path_str.clone());
            p.from_wallpaper = true;
        }
        Some((p_dark, p_light, encode_backdrop_jpeg(&img)))
    }

    /// Extrait 4 couleurs harmonieuses des quadrants d'une image BGRA32 (fonction pure testable).
    pub fn extract_palette(bgra: &[u8], w: usize, h: usize, dark: bool) -> WallpaperPalette {
        if w < 2 || h < 2 || bgra.len() < w * h * 4 {
            return Self::preset_palette("nebula", dark);
        }
        let mx = w / 2;
        let my = h / 2;
        let q1 = quadrant_color(bgra, w, 0, 0, mx, my);
        let q2 = quadrant_color(bgra, w, mx, 0, w, my);
        let q3 = quadrant_color(bgra, w, 0, my, mx, h);
        let q4 = quadrant_color(bgra, w, mx, my, w, h);

        let quads = [q1, q2, q3, q4];
        let mut best = q1;
        let mut best_score = -1.0f64;
        for q in quads {
            let (_, sat, val) = rgb_to_hsv(q);
            let score = sat * 0.75 + val * 0.25;
            if score > best_score {
                best_score = score;
                best = q;
            }
        }

        let (mut ah, mut asat, _) = rgb_to_hsv(best);
        if asat < 0.14 {
            if let Some(win) = Self::windows_accent_color() {
                let (wh, ws, _) = rgb_to_hsv(win);
                ah = wh;
                asat = ws;
            } else {
                ah = 168.0;
                asat = 0.72;
            }
        }

        // Les teintes bleu profond / indigo (205°-295°) sont éclaircies en mode sombre pour garder un contraste impeccable.
        let cool_band = (205.0..=295.0).contains(&ah);
        let dark_sat = if cool_band {
            asat.clamp(0.46, 0.66)
        } else {
            (asat + 0.12).clamp(0.56, 0.80)
        };
        let dark_val = if cool_band { 0.99 } else { 0.94 };
        let accent = if dark {
            hsv_to_rgb(ah, dark_sat, dark_val)
        } else {
            hsv_to_rgb(ah, (asat + 0.16).clamp(0.66, 0.90), 0.54)
        };

        let sec_hue = (ah + 34.0) % 360.0;
        let sec_cool = (205.0..=295.0).contains(&sec_hue);
        let secondary = if dark {
            hsv_to_rgb(
                sec_hue,
                if sec_cool {
                    asat.clamp(0.46, 0.66)
                } else {
                    (asat + 0.08).clamp(0.56, 0.80)
                },
                if sec_cool { 0.99 } else { 0.96 },
            )
        } else {
            hsv_to_rgb((ah + 32.0) % 360.0, (asat + 0.10).clamp(0.65, 0.88), 0.62)
        };

        WallpaperPalette {
            source_label: "Nébuleuse sombre".to_string(),
            wallpaper_path: None,
            from_wallpaper: false,
            accent,
            secondary,
            glow_a: tune_halo(q1, ah, dark),
            glow_b: tune_halo(q4, (ah + 70.0) % 360.0, dark),
            glow_c: tune_halo(q2, (ah + 35.0) % 360.0, dark),
            glow_d: tune_halo(q3, (ah + 145.0) % 360.0, dark),
            tint_base: if dark {
                hsv_to_rgb(ah, 0.34, 0.06)
            } else {
                hsv_to_rgb(ah, 0.08, 0.94)
            },
        }
    }

    fn fallback_with_accent(dark: bool) -> WallpaperPalette {
        let Some(win) = Self::windows_accent_color() else {
            return Self::preset_palette("nebula", dark);
        };
        let (h, s, _) = rgb_to_hsv(win);
        if s < 0.18 {
            return Self::preset_palette("nebula", dark);
        }
        WallpaperPalette {
            source_label: "Couleur d'accent Windows".to_string(),
            wallpaper_path: None,
            from_wallpaper: false,
            accent: if dark {
                hsv_to_rgb(h, s.clamp(0.60, 0.85), 0.92)
            } else {
                hsv_to_rgb(h, s.clamp(0.70, 0.92), 0.54)
            },
            secondary: if dark {
                hsv_to_rgb((h + 36.0) % 360.0, 0.72, 0.96)
            } else {
                hsv_to_rgb((h + 34.0) % 360.0, 0.72, 0.62)
            },
            glow_a: hsv_to_rgb(h, 0.74, 0.88),
            glow_b: hsv_to_rgb((h + 68.0) % 360.0, 0.70, 0.85),
            glow_c: hsv_to_rgb((h + 30.0) % 360.0, 0.72, 0.90),
            glow_d: hsv_to_rgb((h + 150.0) % 360.0, 0.65, 0.84),
            tint_base: if dark {
                hsv_to_rgb(h, 0.34, 0.05)
            } else {
                hsv_to_rgb(h, 0.07, 0.94)
            },
        }
    }

    pub fn preset_palette(mode: &str, dark: bool) -> WallpaperPalette {
        match mode {
            "emerald" => WallpaperPalette {
                source_label: "Préréglage Émeraude".to_string(),
                wallpaper_path: None,
                from_wallpaper: false,
                accent: Rgb::from_hex(if dark { "#3CE8B5" } else { "#008568" }),
                secondary: Rgb::from_hex(if dark { "#22D3EE" } else { "#0891B2" }),
                glow_a: Rgb::from_hex("#3CE8B5"),
                glow_b: Rgb::from_hex("#14B8A6"),
                glow_c: Rgb::from_hex("#0EA5E9"),
                glow_d: Rgb::from_hex("#2DD4BF"),
                tint_base: Rgb::from_hex(if dark { "#040A09" } else { "#E6F2F0" }),
            },
            "sapphire" => WallpaperPalette {
                source_label: "Préréglage Saphir".to_string(),
                wallpaper_path: None,
                from_wallpaper: false,
                accent: Rgb::from_hex(if dark { "#5CA4FF" } else { "#1D63D8" }),
                secondary: Rgb::from_hex(if dark { "#7C7CFF" } else { "#4F46E5" }),
                glow_a: Rgb::from_hex("#3B82F6"),
                glow_b: Rgb::from_hex("#6366F1"),
                glow_c: Rgb::from_hex("#06B6D4"),
                glow_d: Rgb::from_hex("#818CF8"),
                tint_base: Rgb::from_hex(if dark { "#04070F" } else { "#E6ECF8" }),
            },
            "amethyst" => WallpaperPalette {
                source_label: "Préréglage Améthyste".to_string(),
                wallpaper_path: None,
                from_wallpaper: false,
                accent: Rgb::from_hex(if dark { "#C084FC" } else { "#7E3AF2" }),
                secondary: Rgb::from_hex(if dark { "#F472B6" } else { "#DB2777" }),
                glow_a: Rgb::from_hex("#A855F7"),
                glow_b: Rgb::from_hex("#EC4899"),
                glow_c: Rgb::from_hex("#6366F1"),
                glow_d: Rgb::from_hex("#C084FC"),
                tint_base: Rgb::from_hex(if dark { "#08050F" } else { "#EFEAF8" }),
            },
            _ => WallpaperPalette {
                source_label: "Préréglage Nébuleuse sombre".to_string(),
                wallpaper_path: None,
                from_wallpaper: false,
                accent: Rgb::from_hex(if dark { "#48E8C7" } else { "#008770" }),
                secondary: Rgb::from_hex(if dark { "#4B93FF" } else { "#256CE0" }),
                glow_a: Rgb::from_hex("#48E8C7"),
                glow_b: Rgb::from_hex("#8F64FF"),
                glow_c: Rgb::from_hex("#4B93FF"),
                glow_d: Rgb::from_hex("#E855B5"),
                tint_base: Rgb::from_hex(if dark { "#04060C" } else { "#E5EBF7" }),
            },
        }
    }
}

/// Miniature déjà floutée du fond d'écran (data URI JPEG de quelques Ko).
/// Le flou est calculé ici une fois pour toutes : l'interface n'applique plus de `filter: blur()`
/// plein écran, très coûteux pour WebView2 à chaque défilement.
fn encode_backdrop_jpeg(img: &image::DynamicImage) -> Option<String> {
    let thumb = img.resize_to_fill(192, 120, FilterType::Triangle).to_rgb8();
    let blurred = image::imageops::blur(&thumb, 5.0);
    let mut out = Cursor::new(Vec::new());
    image::DynamicImage::ImageRgb8(blurred)
        .write_to(&mut out, image::ImageFormat::Jpeg)
        .ok()?;
    let b64 = base64::engine::general_purpose::STANDARD.encode(out.into_inner());
    Some(format!("data:image/jpeg;base64,{}", b64))
}

fn tune_halo(raw: Rgb, fallback_hue: f64, dark: bool) -> Rgb {
    let (mut h, mut s, v) = rgb_to_hsv(raw);
    if s < 0.12 {
        h = fallback_hue;
        s = 0.55;
    }
    if dark {
        hsv_to_rgb(h, (s + 0.18).clamp(0.45, 0.88), (v + 0.22).clamp(0.58, 0.92))
    } else {
        hsv_to_rgb(h, (s + 0.10).clamp(0.35, 0.75), (v + 0.15).clamp(0.62, 0.88))
    }
}

fn quadrant_color(bgra: &[u8], stride_px: usize, x0: usize, y0: usize, x1: usize, y1: usize) -> Rgb {
    let (mut sr, mut sg, mut sb, mut sw) = (0.0, 0.0, 0.0, 0.0);
    for y in y0..y1 {
        for x in x0..x1 {
            let idx = (y * stride_px + x) * 4;
            let b = bgra[idx] as f64;
            let g = bgra[idx + 1] as f64;
            let r = bgra[idx + 2] as f64;
            let max = r.max(g).max(b);
            let min = r.min(g).min(b);
            let sat = if max == 0.0 { 0.0 } else { (max - min) / max };
            let lum = max / 255.0;
            let w = 0.15 + sat * sat * 2.5 * if lum > 0.08 && lum < 0.96 { 1.0 } else { 0.3 };
            sr += r * w;
            sg += g * w;
            sb += b * w;
            sw += w;
        }
    }
    if sw <= 0.0 {
        return Rgb::new(72, 160, 220);
    }
    Rgb::new(
        (sr / sw).round().clamp(0.0, 255.0) as u8,
        (sg / sw).round().clamp(0.0, 255.0) as u8,
        (sb / sw).round().clamp(0.0, 255.0) as u8,
    )
}

pub fn rgb_to_hsv(c: Rgb) -> (f64, f64, f64) {
    let r = c.r as f64 / 255.0;
    let g = c.g as f64 / 255.0;
    let b = c.b as f64 / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let mut h = 0.0;
    if d > 1e-6 {
        if (max - r).abs() < 1e-9 {
            h = 60.0 * (((g - b) / d) % 6.0);
        } else if (max - g).abs() < 1e-9 {
            h = 60.0 * (((b - r) / d) + 2.0);
        } else {
            h = 60.0 * (((r - g) / d) + 4.0);
        }
        if h < 0.0 {
            h += 360.0;
        }
    }
    let s = if max <= 1e-6 { 0.0 } else { d / max };
    (h, s, max)
}

pub fn hsv_to_rgb(h: f64, s: f64, v: f64) -> Rgb {
    let h = ((h % 360.0) + 360.0) % 360.0;
    let c = v * s;
    let x = c * (1.0 - (((h / 60.0) % 2.0) - 1.0).abs());
    let m = v - c;
    let (r, g, b) = if h < 60.0 {
        (c, x, 0.0)
    } else if h < 120.0 {
        (x, c, 0.0)
    } else if h < 180.0 {
        (0.0, c, x)
    } else if h < 240.0 {
        (0.0, x, c)
    } else if h < 300.0 {
        (x, 0.0, c)
    } else {
        (c, 0.0, x)
    };
    Rgb::new(
        ((r + m) * 255.0).round().clamp(0.0, 255.0) as u8,
        ((g + m) * 255.0).round().clamp(0.0, 255.0) as u8,
        ((b + m) * 255.0).round().clamp(0.0, 255.0) as u8,
    )
}
