//! Lecture native des raccourcis Windows (.lnk, format MS-SHLLINK).
//!
//! Remplace l'appel à PowerShell + WScript.Shell, qui coûtait un processus (environ une seconde) par
//! raccourci du dossier Démarrage. Seule la cible et ses arguments sont lus ; rien n'est jamais écrit.

use std::path::Path;

const HEADER_SIZE: usize = 0x4C;
const LINK_CLSID: [u8; 16] = [
    0x01, 0x14, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46,
];

const HAS_ID_LIST: u32 = 0x1;
const HAS_LINK_INFO: u32 = 0x2;
const HAS_NAME: u32 = 0x4;
const HAS_RELATIVE_PATH: u32 = 0x8;
const HAS_WORKING_DIR: u32 = 0x10;
const HAS_ARGUMENTS: u32 = 0x20;
const HAS_ICON_LOCATION: u32 = 0x40;
const IS_UNICODE: u32 = 0x80;

const LINK_INFO_VOLUME_ID_AND_LOCAL_BASE_PATH: u32 = 0x1;
const ENV_BLOCK_SIGNATURE: u32 = 0xA000_0001;

/// Cible d'un raccourci.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LnkTarget {
    /// Chemin du programme ou du document visé, variables d'environnement développées.
    pub path: Option<String>,
    /// Arguments passés au programme, tels qu'enregistrés dans le raccourci.
    pub arguments: String,
}

fn u16_at(b: &[u8], o: usize) -> Option<u16> {
    b.get(o..o + 2).map(|s| u16::from_le_bytes([s[0], s[1]]))
}

