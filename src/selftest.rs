use std::collections::HashSet;
use std::fs::{self, File};
use std::io::Write;
use std::path::Path;

use crate::core::adb::Adb;
use crate::core::apps::AppsCatalog;
use crate::core::cleaner::{Cleaner, DuplicateFinder, Fs, FsSpec};
use crate::core::common::{unique_suffix, CancelToken, Fmt, Paths, Store, APP_VERSION};
use crate::core::github_tools::{GhAsset, GitHubTools};
use crate::core::metrics::{CrashReader, DiskHealthReader, MetricSnapshot, Metrics, NetworkSnapshot};
use crate::core::pc_profile::PcProfiles;
use crate::core::phone_optimizer::PhoneOptimizer;
use crate::core::reg::{Hive, Reg, RegValue};
use crate::core::startup::StartupManager;
use crate::core::sysinfo::{Health, SysInfo, SysSnapshot};
use crate::core::tools::{Dns, MaintenanceSchedule, PowerPlans, Tools, Win11Check};
use crate::core::tv_optimizer::TvOptimizer;
use crate::core::tweak_catalog::TweakCatalog;
use crate::core::tweaks::{Effect, PcCondition, Prof, Risk, Tweak, TweakEngine, TweakOp};
use crate::core::updater::Updater;
use crate::core::usb::{
    Disks, Hashing, ImageCustomizer, IsoBuilder, IsoKind, IsoProbe, Multiboot, RescueKit,
    Unattend, UnattendOptions, WinDownload,
};
use crate::core::wallpaper::{hsv_to_rgb, rgb_to_hsv, Rgb, WallpaperTheme};
use crate::core::wireless_battery::WirelessBattery;

struct Runner {
    passed: usize,
    failed: usize,
    lines: Vec<String>,
}

impl Runner {
    fn new() -> Self {
        Self {
            passed: 0,
            failed: 0,
            lines: Vec::new(),
        }
    }

    fn log(&mut self, msg: impl Into<String>) {
        let s = msg.into();
        println!("{}", s);
        self.lines.push(s);
    }

    fn check(&mut self, name: &str, cond: bool, detail: &str) {
        if cond {
            self.passed += 1;
            self.log(format!("  [OK] {}", name));
        } else {
            self.failed += 1;
            self.log(format!("  [KO] {} — {}", name, detail));
        }
    }

    fn section(&mut self, title: &str) {
        self.log(format!("\n=== {} ===", title));
    }
}

