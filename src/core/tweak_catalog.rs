use std::sync::LazyLock;

use crate::core::reg::{Hive, RegValue};
use crate::core::tweaks::{Effect, PcCondition, Prof, Risk, Tweak, TweakOp};

const ADV: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced";
const CDM: &str = r"Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager";
const POL: &str = r"SOFTWARE\Policies\Microsoft\Windows";
const DESK: &str = r"Control Panel\Desktop";
const THEME: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
const SEARCH: &str = r"Software\Microsoft\Windows\CurrentVersion\Search";

pub const CAT_PERF: &str = "Performance";
pub const CAT_GAME: &str = "Jeux";
pub const CAT_PRIV: &str = "Confidentialité";
pub const CAT_UI: &str = "Interface";
pub const CAT_NET: &str = "Réseau et mises à jour";
pub const CAT_SVC: &str = "Services";

pub const CATEGORIES: [&str; 6] = [CAT_PERF, CAT_GAME, CAT_PRIV, CAT_UI, CAT_NET, CAT_SVC];

pub const PRESET_ZEN: &[&str] = &[
    "ui.searchhide",
    "ui.taskview",
    "ui.nobadges",
    "perf.widgets",
    "ui.alttab_windows",
    "ui.snap_clean",
    "ui.shake",
    "ui.chat",
    "priv.startrecs",
];

pub const PRESET_DEV: &[&str] = &[
    "ui.ext",
    "ui.hidden",
    "ui.thispc",
    "ui.classic",
    "ui.compact",
    "ui.fullpath_title",
    "ui.expand_folder",
    "ui.alttab_windows",
    "ui.endtask",
    "ui.clipboard_history",
    "ui.fast_keyboard",
    "ui.longpaths",
    "perf.menudelay",
    "ui.sync_ads",
];

pub const PRESET_CLASSIC: &[&str] = &[
    "ui.left",
    "ui.classic",
    "ui.compact",
    "ui.thispc",
    "ui.nocombine",
    "ui.gallery",
    "ui.hide_home",
    "ui.seconds",
    "ui.sync_ads",
];

pub const WIZARD_DEBLOAT: &[&str] = &[
    "priv.copilot",
    "priv.recall",
    "priv.suggest",
    "priv.startrecs",
    "priv.bing",
    "priv.spotlight",
    "priv.edge_ai",
    "priv.edge_extras",
    "priv.consumer",
    "ui.nag",
    "perf.widgets",
];

pub const WIZARD_DESKTOP: &[&str] = &[
    "ui.ext",
    "ui.thispc",
    "ui.classic",
    "ui.alttab_windows",
    "ui.endtask",
    "ui.sync_ads",
    "ui.clipboard_history",
    "ui.longpaths",
    "perf.menudelay",
];

pub const WIZARD_UPDATES: &[&str] = &["net.defer_features", "net.noreboot", "net.p2p"];

pub const PERSONALIZE_GROUPS: &[(&str, &[&str])] = &[
    (
        "Barre des tâches et menu Démarrer",
        &[
            "ui.left",
            "ui.searchhide",
            "ui.searchicon",
            "ui.taskview",
            "ui.nobadges",
            "ui.nocombine",
            "ui.start_morepins",
            "ui.endtask",
            "ui.seconds",
            "perf.widgets",
            "ui.chat",
            "priv.startrecs",
        ],
    ),
    (
        "Explorateur de fichiers",
        &[
            "ui.ext",
            "ui.hidden",
            "ui.thispc",
            "ui.classic",
            "ui.compact",
            "ui.fullpath_title",
            "ui.expand_folder",
            "ui.sync_ads",
            "ui.gallery",
            "ui.hide_home",
            "ui.recent",
        ],
    ),
    (
        "Fenêtres, focus et confort de saisie",
        &[
            "ui.dark",
            "ui.accent_titlebar",
            "ui.alttab_windows",
            "ui.clipboard_history",
            "ui.fast_keyboard",
            "ui.snap_clean",
            "ui.shake",
            "perf.menudelay",
            "perf.transparency",
            "perf.visual",
            "ui.sticky",
            "ui.longpaths",
        ],
    ),
];

fn u_dw(key: &str, name: &str, v: i32, d: Option<i32>) -> TweakOp {
    TweakOp::reg(
        Hive::CurrentUser,
        key,
        name,
        Some(RegValue::DWord(v)),
        d.map(RegValue::DWord),
    )
}

fn u_str(key: &str, name: &str, v: &str, d: Option<&str>) -> TweakOp {
    TweakOp::reg(
        Hive::CurrentUser,
        key,
        name,
        Some(RegValue::String(v.to_string())),
        d.map(|s| RegValue::String(s.to_string())),
    )
}

fn u_bin(key: &str, name: &str, v: &[u8], d: &[u8]) -> TweakOp {
    TweakOp::reg(
        Hive::CurrentUser,
        key,
        name,
        Some(RegValue::Binary(v.to_vec())),
        Some(RegValue::Binary(d.to_vec())),
    )
}

fn m_dw(key: &str, name: &str, v: i32, d: Option<i32>) -> TweakOp {
    TweakOp::reg(
        Hive::LocalMachine,
        key,
        name,
        Some(RegValue::DWord(v)),
        d.map(RegValue::DWord),
    )
}

fn m_str(key: &str, name: &str, v: &str, d: Option<&str>) -> TweakOp {
    TweakOp::reg(
        Hive::LocalMachine,
        key,
        name,
        Some(RegValue::String(v.to_string())),
        d.map(|s| RegValue::String(s.to_string())),
    )
}

fn svc(name: &str, target: i32, def: i32) -> TweakOp {
    TweakOp::Service {
        name: name.to_string(),
        target,
        def,
    }
}

fn task(path: &str) -> TweakOp {
    TweakOp::Task {
        path: path.to_string(),
    }
}

#[allow(clippy::too_many_arguments)]
fn tw(
    id: &'static str,
    cat: &'static str,
    title: &'static str,
    desc: &'static str,
    risk: Risk,
    profiles: Prof,
    effect: Effect,
    ops: Vec<TweakOp>,
) -> Tweak {
    Tweak {
        id,
        cat,
        title,
        desc,
        risk,
        profiles,
        effect,
        min_build: 0,
        max_build: i32::MAX,
        condition: PcCondition::Always,
        warning: None,
        settings_uri: None,
        ops,
    }
}

static ALL_TWEAKS: LazyLock<Vec<Tweak>> = LazyLock::new(build_catalog);

pub struct TweakCatalog;

