use regex::Regex;
use serde::Serialize;
use std::collections::HashSet;
use std::sync::{LazyLock, Mutex};

use crate::core::common::{CancelToken, Job, Os, Proc, Ps, Store};

#[derive(Clone, Debug, Serialize)]
pub struct BloatApp {
    pub pattern: String,
    pub label: String,
    pub note: String,
    pub package: String,
    pub package_name: String,
    pub recommended: bool,
    pub selected: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct SoftApp {
    pub id: String,
    pub label: String,
    pub note: String,
    pub group: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct WingetSearchHit {
    pub name: String,
    pub id: String,
    pub version: String,
    pub meta: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct UpgradeApp {
    pub name: String,
    pub id: String,
    pub current: String,
    pub available: String,
    pub version_summary: String,
}

static SAFE_PKG_ID: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[A-Za-z0-9][A-Za-z0-9.+_\-]{0,127}$").unwrap());
static MULTI_SPACE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s{2,}").unwrap());
static NON_WS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\S+").unwrap());

const WINGET_ADMIN_SCOPE_BLOCKED: i32 = -1978335107; // 0x8A1500CD

pub struct AppsCatalog;

impl AppsCatalog {
    pub fn is_valid_winget_id(id: &str) -> bool {
        SAFE_PKG_ID.is_match(id)
    }

    pub fn templates() -> Vec<BloatApp> {
        let b = |pat: &str, label: &str, rec: bool, note: &str| BloatApp {
            pattern: pat.to_string(),
            label: label.to_string(),
            note: note.to_string(),
            package: String::new(),
            package_name: String::new(),
            recommended: rec,
            selected: rec,
        };
        vec![
            b("Microsoft.BingNews", "Actualités", true, "Flux d'actualités MSN"),
            b("Microsoft.BingWeather", "Météo", false, "Pratique pour certains"),
            b("Microsoft.BingSearch", "Recherche Bing", true, "Intégration Bing"),
            b("Microsoft.BingFinance", "Finance MSN", true, "Flux boursier MSN"),
            b("Microsoft.BingSports", "Sports MSN", true, "Flux sportif MSN"),
            b("Microsoft.BingTravel", "Voyages MSN", true, "Application obsolète"),
            b("Microsoft.BingFoodAndDrink", "Cuisine MSN", true, "Application obsolète"),
            b("Microsoft.BingHealthAndFitness", "Santé MSN", true, "Application obsolète"),
            b("Microsoft.GetHelp", "Obtenir de l'aide", true, "Rarement utilisé"),
            b("Microsoft.Getstarted", "Astuces", true, "Promotion de fonctionnalités"),
            b("Microsoft.MicrosoftOfficeHub", "Microsoft 365 (raccourci)", true, "Publicité pour l'abonnement"),
            b("Microsoft.MicrosoftSolitaireCollection", "Solitaire Collection", true, "Contient de la publicité"),
            b("Microsoft.MicrosoftJournal", "Microsoft Journal", true, "Prise de notes stylet"),
            b("Microsoft.Office.Sway", "Sway", true, "Présentations en ligne Microsoft"),
            b("Microsoft.NetworkSpeedTest", "Test de débit", true, "Application Microsoft obsolète"),
            b("Microsoft.OneConnect", "Forfaits mobiles", true, "Connectivité cellulaire rarement utile"),
            b("Microsoft.Print3D", "Impression 3D", true, "Imprimantes 3D uniquement"),
            b("Microsoft.Messaging", "Messagerie", true, "Application obsolète"),
            b("Microsoft.People", "Contacts", true, "Application obsolète"),
            b("Microsoft.PowerAutomateDesktop", "Power Automate", true, "Automatisation pour professionnels"),
            b("Microsoft.Todos", "To Do", false, "Listes de tâches"),
            b("Microsoft.WindowsCommunicationsApps", "Courrier et Calendrier", true, "Remplacé par Outlook / webmail"),
            b("Microsoft.WindowsFeedbackHub", "Hub de commentaires", true, "Envoi d'avis à Microsoft"),
            b("Microsoft.WindowsMaps", "Cartes", true, "Application obsolète"),
            b("Microsoft.WindowsSoundRecorder", "Enregistreur vocal", false, ""),
            b("Microsoft.YourPhone", "Mobile connecté", false, "Liaison avec un téléphone"),
            b("Microsoft.ZuneMusic", "Lecteur multimédia", false, "Lecture audio de Windows"),
            b("Microsoft.ZuneVideo", "Films et TV", true, "Remplacé par le Lecteur"),
            b("Microsoft.XboxApp", "Xbox (ancienne)", false, "Utile pour Game Pass"),
            b("Microsoft.GamingApp", "Xbox", false, "Utile pour Game Pass"),
            b("Microsoft.XboxGamingOverlay", "Xbox Game Bar", false, "Capture et surcouche en jeu"),
            b("Microsoft.XboxGameOverlay", "Xbox Game Overlay", false, ""),
            b("Microsoft.XboxSpeechToTextOverlay", "Xbox Speech to Text", true, ""),
            b("Microsoft.Xbox.TCUI", "Xbox TCUI", false, "Nécessaire à certains jeux Xbox"),
            b("Microsoft.XboxIdentityProvider", "Xbox Identity", false, "Connexion aux jeux Xbox"),
            b("Microsoft.MixedReality.Portal", "Portail de réalité mixte", true, ""),
            b("Microsoft.Microsoft3DViewer", "Visionneuse 3D", true, ""),
            b("Microsoft.MSPaint", "Paint 3D", true, "Paint classique non concerné"),
            b("Microsoft.SkypeApp", "Skype", true, "Service arrêté par Microsoft"),
            b("Microsoft.Office.OneNote", "OneNote (Store)", false, ""),
            b("Microsoft.Wallet", "Portefeuille", true, ""),
            b("Microsoft.549981C3F5F10", "Cortana", true, "Service arrêté"),
            b("Microsoft.Copilot", "Copilot", false, "Assistant IA de Microsoft"),
            b("Microsoft.Windows.Ai.Copilot.Provider", "Fournisseur Copilot IA", false, "Extension IA Windows"),
            b("Microsoft.Windows.DevHome", "Dev Home", true, "Pour développeurs, abandonné"),
            b("Microsoft.OutlookForWindows", "Outlook (nouveau)", false, ""),
            b("MicrosoftCorporationII.MicrosoftFamily", "Family Safety", true, "Contrôle parental"),
            b("MicrosoftCorporationII.QuickAssist", "Assistance rapide", false, "Aide à distance"),
            b("MicrosoftTeams", "Teams (ancien)", true, ""),
            b("MSTeams", "Teams", false, "Si vous n'utilisez pas Teams"),
            b("Clipchamp.Clipchamp", "Clipchamp", true, "Montage vidéo en ligne"),
            b("SpotifyAB.SpotifyMusic", "Spotify", true, "Installé d'office"),
            b("Disney.", "Disney+", true, "Installé d'office"),
            b("king.com.", "Jeux King (Candy Crush...)", true, "Installés d'office"),
            b("Facebook.", "Facebook / Instagram", true, "Installés d'office"),
            b("BytedancePte.", "TikTok", true, "Installé d'office"),
            b("AmazonVideo.PrimeVideo", "Prime Video", true, "Installé d'office"),
            b("7EE7776C.LinkedInforWindows", "LinkedIn", true, "Installé d'office"),
            b("Netflix", "Netflix", false, ""),
            b("22364Disney.", "Disney+", true, "Installé d'office"),
            b("Microsoft.Advertising.Xaml", "Bibliothèque publicitaire", true, "Ancienne, inutile"),
            b("Microsoft.WindowsAlarms", "Horloge", false, "Alarmes, minuteurs, horloges mondiales"),
            b("Microsoft.MicrosoftStickyNotes", "Pense-bêtes", false, "Notes sur le bureau"),
            b("Microsoft.WindowsCamera", "Caméra", false, "Inutile sans webcam"),
            b("Microsoft.Whiteboard", "Whiteboard", false, "Tableau blanc collaboratif"),
        ]
    }

    pub fn bloat_prefixes_for_image() -> Vec<String> {
        Self::templates()
            .into_iter()
            .filter(|t| t.recommended)
            .map(|t| t.pattern)
            .collect()
    }

    pub fn all_patterns() -> Vec<String> {
        let mut seen = HashSet::new();
        Self::templates()
            .into_iter()
            .map(|t| t.pattern)
            .filter(|p| seen.insert(p.clone()))
            .collect()
    }

    pub fn list_installed() -> Result<Vec<BloatApp>, String> {
        let (out, err) = Ps::run(
            "Get-AppxPackage | ForEach-Object { $_.Name + '|' + $_.PackageFullName }",
            &CancelToken::new(),
        );
        if !err.is_empty() && out.is_empty() {
            return Err(err);
        }
        let tmpls = Self::templates();
        let mut res = Vec::new();
        for line in out.lines() {
            let Some((name, full)) = line.split_once('|') else {
                continue;
            };
            let matched = tmpls.iter().find(|t| {
                if t.pattern.ends_with('.') {
                    name.to_ascii_lowercase()
                        .starts_with(&t.pattern.to_ascii_lowercase())
                } else {
                    name.eq_ignore_ascii_case(&t.pattern)
                }
            });
            if let Some(m) = matched {
                res.push(BloatApp {
                    pattern: m.pattern.clone(),
                    label: m.label.clone(),
                    note: m.note.clone(),
                    recommended: m.recommended,
                    selected: m.recommended,
                    package: full.trim().to_string(),
                    package_name: name.trim().to_string(),
                });
            }
        }
        res.sort_by(|a, b| {
            b.recommended
                .cmp(&a.recommended)
                .then_with(|| a.label.to_lowercase().cmp(&b.label.to_lowercase()))
        });
        Ok(res)
    }

    pub fn remove(app: &BloatApp, provisioned: bool, job: &Job) {
        job.log(format!("Retrait : {}", app.label));
        let (_, err) = Ps::run(
            &format!("Remove-AppxPackage -Package {} -ErrorAction Stop", Ps::quote(&app.package)),
            &job.token,
        );
        if !err.is_empty() {
            job.log(format!("  {}", err));
        }
        if provisioned && Os::is_admin() {
            let _ = Ps::run(
                &format!(
                    "Get-AppxProvisionedPackage -Online | Where-Object DisplayName -eq {} | Remove-AppxProvisionedPackage -Online -ErrorAction SilentlyContinue | Out-Null",
                    Ps::quote(&app.package_name)
                ),
                &job.token,
            );
        }
        Store::add_history(
            &format!("app:{}", app.package_name),
            &format!("Application : {}", app.label),
            "Retirée (réinstallable depuis le Store)",
        );
    }

    pub fn software() -> Vec<SoftApp> {
        let s = |id: &str, label: &str, group: &str, note: &str| SoftApp {
            id: id.to_string(),
            label: label.to_string(),
            group: group.to_string(),
            note: note.to_string(),
        };
        vec![
            s("Mozilla.Firefox", "Firefox", "Navigateurs", "Navigateur indépendant"),
            s("Google.Chrome", "Chrome", "Navigateurs", ""),
            s("Brave.Brave", "Brave", "Navigateurs", "Bloqueur de pubs intégré"),
            s("LibreWolf.LibreWolf", "LibreWolf", "Navigateurs", "Firefox centré confidentialité"),

            s("Microsoft.PowerToys", "PowerToys", "Personnalisation", "FancyZones, Command Palette, Color Picker (Microsoft)"),
            s("CharlesMilette.TranslucentTB", "TranslucentTB", "Personnalisation", "Barre des tâches transparente ou acrylique ultra-légère"),
            s("RamenSoftware.Windhawk", "Windhawk", "Personnalisation", "Marketplace de mods pour personnaliser Windows 11"),
            s("valinet.ExplorerPatcher", "ExplorerPatcher", "Personnalisation", "Retrouve la barre des tâches et l'interface classiques"),

            s("7zip.7zip", "7-Zip", "Utilitaires", "Archives"),
            s("voidtools.Everything", "Everything", "Utilitaires", "Recherche instantanée de fichiers"),
            s("MartiCliment.UniGetUI", "UniGetUI", "Utilitaires", "Interface graphique complète pour winget, Scoop et Chocolatey"),
            s("Notepad++.Notepad++", "Notepad++", "Utilitaires", "Éditeur de texte"),
            s("ShareX.ShareX", "ShareX", "Utilitaires", "Captures d'écran"),
            s("SumatraPDF.SumatraPDF", "Sumatra PDF", "Utilitaires", "Lecteur PDF très léger"),
            s("qBittorrent.qBittorrent", "qBittorrent", "Utilitaires", "Client BitTorrent libre, sans publicité"),
            s("LocalSend.LocalSend", "LocalSend", "Utilitaires", "Partage local PC / téléphone / TV sans cloud"),
            s("Genymobile.scrcpy", "scrcpy", "Utilitaires", "Affichage et contrôle d'écran Android en direct"),
            s("RustDesk.RustDesk", "RustDesk", "Utilitaires", "Prise en main à distance libre"),

            s("VideoLAN.VLC", "VLC", "Multimédia", "Lit tout"),
            s("OBSProject.OBSStudio", "OBS Studio", "Multimédia", "Enregistrement et diffusion"),
            s("HandBrake.HandBrake", "HandBrake", "Multimédia", "Conversion vidéo"),
            s("Audacity.Audacity", "Audacity", "Multimédia", "Édition audio"),
            s("KDE.Krita", "Krita", "Multimédia", "Dessin"),
            s("GIMP.GIMP", "GIMP", "Multimédia", "Retouche d'images"),
            s("dotPDN.PaintDotNet", "Paint.NET", "Multimédia", "Retouche photo légère et rapide"),
            s("Inkscape.Inkscape", "Inkscape", "Multimédia", "Dessin vectoriel"),
            s("BlenderFoundation.Blender", "Blender", "Multimédia", "Modélisation et rendu 3D"),
            s("Spotify.Spotify", "Spotify", "Multimédia", "Musique en streaming"),

            s("TheDocumentFoundation.LibreOffice", "LibreOffice", "Bureautique", "Suite bureautique gratuite"),
            s("Mozilla.Thunderbird", "Thunderbird", "Bureautique", "Messagerie"),
            s("Adobe.Acrobat.Reader.64-bit", "Acrobat Reader", "Bureautique", "Lecteur PDF d'Adobe"),
            s("Obsidian.Obsidian", "Obsidian", "Bureautique", "Notes et base de connaissances"),

            s("Discord.Discord", "Discord", "Communication", ""),
            s("OpenWhisperSystems.Signal", "Signal", "Communication", "Messagerie chiffrée"),
            s("Zoom.Zoom", "Zoom", "Communication", ""),
            s("Telegram.TelegramDesktop", "Telegram", "Communication", ""),

            s("Valve.Steam", "Steam", "Jeux", ""),
            s("EpicGames.EpicGamesLauncher", "Epic Games", "Jeux", ""),
            s("GOG.Galaxy", "GOG Galaxy", "Jeux", "Jeux sans DRM"),

            s("Bitwarden.Bitwarden", "Bitwarden", "Sécurité", "Gestionnaire de mots de passe"),
            s("KeePassXCTeam.KeePassXC", "KeePassXC", "Sécurité", "Mots de passe, hors ligne"),
            s("Malwarebytes.Malwarebytes", "Malwarebytes", "Sécurité", "Analyse complémentaire"),

            s("CrystalDewWorld.CrystalDiskInfo", "CrystalDiskInfo", "Diagnostic", "Santé des disques"),
            s("REALiX.HWiNFO", "HWiNFO", "Diagnostic", "Matériel et températures"),
            s("AntibodySoftware.WizTree", "WizTree", "Diagnostic", "Espace disque"),
            s("Klocman.BulkCrapUninstaller", "BCUninstaller", "Diagnostic", "Désinstallation en masse"),
            s("Microsoft.Sysinternals.Autoruns", "Autoruns", "Diagnostic", "Démarrage en détail"),

            s("Ventoy.Ventoy", "Ventoy", "Clés USB", "Clé multiboot"),
            s("Rufus.Rufus", "Rufus", "Clés USB", "Référence des clés bootables"),

            s("Microsoft.VisualStudioCode", "VS Code", "Développement", ""),
            s("Git.Git", "Git", "Développement", ""),
            s("Python.Python.3.13", "Python 3.13", "Développement", ""),
            s("Microsoft.WindowsTerminal", "Windows Terminal", "Développement", "Terminal moderne à onglets"),
            s("Oracle.VirtualBox", "VirtualBox", "Développement", "Machines virtuelles"),
            s("WinSCP.WinSCP", "WinSCP", "Développement", "Transfert SFTP / FTP"),

            s("Microsoft.VCRedist.2015+.x64", "Visual C++ 2015+", "Composants", "Requis par beaucoup de jeux"),
            s("Microsoft.DotNet.DesktopRuntime.8", ".NET Desktop 8", "Composants", "Requis par certaines applications"),
        ]
    }

    pub fn quick_pack_ids(pack: &str) -> &'static [&'static str] {
        match pack {
            "essentials" => &[
                "Mozilla.Firefox",
                "7zip.7zip",
                "VideoLAN.VLC",
                "SumatraPDF.SumatraPDF",
                "LocalSend.LocalSend",
            ],
            "productivity" => &[
                "Microsoft.PowerToys",
                "voidtools.Everything",
                "Notepad++.Notepad++",
                "ShareX.ShareX",
                "Obsidian.Obsidian",
            ],
            "personalize" => &[
                "Microsoft.PowerToys",
                "CharlesMilette.TranslucentTB",
                "RamenSoftware.Windhawk",
                "MartiCliment.UniGetUI",
            ],
            "dev" => &[
                "Microsoft.VisualStudioCode",
                "Git.Git",
                "Microsoft.WindowsTerminal",
                "Python.Python.3.13",
                "7zip.7zip",
            ],
            _ => &[],
        }
    }

    pub fn winget_available() -> bool {
        Proc::run_raw("winget.exe", "--version", |_| {}, &CancelToken::new(), None)
            .map(|c| c == 0)
            .unwrap_or(false)
    }

    pub fn install_by_id(id: &str, label: &str, job: &Job) -> Result<i32, String> {
        if id.trim().is_empty() || !SAFE_PKG_ID.is_match(id) {
            return Err("Identifiant de paquet invalide.".to_string());
        }
        job.status(format!(
            "Installation de {}",
            if label.trim().is_empty() { id } else { label }
        ));
        let base_args = format!(
            "install --id \"{}\" --exact --source winget --silent --accept-package-agreements --accept-source-agreements --disable-interactivity",
            id
        );
        let log_line = |l: &str| {
            if l.len() > 3 && !l.contains('█') && !l.contains('▒') {
                job.log(l.trim());
            }
        };
        let mut code = Proc::run_raw("winget.exe", &base_args, log_line, &job.token, None)?;
        if code == WINGET_ADMIN_SCOPE_BLOCKED {
            job.log("winget refuse l'installation utilisateur en mode administrateur : nouvelle tentative au niveau machine…");
            code = Proc::run_raw(
                "winget.exe",
                &format!("{} --scope machine", base_args),
                log_line,
                &job.token,
                None,
            )?;
        }
        Ok(code)
    }

    pub fn search_winget(query: &str, token: &CancelToken) -> Vec<WingetSearchHit> {
        let q = query.trim().replace('"', "");
        if q.chars().count() < 2 {
            return Vec::new();
        }
        let out = Mutex::new(String::new());
        let _ = Proc::run_raw(
            "winget.exe",
            &format!(
                "search \"{}\" --source winget --accept-source-agreements --disable-interactivity -n 30",
                q
            ),
            |l| {
                if let Ok(mut g) = out.lock() {
                    g.push_str(l);
                    g.push('\n');
                }
            },
            token,
            None,
        );
        Self::parse_winget_search(&out.into_inner().unwrap_or_default())
    }

    pub fn parse_winget_search(output: &str) -> Vec<WingetSearchHit> {
        let mut res = Vec::new();
        let lines: Vec<&str> = output.lines().filter(|l| !l.trim().is_empty()).collect();
        let Some(sep) = lines
            .iter()
            .position(|l| {
                let t = l.trim();
                t.len() >= 16 && t.chars().all(|c| c == '-')
            })
        else {
            return res;
        };
        if sep == 0 {
            return res;
        }
        let header = lines[sep - 1];
        let cols: Vec<usize> = NON_WS.find_iter(header).map(|m| m.start()).collect();
        if cols.len() < 3 {
            return res;
        }
        let (id_col, ver_col) = (cols[1], cols[2]);
        let match_col = cols.get(3).copied();

        let mut seen = HashSet::new();
        for &l in &lines[sep + 1..] {
            if l.len() <= ver_col {
                continue;
            }
            let mut name = slice_cols(l, 0, id_col);
            let mut id = slice_cols(l, id_col, ver_col);
            let mut ver = match match_col {
                Some(mc) if mc > ver_col => slice_cols(l, ver_col, mc),
                _ => slice_cols(l, ver_col, l.len()),
            };
            if !SAFE_PKG_ID.is_match(&id) {
                let parts: Vec<&str> = MULTI_SPACE.split(l.trim()).collect();
                if parts.len() < 3 || !SAFE_PKG_ID.is_match(parts[1]) {
                    continue;
                }
                name = parts[0].to_string();
                id = parts[1].to_string();
                ver = parts[2].to_string();
            }
            if name.is_empty() || !seen.insert(id.to_ascii_lowercase()) {
                continue;
            }
            let meta = if ver.is_empty() {
                id.clone()
            } else {
                format!("{}  ·  v{}", id, ver)
            };
            res.push(WingetSearchHit {
                name,
                id,
                version: ver,
                meta,
            });
        }
        res
    }

    pub fn list_upgrades(token: &CancelToken) -> Vec<UpgradeApp> {
        let out = Mutex::new(String::new());
        let _ = Proc::run_raw(
            "winget.exe",
            "upgrade --source winget --accept-source-agreements --disable-interactivity",
            |l| {
                if let Ok(mut g) = out.lock() {
                    g.push_str(l);
                    g.push('\n');
                }
            },
            token,
            None,
        );
        Self::parse_winget_upgrades(&out.into_inner().unwrap_or_default())
    }

    pub fn parse_winget_upgrades(output: &str) -> Vec<UpgradeApp> {
        let mut res = Vec::new();
        let lines: Vec<&str> = output.lines().filter(|l| !l.trim().is_empty()).collect();
        let Some(sep) = lines
            .iter()
            .position(|l| {
                let t = l.trim();
                t.len() >= 20 && t.chars().all(|c| c == '-')
            })
        else {
            return res;
        };
        if sep == 0 {
            return res;
        }
        let header = lines[sep - 1];
        let cols: Vec<usize> = NON_WS.find_iter(header).map(|m| m.start()).collect();
        if cols.len() < 4 {
            return res;
        }
        let (id_col, cur_col, avail_col) = (cols[1], cols[2], cols[3]);
        let src_col = cols.get(4).copied();

        let mut seen = HashSet::new();
        for &l in &lines[sep + 1..] {
            if l.len() <= avail_col {
                continue;
            }
            if l.trim_start()
                .chars()
                .next()
                .map(|c| c.is_ascii_digit())
                .unwrap_or(false)
                && !l.contains("  ")
            {
                break;
            }
            let mut name = slice_cols(l, 0, id_col);
            let mut id = slice_cols(l, id_col, cur_col);
            let mut cur = slice_cols(l, cur_col, avail_col);
            let mut avail = match src_col {
                Some(sc) if sc > avail_col => slice_cols(l, avail_col, sc),
                _ => slice_cols(l, avail_col, l.len()),
            };
            if !SAFE_PKG_ID.is_match(&id) {
                let parts: Vec<&str> = MULTI_SPACE.split(l.trim()).collect();
                if parts.len() < 4 || !SAFE_PKG_ID.is_match(parts[1]) {
                    continue;
                }
                name = parts[0].to_string();
                id = parts[1].to_string();
                cur = parts[2].to_string();
                avail = parts[3].to_string();
            }
            if name.is_empty() || avail.is_empty() || !seen.insert(id.to_ascii_lowercase()) {
                continue;
            }
            let version_summary = format!("{}  →  {}", if cur.is_empty() { "?" } else { &cur }, avail);
            res.push(UpgradeApp {
                name,
                id,
                current: cur,
                available: avail,
                version_summary,
            });
        }
        res.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        res
    }

    pub fn upgrade_by_id(id: &str, name: &str, job: &Job) -> Result<i32, String> {
        if !SAFE_PKG_ID.is_match(id) {
            return Err("Identifiant de paquet invalide.".to_string());
        }
        job.status(format!("Mise à jour de {}", name));
        Proc::run_raw(
            "winget.exe",
            &format!(
                "upgrade --id \"{}\" --exact --source winget --silent --accept-package-agreements --accept-source-agreements --disable-interactivity",
                id
            ),
            |l| {
                if l.len() > 3 && !l.contains('█') && !l.contains('▒') {
                    job.log(l.trim());
                }
            },
            &job.token,
            None,
        )
    }
}

fn slice_cols(s: &str, start: usize, end: usize) -> String {
    let chars: Vec<char> = s.chars().collect();
    if start >= chars.len() || end <= start {
        return String::new();
    }
    let e = end.min(chars.len());
    chars[start..e].iter().collect::<String>().trim().to_string()
}