fn u32_at(b: &[u8], o: usize) -> Option<u32> {
    b.get(o..o + 4).map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

/// Chaîne terminée par un zéro, dans la page de code ANSI (Windows-1252 pour le français).
fn ansi_z(b: &[u8], o: usize) -> Option<String> {
    let rest = b.get(o..)?;
    let end = rest.iter().position(|&c| c == 0)?;
    Some(rest[..end].iter().map(|&c| cp1252(c)).collect())
}

/// Chaîne UTF-16 terminée par un zéro.
fn utf16_z(b: &[u8], o: usize) -> Option<String> {
    let rest = b.get(o..)?;
    let mut units = Vec::new();
    for ch in rest.chunks_exact(2) {
        let u = u16::from_le_bytes([ch[0], ch[1]]);
        if u == 0 {
            return Some(String::from_utf16_lossy(&units));
        }
        units.push(u);
    }
    None
}

fn cp1252(c: u8) -> char {
    const HIGH: [char; 32] = [
        '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8D}', 'Ž', '\u{8F}',
        '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9D}', 'ž', 'Ÿ',
    ];
    match c {
        0x80..=0x9F => HIGH[(c - 0x80) as usize],
        _ => c as char,
    }
}

/// Développe %VARIABLE% avec l'environnement courant (les variables inconnues restent telles quelles).
pub fn expand_env(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        match after.find('%') {
            Some(end) if end > 0 => {
                let name = &after[..end];
                match std::env::var(name) {
                    Ok(v) => out.push_str(&v),
                    Err(_) => {
                        out.push('%');
                        out.push_str(name);
                        out.push('%');
                    }
                }
                rest = &after[end + 1..];
            }
            _ => {
                out.push('%');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// Lit une StringData (longueur en caractères puis texte), renvoie le texte et la position suivante.
fn string_data(b: &[u8], o: usize, unicode: bool) -> Option<(String, usize)> {
    let count = u16_at(b, o)? as usize;
    let start = o + 2;
    if unicode {
        let bytes = b.get(start..start + count * 2)?;
        let units: Vec<u16> = bytes.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        Some((String::from_utf16_lossy(&units), start + count * 2))
    } else {
        let bytes = b.get(start..start + count)?;
        Some((bytes.iter().map(|&c| cp1252(c)).collect(), start + count))
    }
}

/// Analyse le contenu d'un fichier .lnk. `lnk_dir` sert à résoudre un chemin relatif.
pub fn parse(bytes: &[u8], lnk_dir: Option<&Path>) -> Option<LnkTarget> {
    if bytes.len() < HEADER_SIZE || u32_at(bytes, 0)? as usize != HEADER_SIZE || bytes[4..20] != LINK_CLSID {
        return None;
    }
    let flags = u32_at(bytes, 20)?;
    let unicode = flags & IS_UNICODE != 0;
    let mut pos = HEADER_SIZE;

    if flags & HAS_ID_LIST != 0 {
        let size = u16_at(bytes, pos)? as usize;
        pos += 2 + size;
    }

    let mut info_path: Option<String> = None;
    if flags & HAS_LINK_INFO != 0 {
        let info = pos;
        let info_size = u32_at(bytes, info)? as usize;
        let header = u32_at(bytes, info + 4)? as usize;
        let info_flags = u32_at(bytes, info + 8)?;
        if info_flags & LINK_INFO_VOLUME_ID_AND_LOCAL_BASE_PATH != 0 {
            let base_off = u32_at(bytes, info + 16)? as usize;
            let suffix_off = u32_at(bytes, info + 24)? as usize;
            let (base, suffix) = if header >= 0x24 {
                let bu = u32_at(bytes, info + 28)? as usize;
                let su = u32_at(bytes, info + 32)? as usize;
                (
                    if bu > 0 { utf16_z(bytes, info + bu) } else { ansi_z(bytes, info + base_off) },
                    if su > 0 { utf16_z(bytes, info + su) } else { ansi_z(bytes, info + suffix_off) },
                )
            } else {
                (ansi_z(bytes, info + base_off), ansi_z(bytes, info + suffix_off))
            };
            if let Some(b) = base.filter(|s| !s.is_empty()) {
                let s = suffix.unwrap_or_default();
                info_path = Some(if s.is_empty() {
                    b
                } else if b.ends_with('\\') {
                    format!("{}{}", b, s)
                } else {
                    format!("{}\\{}", b, s)
                });
            }
        }
        pos = info.checked_add(info_size)?;
    }

    let mut relative: Option<String> = None;
    let mut arguments = String::new();
    for (flag, slot) in [
        (HAS_NAME, 0u8),
        (HAS_RELATIVE_PATH, 1),
        (HAS_WORKING_DIR, 2),
        (HAS_ARGUMENTS, 3),
        (HAS_ICON_LOCATION, 4),
    ] {
        if flags & flag != 0 {
            let (text, next) = string_data(bytes, pos, unicode)?;
            pos = next;
            match slot {
                1 => relative = Some(text),
                3 => arguments = text,
                _ => {}
            }
        }
    }

    // Blocs ExtraData : la cible avec ses variables (%ProgramFiles%…) est la plus fiable quand elle existe.
    let mut env_target: Option<String> = None;
    while let Some(size) = u32_at(bytes, pos).map(|s| s as usize) {
        if size < 4 {
            break;
        }
        if u32_at(bytes, pos + 4) == Some(ENV_BLOCK_SIGNATURE) && size >= 0x314 {
            let wide = utf16_z(bytes, pos + 8 + 260).filter(|s| !s.is_empty());
            env_target = wide.or_else(|| ansi_z(bytes, pos + 8).filter(|s| !s.is_empty()));
        }
        pos = pos.checked_add(size)?;
    }

    let path = env_target
        .map(|t| expand_env(&t))
        .or(info_path)
        .or_else(|| {
            relative.filter(|r| !r.is_empty()).map(|r| match lnk_dir {
                Some(d) => normalize(&d.join(&r).to_string_lossy()),
                None => r,
            })
        });
    if path.is_none() && arguments.is_empty() {
        return None;
    }
    Some(LnkTarget { path, arguments: arguments.trim().to_string() })
}

/// Retire les segments « . » et « .. » d'un chemin Windows sans toucher au disque.
fn normalize(p: &str) -> String {
    let unified = p.replace('/', "\\");
    let mut parts: Vec<&str> = Vec::new();
    for seg in unified.split('\\') {
        match seg {
            "." => {}
            ".." => {
                if parts.len() > 1 {
                    parts.pop();
                }
            }
            "" if !parts.is_empty() => {}
            s => parts.push(s),
        }
    }
    parts.join("\\")
}

/// Lit un fichier .lnk sur le disque.
pub fn read(path: &Path) -> Option<LnkTarget> {
    let meta = std::fs::metadata(path).ok()?;
    // Un raccourci fait quelques Ko : au-delà, ce n'en est pas un.
    if meta.len() > 1 << 20 {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    parse(&bytes, path.parent())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn utf16z(s: &str) -> Vec<u8> {
        s.encode_utf16().chain(std::iter::once(0)).flat_map(|u| u.to_le_bytes()).collect()
    }

    fn sd(s: &str) -> Vec<u8> {
        let units: Vec<u16> = s.encode_utf16().collect();
        let mut v = (units.len() as u16).to_le_bytes().to_vec();
        v.extend(units.iter().flat_map(|u| u.to_le_bytes()));
        v
    }

    /// Construit un raccourci minimal mais conforme, comme ceux que crée l'Explorateur.
    pub(crate) fn build(local_base: Option<&str>, unicode_info: bool, relative: Option<&str>, args: Option<&str>, env: Option<&str>) -> Vec<u8> {
        let mut flags = IS_UNICODE;
        if local_base.is_some() {
            flags |= HAS_LINK_INFO;
        }
        if relative.is_some() {
            flags |= HAS_RELATIVE_PATH;
        }
        if args.is_some() {
            flags |= HAS_ARGUMENTS;
        }
        if env.is_some() {
            flags |= 0x200;
        }
        let mut b = vec![0u8; HEADER_SIZE];
        b[0..4].copy_from_slice(&(HEADER_SIZE as u32).to_le_bytes());
        b[4..20].copy_from_slice(&LINK_CLSID);
        b[20..24].copy_from_slice(&flags.to_le_bytes());
        // Liste d'identifiants : présente dans les vrais raccourcis, ignorée par le lecteur.
        b[20..24].copy_from_slice(&(flags | HAS_ID_LIST).to_le_bytes());
        b.extend_from_slice(&4u16.to_le_bytes());
        b.extend_from_slice(&[2, 0, 0, 0]);

        if let Some(base) = local_base {
            let header: u32 = if unicode_info { 0x24 } else { 0x1C };
            let mut body = Vec::new();
            let ansi: Vec<u8> = base.chars().map(|c| if (c as u32) < 0x80 { c as u8 } else { b'?' }).chain(std::iter::once(0)).collect();
            let base_off = header as usize;
            body.extend(&ansi);
            let suffix_off = base_off + body.len();
            body.push(0);
            let (bu, su) = if unicode_info {
                let bu = base_off + body.len();
                body.extend(utf16z(base));
                let su = base_off + body.len();
                body.extend(utf16z(""));
                (bu as u32, su as u32)
            } else {
                (0, 0)
            };
            let size = header as usize + body.len();
            let mut info = Vec::new();
            info.extend(&(size as u32).to_le_bytes());
            info.extend(&header.to_le_bytes());
            info.extend(&LINK_INFO_VOLUME_ID_AND_LOCAL_BASE_PATH.to_le_bytes());
            info.extend(&0u32.to_le_bytes()); // VolumeID (non lu)
            info.extend(&(base_off as u32).to_le_bytes());
            info.extend(&0u32.to_le_bytes());
            info.extend(&(suffix_off as u32).to_le_bytes());
            if unicode_info {
                info.extend(&bu.to_le_bytes());
                info.extend(&su.to_le_bytes());
            }
            info.extend(body);
            b.extend(info);
        }
        if let Some(r) = relative {
            b.extend(sd(r));
        }
        if let Some(a) = args {
            b.extend(sd(a));
        }
        if let Some(e) = env {
            let mut blk = vec![0u8; 0x314];
            blk[0..4].copy_from_slice(&0x314u32.to_le_bytes());
            blk[4..8].copy_from_slice(&ENV_BLOCK_SIGNATURE.to_le_bytes());
            let w = utf16z(e);
            blk[8 + 260..8 + 260 + w.len()].copy_from_slice(&w);
            b.extend(blk);
        }
        b.extend(&0u32.to_le_bytes()); // TerminalBlock
        b
    }

    #[test]
    fn reads_local_base_path_and_arguments() {
        let b = build(Some(r"C:\Program Files\Discord\Update.exe"), false, None, Some("--processStart Discord.exe"), None);
        let t = parse(&b, None).unwrap();
        assert_eq!(t.path.as_deref(), Some(r"C:\Program Files\Discord\Update.exe"));
        assert_eq!(t.arguments, "--processStart Discord.exe");
    }

    #[test]
    fn prefers_unicode_link_info_for_accented_paths() {
        let b = build(Some(r"C:\Users\Zoé\Applications\Démarreur.exe"), true, None, None, None);
        assert_eq!(parse(&b, None).unwrap().path.as_deref(), Some(r"C:\Users\Zoé\Applications\Démarreur.exe"));
    }

    #[test]
    fn environment_block_wins_and_is_expanded() {
        std::env::set_var("OPTITECH_LNK_TEST", r"D:\Outils");
        let b = build(Some(r"C:\ancien\chemin.exe"), false, None, None, Some(r"%OPTITECH_LNK_TEST%\app.exe"));
        assert_eq!(parse(&b, None).unwrap().path.as_deref(), Some(r"D:\Outils\app.exe"));
        assert_eq!(expand_env("%INCONNUE_OPTITECH%\\x"), "%INCONNUE_OPTITECH%\\x");
        assert_eq!(expand_env("100% sûr"), "100% sûr");
    }

    #[test]
    fn falls_back_to_relative_path() {
        let b = build(None, false, Some(r"..\..\Programs\Outil\outil.exe"), None, None);
        let t = parse(&b, Some(Path::new(r"C:\Users\A\Start Menu\Startup"))).unwrap();
        assert_eq!(t.path.as_deref(), Some(r"C:\Users\A\Programs\Outil\outil.exe"));
    }

    #[test]
    fn rejects_garbage_and_truncated_files() {
        assert!(parse(b"pas un raccourci", None).is_none());
        assert!(parse(&[0u8; 200], None).is_none());
        let good = build(Some(r"C:\a.exe"), false, None, Some("-x"), None);
        for cut in [HEADER_SIZE, HEADER_SIZE + 3, good.len() / 2] {
            // Tronqué : soit rien, soit une lecture partielle cohérente, jamais de panique.
            let _ = parse(&good[..cut], None);
        }
        assert_eq!(cp1252(0x80), '€');
        assert_eq!(cp1252(0xE9), 'é');
    }
}