pub fn run(log_path: Option<&str>) -> i32 {
    let mut r = Runner::new();
    r.log(format!("OptiTech {} — Auto-tests natifs Rust", APP_VERSION));

    // 1. Catalogue de réglages & garde-fous de sécurité
    r.section("Catalogue de réglages & garde-fous");
    let all = TweakCatalog::all();
    r.check(
        "Nombre de réglages (>= 80)",
        all.len() >= 80,
        &format!("trouvé {}", all.len()),
    );
    let mut ids = HashSet::new();
    let unique_ids = all.iter().all(|t| ids.insert(t.id));
    r.check("Identifiants uniques", unique_ids, "doublon trouvé");
    let no_adv_in_prof = all
        .iter()
        .all(|t| t.risk != Risk::Advanced || t.profiles == Prof::NONE);
    r.check(
        "Aucun réglage Avancé dans un profil",
        no_adv_in_prof,
        "un réglage Avancé est dans un profil",
    );
    let no_forbidden = all.iter().all(|t| {
        let d = t.details().to_ascii_lowercase();
        !d.contains("windefend") && !d.contains("wuauserv") && !d.contains("featuresettingsoverride")
    });
    r.check(
        "Defender / Windows Update / Spectre jamais désactivés",
        no_forbidden,
        "opération interdite détectée",
    );
    r.check(
        "Recherche libre TweakCatalog::matches",
        TweakCatalog::matches(TweakCatalog::by_id("priv.copilot").unwrap(), "copilot")
            && !TweakCatalog::matches(TweakCatalog::by_id("priv.copilot").unwrap(), "zzzzzz"),
        "matches incorrect",
    );

    // 2. Moteur registre réversible (bac à sable HKCU isolé)
    r.section("Moteur registre réversible & rollback");
    let sandbox_root = format!(r"Software\OptiTech-SelfTest-{}", unique_suffix());
    let sandbox_leaf = format!(r"{}\SubA\SubB", sandbox_root);
    let test_tweak = Tweak {
        id: "selftest.reg.roundtrip",
        cat: "Test",
        title: "Test registre",
        desc: "Test isolé",
        risk: Risk::Safe,
        profiles: Prof::NONE,
        effect: Effect::Immediate,
        min_build: 0,
        max_build: i32::MAX,
        condition: PcCondition::Always,
        warning: None,
        settings_uri: None,
        ops: vec![
            TweakOp::reg(
                Hive::CurrentUser,
                &sandbox_leaf,
                "Flag",
                Some(RegValue::DWord(1)),
                Some(RegValue::DWord(0)),
            ),
            TweakOp::reg(
                Hive::CurrentUser,
                &sandbox_leaf,
                "Label",
                Some(RegValue::String("ok".into())),
                None,
            ),
        ],
    };
    let ap = TweakEngine::apply(&test_tweak);
    r.check("Application dans le bac à sable HKCU", ap.is_ok(), &format!("{:?}", ap));
    r.check("État détecté comme appliqué", test_tweak.is_applied(), "is_applied=false");
    r.check("Sauvegarde créée dans state.json", Store::has_backup(test_tweak.id), "backup manquant");
    let rv = TweakEngine::revert(&test_tweak);
    r.check("Annulation complète dans le bac à sable", rv.is_ok(), &format!("{:?}", rv));
    r.check(
        "Sous-clés créées élaguées après annulation",
        !Reg::key_exists(Hive::CurrentUser, &sandbox_leaf),
        "sous-clé vide restante",
    );
    r.check("Sauvegarde retirée après annulation", !Store::has_backup(test_tweak.id), "backup encore là");
    Reg::delete_tree(Hive::CurrentUser, &sandbox_root);

    // 3. Migration OptiWin -> OptiTech
    r.section("Chemins, migration OptiWin et formatage");
    let tmp = std::env::temp_dir().join(format!("optitech-st-{}", unique_suffix()));
    let _ = fs::create_dir_all(&tmp);
    let legacy = tmp.join("OptiWin");
    let newer = tmp.join("OptiTech");
    let _ = fs::create_dir_all(&legacy);
    let _ = fs::write(legacy.join("state.json"), "{}");
    r.check(
        "Migration dossier OptiWin -> OptiTech",
        Paths::migrate_legacy(&legacy, &newer) && newer.join("state.json").is_file() && !legacy.exists(),
        "migration échouée",
    );
    r.check(
        "Formatage tailles FR",
        Fmt::size(0) == "0 o" && Fmt::size(1536) == "2 Ko" && Fmt::size(2i64 << 30).contains("2,0 Go"),
        &format!("{}, {}", Fmt::size(1536), Fmt::size(2i64 << 30)),
    );
    r.check("Accord pluriel FR", Fmt::n(1, "réglage", None) == "1 réglage" && Fmt::n(3, "réglage", None) == "3 réglages", "pluriel KO");

    // 4. Nettoyeur (protection racines + liens symboliques) & Doublons SHA-256
    r.section("Nettoyeur, garde-fous fichiers & doublons SHA-256");
    r.check(
        "Racine système C:\\ refusée",
        !Fs::is_safe_root(Path::new(r"C:\")) && !Fs::is_safe_root(&Paths::user_profile()),
        "racine dangereuse acceptée",
    );
    let clean_box = tmp.join("cleanbox");
    let _ = fs::create_dir_all(&clean_box);
    let _ = fs::write(clean_box.join("a.tmp"), vec![1u8; 4096]);
    let _ = fs::write(clean_box.join("b.tmp"), vec![2u8; 2048]);
    let spec = vec![FsSpec::dir(&clean_box)];
    let measured = Fs::measure(&spec, &CancelToken::new());
    r.check("Fs::measure exact", measured == 6144, &format!("mesuré {}", measured));
    let deleted = Fs::delete(&spec, &CancelToken::new());
    r.check("Fs::delete exact", deleted == 6144 && Fs::measure(&spec, &CancelToken::new()) == 0, &format!("supprimé {}", deleted));
    r.check("Catalogue nettoyage complet (15 catégories)", Cleaner::catalog_meta().len() == 15, "nombre incorrect");

    let dup_dir = tmp.join("dups");
    let _ = fs::create_dir_all(&dup_dir);
    let payload = vec![0x42u8; 70_000];
    let _ = fs::write(dup_dir.join("one.bin"), &payload);
    let _ = fs::write(dup_dir.join("two.bin"), &payload);
    let mut diff_payload = payload.clone();
    diff_payload[69_999] = 0x99;
    let _ = fs::write(dup_dir.join("three.bin"), &diff_payload);
    let dres = DuplicateFinder::scan(&dup_dir, 1024, &CancelToken::new(), &|_| {}).unwrap_or_default();
    r.check(
        "DuplicateFinder 3 passes (64Ko + SHA-256 complet)",
        dres.group_count == 1 && dres.rows.len() == 2 && dres.wasted_bytes == 70_000,
        &format!("groups={} rows={} waste={}", dres.group_count, dres.rows.len(), dres.wasted_bytes),
    );

    // 5. Glassmorphisme adaptatif & batteries sans fil
    r.section("Glassmorphisme adaptatif & batteries sans fil");
    let mut bgra = vec![0u8; 16 * 16 * 4];
    for px in bgra.chunks_exact_mut(4) {
        px[0] = 220; // B
        px[1] = 80;  // G
        px[2] = 40;  // R (bleu profond)
        px[3] = 255;
    }
    let pal_dark = WallpaperTheme::extract_palette(&bgra, 16, 16, true);
    let pal_light = WallpaperTheme::extract_palette(&bgra, 16, 16, false);
    let (_, _, v_dark) = rgb_to_hsv(pal_dark.accent);
    r.check(
        "Boost luminance teintes bleu/indigo en mode sombre",
        v_dark >= 0.90 && pal_dark.accent != pal_light.accent,
        &format!("v_dark={:.2}", v_dark),
    );
    let rt = hsv_to_rgb(180.0, 0.5, 0.8);
    let (h, _, _) = rgb_to_hsv(rt);
    r.check("Aller-retour RGB <-> HSV", (h - 180.0).abs() < 2.0, &format!("h={}", h));
    r.check(
        "Préréglages Glass (nebula/emerald/sapphire/amethyst)",
        WallpaperTheme::preset_palette("emerald", true).accent == Rgb::from_hex("#3CE8B5")
            && WallpaperTheme::preset_palette("amethyst", true).accent == Rgb::from_hex("#C084FC"),
        "préréglage KO",
    );
    r.check(
        "WirelessBattery classification & niveaux",
        WirelessBattery::guess_kind("Logitech MX Master 3S") == "Souris"
            && WirelessBattery::guess_kind("Sony WH-1000XM5") == "Audio"
            && WirelessBattery::level_for_percent(12) == "bad"
            && WirelessBattery::level_for_percent(25) == "warn"
            && WirelessBattery::level_for_percent(80) == "ok"
            && WirelessBattery::xinput_level_to_percent(3) == 100
            && WirelessBattery::clean_device_name("AirPods Pro Hands-Free AG Audio") == "AirPods Pro",
        "classification KO",
    );

    // 6. Applications, Winget & GitHub Tools
    r.section("Applications, Winget & outils GitHub");
    r.check("64+ modèles Appx & 55+ logiciels winget", AppsCatalog::templates().len() >= 64 && AppsCatalog::software().len() >= 55, "catalogues incomplets");
    let sample_upg = "Nom               ID                    Version   Disponible Source\n\
                      -------------------------------------------------------------------\n\
                      Mozilla Firefox   Mozilla.Firefox       132.0     133.0      winget\n\
                      1 mises à niveau disponibles.\n";
    let upgs = AppsCatalog::parse_winget_upgrades(sample_upg);
    r.check("ParseWingetUpgrades", upgs.len() == 1 && upgs[0].id == "Mozilla.Firefox" && upgs[0].available == "133.0", "parse upgrade KO");
    let sample_search = "Nom           ID                  Version Source\n\
                         ------------------------------------------------\n\
                         7-Zip         7zip.7zip           24.09   winget\n";
    let hits = AppsCatalog::parse_winget_search(sample_search);
    r.check("ParseWingetSearch", hits.len() == 1 && hits[0].id == "7zip.7zip", "parse search KO");
    let fake_assets = vec![
        GhAsset { name: "app-debug.apk".into(), url: "https://github.com/a".into(), size: 10 },
        GhAsset { name: "app-arm64-v8a-release.apk".into(), url: "https://github.com/b".into(), size: 10 },
        GhAsset { name: "app-armeabi-v7a-release.apk".into(), url: "https://github.com/c".into(), size: 10 },
    ];
    let picked = GitHubTools::pick_apk_asset(&fake_assets, "arm64-v8a", "release.apk");
    r.check(
        "Sélection APK par ABI (ignore debug)",
        picked.map(|a| a.name.as_str()) == Some("app-arm64-v8a-release.apk"),
        "pick_apk KO",
    );
    r.check("8 modules Windows configurés", GitHubTools::win_modules().len() == 8, "modules KO");

    // 7. ADB, TV (87 paquets) & Téléphone (147 paquets)
    r.section("ADB, Téléviseur Android TV & Smartphone Android");
    r.check(
        "Validateurs ADB (anti-injection)",
        Adb::is_valid_host("192.168.1.42:5555")
            && !Adb::is_valid_host("192.168.1.1; rm -rf")
            && Adb::is_valid_package("com.example.app")
            && !Adb::is_valid_package("com.example;reboot")
            && Adb::is_valid_pair_code("123456")
            && !Adb::is_valid_pair_code("12345")
            && Adb::is_valid_dns_host("dns.adguard-dns.com")
            && Adb::is_trusted_google_url("https://dl.google.com/android/repository/platform-tools-latest-windows.zip")
            && !Adb::is_trusted_google_url("http://dl.google.com/foo.zip"),
        "validation ADB KO",
    );
    let tv_cat = TvOptimizer::catalog();
    r.check("Catalogue TV complet (>= 85 paquets)", tv_cat.len() >= 85, &format!("len={}", tv_cat.len()));
    r.check(
        "TV : aucun paquet protégé dans le catalogue",
        tv_cat.iter().all(|i| !TvOptimizer::is_protected(&i.package)),
        "conflit protégé TV",
    );
    let tv_plan = TvOptimizer::build_plan(
        &[
            "com.google.android.tvrecommendations".into(),
            "com.google.android.tvlauncher".into(),
            "com.custom.launcher".into(),
        ],
        Some("com.custom.launcher"),
    );
    r.check(
        "TV BuildPlan exclut lanceur actif & protégés",
        tv_plan.len() == 1 && tv_plan[0].package == "com.google.android.tvrecommendations",
        "TV build_plan KO",
    );

    let ph_cat = PhoneOptimizer::catalog();
    r.check("Catalogue Téléphone UAD-NG (>= 140 paquets)", ph_cat.len() >= 140, &format!("len={}", ph_cat.len()));
    r.check(
        "Téléphone : appels/SMS/Play Store/clavier protégés",
        PhoneOptimizer::is_protected("com.android.phone")
            && PhoneOptimizer::is_protected("com.android.vending")
            && PhoneOptimizer::is_protected("com.android.mms")
            && ph_cat.iter().all(|i| !PhoneOptimizer::is_protected(&i.package)),
        "protection téléphone KO",
    );
    let (blvl, btmp, bhlth, bst) = PhoneOptimizer::parse_battery("  level: 84\n  temperature: 315\n  health: 2\n  status: 2\n");
    r.check(
        "ParseBattery Android",
        blvl == 84 && (btmp - 31.5).abs() < 0.01 && bhlth == "Bonne" && bst == "En charge",
        "parse_battery KO",
    );
    r.check("ParseWifiIp", Adb::parse_wifi_ip("192.168.1.0/24 dev wlan0 src 192.168.1.77").as_deref() == Some("192.168.1.77"), "parse_wifi_ip KO");

    // 8. USB, ISO, Unattend, ESD, Multiboot & RescueKit
    r.section("USB, ISO, Unattend, ESD, Multiboot & Kit de secours");
    let dp_gpt = Disks::diskpart_script(2, true, 64_000_000_000, "X", "OPTITECHUSB");
    r.check(
        "DiskPart GPT plafonne FAT32 à 32 Go sans active",
        dp_gpt.contains("convert gpt") && dp_gpt.contains("size=32000") && !dp_gpt.contains("active"),
        "diskpart GPT KO",
    );
    let u_xml = Unattend::build(
        &UnattendOptions {
            bypass_hardware: true,
            bypass_online_account: true,
            local_account: "Paul".into(),
            no_bitlocker: true,
            skip_privacy: true,
            use_current_locale: true,
        },
        "amd64",
    )
    .unwrap_or_default();
    r.check(
        "Unattend XML valide sans partitionnement destructeur",
        roxmltree::Document::parse(&u_xml).is_ok()
            && u_xml.contains("BypassTPMCheck")
            && u_xml.contains("BypassNRO")
            && u_xml.contains("<Name>Paul</Name>")
            && !u_xml.contains("DiskConfiguration"),
        "Unattend XML KO",
    );
    r.check(
        "Validation nom de compte Unattend",
        Unattend::is_valid_account_name("Jean-Luc") && !Unattend::is_valid_account_name("Bad/Name"),
        "validation compte KO",
    );
    let sample_esd = r#"<MCT><Catalogs><Catalog><PublishedMedia><Files>
        <File><FileName>26100.1742.esd</FileName><LanguageCode>fr-fr</LanguageCode><Language>French</Language>
        <Edition>Professional</Edition><Architecture>x64</Architecture><Size>4500000000</Size>
        <FilePath>https://dl.delivery.mp.microsoft.com/26100.1742.esd</FilePath>
        <Sha1>0123456789abcdef0123456789abcdef01234567</Sha1></File>
        <File><FileName>evil.esd</FileName><LanguageCode>fr-fr</LanguageCode><Language>French</Language>
        <Edition>Professional</Edition><Architecture>x64</Architecture><Size>100</Size>
        <FilePath>https://evil.example.com/evil.esd</FilePath>
        <Sha1>0123456789abcdef0123456789abcdef01234567</Sha1></File>
    </Files></PublishedMedia></Catalog></Catalogs></MCT>"#;
    let esds = WinDownload::parse_catalog(sample_esd);
    r.check(
        "WinDownload rejette les hôtes non Microsoft",
        esds.len() == 1 && esds[0].build == "26100.1742",
        "parse_catalog KO",
    );
    let rescue_dir = tmp.join("rescue");
    r.check(
        "Kit de secours extrait avec CRLF",
        RescueKit::write_to(&rescue_dir).is_ok()
            && rescue_dir.join("secours.cmd").is_file()
            && rescue_dir.join("LISEZMOI.txt").is_file()
            && RescueKit::script_text().contains("\r\n"),
        "RescueKit KO",
    );
    r.check("Multiboot Ventoy args", Multiboot::install_args(3, true) == "VTOYCLI /I /PhyDrive:3 /GPT", "Ventoy args KO");
    r.check("IsoBuilder safe_label", IsoBuilder::safe_label("Win 11 !@#") == "Win11", "safe_label KO");

    // Probe synthetic ISO (hybrid MBR + ISO9660)
    let fake_iso = tmp.join("test.iso");
    {
        let mut f = File::create(&fake_iso).unwrap();
        let mut buf = vec![0u8; 2048 * 18];
        buf[0] = 0xEB;
        buf[510] = 0x55;
        buf[511] = 0xAA;
        let off = 16 * 2048;
        buf[off] = 1;
        buf[off + 1..off + 6].copy_from_slice(b"CD001");
        buf[off + 40..off + 48].copy_from_slice(b"OPTITEST");
        let _ = f.write_all(&buf);
    }
    let iso_info = IsoProbe::inspect(&fake_iso).ok();
    r.check(
        "IsoProbe détecte MBR + ISO9660 + label",
        iso_info
            .as_ref()
            .map(|i| i.kind == IsoKind::Hybrid && i.has_iso9660 && i.label == "OPTITEST")
            .unwrap_or(false),
        "IsoProbe KO",
    );
    let wim_eds = ImageCustomizer::parse_editions("Index : 1\nName : Windows 11 Home\nIndex : 6\nName : Windows 11 Pro\n");
    r.check("ImageCustomizer::parse_editions", wim_eds.len() == 2 && wim_eds[1].index == 6, "parse_editions KO");

    // 9. Diagnostic, Outils, Planning, DNS, PowerPlans, PcProfile & Updater
    r.section("Diagnostic, Outils, Planning, DNS, Profil PC & Mise à jour");
    let sched = MaintenanceSchedule::default_weekly();
    let sched_xml = Tools::weekly_xml(r"C:\OptiTech\OptiTech.exe");
    r.check(
        "MaintenanceSchedule XML valide",
        sched_xml.contains("--maintenance") && sched_xml.contains("<Sunday/>") && sched.summary_text().contains("dimanche"),
        "MaintenanceSchedule KO",
    );
    let dns_q = Dns::build_query("www.example.com");
    r.check("Paquet requête DNS UDP valide", dns_q.len() > 20 && dns_q[5] == 1, "DNS query KO");
    let plans = PowerPlans::parse_list("Power Scheme GUID: 381b4222-f694-41f0-9685-ff5bb260df2e  (Balanced) *\n");
    r.check("PowerPlans::parse_list", plans.len() == 1 && plans[0].is_active, "PowerPlans KO");
    r.check(
        "Win11Check détection génération CPU",
        Win11Check::cpu_generation("Intel Core i7-12700K") == Some(true)
            && Win11Check::cpu_generation("Intel Core i5-6500") == Some(false)
            && Win11Check::cpu_generation("AMD Ryzen 7 5800X") == Some(true),
        "Win11Check KO",
    );
    let m1 = MetricSnapshot { ram: 8 << 30, processes: 120, boot_ms: 20_000, uptime_min: 10.0, ..Default::default() };
    let m2 = MetricSnapshot { ram: 6 << 30, processes: 100, boot_ms: 15_000, uptime_min: 6.0, ..Default::default() };
    let cmp = Metrics::compare(&m1, &m2);
    r.check("Metrics::compare détecte améliorations", cmp.iter().any(|x| x.level == "ok"), "compare KO");
    r.check("NetworkSnapshot::format_speed", NetworkSnapshot::format_speed(1_000_000_000) == "1 Gbit/s", "format_speed KO");
    let bsod_xml = r#"<Event xmlns="http://schemas.microsoft.com/win/2004/08/events/event"><System><EventID>1001</EventID><TimeCreated SystemTime="2026-12-01T10:00:00Z"/></System><EventData><Data Name="param1">0x0000001e (0x0)</Data></EventData></Event>"#;
    r.check("CrashReader::parse_event_xml", CrashReader::parse_event_xml(bsod_xml).map(|c| c.level == "bad").unwrap_or(false), "CrashReader KO");
    let dh = DiskHealthReader::parse(r#"[{"Name":"Samsung 980","Media":"SSD","Bus":"NVMe","Size":1000000000000,"Health":"Healthy","HasCounters":true,"Temp":42,"Wear":5,"Hours":1000,"ReadErr":0,"WriteErr":0}]"#);
    r.check("DiskHealthReader::parse", dh.len() == 1 && dh[0].level == "ok", "DiskHealth KO");

    let filtered = PcProfiles::filter_software(&[
        "Mozilla.Firefox".into(),
        "Microsoft.VCRedist.2015+.x64".into(),
        "bad id; calc".into(),
    ]);
    r.check("PcProfiles::filter_software filtre système & injections", filtered == vec!["Mozilla.Firefox".to_string()], "filter_software KO");
    r.check("StartupManager::exe_from", StartupManager::exe_from("\"C:\\Program Files\\App\\app.exe\" --min").as_deref() == Some(r"C:\Program Files\App\app.exe"), "exe_from KO");

    // Updater
    let v_old = Updater::parse_tag("v26.12.1").unwrap();
    let v_cur = Updater::current();
    r.check(
        "Updater version & comparaison",
        Updater::parse_tag(&format!("v{}", APP_VERSION))
            .map(|v| (v.major, v.minor, v.patch) == (v_cur.major, v_cur.minor, v_cur.patch))
            .unwrap_or(false)
            && (v_cur.major, v_cur.minor) == (26, 12)
            && Updater::is_newer(v_cur, v_old),
        &format!("cur={:?}", v_cur),
    );
    r.check(
        "Updater HTTPS GitHub uniquement",
        Updater::is_trusted_url("https://github.com/Paulow78/OptiWin/releases")
            && !Updater::is_trusted_url("http://github.com/Paulow78/OptiWin")
            && !Updater::is_trusted_url("https://evil.com/OptiTech.exe"),
        "is_trusted KO",
    );
    let fake_exe_a = tmp.join("cur.exe");
    let fake_exe_b = tmp.join("new.exe");
    let mut mz = vec![0u8; 2048];
    mz[0] = b'M';
    mz[1] = b'Z';
    let _ = fs::write(&fake_exe_a, &mz);
    mz[100] = 0x77;
    let _ = fs::write(&fake_exe_b, &mz);
    let hash_b = Hashing::sha256(&fake_exe_b, None).unwrap();
    r.check("Updater::verify MZ + SHA-256", Updater::verify(&fake_exe_b, &hash_b).is_ok(), "verify KO");
    r.check(
        "Updater::swap atomique (.old)",
        Updater::swap(&fake_exe_a, &fake_exe_b).is_ok()
            && tmp.join("cur.exe.old").is_file()
            && Hashing::sha256(&fake_exe_a, None).unwrap() == hash_b,
        "swap KO",
    );

    // Health & RecommendedProfile
    let fake_old = SysSnapshot {
        machine: "OLD".into(),
        os_name: "Windows 10".into(),
        os_version: "22H2".into(),
        cpu: "Core i3".into(),
        gpu: "Intel HD".into(),
        disk_model: "WDC".into(),
        disk_type: "HDD".into(),
        disk_health: "Bonne".into(),
        build: 19045,
        ubr: 0,
        cores: 2,
        threads: 4,
        cpu_mhz: 2000,
        ram: 4i64 << 30,
        is_laptop: false,
        system_disk_is_hdd: true,
        is_uefi: true,
        secure_boot: false,
        disk_unhealthy: false,
        tpm_major: None,
        installed_on: None,
        is_fresh_install: false,
    };
    r.check("RecommendedProfile -> OldPc sur 4Go/HDD", SysInfo::recommended_profile(&fake_old) == Prof::OLD_PC, "profile KO");
    let hr = Health::compute(&fake_old, 2i64 << 30, 8, 4);
    r.check("Health::compute score transparent", hr.score < 100 && !hr.insights.is_empty(), "health KO");

    let _ = fs::remove_dir_all(&tmp);

    // Lectures natives (26.12.3) : plus de PowerShell pour la fiche système et les raccourcis.
    r.section("Lectures natives & caches (chargement rapide)");
    let t0 = std::time::Instant::now();
    let snap = SysInfo::current();
    let snap_ms = t0.elapsed().as_millis();
    r.log(format!(
        "  fiche système en {} ms : {} cœurs / {} threads, disque « {} » ({}), TPM {:?}",
        snap_ms, snap.cores, snap.threads, snap.disk_model, snap.disk_type, snap.tpm_major
    ));
    r.check(
        "Cœurs physiques lus nativement",
        snap.cores >= 1 && snap.cores <= snap.threads.max(1),
        &format!("{} cœurs / {} threads", snap.cores, snap.threads),
    );
    #[cfg(windows)]
    r.check(
        "Fiche système sans PowerShell (< 1,5 s)",
        snap_ms < 1500,
        &format!("{} ms", snap_ms),
    );
    let full = SysInfo::current_full();
    r.log(format!("  santé du disque système : {}", full.disk_health));
    r.check("Santé du disque traduite", !full.disk_health.is_empty(), "vide");
    let startup = StartupManager::list();
    let folder_items: Vec<_> = startup
        .iter()
        .filter(|i| i.approved_key.ends_with("StartupFolder"))
        .collect();
    let resolved = folder_items.iter().filter(|i| i.exe_path.is_some()).count();
    r.log(format!(
        "  {} éléments au démarrage, dont {} dans les dossiers Démarrage ({} cibles résolues)",
        startup.len(),
        folder_items.len(),
        resolved
    ));
    r.check(
        "Éléments du dossier Démarrage tous décrits",
        folder_items.iter().all(|i| !i.command.trim().is_empty()),
        "commande vide",
    );
    let calls = std::sync::atomic::AtomicUsize::new(0);
    let key = "selftest.memo";
    for _ in 0..3 {
        let _ = crate::core::perf::Memo::get(key, std::time::Duration::from_secs(60), || {
            calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            42u32
        });
    }
    r.check(
        "Cache mémoire : un seul calcul pour trois lectures",
        calls.load(std::sync::atomic::Ordering::SeqCst) == 1,
        "calcul répété",
    );
    let t1 = std::time::Instant::now();
    let _ = WallpaperTheme::resolve(true, false);
    let first = t1.elapsed().as_millis();
    let t2 = std::time::Instant::now();
    let _ = WallpaperTheme::resolve(false, false);
    let second = t2.elapsed().as_millis();
    r.log(format!("  palette du fond d'écran : {} ms puis {} ms (cache)", first, second));
    r.check("Palette resservie depuis le cache", second <= first.max(50), &format!("{} ms", second));

    r.log(format!(
        "\nRÉSUMÉ : {} réussis, {} échoués (total {}).",
        r.passed,
        r.failed,
        r.passed + r.failed
    ));

    if let Some(p) = log_path {
        let _ = fs::write(p, r.lines.join("\r\n"));
    }

    if r.failed == 0 {
        0
    } else {
        1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn run_full_selftest_suite() {
        let tmp_data = std::env::temp_dir().join(format!("optitech-cargo-test-{}", unique_suffix()));
        std::env::set_var("OPTITECH_DATA", &tmp_data);
        let code = run(None);
        let _ = fs::remove_dir_all(&tmp_data);
        assert_eq!(code, 0, "Certains auto-tests OptiTech ont échoué");
    }
}