impl TweakCatalog {
    pub fn all() -> &'static [Tweak] {
        &ALL_TWEAKS
    }

    pub fn by_id(id: &str) -> Option<&'static Tweak> {
        ALL_TWEAKS.iter().find(|t| t.id == id)
    }

    pub fn for_profile(p: Prof) -> Vec<&'static Tweak> {
        ALL_TWEAKS
            .iter()
            .filter(|t| {
                t.profiles.contains(p) && t.is_supported() && t.fits_this_pc() && !t.blocked()
            })
            .collect()
    }

    pub fn matches(t: &Tweak, query: &str) -> bool {
        let q = query.trim().to_lowercase();
        if q.is_empty() {
            return true;
        }
        t.title.to_lowercase().contains(&q)
            || t.desc.to_lowercase().contains(&q)
            || t.cat.to_lowercase().contains(&q)
            || t.id.to_lowercase().contains(&q)
    }
}

fn build_catalog() -> Vec<Tweak> {
    let pol_feeds = format!(r"{}\Windows Feeds", POL);
    let pol_dvr = format!(r"{}\GameDVR", POL);
    let pol_dc = format!(r"{}\DataCollection", POL);
    let pol_sys = format!(r"{}\System", POL);
    let pol_copilot = format!(r"{}\WindowsCopilot", POL);
    let pol_ai = format!(r"{}\WindowsAI", POL);
    let pol_search = format!(r"{}\Windows Search", POL);
    let pol_cloud = format!(r"{}\CloudContent", POL);
    let pol_wer = format!(r"{}\Windows Error Reporting", POL);
    let pol_do = format!(r"{}\DeliveryOptimization", POL);
    let pol_wu = format!(r"{}\WindowsUpdate", POL);
    let pol_wu_au = format!(r"{}\WindowsUpdate\AU", POL);
    let desk_wm = format!(r"{}\WindowMetrics", DESK);
    let adv_dev = format!(r"{}\TaskbarDeveloperSettings", ADV);

    vec![
        // ───────────── PERFORMANCE ─────────────
        tw(
            "perf.visual",
            CAT_PERF,
            "Effets visuels allégés",
            "Supprime animations et ombres, garde le lissage des polices. Gain net sur les vieilles cartes graphiques.",
            Risk::Safe,
            Prof::OLD_PC,
            Effect::Logoff,
            vec![
                u_dw(
                    r"Software\Microsoft\Windows\CurrentVersion\Explorer\VisualEffects",
                    "VisualFXSetting",
                    3,
                    Some(0),
                ),
                u_bin(
                    DESK,
                    "UserPreferencesMask",
                    &[0x90, 0x12, 0x03, 0x80, 0x10, 0, 0, 0],
                    &[0x9E, 0x1E, 0x07, 0x80, 0x12, 0, 0, 0],
                ),
                u_str(&desk_wm, "MinAnimate", "0", Some("1")),
                u_dw(ADV, "TaskbarAnimations", 0, Some(1)),
                u_dw(ADV, "ListviewAlphaSelect", 0, Some(1)),
                u_dw(ADV, "ListviewShadow", 0, Some(1)),
                u_dw(r"Software\Microsoft\Windows\DWM", "EnableAeroPeek", 0, Some(1)),
            ],
        ),
        tw(
            "perf.transparency",
            CAT_PERF,
            "Désactiver la transparence",
            "Retire l'effet translucide de la barre des tâches et des menus. Soulage le processeur graphique.",
            Risk::Safe,
            Prof::OLD_PC | Prof::LAPTOP,
            Effect::Immediate,
            vec![u_dw(THEME, "EnableTransparency", 0, Some(1))],
        ),
        tw(
            "perf.menudelay",
            CAT_PERF,
            "Menus plus réactifs",
            "Réduit le délai d'ouverture des sous-menus de 400 à 50 ms.",
            Risk::Safe,
            Prof::OLD_PC | Prof::FRESH | Prof::GAMING,
            Effect::Logoff,
            vec![u_str(DESK, "MenuShowDelay", "50", Some("400"))],
        ),
        tw(
            "perf.startdelay",
            CAT_PERF,
            "Sans délai au démarrage des applications",
            "Windows attend normalement quelques secondes avant de lancer les programmes de démarrage. Utile surtout sur SSD.",
            Risk::Safe,
            Prof::FRESH | Prof::GAMING,
            Effect::Immediate,
            vec![
                u_dw(
                    r"Software\Microsoft\Windows\CurrentVersion\Explorer\Serialize",
                    "StartupDelayInMSec",
                    0,
                    None,
                ),
                u_dw(
                    r"Software\Microsoft\Windows\CurrentVersion\Explorer\Serialize",
                    "WaitForIdleState",
                    0,
                    None,
                ),
            ],
        )
        .cond(PcCondition::NotOnHdd),
        tw(
            "perf.bgapps",
            CAT_PERF,
            "Bloquer les applications en arrière-plan",
            "Les applications du Store ne tournent plus en tâche de fond. Certaines notifications peuvent arriver plus tard.",
            Risk::Moderate,
            Prof::OLD_PC | Prof::LAPTOP,
            Effect::Immediate,
            vec![
                u_dw(
                    r"Software\Microsoft\Windows\CurrentVersion\BackgroundAccessApplications",
                    "GlobalUserDisabled",
                    1,
                    Some(0),
                ),
                u_dw(SEARCH, "BackgroundAppGlobalToggle", 0, None),
            ],
        ),
        tw(
            "perf.widgets",
            CAT_PERF,
            "Désactiver les widgets et les actualités",
            "Supprime le panneau d'actualités de la barre des tâches, qui garde un navigateur web en mémoire.",
            Risk::Safe,
            Prof::ALL5,
            Effect::Logoff,
            vec![
                m_dw(r"SOFTWARE\Policies\Microsoft\Dsh", "AllowNewsAndInterests", 0, None),
                m_dw(&pol_feeds, "EnableFeeds", 0, None),
            ],
        )
        .min_b(19041)
        .manual("ms-settings:taskbar"),
        tw(
            "perf.edge",
            CAT_PERF,
            "Empêcher Edge de rester en mémoire",
            "Coupe le préchargement d'Edge et son activité une fois fermé. Edge affichera « géré par votre organisation ».",
            Risk::Safe,
            Prof::OLD_PC | Prof::LAPTOP | Prof::GAMING,
            Effect::Immediate,
            vec![
                m_dw(r"SOFTWARE\Policies\Microsoft\Edge", "StartupBoostEnabled", 0, None),
                m_dw(r"SOFTWARE\Policies\Microsoft\Edge", "BackgroundModeEnabled", 0, None),
            ],
        ),
        tw(
            "perf.search",
            CAT_PERF,
            "Arrêter l'indexation de la recherche",
            "Évite le disque à 100 % sur un disque dur. La recherche reste possible, mais les résultats seront plus lents.",
            Risk::Moderate,
            Prof::OLD_PC,
            Effect::Immediate,
            vec![svc("WSearch", 4, 2)],
        )
        .cond(PcCondition::OnHdd),
        tw(
            "perf.sysmain",
            CAT_PERF,
            "Désactiver SysMain (Superfetch)",
            "À essayer si le disque reste saturé. Peu utile sur SSD, et peut ralentir l'ouverture des applications sur HDD avec assez de RAM.",
            Risk::Moderate,
            Prof::NONE,
            Effect::Immediate,
            vec![svc("SysMain", 4, 2)],
        ),
        tw(
            "perf.lastaccess",
            CAT_PERF,
            "Ne plus enregistrer la date de dernier accès",
            "Évite une écriture sur le disque à chaque lecture de fichier. Gain réel sur disque dur.",
            Risk::Safe,
            Prof::OLD_PC,
            Effect::Reboot,
            vec![m_dw(
                r"SYSTEM\CurrentControlSet\Control\FileSystem",
                "NtfsDisableLastAccessUpdate",
                0x8000_0001u32 as i32,
                Some(0x8000_0002u32 as i32),
            )],
        )
        .cond(PcCondition::OnHdd),
        tw(
            "perf.hibernate",
            CAT_PERF,
            "Désactiver la veille prolongée",
            "Libère plusieurs Go (hiberfil.sys) sur un petit disque. Désactive aussi le démarrage rapide.",
            Risk::Moderate,
            Prof::NONE,
            Effect::Immediate,
            vec![TweakOp::Cmd {
                exe: "powercfg.exe".to_string(),
                on_args: "/h off".to_string(),
                off_args: "/h on".to_string(),
                check_key: r"SYSTEM\CurrentControlSet\Control\Power".to_string(),
                check_val_name: "HibernateEnabled".to_string(),
                check_expected: 0,
                text: "powercfg /h off".to_string(),
            }],
        ),
        tw(
            "perf.faststart",
            CAT_PERF,
            "Désactiver le démarrage rapide",
            "Un arrêt devient un vrai arrêt. Le démarrage à froid sera un peu plus long, mais règle bien des pilotes capricieux.",
            Risk::Moderate,
            Prof::NONE,
            Effect::Reboot,
            vec![m_dw(
                r"SYSTEM\CurrentControlSet\Control\Session Manager\Power",
                "HiberbootEnabled",
                0,
                Some(1),
            )],
        ),
        tw(
            "perf.storagesense",
            CAT_PERF,
            "Activer l'assistant de stockage",
            "Windows supprime automatiquement les fichiers temporaires inutiles quand l'espace vient à manquer.",
            Risk::Safe,
            Prof::FRESH | Prof::OLD_PC,
            Effect::Immediate,
            vec![u_dw(
                r"Software\Microsoft\Windows\CurrentVersion\StorageSense\Parameters\StoragePolicy",
                "01",
                1,
                Some(0),
            )],
        )
        .min_b(17763),
        tw(
            "perf.ntfsmem",
            CAT_PERF,
            "Cache NTFS élargi",
            "Windows garde davantage de métadonnées de fichiers en mémoire : les gros dossiers s'ouvrent plus vite. Réservé aux PC qui ont au moins 16 Go de RAM.",
            Risk::Moderate,
            Prof::NONE,
            Effect::Reboot,
            vec![m_dw(
                r"SYSTEM\CurrentControlSet\Control\FileSystem",
                "NtfsMemoryUsage",
                2,
                None,
            )],
        )
        .cond(PcCondition::RamAtLeast15Gb),
        tw(
            "perf.throttling",
            CAT_PERF,
            "Désactiver la limitation énergétique des processus",
            "Empêche Windows de brider la fréquence CPU des tâches en arrière-plan (audio, rendu, streaming). Réservé aux PC fixes.",
            Risk::Moderate,
            Prof::NONE,
            Effect::Reboot,
            vec![m_dw(
                r"SYSTEM\CurrentControlSet\Control\Power\PowerThrottling",
                "PowerThrottlingOff",
                1,
                None,
            )],
        )
        .cond(PcCondition::Desktop),

        // ───────────── JEUX ─────────────
        tw(
            "game.mode",
            CAT_GAME,
            "Activer le mode Jeu",
            "Windows donne la priorité au jeu et suspend les mises à jour de pilotes pendant la partie.",
            Risk::Safe,
            Prof::GAMING,
            Effect::Immediate,
            vec![
                u_dw(r"Software\Microsoft\GameBar", "AutoGameModeEnabled", 1, None),
                u_dw(r"Software\Microsoft\GameBar", "AllowAutoGameMode", 1, None),
            ],
        ),
        tw(
            "game.dvr",
            CAT_GAME,
            "Couper l'enregistrement en arrière-plan",
            "Désactive Game DVR, qui encode en permanence les dernières minutes de jeu.",
            Risk::Safe,
            Prof::GAMING | Prof::OLD_PC,
            Effect::Logoff,
            vec![
                u_dw(r"System\GameConfigStore", "GameDVR_Enabled", 0, Some(1)),
                u_dw(
                    r"Software\Microsoft\Windows\CurrentVersion\GameDVR",
                    "AppCaptureEnabled",
                    0,
                    None,
                ),
                m_dw(&pol_dvr, "AllowGameDVR", 0, None),
            ],
        ),
        tw(
            "game.hags",
            CAT_GAME,
            "Planification GPU accélérée (HAGS)",
            "Réduit la latence lorsque la carte graphique et son pilote le gèrent. Sans effet sinon.",
            Risk::Moderate,
            Prof::GAMING,
            Effect::Reboot,
            vec![m_dw(
                r"SYSTEM\CurrentControlSet\Control\GraphicsDrivers",
                "HwSchMode",
                2,
                Some(1),
            )],
        )
        .min_b(19041),
        tw(
            "game.vrr",
            CAT_GAME,
            "Optimisations pour les jeux fenêtrés (VRR)",
            "Active le taux de rafraîchissement variable et réduit la latence d'affichage des jeux en fenêtre sans bordure.",
            Risk::Safe,
            Prof::GAMING,
            Effect::Reboot,
            vec![u_str(
                r"Software\Microsoft\DirectX\UserGpuPreferences",
                "DirectXUserGlobalSettings",
                "VRROptimizeEnable=1;SwapEffectUpgradeEnable=1;",
                None,
            )],
        )
        .min_b(22621),
        tw(
            "game.mouse",
            CAT_GAME,
            "Souris sans accélération",
            "Le déplacement du curseur devient proportionnel au geste. Précieux pour viser.",
            Risk::Safe,
            Prof::GAMING,
            Effect::Logoff,
            vec![
                u_str(r"Control Panel\Mouse", "MouseSpeed", "0", Some("1")),
                u_str(r"Control Panel\Mouse", "MouseThreshold1", "0", Some("6")),
                u_str(r"Control Panel\Mouse", "MouseThreshold2", "0", Some("10")),
            ],
        ),
        tw(
            "game.highperf",
            CAT_GAME,
            "Plan d'alimentation Performances élevées",
            "Le processeur reste à sa fréquence haute. À réserver à un PC fixe : consommation et chaleur augmentent.",
            Risk::Moderate,
            Prof::GAMING,
            Effect::Immediate,
            vec![TweakOp::PowerPlanHighPerf],
        )
        .cond(PcCondition::Desktop),
        tw(
            "game.fso",
            CAT_GAME,
            "Désactiver les optimisations plein écran",
            "Les jeux en plein écran retrouvent le mode exclusif classique. Corrige parfois des saccades ou un délai d'affichage ; à essayer jeu par jeu.",
            Risk::Moderate,
            Prof::NONE,
            Effect::Logoff,
            vec![
                u_dw(r"System\GameConfigStore", "GameDVR_FSEBehaviorMode", 2, Some(0)),
                u_dw(r"System\GameConfigStore", "GameDVR_HonorUserFSEBehaviorMode", 1, Some(0)),
                u_dw(r"System\GameConfigStore", "GameDVR_FSEBehavior", 2, Some(0)),
                u_dw(
                    r"System\GameConfigStore",
                    "GameDVR_DXGIHonorFSEWindowsCompatible",
                    1,
                    Some(0),
                ),
            ],
        ),
        tw(
            "game.hvci",
            CAT_GAME,
            "Désactiver l'intégrité de la mémoire",
            "Gain possible en jeu, documenté par Microsoft, mais baisse réelle de la protection contre les pilotes malveillants.",
            Risk::Advanced,
            Prof::NONE,
            Effect::Reboot,
            vec![m_dw(
                r"SYSTEM\CurrentControlSet\Control\DeviceGuard\Scenarios\HypervisorEnforcedCodeIntegrity",
                "Enabled",
                0,
                Some(1),
            )],
        )
        .min_b(19041)
        .warn("Ce réglage réduit la sécurité de Windows. Ne l'activez que si vous en avez un besoin précis."),

        // ───────────── CONFIDENTIALITÉ ─────────────
        tw(
            "priv.telemetry",
            CAT_PRIV,
            "Réduire la télémétrie au minimum",
            "Limite les données de diagnostic envoyées à Microsoft et arrête le service DiagTrack. À éviter sur un PC Windows Insider.",
            Risk::Safe,
            Prof::OLD_PC | Prof::FRESH | Prof::PRIVACY | Prof::GAMING,
            Effect::Reboot,
            vec![
                m_dw(&pol_dc, "AllowTelemetry", 0, None),
                m_dw(&pol_dc, "LimitDiagnosticLogCollection", 1, None),
                svc("DiagTrack", 4, 2),
            ],
        )
        .cond(PcCondition::NotInsider),
        tw(
            "priv.ads",
            CAT_PRIV,
            "Couper l'identifiant publicitaire",
            "Les applications ne peuvent plus vous suivre pour personnaliser leurs publicités.",
            Risk::Safe,
            Prof::FRESH | Prof::PRIVACY,
            Effect::Immediate,
            vec![
                u_dw(r"Software\Microsoft\Windows\CurrentVersion\AdvertisingInfo", "Enabled", 0, Some(1)),
                u_dw(
                    r"Software\Microsoft\Windows\CurrentVersion\Privacy",
                    "TailoredExperiencesWithDiagnosticDataEnabled",
                    0,
                    Some(1),
                ),
                u_dw(r"Control Panel\International\User Profile", "HttpAcceptLanguageOptOut", 1, None),
            ],
        ),
        tw(
            "priv.suggest",
            CAT_PRIV,
            "Stopper suggestions et applications installées d'office",
            "Plus de publicités dans le menu Démarrer ni de Candy Crush qui réapparaît après une mise à jour.",
            Risk::Safe,
            Prof::FRESH | Prof::PRIVACY | Prof::OLD_PC,
            Effect::Immediate,
            vec![
                u_dw(CDM, "SilentInstalledAppsEnabled", 0, Some(1)),
                u_dw(CDM, "SystemPaneSuggestionsEnabled", 0, Some(1)),
                u_dw(CDM, "SoftLandingEnabled", 0, Some(1)),
                u_dw(CDM, "OemPreInstalledAppsEnabled", 0, Some(1)),
                u_dw(CDM, "PreInstalledAppsEnabled", 0, Some(1)),
                u_dw(CDM, "RotatingLockScreenOverlayEnabled", 0, Some(1)),
                u_dw(CDM, "SubscribedContent-338387Enabled", 0, Some(1)),
                u_dw(CDM, "SubscribedContent-338388Enabled", 0, Some(1)),
                u_dw(CDM, "SubscribedContent-338389Enabled", 0, Some(1)),
                u_dw(CDM, "SubscribedContent-338393Enabled", 0, Some(1)),
                u_dw(CDM, "SubscribedContent-353694Enabled", 0, Some(1)),
                u_dw(CDM, "SubscribedContent-353696Enabled", 0, Some(1)),
            ],
        ),
        tw(
            "priv.startrecs",
            CAT_PRIV,
            "Retirer les recommandations du menu Démarrer",
            "Masque les conseils et les promotions d'applications dans le menu Démarrer de Windows 11.",
            Risk::Safe,
            Prof::FRESH | Prof::PRIVACY,
            Effect::Explorer,
            vec![u_dw(ADV, "Start_IrisRecommendations", 0, Some(1))],
        )
        .min_b(22621),
        tw(
            "priv.bing",
            CAT_PRIV,
            "Retirer Bing de la recherche Windows",
            "Le menu Démarrer ne cherche plus que sur le PC. Plus rapide, et rien n'est envoyé sur le web.",
            Risk::Safe,
            Prof::FRESH | Prof::PRIVACY | Prof::OLD_PC,
            Effect::Explorer,
            vec![
                u_dw(SEARCH, "BingSearchEnabled", 0, None),
                u_dw(
                    r"Software\Policies\Microsoft\Windows\Explorer",
                    "DisableSearchBoxSuggestions",
                    1,
                    None,
                ),
            ],
        )
        .min_b(19041),
        tw(
            "priv.activity",
            CAT_PRIV,
            "Désactiver l'historique d'activité",
            "Windows ne conserve plus la liste des applications et documents utilisés.",
            Risk::Safe,
            Prof::FRESH | Prof::PRIVACY,
            Effect::Immediate,
            vec![
                m_dw(&pol_sys, "EnableActivityFeed", 0, None),
                m_dw(&pol_sys, "PublishUserActivities", 0, None),
                m_dw(&pol_sys, "UploadUserActivities", 0, None),
            ],
        ),
        tw(
            "priv.copilot",
            CAT_PRIV,
            "Masquer Copilot",
            "Retire le bouton et désactive l'intégration de Copilot dans Windows.",
            Risk::Safe,
            Prof::FRESH | Prof::PRIVACY | Prof::OLD_PC,
            Effect::Explorer,
            vec![
                u_dw(ADV, "ShowCopilotButton", 0, None),
                u_dw(
                    r"Software\Policies\Microsoft\Windows\WindowsCopilot",
                    "TurnOffWindowsCopilot",
                    1,
                    None,
                ),
                m_dw(&pol_copilot, "TurnOffWindowsCopilot", 1, None),
            ],
        )
        .min_b(22621),
        tw(
            "priv.recall",
            CAT_PRIV,
            "Désactiver Recall",
            "Empêche la capture régulière de l'écran sur les PC compatibles Copilot+.",
            Risk::Safe,
            Prof::FRESH | Prof::PRIVACY,
            Effect::Reboot,
            vec![
                m_dw(&pol_ai, "DisableAIDataAnalysis", 1, None),
                m_dw(&pol_ai, "AllowRecallEnablement", 0, None),
            ],
        )
        .min_b(26100),
        tw(
            "priv.cortana",
            CAT_PRIV,
            "Désactiver Cortana",
            "Retire Cortana de la recherche de Windows 10.",
            Risk::Safe,
            Prof::FRESH | Prof::PRIVACY | Prof::OLD_PC,
            Effect::Logoff,
            vec![m_dw(&pol_search, "AllowCortana", 0, None)],
        )
        .max_b(21999),
        tw(
            "priv.feedback",
            CAT_PRIV,
            "Stopper les demandes d'avis",
            "Windows ne vous interrompt plus pour vous demander votre opinion.",
            Risk::Safe,
            Prof::FRESH | Prof::PRIVACY,
            Effect::Immediate,
            vec![
                u_dw(r"Software\Microsoft\Siuf\Rules", "NumberOfSIUFInPeriod", 0, None),
                m_dw(&pol_dc, "DoNotShowFeedbackNotifications", 1, None),
            ],
        ),
        tw(
            "priv.inking",
            CAT_PRIV,
            "Ne plus analyser la saisie",
            "Windows cesse de collecter vos frappes et votre écriture pour personnaliser le clavier.",
            Risk::Safe,
            Prof::PRIVACY,
            Effect::Immediate,
            vec![
                u_dw(r"Software\Microsoft\InputPersonalization", "RestrictImplicitInkCollection", 1, None),
                u_dw(r"Software\Microsoft\InputPersonalization", "RestrictImplicitTextCollection", 1, None),
                u_dw(r"Software\Microsoft\InputPersonalization\TrainedDataStore", "HarvestContacts", 0, None),
                u_dw(r"Software\Microsoft\Personalization\Settings", "AcceptedPrivacyPolicy", 0, None),
            ],
        ),
        tw(
            "priv.ceip",
            CAT_PRIV,
            "Couper les tâches de collecte de données",
            "Désactive les tâches planifiées du programme d'amélioration de l'expérience utilisateur.",
            Risk::Safe,
            Prof::OLD_PC | Prof::PRIVACY,
            Effect::Immediate,
            vec![
                task(r"\Microsoft\Windows\Application Experience\Microsoft Compatibility Appraiser"),
                task(r"\Microsoft\Windows\Application Experience\ProgramDataUpdater"),
                task(r"\Microsoft\Windows\Autochk\Proxy"),
                task(r"\Microsoft\Windows\Customer Experience Improvement Program\Consolidator"),
                task(r"\Microsoft\Windows\Customer Experience Improvement Program\UsbCeip"),
                task(r"\Microsoft\Windows\DiskDiagnostic\Microsoft-Windows-DiskDiagnosticDataCollector"),
            ],
        ),
        tw(
            "priv.consumer",
            CAT_PRIV,
            "Bloquer les contenus promotionnels de Windows",
            "Stratégie « expériences grand public » : plus d'applications suggérées ni d'offres installées en arrière-plan. L'édition Famille ignore cette stratégie.",
            Risk::Safe,
            Prof::FRESH | Prof::PRIVACY,
            Effect::Logoff,
            vec![m_dw(&pol_cloud, "DisableWindowsConsumerFeatures", 1, None)],
        ),
        tw(
            "priv.wer",
            CAT_PRIV,
            "Ne plus envoyer les rapports d'erreurs",
            "Windows ne collecte plus, ni n'envoie à Microsoft, les rapports des programmes qui plantent.",
            Risk::Safe,
            Prof::PRIVACY,
            Effect::Immediate,
            vec![m_dw(&pol_wer, "Disabled", 1, None)],
        ),
        tw(
            "priv.edge_extras",
            CAT_PRIV,
            "Alléger Microsoft Edge (barre latérale et suivi)",
            "Coupe la barre latérale, l'assistant shopping et la télémétrie d'Edge via ses stratégies officielles.",
            Risk::Safe,
            Prof::PRIVACY | Prof::FRESH,
            Effect::Immediate,
            vec![
                m_dw(r"SOFTWARE\Policies\Microsoft\Edge", "HubsSidebarEnabled", 0, None),
                m_dw(r"SOFTWARE\Policies\Microsoft\Edge", "EdgeShoppingAssistantEnabled", 0, None),
                m_dw(r"SOFTWARE\Policies\Microsoft\Edge", "PersonalizationReportingEnabled", 0, None),
                m_dw(r"SOFTWARE\Policies\Microsoft\Edge", "DiagnosticData", 0, None),
            ],
        ),
        tw(
            "priv.spotlight",
            CAT_PRIV,
            "Couper Windows Spotlight et suggestions cloud",
            "Désactive les fonds d'écran et encarts publicitaires Windows Spotlight ainsi que les expériences personnalisées.",
            Risk::Safe,
            Prof::PRIVACY,
            Effect::Logoff,
            vec![
                m_dw(&pol_cloud, "DisableWindowsSpotlightFeatures", 1, None),
                m_dw(&pol_cloud, "DisableTailoredExperiencesWithDiagnosticData", 1, None),
            ],
        ),
        tw(
            "priv.edge_ai",
            CAT_PRIV,
            "Désactiver les encarts IA et Collections dans Edge",
            "Coupe le contexte Discover/Copilot, Collections et les recommandations d'Edge via ses stratégies officielles.",
            Risk::Safe,
            Prof::PRIVACY,
            Effect::Immediate,
            vec![
                m_dw(r"SOFTWARE\Policies\Microsoft\Edge", "DiscoverPageContextEnabled", 0, None),
                m_dw(r"SOFTWARE\Policies\Microsoft\Edge", "EdgeCollectionsEnabled", 0, None),
                m_dw(r"SOFTWARE\Policies\Microsoft\Edge", "ShowRecommendationsEnabled", 0, None),
                m_dw(
                    r"SOFTWARE\Policies\Microsoft\Edge",
                    "SpotlightExperiencesAndRecommendationsEnabled",
                    0,
                    None,
                ),
            ],
        ),
        tw(
            "priv.clipboard",
            CAT_PRIV,
            "Couper la synchro cloud du presse-papiers",
            "Empêche Windows d'envoyer ce que vous copiez dans le cloud Microsoft.",
            Risk::Safe,
            Prof::PRIVACY,
            Effect::Immediate,
            vec![m_dw(&pol_sys, "AllowCrossDeviceClipboard", 0, None)],
        ),
        tw(
            "priv.location",
            CAT_PRIV,
            "Refuser la localisation aux applications",
            "Coupe l'accès à la position pour toutes les applications. La météo locale et « Localiser mon appareil » cesseront de fonctionner.",
            Risk::Moderate,
            Prof::NONE,
            Effect::Immediate,
            vec![m_str(
                r"SOFTWARE\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\location",
                "Value",
                "Deny",
                Some("Allow"),
            )],
        ),

        // ───────────── INTERFACE ─────────────
        tw(
            "ui.ext",
            CAT_UI,
            "Afficher les extensions de fichiers",
            "Indispensable pour repérer un faux document qui serait en réalité un programme.",
            Risk::Safe,
            Prof::FRESH,
            Effect::Explorer,
            vec![u_dw(ADV, "HideFileExt", 0, Some(1))],
        ),
        tw(
            "ui.hidden",
            CAT_UI,
            "Afficher les fichiers cachés",
            "Rend visibles les dossiers comme AppData.",
            Risk::Safe,
            Prof::NONE,
            Effect::Explorer,
            vec![u_dw(ADV, "Hidden", 1, Some(2))],
        ),
        tw(
            "ui.thispc",
            CAT_UI,
            "L'Explorateur s'ouvre sur « Ce PC »",
            "Plutôt que sur l'accueil et les fichiers récents.",
            Risk::Safe,
            Prof::FRESH,
            Effect::Explorer,
            vec![u_dw(ADV, "LaunchTo", 1, Some(2))],
        ),
        tw(
            "ui.classic",
            CAT_UI,
            "Menu contextuel complet (clic droit)",
            "Retrouve directement toutes les options, sans passer par « Afficher d'autres options ».",
            Risk::Safe,
            Prof::FRESH,
            Effect::Explorer,
            vec![u_str(
                r"Software\Classes\CLSID\{86ca1aa0-34aa-4e8b-a509-50c905bae2a2}\InprocServer32",
                "",
                "",
                None,
            )
            .with_prune(r"Software\Classes\CLSID")],
        )
        .min_b(22000),
        tw(
            "ui.sync_ads",
            CAT_UI,
            "Masquer les offres OneDrive dans l'Explorateur",
            "Supprime les bandeaux promotionnels de stockage cloud dans les fenêtres de l'Explorateur.",
            Risk::Safe,
            Prof::FRESH | Prof::PRIVACY,
            Effect::Explorer,
            vec![u_dw(ADV, "ShowSyncProviderNotifications", 0, Some(1))],
        ),
        tw(
            "ui.gallery",
            CAT_UI,
            "Masquer « Galerie » dans l'Explorateur",
            "Retire l'entrée Galerie du volet de navigation de l'Explorateur Windows 11.",
            Risk::Safe,
            Prof::NONE,
            Effect::Explorer,
            vec![u_dw(
                r"Software\Classes\CLSID\{e88865ea-0e1c-4e20-9aa6-edcd0212c87c}",
                "System.IsPinnedToNameSpaceTree",
                0,
                None,
            )
            .with_prune(r"Software\Classes\CLSID")],
        )
        .min_b(22631),
        tw(
            "ui.hide_home",
            CAT_UI,
            "Masquer « Accueil » dans l'Explorateur",
            "Retire l'entrée Accueil du volet gauche de l'Explorateur Windows 11 pour un accès direct à vos lecteurs.",
            Risk::Safe,
            Prof::NONE,
            Effect::Explorer,
            vec![u_dw(
                r"Software\Classes\CLSID\{f874310e-b6b7-47dc-bc84-b9e6b38f5903}",
                "System.IsPinnedToNameSpaceTree",
                0,
                None,
            )
            .with_prune(r"Software\Classes\CLSID")],
        )
        .min_b(22621),
        tw(
            "ui.fullpath_title",
            CAT_UI,
            "Chemin complet dans la barre de titre",
            "Affiche le chemin exact du dossier courant en haut de chaque fenêtre de l'Explorateur.",
            Risk::Safe,
            Prof::NONE,
            Effect::Explorer,
            vec![u_dw(
                r"Software\Microsoft\Windows\CurrentVersion\Explorer\CabinetState",
                "FullPath",
                1,
                Some(0),
            )],
        ),
        tw(
            "ui.expand_folder",
            CAT_UI,
            "Déplier le dossier actif dans le volet gauche",
            "L'arborescence de l'Explorateur suit automatiquement le dossier ouvert pour naviguer plus vite.",
            Risk::Safe,
            Prof::NONE,
            Effect::Explorer,
            vec![u_dw(ADV, "NavPaneExpandToCurrentFolder", 1, Some(0))],
        ),
        tw(
            "ui.left",
            CAT_UI,
            "Barre des tâches alignée à gauche",
            "Replace le menu Démarrer dans le coin, comme sur Windows 10.",
            Risk::Safe,
            Prof::NONE,
            Effect::Immediate,
            vec![u_dw(ADV, "TaskbarAl", 0, Some(1))],
        )
        .min_b(22000),
        tw(
            "ui.taskview",
            CAT_UI,
            "Masquer le bouton Vue des tâches",
            "Libère de la place dans la barre des tâches.",
            Risk::Safe,
            Prof::NONE,
            Effect::Immediate,
            vec![u_dw(ADV, "ShowTaskViewButton", 0, Some(1))],
        ),
        tw(
            "ui.searchicon",
            CAT_UI,
            "Recherche réduite à une icône",
            "Remplace le large champ de recherche de la barre des tâches.",
            Risk::Safe,
            Prof::FRESH,
            Effect::Immediate,
            vec![u_dw(SEARCH, "SearchboxTaskbarMode", 1, Some(2))],
        ),
        tw(
            "ui.searchhide",
            CAT_UI,
            "Masquer la recherche de la barre des tâches",
            "Libère un maximum d'espace : le menu Démarrer reste accessible d'une touche Win.",
            Risk::Safe,
            Prof::NONE,
            Effect::Immediate,
            vec![u_dw(SEARCH, "SearchboxTaskbarMode", 0, Some(2))],
        ),
        tw(
            "ui.start_morepins",
            CAT_UI,
            "Plus d'applications épinglées dans Démarrer",
            "Réduit la zone « Nos recommandations » pour afficher davantage d'applications épinglées (Windows 11).",
            Risk::Safe,
            Prof::NONE,
            Effect::Explorer,
            vec![u_dw(ADV, "Start_Layout", 1, Some(0))],
        )
        .min_b(22621),
        tw(
            "ui.nocombine",
            CAT_UI,
            "Ne jamais fusionner les boutons de la barre des tâches",
            "Affiche le titre complet de chaque fenêtre ouverte pour basculer sans survol.",
            Risk::Safe,
            Prof::NONE,
            Effect::Explorer,
            vec![u_dw(ADV, "TaskbarGlomLevel", 2, Some(0))],
        ),
        tw(
            "ui.nobadges",
            CAT_UI,
            "Masquer les badges de la barre des tâches",
            "Supprime les pastilles chiffrées distrayantes sur les icônes pendant le travail.",
            Risk::Safe,
            Prof::NONE,
            Effect::Immediate,
            vec![u_dw(ADV, "TaskbarBadges", 0, Some(1))],
        ),
        tw(
            "ui.accent_titlebar",
            CAT_UI,
            "Couleur d'accent sur les barres de titre",
            "Colore la barre supérieure de la fenêtre active pour la distinguer d'un coup d'œil en multi-fenêtres.",
            Risk::Safe,
            Prof::NONE,
            Effect::Immediate,
            vec![u_dw(r"Software\Microsoft\Windows\DWM", "ColorPrevalence", 1, Some(0))],
        ),
        tw(
            "ui.alttab_windows",
            CAT_UI,
            "Alt+Tab uniquement sur les fenêtres (sans onglets Edge)",
            "Évite de noyer Alt+Tab sous les onglets du navigateur pour retrouver vos applications instantanément.",
            Risk::Safe,
            Prof::FRESH,
            Effect::Explorer,
            vec![u_dw(ADV, "MultiTaskingAltTabFilter", 3, Some(0))],
        )
        .min_b(19041),
        tw(
            "ui.clipboard_history",
            CAT_UI,
            "Activer l'historique du presse-papiers (Win+V)",
            "Conserve vos derniers textes et captures copiés en local, accessibles d'un simple Win+V.",
            Risk::Safe,
            Prof::NONE,
            Effect::Immediate,
            vec![u_dw(
                r"Software\Microsoft\Clipboard",
                "EnableClipboardHistory",
                1,
                Some(0),
            )],
        )
        .min_b(17763),
        tw(
            "ui.fast_keyboard",
            CAT_UI,
            "Répétition clavier accélérée",
            "Réduit le délai avant répétition d'une touche maintenue : navigation au clavier nettement plus vive.",
            Risk::Safe,
            Prof::NONE,
            Effect::Logoff,
            vec![
                u_str(r"Control Panel\Keyboard", "KeyboardDelay", "0", Some("1")),
                u_str(r"Control Panel\Keyboard", "KeyboardSpeed", "31", Some("31")),
            ],
        ),
        tw(
            "ui.snap_clean",
            CAT_UI,
            "Désactiver les suggestions d'ancrage (Snap Assist)",
            "Ancre votre fenêtre sur la moitié de l'écran sans afficher la grille de suggestions sur l'autre moitié.",
            Risk::Safe,
            Prof::NONE,
            Effect::Immediate,
            vec![u_dw(ADV, "SnapAssist", 0, Some(1))],
        ),
        tw(
            "ui.endtask",
            CAT_UI,
            "« Fin de tâche » dans la barre des tâches",
            "Clic droit sur une application bloquée pour la fermer, sans ouvrir le Gestionnaire des tâches.",
            Risk::Safe,
            Prof::FRESH | Prof::GAMING,
            Effect::Immediate,
            vec![u_dw(&adv_dev, "TaskbarEndTask", 1, None)],
        )
        .min_b(22631),
        tw(
            "ui.dark",
            CAT_UI,
            "Thème sombre",
            "Pour Windows et les applications.",
            Risk::Safe,
            Prof::NONE,
            Effect::Immediate,
            vec![
                u_dw(THEME, "AppsUseLightTheme", 0, Some(1)),
                u_dw(THEME, "SystemUsesLightTheme", 0, Some(1)),
            ],
        ),
        tw(
            "ui.sticky",
            CAT_UI,
            "Couper l'alerte des touches rémanentes",
            "Plus de fenêtre après cinq appuis sur Maj, notamment en jeu.",
            Risk::Safe,
            Prof::GAMING,
            Effect::Logoff,
            vec![u_str(
                r"Control Panel\Accessibility\StickyKeys",
                "Flags",
                "506",
                Some("510"),
            )],
        ),
        tw(
            "ui.shake",
            CAT_UI,
            "Désactiver « Secouer pour réduire »",
            "Empêche de réduire toutes les autres fenêtres par accident en déplaçant une fenêtre rapidement.",
            Risk::Safe,
            Prof::NONE,
            Effect::Explorer,
            vec![u_dw(ADV, "DisallowShaking", 1, Some(0))],
        ),
        tw(
            "ui.nag",
            CAT_UI,
            "Supprimer « Finalisons la configuration »",
            "Cet écran plein écran qui réapparaît après les mises à jour pour vendre des services Microsoft.",
            Risk::Safe,
            Prof::FRESH | Prof::PRIVACY,
            Effect::Immediate,
            vec![u_dw(
                r"Software\Microsoft\Windows\CurrentVersion\UserProfileEngagement",
                "ScoobeSystemSettingEnabled",
                0,
                None,
            )],
        ),
        tw(
            "ui.longpaths",
            CAT_UI,
            "Autoriser les chemins de plus de 260 caractères",
            "Évite des erreurs de copie sur les arborescences profondes.",
            Risk::Safe,
            Prof::FRESH,
            Effect::Immediate,
            vec![m_dw(
                r"SYSTEM\CurrentControlSet\Control\FileSystem",
                "LongPathsEnabled",
                1,
                Some(0),
            )],
        ),
        tw(
            "ui.verbose_boot",
            CAT_UI,
            "Messages détaillés au démarrage et à l'arrêt",
            "Affiche l'étape précise en cours au lieu d'un simple « Préparation de Windows » : pratique pour repérer ce qui bloque.",
            Risk::Safe,
            Prof::NONE,
            Effect::Reboot,
            vec![m_dw(
                r"SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System",
                "VerboseStatus",
                1,
                None,
            )],
        ),
        tw(
            "ui.seconds",
            CAT_UI,
            "Afficher les secondes dans l'horloge",
            "Dans la barre des tâches, à côté de l'heure. Réveille l'écran un peu plus souvent : à éviter sur batterie.",
            Risk::Safe,
            Prof::NONE,
            Effect::Explorer,
            vec![u_dw(ADV, "ShowSecondsInSystemClock", 1, Some(0))],
        ),
        tw(
            "ui.compact",
            CAT_UI,
            "Explorateur en affichage compact",
            "Resserre les lignes de l'Explorateur de Windows 11, comme sur Windows 10.",
            Risk::Safe,
            Prof::NONE,
            Effect::Explorer,
            vec![u_dw(ADV, "UseCompactMode", 1, Some(0))],
        )
        .min_b(22000),
        tw(
            "ui.recent",
            CAT_UI,
            "Ne plus lister les fichiers récents",
            "L'accueil de l'Explorateur et les listes de raccourcis n'affichent plus les derniers fichiers ouverts.",
            Risk::Safe,
            Prof::NONE,
            Effect::Explorer,
            vec![
                u_dw(r"Software\Microsoft\Windows\CurrentVersion\Explorer", "ShowRecent", 0, Some(1)),
                u_dw(
                    r"Software\Microsoft\Windows\CurrentVersion\Explorer",
                    "ShowFrequent",
                    0,
                    Some(1),
                ),
            ],
        ),
        tw(
            "ui.chat",
            CAT_UI,
            "Masquer le bouton Chat (Teams)",
            "Libère de la place dans la barre des tâches de Windows 11.",
            Risk::Safe,
            Prof::FRESH,
            Effect::Immediate,
            vec![u_dw(ADV, "TaskbarMn", 0, Some(1))],
        )
        .min_b(22000)
        .max_b(22630),

        // ───────────── RÉSEAU ET MISES À JOUR ─────────────
        tw(
            "net.p2p",
            CAT_NET,
            "Ne plus partager les mises à jour en P2P",
            "Votre connexion cesse de servir à envoyer des mises à jour à d'autres PC.",
            Risk::Safe,
            Prof::ALL5,
            Effect::Immediate,
            vec![m_dw(&pol_do, "DODownloadMode", 0, None)],
        ),
        tw(
            "net.noreboot",
            CAT_NET,
            "Pas de redémarrage automatique en session",
            "Windows ne redémarre plus seul pour une mise à jour tant que vous êtes connecté. Les mises à jour restent actives.",
            Risk::Safe,
            Prof::FRESH | Prof::GAMING,
            Effect::Immediate,
            vec![m_dw(&pol_wu_au, "NoAutoRebootWithLoggedOnUsers", 1, None)],
        ),
        tw(
            "net.defer_features",
            CAT_NET,
            "Mises à jour sécurité prioritaire (WinUtil)",
            "Reporte les grosses mises à jour de fonctionnalités d'un an (et qualité de 4 jours) tout en gardant 100 % des correctifs de sécurité actifs.",
            Risk::Safe,
            Prof::NONE,
            Effect::Immediate,
            vec![
                m_dw(&pol_wu, "DeferFeatureUpdates", 1, None),
                m_dw(&pol_wu, "DeferFeatureUpdatesPeriodInDays", 365, None),
                m_dw(&pol_wu, "DeferQualityUpdates", 1, None),
                m_dw(&pol_wu, "DeferQualityUpdatesPeriodInDays", 4, None),
            ],
        ),
        tw(
            "net.nodrivers",
            CAT_NET,
            "Exclure les pilotes de Windows Update",
            "Évite qu'une mise à jour remplace un pilote qui fonctionne. Vous gérez alors vos pilotes vous-même.",
            Risk::Moderate,
            Prof::NONE,
            Effect::Immediate,
            vec![m_dw(&pol_wu, "ExcludeWUDriversInQualityUpdate", 1, None)],
        ),

        // ───────────── SERVICES ─────────────
        tw(
            "svc.rare",
            CAT_SVC,
            "Passer les services rarement utiles en manuel",
            "Cartes hors ligne, suivi des liens distribués, assistant de compatibilité. Ils se lancent encore si un programme en a besoin.",
            Risk::Safe,
            Prof::OLD_PC,
            Effect::Reboot,
            vec![
                svc("MapsBroker", 3, 2),
                svc("TrkWks", 3, 2),
                svc("PcaSvc", 3, 2),
            ],
        ),
        tw(
            "svc.legacy",
            CAT_SVC,
            "Désactiver Fax et le mode démo",
            "Services sans utilité sur un PC domestique.",
            Risk::Safe,
            Prof::OLD_PC | Prof::FRESH,
            Effect::Immediate,
            vec![svc("Fax", 4, 3), svc("RetailDemo", 4, 3)],
        ),
        tw(
            "svc.spooler",
            CAT_SVC,
            "Désactiver le service d'impression",
            "Uniquement si vous n'avez aucune imprimante. Libère un peu de mémoire et ferme une surface d'attaque.",
            Risk::Moderate,
            Prof::NONE,
            Effect::Immediate,
            vec![svc("Spooler", 4, 2)],
        ),
    ]
}
