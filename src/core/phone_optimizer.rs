use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::Path;
use std::sync::LazyLock;

use crate::core::adb::Adb;
use crate::core::common::{CancelToken, Fmt, Job, Store};
use crate::core::tv_optimizer::{capitalize, TvItem, TvOptimizer};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct PhoneInfo {
    pub brand: String,
    pub model: String,
    pub android: String,
    pub serial: String,
    pub security_patch: String,
    pub soc: String,
    pub resolution: String,
    pub abi: String,
    pub sdk: i32,
    pub battery_level: i32,
    pub battery_temp_c: f64,
    pub battery_health: String,
    pub battery_status: String,
    pub storage_free: i64,
    pub storage_total: i64,
    pub ram_total: i64,
    pub ram_free: i64,
    pub name: String,
    pub id: String,
    pub battery_text: String,
}

impl PhoneInfo {
    pub fn finalize(&mut self) {
        self.name = format!("{} {}", capitalize(&self.brand), self.model)
            .trim()
            .to_string();
        let raw = if !self.serial.is_empty() {
            self.serial.clone()
        } else {
            format!("{}-{}", self.brand, self.model)
        };
        self.id = raw
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
            .collect::<String>()
            .to_ascii_lowercase();
        if self.battery_level >= 0 {
            let mut s = format!("{} %", self.battery_level);
            if self.battery_temp_c > 0.0 {
                s.push_str(&format!("  ·  {} °C", Fmt::fr_dec(self.battery_temp_c, 1)));
            }
            if !self.battery_health.is_empty() {
                s.push_str(&format!("  ·  {}", self.battery_health));
            }
            self.battery_text = s;
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PhoneDisabledEntry {
    pub package: String,
    pub label: String,
    pub was_uninstalled: bool,
}

impl PhoneDisabledEntry {
    pub fn raw(&self) -> String {
        if self.was_uninstalled {
            format!("u:{}", self.package)
        } else {
            self.package.clone()
        }
    }
}

pub const G_ADS: &str = "Publicités, pistage et installeurs fantômes";
pub const G_CARRIER: &str = "Applications opérateurs (Orange, SFR, Bouygues, etc.)";
pub const G_SAMSUNG: &str = "Samsung (Galaxy / One UI)";
pub const G_XIAOMI: &str = "Xiaomi / Redmi / POCO (MIUI / HyperOS)";
pub const G_OPPO: &str = "Oppo / Realme / OnePlus (ColorOS / OxygenOS)";
pub const G_OTHER: &str = "Motorola / Sony / Huawei / Honor";
pub const G_SOCIAL: &str = "Réseaux sociaux et partenaires préinstallés";
pub const G_GOOGLE: &str = "Extras Google (optionnels)";

pub const TIER_REC: &str = "Recommandé";
pub const TIER_OPT: &str = "Optionnel";
pub const TIER_ADV: &str = "Avancé";

static BAT_LEVEL_RX: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^\s*level:\s*(\d+)").unwrap());
static BAT_TEMP_RX: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^\s*temperature:\s*(\d+)").unwrap());
static BAT_HEALTH_RX: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^\s*health:\s*(\d+)").unwrap());
static BAT_STATUS_RX: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^\s*status:\s*(\d+)").unwrap());
static WM_SIZE_RX: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(\d{3,4}x\d{3,4})").unwrap());

const PROTECTED_EXACT: &[&str] = &[
    "android",
    "com.android.systemui",
    "com.android.settings",
    "com.android.shell",
    "com.android.phone",
    "com.android.telecom",
    "com.android.server.telecom",
    "com.android.incallui",
    "com.android.dialer",
    "com.google.android.dialer",
    "com.samsung.android.dialer",
    "com.samsung.android.incallui",
    "com.android.mms",
    "com.google.android.apps.messaging",
    "com.samsung.android.messaging",
    "com.android.contacts",
    "com.google.android.contacts",
    "com.samsung.android.app.contacts",
    "com.android.vending",
    "com.google.android.gms",
    "com.google.android.gsf",
    "com.google.android.webview",
    "com.android.webview",
    "com.android.packageinstaller",
    "com.google.android.packageinstaller",
    "com.android.permissioncontroller",
    "com.google.android.permissioncontroller",
    "com.android.bluetooth",
    "com.android.nfc",
    "com.android.keychain",
    "com.android.certinstaller",
    "com.android.emergency",
    "com.android.cellbroadcastreceiver",
    "com.google.android.cellbroadcastreceiver",
    "com.android.deskclock",
    "com.google.android.deskclock",
    "com.sec.android.app.clockpackage",
    "com.sec.android.app.camera",
    "com.android.camera",
    "com.android.camera2",
    "com.google.android.googlecamera",
    "com.samsung.android.honeyboard",
    "com.sec.android.app.launcher",
    "com.miui.home",
    "com.android.launcher3",
    "com.google.android.apps.nexuslauncher",
    "com.oppo.launcher",
    "com.oneplus.launcher",
    "com.google.android.ext.services",
    "com.android.externalstorage",
    "com.android.documentsui",
    "com.google.android.documentsui",
];

const PROTECTED_PREFIX: &[&str] = &[
    "com.android.providers.",
    "com.android.inputmethod.",
    "com.google.android.inputmethod.",
    "com.android.server.",
    "com.android.internal.",
    "com.qualcomm.",
    "com.mediatek.",
    "com.qti.",
];

pub struct PhoneOptimizer;

impl PhoneOptimizer {
    pub fn catalog() -> Vec<TvItem> {
        let i = |pkg: &str, label: &str, group: &str, rec: bool, note: &str, tier: Option<&str>| {
            let t = tier.unwrap_or(if rec { TIER_REC } else { TIER_OPT });
            TvItem {
                detail: if note.is_empty() {
                    pkg.to_string()
                } else {
                    format!("{}  ·  {}", note, pkg)
                },
                package: pkg.to_string(),
                label: label.to_string(),
                note: note.to_string(),
                group: group.to_string(),
                tier: t.to_string(),
                recommended: rec,
                selected: rec,
            }
        };

        vec![
            // Publicités, pistage et installeurs fantômes
            i("com.facebook.system", "Facebook App Installer", G_ADS, true, "Service système en arrière-plan (inutile même si vous utilisez Facebook)", None),
            i("com.facebook.appmanager", "Facebook App Manager", G_ADS, true, "Mises à jour silencieuses Meta hors Play Store", None),
            i("com.facebook.services", "Facebook Services", G_ADS, true, "Service de fond Meta permanent", None),
            i("com.aura.oobe.samsung", "AppCloud / Aura (Samsung)", G_ADS, true, "Installe des jeux et apps sponsorisés après les mises à jour", None),
            i("com.aura.oobe.samsung.gl", "AppCloud Global (Samsung)", G_ADS, true, "Installeur d'applications sponsorisées", None),
            i("com.aura.oobe.bouygues", "AppCloud Bouygues", G_ADS, true, "Installeur d'applications sponsorisées", None),
            i("com.aura.oobe.vodafone", "AppCloud Vodafone", G_ADS, true, "Installeur d'applications sponsorisées", None),
            i("com.dti.samsung", "Digital Turbine (Samsung)", G_ADS, true, "Recommandations et préinstallations publicitaires", None),
            i("com.dti.motorola", "Digital Turbine (Motorola)", G_ADS, true, "Installeur d'applications sponsorisées", None),
            i("com.dti.tracfone", "Digital Turbine (opérateur)", G_ADS, true, "Installeur publicitaire", None),
            i("com.ironsrc.appcloud.oobe", "IronSource AppCloud", G_ADS, true, "Installeur d'apps sponsorisées opérateur", None),
            i("com.ironsrc.appcloud.oobe.hutchison", "IronSource AppCloud (opérateur)", G_ADS, true, "Installeur publicitaire", None),
            i("com.google.android.feedback", "Envoi d'avis à Google", G_ADS, true, "Rapports de commentaires", None),
            i("com.google.android.partnersetup", "Google Partner Setup", G_ADS, true, "Préconfiguration partenaire", None),
            i("com.google.android.apps.turbo", "Device Health Services (prédictions)", G_ADS, false, "Estimation d'autonomie restante", Some(TIER_ADV)),
            i("com.google.android.as.oss", "Private Compute Services", G_ADS, false, "Services de suggestions IA locales Google", Some(TIER_ADV)),
            i("com.miui.msa.global", "MSA — Publicités MIUI/HyperOS", G_ADS, true, "Moteur d'affichage des publicités système Xiaomi", None),
            i("com.miui.analytics", "Statistiques Xiaomi (Analytics)", G_ADS, true, "Collecte de télémétrie en continu", None),
            i("com.miui.daemon", "MIUI Daemon", G_ADS, true, "Collecte d'usage en arrière-plan", None),
            i("com.xiaomi.joyose", "Xiaomi Joyose", G_ADS, false, "Télémétrie et gestion thermique/jeux (désactiver peut affecter certains jeux)", Some(TIER_ADV)),
            i("com.samsung.android.rubin.app", "Service de personnalisation Samsung", G_ADS, true, "Analyse vos habitudes d'utilisation", None),
            i("com.samsung.android.ipsgeofence", "Géolocalisation publicitaire Samsung", G_ADS, true, "Visites de lieux pour ciblage", None),
            i("com.samsung.android.mdx.kit", "Samsung Diagnostics / Kit", G_ADS, false, "Télémétrie Samsung", Some(TIER_ADV)),
            i("com.samsung.android.dqagent", "Samsung Device Quality Agent", G_ADS, true, "Collecte de diagnostics qualité Samsung", None),
            i("com.samsung.android.beaconmanager", "Samsung Beacon Manager", G_ADS, true, "Détection de balises marketing Bluetooth", None),
            i("com.heytap.mcs", "Push marketing HeyTap", G_ADS, true, "Notifications promotionnelles Oppo/Realme", None),
            i("com.nearme.statistics.rom", "Statistiques ColorOS / Realme", G_ADS, true, "Mesure d'usage", None),
            i("com.oplus.statistics.rom", "Statistiques Oplus / OnePlus", G_ADS, true, "Télémétrie OxygenOS / ColorOS", None),
            i("com.android.traceur", "Traceur système Android", G_ADS, true, "Enregistreur de traces développeur inutilisé au quotidien", None),

            // Opérateurs mobiles
            i("com.orange.aura.oobe", "AppCloud / Aura Orange", G_CARRIER, true, "Installeur d'applications sponsorisées Orange", None),
            i("com.orange.update", "Mise à jour apps Orange", G_CARRIER, true, "Pousse des apps partenaires Orange", None),
            i("com.orange.mylivebox.fr", "Orange et moi / Ma Livebox", G_CARRIER, false, "Application opérateur préinstallée", None),
            i("com.orange.mail.fr", "Mail Orange", G_CARRIER, false, "Client mail opérateur préinstallé", None),
            i("com.sfr.android.sfrjeux", "SFR Jeux", G_CARRIER, true, "Boutique de jeux préinstallée SFR", None),
            i("com.sfr.android.moncompte", "SFR & Moi", G_CARRIER, false, "Application opérateur préinstallée", None),
            i("com.sfr.android.sfrcloud", "SFR Cloud", G_CARRIER, false, "Stockage cloud opérateur", None),
            i("com.bouyguestelecom.ecm.android", "Bouygues Telecom (Espace client)", G_CARRIER, false, "Application opérateur préinstallée", None),
            i("fr.bouyguestelecom.tv.android", "B.tv (Bouygues)", G_CARRIER, false, "Application TV opérateur préinstallée", None),
            i("com.vodafone.mCare", "My Vodafone", G_CARRIER, false, "Application opérateur préinstallée", None),
            i("com.att.dh", "Device Help (AT&T)", G_CARRIER, true, "Application opérateur préinstallée", None),
            i("com.vzw.hss.myverizon", "My Verizon", G_CARRIER, false, "Application opérateur préinstallée", None),
            i("com.tmobile.pr.adapt", "T-Mobile AppSelector", G_CARRIER, true, "Installeur d'apps sponsorisées opérateur", None),

            // Samsung
            i("com.samsung.android.bixby.agent", "Bixby Voice", G_SAMSUNG, false, "Assistant vocal Samsung", None),
            i("com.samsung.android.bixby.wakeup", "Réveil vocal Bixby", G_SAMSUNG, true, "Écoute en arrière-plan pour Bixby", None),
            i("com.samsung.android.visionintelligence", "Bixby Vision", G_SAMSUNG, false, "Analyse visuelle Bixby", None),
            i("com.samsung.android.app.spage", "Samsung Free / Daily", G_SAMSUNG, true, "Flux d'actualités sur l'écran gauche", None),
            i("com.samsung.sree", "Samsung Global Goals", G_SAMSUNG, true, "Application promotionnelle préinstallée", None),
            i("com.samsung.android.kidsinstaller", "Samsung Kids (installeur)", G_SAMSUNG, true, "Installeur de l'espace enfants", None),
            i("com.samsung.android.tvplus", "Samsung TV Plus", G_SAMSUNG, false, "Chaînes TV gratuites Samsung", None),
            i("com.samsung.android.arzone", "Zone AR Samsung", G_SAMSUNG, true, "Filtres et autocollants réalité augmentée", None),
            i("com.samsung.android.aremoji", "AR Emoji", G_SAMSUNG, true, "Avatars animés", None),
            i("com.samsung.android.aremojieditor", "Éditeur AR Emoji", G_SAMSUNG, true, "", None),
            i("com.sec.android.mimage.avatarstickers", "Autocollants AR Emoji", G_SAMSUNG, true, "", None),
            i("com.samsung.android.ardrawing", "Dessin AR (AR Doodle)", G_SAMSUNG, true, "Effets de dessin en réalité augmentée", None),
            i("com.samsung.android.game.gamehome", "Gaming Hub / Game Launcher", G_SAMSUNG, false, "Regroupe les jeux et ajoute des pubs de jeux", None),
            i("com.samsung.android.game.gametools", "Game Booster / Game Tools", G_SAMSUNG, false, "Surcouche en jeu Samsung", Some(TIER_ADV)),
            i("com.samsung.android.app.tips", "Conseils Samsung (Tips)", G_SAMSUNG, true, "Guides et astuces préinstallés", None),
            i("com.samsung.android.app.sbrowseredge", "Volet Edge Samsung Internet", G_SAMSUNG, true, "Extension latérale du navigateur Samsung", None),
            i("com.samsung.android.app.cocktailbarservice", "Écran latéral (Edge Panels)", G_SAMSUNG, false, "Volet latéral coulissant One UI", Some(TIER_ADV)),
            i("com.samsung.android.mapsagent", "Recommandations d'apps Samsung", G_SAMSUNG, true, "Suggestions commerciales lors de la configuration", None),
            i("com.samsung.android.dynamiclock", "Écran verrouillage dynamique Samsung", G_SAMSUNG, true, "Change automatiquement les fonds d'écran avec pubs", None),
            i("com.samsung.android.samsungpass", "Samsung Pass", G_SAMSUNG, false, "Si vous utilisez Bitwarden ou KeePassXC", None),
            i("com.samsung.android.samsungpassautofill", "Saisie auto Samsung Pass", G_SAMSUNG, false, "Si vous n'utilisez pas Samsung Pass", None),
            i("com.sec.android.app.sbrowser", "Samsung Internet", G_SAMSUNG, false, "Si vous utilisez Chrome, Firefox ou Brave", None),
            i("com.samsung.android.spay", "Samsung Wallet / Pay", G_SAMSUNG, false, "Si vous n'utilisez pas Samsung Pay", None),
            i("com.samsung.android.scloud", "Samsung Cloud", G_SAMSUNG, false, "Si vous utilisez Google Drive / Photos", None),
            i("com.samsung.android.app.watchmanagerstub", "Installeur Galaxy Wearable", G_SAMSUNG, false, "Si vous n'avez pas de montre/écouteurs Galaxy", None),
            i("com.samsung.android.app.routines", "Modes et routines", G_SAMSUNG, false, "Automatisations Samsung", None),
            i("com.sec.android.app.samsungapps", "Galaxy Store", G_SAMSUNG, false, "Boutique Samsung (gardez-la si vous mettez à jour les apps Samsung)", Some(TIER_ADV)),

            // Xiaomi / Redmi / POCO
            i("com.mi.globalbrowser", "Navigateur Mi", G_XIAOMI, true, "Navigateur préinstallé avec flux d'actualités", None),
            i("com.miui.videoplayer", "Mi Vidéo", G_XIAOMI, true, "Lecteur vidéo avec publicités intégrées", None),
            i("com.miui.player", "Mi Musique", G_XIAOMI, true, "Lecteur audio avec contenus sponsorisés", None),
            i("com.xiaomi.mipicks", "GetApps (Boutique Xiaomi)", G_XIAOMI, true, "Boutique doublon du Play Store", None),
            i("com.miui.miservice", "Services et commentaires Xiaomi", G_XIAOMI, true, "Envoi de rapports", None),
            i("com.miui.bugreport", "Rapport de bugs MIUI", G_XIAOMI, true, "", None),
            i("com.miui.yellowpage", "Pages Jaunes Xiaomi", G_XIAOMI, true, "Annuaire commercial intégré", None),
            i("com.miui.android.fashiongallery", "Carrousel de fonds d'écran", G_XIAOMI, true, "Écran de verrouillage publicitaire", None),
            i("com.miui.hybrid", "Quick Apps Xiaomi", G_XIAOMI, true, "Moteur d'applications instantanées", None),
            i("com.miui.hybrid.accessory", "Accessoire Quick Apps", G_XIAOMI, true, "", None),
            i("com.xiaomi.glgm", "Jeux Xiaomi (Game Center)", G_XIAOMI, true, "Portail de jeux préinstallé", None),
            i("com.xiaomi.payment", "Mi Coin / Paiements Xiaomi", G_XIAOMI, true, "", None),
            i("com.xiaomi.midrop", "ShareMe (Mi Drop)", G_XIAOMI, false, "Doublon si vous utilisez LocalSend", None),
            i("com.miui.mishare.connectivity", "Mi Share", G_XIAOMI, false, "Partage propriétaire Xiaomi", Some(TIER_ADV)),
            i("com.miui.phrase", "Expressions fréquentes MIUI", G_XIAOMI, true, "Suggestions clavier MIUI", None),
            i("com.miui.compass", "Boussole Xiaomi", G_XIAOMI, false, "", None),
            i("com.miui.notes", "Notes Xiaomi", G_XIAOMI, false, "Si vous utilisez un autre bloc-notes", None),
            i("com.mi.globalminusscreen", "App Vault (écran gauche)", G_XIAOMI, false, "Widgets et actualités à gauche de l'accueil", None),
            i("com.miui.cloudservice", "Xiaomi Cloud", G_XIAOMI, false, "Si vous n'utilisez pas la sauvegarde Xiaomi", Some(TIER_ADV)),
            i("com.miui.cleanmaster", "Nettoyeur MIUI", G_XIAOMI, false, "Outil préinstallé contenant des publicités", None),

            // Oppo / Realme / OnePlus
            i("com.heytap.market", "App Market (Oppo / Realme)", G_OPPO, true, "Boutique redondante avec le Play Store", None),
            i("com.heytap.browser", "Navigateur HeyTap", G_OPPO, true, "Navigateur préinstallé avec flux d'actualités", None),
            i("com.heytap.pictorial", "Magazine écran de verrouillage", G_OPPO, true, "Fonds d'écran et articles sur l'écran verrouillé", None),
            i("com.heytap.music", "Musique HeyTap", G_OPPO, true, "", None),
            i("com.heytap.cloud", "HeyTap Cloud", G_OPPO, false, "Si vous n'utilisez pas le cloud Oppo/Realme", None),
            i("com.heytap.usercenter", "Compte HeyTap", G_OPPO, false, "Synchronisation de compte Oppo/Realme", Some(TIER_ADV)),
            i("com.finshell.wallet", "FinShell Pay", G_OPPO, true, "Portefeuille commercial préinstallé", None),
            i("com.coloros.gamespace", "Espace Jeux (Game Space)", G_OPPO, false, "", None),
            i("com.oplus.games", "Jeux Oplus / OnePlus", G_OPPO, false, "Hub de jeux préinstallé", None),
            i("com.oneplus.mall", "OnePlus Store", G_OPPO, true, "Boutique promotionnelle OnePlus", None),
            i("net.oneplus.forums", "OnePlus Community", G_OPPO, true, "Application forum préinstallée", None),
            i("com.oplus.logkit", "Oplus LogKit", G_OPPO, true, "Journaux de diagnostic en fond", None),
            i("com.oppo.quicksearchbox", "Recherche globale Oppo", G_OPPO, true, "Barre de recherche avec recommandations", None),

            // Motorola / Sony / Huawei / Honor
            i("com.motorola.ccc.notification", "Notifications Motorola", G_OTHER, true, "Messages promotionnels et astuces", None),
            i("com.motorola.genie", "Aide Motorola", G_OTHER, true, "Guide préinstallé", None),
            i("com.motorola.bug2go", "Bug2Go Motorola", G_OTHER, true, "Collecte de rapports de bogue", None),
            i("com.motorola.brapps", "Applications partenaires Motorola", G_OTHER, true, "", None),
            i("com.motorola.gamemode", "Gametime Motorola", G_OTHER, false, "Surcouche de jeux Motorola", None),
            i("com.sonymobile.xperialounge.services", "Xperia Lounge Services", G_OTHER, true, "Service promotionnel Sony", None),
            i("com.sonymobile.support", "Assistance Sony", G_OTHER, true, "Guide préinstallé Sony", None),
            i("com.sonyericsson.music", "Musique Sony", G_OTHER, false, "Si vous utilisez un autre lecteur audio", None),
            i("com.huawei.tips", "Conseils Huawei", G_OTHER, true, "", None),
            i("com.huawei.search", "HiSearch Huawei", G_OTHER, true, "Barre de recherche et suggestions", None),
            i("com.huawei.appmarket", "AppGallery Huawei", G_OTHER, false, "Boutique Huawei (garder si vous n'avez pas le Play Store)", Some(TIER_ADV)),
            i("com.huawei.vassistant", "Assistant vocal Huawei", G_OTHER, false, "", None),
            i("com.hihonor.tips", "Conseils Honor", G_OTHER, true, "", None),
            i("com.hihonor.hiboard", "Honor Assistant (écran gauche)", G_OTHER, true, "Flux d'actualités et cartes sponsorisées", None),

            // Réseaux sociaux et partenaires
            i("com.facebook.katana", "Facebook", G_SOCIAL, false, "Si vous ne l'utilisez pas", None),
            i("com.instagram.android", "Instagram", G_SOCIAL, false, "Si vous ne l'utilisez pas", None),
            i("com.zhiliaoapp.musically", "TikTok", G_SOCIAL, false, "Si vous ne l'utilisez pas", None),
            i("com.ss.android.ugc.trill", "TikTok (variante globale)", G_SOCIAL, false, "Si vous ne l'utilisez pas", None),
            i("com.linkedin.android", "LinkedIn", G_SOCIAL, false, "Si vous ne l'utilisez pas", None),
            i("com.snapchat.android", "Snapchat", G_SOCIAL, false, "Si vous ne l'utilisez pas", None),
            i("com.amazon.mShop.android.shopping", "Amazon Shopping", G_SOCIAL, false, "Si vous ne l'utilisez pas", None),
            i("com.amazon.avod.thirdpartyclient", "Prime Video", G_SOCIAL, false, "Si vous ne l'utilisez pas", None),
            i("com.booking", "Booking.com", G_SOCIAL, true, "Application partenaire préinstallée", None),
            i("com.netflix.mediaclient", "Netflix", G_SOCIAL, false, "Si vous ne l'utilisez pas", None),
            i("com.spotify.music", "Spotify", G_SOCIAL, false, "Si vous ne l'utilisez pas", None),
            i("com.microsoft.appmanager", "Lien avec Windows (compagnon)", G_SOCIAL, false, "Si vous ne reliez pas le téléphone à Windows", None),
            i("com.microsoft.skydrive", "Microsoft OneDrive", G_SOCIAL, false, "Si vous ne l'utilisez pas", None),
            i("com.microsoft.office.officehubrow", "Microsoft 365 (Office)", G_SOCIAL, false, "Si vous ne l'utilisez pas", None),
            i("com.microsoft.office.outlook", "Microsoft Outlook", G_SOCIAL, false, "Si vous ne l'utilisez pas", None),
            i("com.ebay.mobile", "eBay", G_SOCIAL, true, "Application partenaire préinstallée", None),
            i("com.einnovation.temu", "Temu", G_SOCIAL, true, "Application partenaire préinstallée", None),
            i("com.alibaba.aliexpresshd", "AliExpress", G_SOCIAL, true, "Application partenaire préinstallée", None),
            i("com.king.candycrushsaga", "Candy Crush Saga", G_SOCIAL, true, "Jeu partenaire préinstallé", None),

            // Extras Google
            i("com.google.android.videos", "Google TV / Play Films", G_GOOGLE, false, "Si vous ne louez pas de films sur Google", None),
            i("com.google.android.play.games", "Google Play Jeux", G_GOOGLE, false, "Si vous ne jouez pas", None),
            i("com.google.android.apps.youtube.music", "YouTube Music", G_GOOGLE, false, "Si vous utilisez un autre service de musique", None),
            i("com.google.android.apps.subscriptions.red", "Google One", G_GOOGLE, false, "Si vous n'avez pas d'abonnement Google One", None),
            i("com.google.android.apps.tachyon", "Google Meet", G_GOOGLE, false, "Si vous ne l'utilisez pas", None),
            i("com.google.android.apps.magazines", "Google Actualités", G_GOOGLE, false, "Si vous ne l'utilisez pas", None),
            i("com.google.android.apps.books", "Google Play Livres", G_GOOGLE, true, "Rarement utilisé", None),
            i("com.google.android.apps.podcasts", "Google Podcasts", G_GOOGLE, true, "Service arrêté par Google", None),
            i("com.google.android.apps.googleassistant", "Assistant Google (raccourci)", G_GOOGLE, false, "Si vous n'utilisez pas l'Assistant vocal", None),
            i("com.google.android.projection.gearhead", "Android Auto", G_GOOGLE, false, "Si vous n'utilisez pas Android Auto en voiture", None),
            i("com.google.android.apps.wellbeing", "Bien-être numérique", G_GOOGLE, false, "Suivi du temps d'écran en arrière-plan", Some(TIER_ADV)),
            i("com.google.android.apps.safetyhub", "Sécurité personnelle Google", G_GOOGLE, false, "Gardez-la si vous utilisez les alertes d'urgence", Some(TIER_ADV)),
        ]
    }

    pub fn is_protected(pkg: &str) -> bool {
        if pkg.is_empty() {
            return true;
        }
        let low = pkg.to_ascii_lowercase();
        PROTECTED_EXACT.iter().any(|&p| p == low)
            || PROTECTED_PREFIX.iter().any(|&p| low.starts_with(p))
    }

    pub fn start_shizuku(adb: &Path, serial: &str, job: &Job) -> Result<String, String> {
        job.status("Démarrage du service Shizuku sur le smartphone");
        let o = Adb::shell(
            adb,
            serial,
            "sh /sdcard/Android/data/moe.shizuku.privileged.api/start.sh",
            &job.token,
        )
        .trim()
        .to_string();
        if !o.is_empty() {
            job.log(&o);
        }
        let low = o.to_ascii_lowercase();
        if low.contains("no such file") || low.contains("not found") {
            return Err("Shizuku n'a pas encore été ouvert une première fois sur le téléphone. Installez Shizuku, ouvrez l'application sur le téléphone puis relancez « Démarrer Shizuku ».".to_string());
        }
        Store::add_history("phone:shizuku", "Shizuku démarré via ADB", serial);
        Ok(o)
    }

    pub fn parse_battery(text: &str) -> (i32, f64, String, String) {
        let level = BAT_LEVEL_RX
            .captures(text)
            .and_then(|c| c[1].parse::<i32>().ok())
            .unwrap_or(-1);
        let temp_c = BAT_TEMP_RX
            .captures(text)
            .and_then(|c| c[1].parse::<i32>().ok())
            .filter(|&v| v > 0)
            .map(|v| v as f64 / 10.0)
            .unwrap_or(-1.0);
        let health = BAT_HEALTH_RX
            .captures(text)
            .map(|c| match &c[1] {
                "2" => "Bonne",
                "3" => "Surchauffe",
                "4" => "Défectueuse",
                "5" => "Surtension",
                "7" => "Froide",
                _ => "",
            })
            .unwrap_or("")
            .to_string();
        let status = BAT_STATUS_RX
            .captures(text)
            .map(|c| match &c[1] {
                "2" => "En charge",
                "3" => "Sur batterie",
                "5" => "Pleine",
                _ => "",
            })
            .unwrap_or("")
            .to_string();
        (level, temp_c, health, status)
    }

    pub fn parse_resolution(wm_size: &str) -> String {
        WM_SIZE_RX
            .captures(wm_size)
            .map(|c| c[1].to_string())
            .unwrap_or_default()
    }

    pub fn read_info(adb: &Path, serial: &str, token: &CancelToken) -> PhoneInfo {
        let p = TvOptimizer::parse_getprop(&Adb::shell(adb, serial, "getprop", token));
        let g = |k: &str| p.get(k).cloned().unwrap_or_default();
        let (st_total, st_free) = TvOptimizer::parse_df(&Adb::shell(adb, serial, "df -k /data", token));
        let mem = Adb::shell(adb, serial, "cat /proc/meminfo", token);
        let (blevel, btemp, bhealth, bstatus) =
            Self::parse_battery(&Adb::shell(adb, serial, "dumpsys battery", token));
        let soc_m = g("ro.soc.model");
        let soc = if !soc_m.is_empty() {
            soc_m
        } else {
            g("ro.board.platform")
        };
        let mut info = PhoneInfo {
            brand: g("ro.product.brand"),
            model: g("ro.product.model"),
            android: g("ro.build.version.release"),
            serial: g("ro.serialno"),
            security_patch: g("ro.build.version.security_patch"),
            soc,
            resolution: Self::parse_resolution(&Adb::shell(adb, serial, "wm size", token)),
            abi: g("ro.product.cpu.abi"),
            sdk: g("ro.build.version.sdk").parse().unwrap_or(0),
            battery_level: blevel,
            battery_temp_c: btemp,
            battery_health: bhealth,
            battery_status: bstatus,
            storage_total: st_total,
            storage_free: st_free,
            ram_total: TvOptimizer::parse_meminfo(&mem, "MemTotal"),
            ram_free: TvOptimizer::parse_meminfo(&mem, "MemAvailable"),
            name: String::new(),
            id: String::new(),
            battery_text: String::new(),
        };
        info.finalize();
        info
    }

    pub fn build_plan(enabled_packages: &[String], home_package: Option<&str>) -> Vec<TvItem> {
        let catalog = Self::catalog();
        let mut seen = HashSet::new();
        let mut res = Vec::new();
        for pkg in enabled_packages {
            if !seen.insert(pkg.clone()) || !Adb::is_valid_package(pkg) || Self::is_protected(pkg) {
                continue;
            }
            if let Some(home) = home_package {
                if pkg.eq_ignore_ascii_case(home) {
                    continue;
                }
            }
            let matched = catalog.iter().find(|c| {
                if c.package.ends_with('.') {
                    pkg.to_ascii_lowercase()
                        .starts_with(&c.package.to_ascii_lowercase())
                } else {
                    pkg.eq_ignore_ascii_case(&c.package)
                }
            });
            if let Some(m) = matched {
                res.push(TvItem {
                    package: pkg.clone(),
                    label: m.label.clone(),
                    note: m.note.clone(),
                    group: m.group.clone(),
                    tier: m.tier.clone(),
                    recommended: m.recommended,
                    detail: if m.note.is_empty() {
                        pkg.clone()
                    } else {
                        format!("{}  ·  {}", m.note, pkg)
                    },
                    selected: m.recommended,
                });
            }
        }
        let order = [
            G_ADS, G_CARRIER, G_SAMSUNG, G_XIAOMI, G_OPPO, G_OTHER, G_SOCIAL, G_GOOGLE,
        ];
        res.sort_by(|a, b| {
            let ga = order.iter().position(|&g| g == a.group).unwrap_or(99);
            let gb = order.iter().position(|&g| g == b.group).unwrap_or(99);
            ga.cmp(&gb)
                .then_with(|| b.recommended.cmp(&a.recommended))
                .then_with(|| a.label.to_lowercase().cmp(&b.label.to_lowercase()))
        });
        res
    }

    pub fn analyze(adb: &Path, serial: &str, token: &CancelToken) -> Vec<TvItem> {
        let enabled = TvOptimizer::parse_packages(&Adb::shell(adb, serial, "pm list packages -e", token));
        let home = TvOptimizer::parse_home(&Adb::shell(
            adb,
            serial,
            "cmd package resolve-activity --brief -c android.intent.category.HOME -a android.intent.action.MAIN",
            token,
        ));
        Self::build_plan(&enabled, home.as_deref())
    }

    fn key(phone_id: &str) -> String {
        format!("phone.off.{}", phone_id)
    }

    pub fn disabled_by_us(phone_id: &str) -> Vec<PhoneDisabledEntry> {
        let mut res = Vec::new();
        let mut seen = HashSet::new();
        for raw in Store::setting(&Self::key(phone_id))
            .unwrap_or_default()
            .split(',')
            .filter(|s| !s.is_empty())
        {
            let (uninst, pkg) = match raw.strip_prefix("u:") {
                Some(p) => (true, p),
                None => (false, raw),
            };
            if !Adb::is_valid_package(pkg) || !seen.insert(pkg.to_ascii_lowercase()) {
                continue;
            }
            res.push(PhoneDisabledEntry {
                label: Self::label_of(pkg),
                package: pkg.to_string(),
                was_uninstalled: uninst,
            });
        }
        res
    }

    fn remember(phone_id: &str, entries: &[PhoneDisabledEntry]) {
        if entries.is_empty() {
            Store::set_setting(&Self::key(phone_id), None);
        } else {
            let joined: Vec<String> = entries.iter().map(|e| e.raw()).collect();
            Store::set_setting(&Self::key(phone_id), Some(&joined.join(",")));
        }
    }

    pub fn label_of(pkg: &str) -> String {
        let cat = Self::catalog();
        cat.iter()
            .find(|c| {
                if c.package.ends_with('.') {
                    pkg.to_ascii_lowercase()
                        .starts_with(&c.package.to_ascii_lowercase())
                } else {
                    c.package == pkg
                }
            })
            .map(|c| c.label.clone())
            .unwrap_or_else(|| pkg.to_string())
    }

    pub fn disable(
        adb: &Path,
        serial: &str,
        phone: &PhoneInfo,
        pkgs: &[String],
        job: &Job,
    ) -> Result<usize, String> {
        let mut ok = 0usize;
        let mut known = Self::disabled_by_us(&phone.id);
        for (i, pkg) in pkgs.iter().enumerate() {
            job.check_cancel()?;
            let label = Self::label_of(pkg);
            job.status(&label);
            job.progress(100.0 * i as f64 / pkgs.len().max(1) as f64);
            if !Adb::is_valid_package(pkg) || Self::is_protected(pkg) {
                job.log(format!("  Ignoré par sécurité : {}", pkg));
                continue;
            }
            let o = Adb::shell(
                adb,
                serial,
                &format!("pm disable-user --user 0 {}", pkg),
                &job.token,
            );
            if o.to_ascii_lowercase().contains("new state: disabled") {
                if !known.iter().any(|x| x.package.eq_ignore_ascii_case(pkg)) {
                    known.push(PhoneDisabledEntry {
                        package: pkg.clone(),
                        label: label.clone(),
                        was_uninstalled: false,
                    });
                }
                Self::remember(&phone.id, &known);
                ok += 1;
                continue;
            }
            // Repli officiel et 100 % réversible (MIUI / One UI)
            let u = Adb::shell(
                adb,
                serial,
                &format!("pm uninstall -k --user 0 {}", pkg),
                &job.token,
            );
            if u.to_ascii_lowercase().contains("success") {
                known.retain(|x| !x.package.eq_ignore_ascii_case(pkg));
                known.push(PhoneDisabledEntry {
                    package: pkg.clone(),
                    label,
                    was_uninstalled: true,
                });
                Self::remember(&phone.id, &known);
                job.log(format!("  Retiré pour l'utilisateur 0 (réversible) : {}", pkg));
                ok += 1;
            } else {
                let msg = if !u.trim().is_empty() { u.trim() } else { o.trim() };
                job.log(format!("  Refusé par le téléphone ({}) : {}", pkg, msg));
            }
        }
        job.progress(100.0);
        if ok > 0 {
            Store::add_history(
                &format!("phone:{}", phone.id),
                &format!("Téléphone : {}", phone.name),
                &Fmt::n(ok, "application allégée", Some("applications allégées")),
            );
        }
        Ok(ok)
    }

    pub fn restore_one(
        adb: &Path,
        serial: &str,
        phone: &PhoneInfo,
        entry: &PhoneDisabledEntry,
        job: &Job,
    ) -> bool {
        if !Adb::is_valid_package(&entry.package) {
            return false;
        }
        let mut ok = false;
        if entry.was_uninstalled {
            let r = Adb::shell(
                adb,
                serial,
                &format!("cmd package install-existing {}", entry.package),
                &job.token,
            );
            ok = r.to_ascii_lowercase().contains("installed for user");
            if !ok {
                job.log(format!("  install-existing {} : {}", entry.package, r.trim()));
            }
        }
        let e = Adb::shell(adb, serial, &format!("pm enable {}", entry.package), &job.token);
        if e.to_ascii_lowercase().contains("new state: enabled") {
            ok = true;
        } else if !ok {
            job.log(format!("  enable {} : {}", entry.package, e.trim()));
        }
        if ok {
            let mut known = Self::disabled_by_us(&phone.id);
            known.retain(|x| !x.package.eq_ignore_ascii_case(&entry.package));
            Self::remember(&phone.id, &known);
        }
        ok
    }

    pub fn restore_all(adb: &Path, serial: &str, phone: &PhoneInfo, job: &Job) -> Result<usize, String> {
        let list = Self::disabled_by_us(&phone.id);
        let mut ok = 0usize;
        for (i, entry) in list.iter().enumerate() {
            job.check_cancel()?;
            job.status(&entry.label);
            job.progress(100.0 * i as f64 / list.len().max(1) as f64);
            if Self::restore_one(adb, serial, phone, entry, job) {
                ok += 1;
            }
        }
        job.progress(100.0);
        Store::add_history(
            &format!("phone:{}", phone.id),
            &format!("Téléphone : {}", phone.name),
            &Fmt::n(ok, "application rétablie", Some("applications rétablies")),
        );
        Ok(ok)
    }
}
