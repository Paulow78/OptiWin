# Journal des versions

Le numéro de version suit la date : `26.12.3` est la troisième version publiée en décembre 2026. Jusqu'à la 26.11.1, l'application s'appelait OptiWin.

## 26.12.3

### Démarrage et pages nettement plus rapides

Mesures sur la machine Windows de l'intégration continue (même procédure, avant et après) :

| Étape | 26.12.2 | 26.12.3 |
|---|---|---|
| Accueil affiché, profil WebView2 déjà initialisé | 7,5 s | 2,7 s |
| Commande `boot_info` | 3,7 à 7,5 s | 0 ms |
| Accueil (`home_data`) | 1,0 à 1,5 s | 1 à 4 ms |
| Diagnostic | 6,1 s | 8 ms |
| Outils | 3,6 s | < 1 ms |
| USB et ISO | 3,1 s | < 1 ms |
| Nettoyer, Démarrage, Applications | 0,4 à 1,5 s | < 1 ms une fois préchauffé |

- **Fiche système sans PowerShell** : cœurs physiques, modèle et type du disque système (requête directe au pilote), TPM (API TBS) sont lus nativement en quelques millisecondes. Seul l'état de santé du disque passe encore par le stockage Windows, en arrière-plan.
- **Raccourcis du dossier Démarrage** lus directement (format `.lnk`) au lieu d'un PowerShell par raccourci, et état des tâches planifiées lu dans le registre.
- **Préchauffage** : dès le lancement, avant même que la fenêtre ne s'affiche, OptiTech prépare la fiche système, la palette du fond d'écran et l'état des réglages. Une fois l'accueil affiché, les pages secondaires se préparent en arrière-plan.
- **Cache intelligent** : les lectures lentes (réseau, journaux, disques, clés USB, winget, applications installées, plans d'alimentation) sont gardées quelques dizaines de secondes et oubliées dès qu'une action modifie l'état. F5 ou *Actualiser* relit tout.
- **Fond d'écran** : palette et miniature floutée mémorisées sur disque, l'image n'est redécodée que si elle change ; décodage compilé en mode optimisé.
- **Interface** : thème, palette et droits injectés dans la page dès sa création (plus de flash sombre en mode clair), accueil chargé en parallèle du démarrage, retour instantané sur une page déjà vue, squelettes de chargement à la place du spinner.

### Nouvelle interface « verre Fluent »

- **Plus aucun flou calculé en direct** : les cartes n'utilisent plus `backdrop-filter` et le fond n'a plus de `filter: blur()` plein écran. Le fond est flou par construction (dégradés teintés + miniature floutée une fois par Rust), les surfaces translucides gardent l'effet verre sans coût au défilement.
- **Hiérarchie claire** : navigation posée sur le fond avec indicateur d'accent, contenu sur une couche à coin arrondi, cartes sobres à filet fin. Les lignes à l'intérieur d'une carte ne sont plus encadrées (séparateurs fins), les réglages hors carte sont des cartes de réglage comme dans les Paramètres de Windows 11.
- **Composants revus** : boutons pleins à l'accent, onglets en contrôle segmenté, interrupteurs style Windows 11, pastilles discrètes, typographie Segoe UI Variable et chiffres tabulaires, fenêtres modales avec pied de page, notifications à liseré coloré.
- **Accueil repensé** : bouton « Appliquer le profil » dans la carte du score, compteurs avec icônes, jauge d'occupation du disque, recommandations à plat, accès rapides vers Personnaliser, Téléphone, Téléviseur et Diagnostic.
- **Fenêtre** : couleur de fond adaptée au thème dès l'ouverture.

### Fiabilité

- Nouveaux auto-tests : lecture native des disques (descripteur de stockage), raccourcis `.lnk` (ANSI, Unicode, variables d'environnement, chemin relatif, fichiers corrompus), XML des tâches planifiées, cache mémoire concurrent, temps de la fiche système et du cache de palette.
- Mesure du chargement intégrée : chaque capture automatique produit un fichier `timings.txt` (étapes du démarrage et durée de chaque commande).

## 26.12.2

### Réécriture complète en Rust natif & Interface Liquid Glass (WebView2)

- **Cœur 100 % Rust natif** : l'intégralité de la logique système (registre 64 bits `KEY_WOW64_64KEY`, appels Win32 `cfgmgr32` / `XInput` / `Toolhelp32` / `Shell32`, disque brut `IOCTL` / `DeviceIoControl`, hachage SHA-256/SHA-1, requêtes DNS UDP natives, client HTTP/TLS `ureq`, ADB multi-threadé, analyse d'images et extraction de palette fond d'écran) a été réécrite en **Rust** sans dépendance à .NET Framework ni C#.
- **Nouvelle interface « Apple Liquid Glass » embarquée (`tao` + `wry` / WebView2)** : rendu matériel à véritable flou vitré (`backdrop-filter: blur(28px) saturate(165%)`), fond d'écran Windows flouté avec 5 halos chromatiques dynamiques adaptés en temps réel, thèmes sombre et clair, mode léger instantané et zéro fichier externe (tout le frontend HTML/CSS/JS et les ressources sont embarqués dans un unique `OptiTech.exe` portable).
- **Parité fonctionnelle complète (13 pages)** :
  - **Accueil** & **Diagnostic** : score de santé, mesures CPU/RAM en direct, moniteur natif de batteries sans fil Bluetooth (`cfgmgr32`) et manettes Xbox (`XInput`), top processus, réseau actif, journaux d'arrêts imprévus (Kernel-Power 41 / BugCheck 1001) et santé SMART des disques.
  - **Optimiser** (81 réglages réversibles, 5 profils, protection UCPD et rollback atomique) & **Personnalisation** (préréglages Zen / Dev / Classique, glassmorphisme adaptatif, 8 modules Windows open-source en 1 clic, assistant post-installation en 4 étapes).
  - **Nettoyer** (15 catégories, analyseur d'espace, gros fichiers > 50 Mo, automatisation planifiée personnalisable et détecteur de doublons SHA-256 en 3 passes), **Démarrage** (`StartupApproved`) et **Applications** (65 modèles Win11Debloat, 58 logiciels, 4 packs rapides, recherche `winget` en direct et mises à jour groupées).
  - **Téléviseur** (87 paquets Shield Optimizer & CleanYourTV, Boutique TV libre SmartTube/Jellyfin/LocalSend, `scrcpy`, gel des apps en cache, DNS privé, ART/DEX, télécommande) & **Téléphone** (147 paquets UAD-NG par niveaux, USB/Wi-Fi/appairage Android 11+, démarrage Shizuku 1 clic, Apps libres, `scrcpy` normal ou écran éteint).
  - **Réinstaller** (export/import de profil PC), **USB et ISO** (UEFI/BIOS, GPT, image brute vérifiée SHA-256, ISO personnalisée/allégée, Ventoy multiboot, téléchargement Microsoft ESD vérifié SHA-1, kit de secours et **Hop** Linux sans clé USB), **Outils** (18 outils de maintenance, plans d'alimentation, test DNS UDP, compatibilité Windows 11) et **Historique** (annulation unitaire ou complète, journal filtrable/exportable).
- **Migration transparente** : compatibilité totale avec le format `state.json` de la v26.12.1 (réglages, sauvegardes, historique et planification conservés automatiquement).
- **Compilation & tests** : nouveau workflow `cargo build --release` (`build.ps1`), auto-tests unifiés exécutables via `cargo test` et `OptiTech.exe --selftest`, et captures automatiques sombres/claires via WebView2.

## 26.12.1

### Glassmorphisme adaptatif au fond d'écran & Nouvelle section Personnalisation

- **Verre liquide adaptatif au fond d'écran du PC** : OptiTech lit votre fond d'écran Windows actif, extrait automatiquement une palette harmonieuse à 4 quadrants en quelques millisecondes et projette un arrière-plan flouté léger mis en cache GPU (`BitmapCache`) derrière les cartes vitrées. Les accents, halos, bordures et reflets se mettent à jour automatiquement dès que vous changez de fond d'écran (`SystemEvents.UserPreferenceChanged`), avec 4 préréglages manuels (*Nébuleuse*, *Émeraude*, *Saphir*, *Améthyste*) et un **mode léger** instantané.
- **Nouvelle page « Personnalisation » (Productivité visuelle)** :
  - **Productivité & Bureau** : 3 préréglages en 1 clic (*Focus Zen*, *Productivité & Dev*, *Windows 10 Classique*) + *Rétablir l'apparence*, bouton *Redémarrer l'Explorateur* et interrupteurs visuels réversibles (barre des tâches, Démarrer, Explorateur, Alt+Tab sans onglets Edge, Win+V, répétition clavier rapide, couleur d'accent sur barres de titre, chemin complet, déplier dossier actif).
  - **Modules Windows open-source (1 clic)** : téléchargement HTTPS et lancement direct (en mode portable pour éviter les blocages admin de `winget`) de **Microsoft PowerToys**, **TranslucentTB**, **Windhawk**, **ExplorerPatcher**, **Wireless Device Battery Monitor (BatteryHub)**, **UniGetUI**, **Flyoobe** et **LocalSend**.
  - **Assistant post-installation** : parcours guidé en 4 étapes inspiré de **Flyoobe**, **Win11Debloat** et **WinUtil** (nettoyage IA/Copilot/Recall/pubs, bureau productif, mises à jour sécurité prioritaire sur 365 jours, packs logiciels essentiels) + lancement de Flyoobe portable.

### Batteries sans fil, Win11Debloat, WinUtil, UniGetUI & Hop

- **Moniteur natif de batteries sans fil (Accueil & Diagnostic)** : inspiré de **Wireless-Device-Battery-Monitor**, lit directement la batterie des souris, claviers, casques Bluetooth/BLE (`cfgmgr32`) et manettes Xbox (`XInput`) sans aucun pilote constructeur, avec installation portable en 1 clic de **BatteryHub** pour les dongles 2,4 GHz propriétaires (Logitech, Razer, SteelSeries, Corsair, AirPods, DualSense).
- **Optimiser (80+ réglages)** : 15 nouveaux réglages réversibles issus de **Win11Debloat** et **WinUtil** (Windows Spotlight, encarts IA d'Edge, mode *Mises à jour sécurité prioritaire* reportant les grosses versions d'un an tout en gardant 100 % des correctifs de sécurité et Defender actifs, productivité bureau/Explorateur).
- **Applications › Recherche winget & Packs rapides** : nouvel onglet inspiré d'**UniGetUI** pour rechercher et installer n'importe quel logiciel du catalogue officiel `winget` en direct, bouton *Ouvrir UniGetUI complet*, catalogue étendu (Win11Debloat + modules Windows) et 4 packs rapides (*Essentiels*, *Productivité*, *Personnalisation*, *Développement*).
- **USB et ISO › Linux sans clé USB (Hop)** : nouvel onglet intégrant **Arjun-Ingole/hop** avec vérification automatique de compatibilité (UEFI, Secure Boot, espace libre), raccourci Gestion des disques et téléchargement/lancement direct de `hop.exe`.

### Smartphone Android & Android TV / NVIDIA Shield TV

- **Contrôle d'écran en direct (`scrcpy`)** : bouton 1 clic sur **Téléphone** (normal et *écran éteint* `--turn-screen-off --stay-awake`) et sur **Téléviseur** téléchargeant automatiquement **Genymobile/scrcpy** portable.
- **Téléphone Android (UAD-NG + Shizuku + Apps libres)** : catalogue étendu à **130+ paquets** (dont opérateurs FR/EU/US et Sony) avec filtres de niveaux **UAD-NG** (*Recommandé*, *Optionnel*, *Avancé*), désactivation réversible depuis la liste d'apps tierces, et nouvel onglet **Apps libres & Shizuku** : démarrage en 1 clic de **Shizuku** par ADB + installation APK adaptée au processeur (ABI) depuis GitHub Releases de **Shizuku**, **Canta**, **Obtainium**, **ReVanced Manager** et **LocalSend**.
- **Téléviseur Android TV / Shield TV (Shield Optimizer + CleanYourTV + Boutique TV)** : catalogue étendu à **75+ paquets** (incluant **NVIDIA Shield Optimizer**), réglage réversible du **gel des applications en cache** (Android 11+), et nouvel onglet **Boutique TV & Lanceur** avec installation 1 clic depuis GitHub Releases de **SmartTube**, **Jellyfin pour Android TV** et **LocalSend**, plus accès rapide aux Paramètres TV.

## 26.11.5

### Correctifs

- **Android (Téléphone & Téléviseur) — téléchargement direct d'`adb` depuis Google** : corrige l'erreur `winget code -1978335107` (*« The requested operation is not permitted from an administrator context on packages installed within the user scope »*) qui bloquait l'installation des outils Android lorsque OptiTech tourne en administrateur. `adb` (Android SDK Platform-Tools) est désormais téléchargé directement en HTTPS depuis `dl.google.com` et extrait dans `%LOCALAPPDATA%\OptiTech\platform-tools`, sans dépendre de `winget`.
- **Détection `adb` améliorée** : repère également un `adb.exe` déjà présent dans le `PATH` ou dans `%LOCALAPPDATA%\Microsoft\WinGet\Links`.
- **Applications (`winget`)** : repli automatique vers `--scope machine` si `winget` refuse une installation utilisateur depuis un contexte administrateur (`-1978335107`).

## 26.11.4

### Visuel « Liquid Glass » & Fond nuit profonde

- **Fond nuit profonde avec nébuleuse colorée** : nouvelle toile de fond très sombre (`#04060C`) éclairée par 5 halos colorés subtils (menthe, saphir, violet électrique, touche magenta, cyan) mis en cache GPU (`BitmapCache`) en une seule passe.
- **Glassmorphisme façon Apple (Liquid Glass)** : cartes, panneaux, dialogues, pilules et boutons vitrés à plusieurs couches, arêtes spéculaires lumineuses (`GlassBorder` / `GlassBorderSoft`) et reflets supérieurs discrets (`CardSheen`) sans flou coûteux par carte. Le **mode léger** reste disponible en un clic.

### Téléphone Android (nouvelle page — USB & Wi-Fi)

- **Connexion USB & Wi-Fi / Réseau** : connexion directe par câble USB, bascule en un clic « Passer en Wi-Fi » (`adb tcpip 5555` + lecture auto de l'IP), scan réseau local (port 5555) et **appairage sans fil Android 11+** par code à 6 chiffres (`adb pair`).
- **Télémétrie en direct** : marque, modèle, Android + patch de sécurité, batterie (% + température + santé), stockage libre/total, RAM disponible/totale, SoC et définition d'écran.
- **Débloatage sûr et réversible (85+ paquets)** : publicités et installeurs fantômes (MSA, AppCloud/Aura, Digital Turbine, Meta Services), Samsung Galaxy/One UI, Xiaomi/Redmi/POCO (MIUI/HyperOS), Oppo/Realme/OnePlus, Motorola/Huawei/Honor, réseaux sociaux/partenaires et extras Google. Blocage strict des composants vitaux (appels, SMS, contacts, clavier, caméra, système, lanceur actif, Play Store). Repli réversible `pm uninstall -k --user 0` restauré automatiquement par `cmd package install-existing`.
- **Optimisation 1 clic & outils** : vidage des caches (`pm trim-caches`), vitesse d'animations (`1× / 0,5× / 0,25× / 0×`), DNS privé chiffré anti-pub/rapide (AdGuard, Cloudflare, Quad9, Automatique), compilation officielle **ART / DEX** (`bg-dexopt-job`), installation d'APK depuis le PC, capture d'écran PNG et liste d'applications tierces (forcer l'arrêt).

### Téléviseur Android TV / Google TV enrichi

- **Catalogue étendu (60+ paquets)** : ajout de NVIDIA Shield (diagnostics/promos), Hisense, Sony Bravia, TCL, Xiaomi PatchWall et applications préinstallées.
- **Nouvelles capacités** : appairage sans fil Android 11+, bouton **Optimiser en 1 clic**, sélecteur de vitesse d'animations (`1× / 0,5× / 0,25× / 0×`), **DNS privé anti-pub/rapide**, optimisation **ART / DEX**, installation d'applications `.apk` depuis le PC, capture d'écran PNG, **télécommande rapide** (Accueil, Retour, OK, Lecture/Pause, Volume, Muet, Veille) et inspecteur d'applications tierces.

### Automatisation du nettoyage PC & nouveaux outils

- **Nettoyer › Automatisation** : choisissez librement le rythme (**quotidien**, **hebdomadaire** avec jour au choix, **toutes les 2 semaines**, **mensuel** avec jour du mois, ou **à l'ouverture de session**), l'heure, la gestion batterie / rattrapage si PC éteint, et exactement quelles catégories sûres nettoyer automatiquement. Bouton « Tester maintenant » intégré.
- **Nettoyer › Fichiers en double** : détecteur rapide en 3 passes (taille → empreinte 64 Ko → **SHA-256** complet) dans le dossier de votre choix, en lecture seule (aucune suppression automatique) avec ouverture directe dans l'Explorateur.
- **Outils › Mode d'alimentation Windows** : bascule en un clic entre vos plans d'alimentation (Économie, Équilibré, Performances élevées…) et bouton pour débloquer le mode **Performances optimales**.
- Palette de commandes (`Ctrl+K`) enrichie avec toutes les nouvelles pages et onglets ; 7 nouveaux auto-tests (144 au total).

## 26.11.3

### Fonctionnalités

- **Palette de commandes (`Ctrl+K`)** : recherche instantanée dans toutes les pages, réglages, profils, outils et actions rapides, pilotable au clavier (`↑↓`, `Entrée`, `Échap`) ou depuis la barre latérale.
- **Applications › Mettre à jour** : nouvel onglet qui liste vos logiciels installés disposant d'une mise à jour via `winget`, avec version actuelle → disponible et mise à jour groupée en un clic. Catalogue d'installation enrichi de 6 logiciels (52 au total : LocalSend, LibreWolf, Paint.NET, Blender, RustDesk, WinSCP).
- **Optimiser** : 8 réglages réversibles de plus (66 au total) : allégement d'Edge (barre latérale, shopping, télémétrie), synchro cloud du presse-papiers, offres OneDrive dans l'Explorateur, Galerie Windows 11, Aero Shake, messages détaillés au démarrage/arrêt, limitation énergétique des processus et VRR pour jeux fenêtrés. Bouton « Réinitialiser les filtres » quand aucun réglage ne correspond.
- **Nettoyer** : nouvelle catégorie pour les caches d'applications courantes (Discord, Spotify, Steam, VS Code). Dans l'analyseur d'espace, bouton « Plus gros fichiers » (> 50 Mo) et bouton pour ouvrir n'importe quel dossier ou fichier dans l'Explorateur.
- **Diagnostic** : nouvelles cartes « Réseau actif » (vitesse de liaison, IP, passerelle et batterie sur portable) et « Stabilité (30 derniers jours) » (arrêts imprévus Kernel-Power 41 et écrans bleus BugCheck 1001 lus dans le journal système), plus ouverture directe de l'emplacement des processus gourmands.
- **Outils** : 3 nouveaux outils : déblocage de la file d'attente d'impression, diagnostic rapide de la connexion réseau et vérification de l'état d'activation de Windows.
- **Accueil** : barre d'actions rapides en 4 raccourcis directs et état de la batterie sur PC portable.

### Visuel et fluidité

- **Mode léger adaptatif** : coupe le verre dépoli, le flou et les animations (activé automatiquement si Windows désactive les animations ou sans accélération matérielle, et basculable dans Outils ou `Ctrl+K`).
- **Compromis verre dépoli / légèreté** : mise en cache GPU (`BitmapCache`) des halos ambiants et du logo, pinceaux figés et mis en cache dans la jauge circulaire et les courbes (zéro allocation par image), courbes lissées avec point lumineux en direct, transitions de page en douceur et survols fluides.
- **Listes virtualisées** : défilement fluide au pixel avec recyclage des conteneurs sur Optimiser, Démarrage, Nettoyer et Applications.

### Optimisations et correctifs

- Démarrage plus rapide : les requêtes WMI de `SysInfo` tournent en parallèle ; le benchmark DNS interroge les 5 serveurs en parallèle (~5× plus rapide) ; l'analyse de nettoyage parallélise sur SSD et reste séquentielle sur disque dur mécanique (HDD).
- L'échantillonnage toutes les 5 s sur l'Accueil (processus et espace disque) ne bloque plus le thread d'interface ; la mémoire est lue en un seul appel noyau.
- Regroupement des écritures `state.json` (`BeginBatch`/`EndBatch`) lors de l'application d'un profil ou d'une annulation complète.
- Correction de fuites de handles `Process` dans les mesures, le rapport système, la détection des navigateurs et le redémarrage de l'Explorateur ; identifiants de requêtes DNS sûrs en concurrence.
- 11 auto-tests de plus (137 au total).

## 26.11.2

**OptiWin devient OptiTech** : l'application ne s'occupe plus seulement de Windows. Réglages, sauvegardes et historique de l'ancienne version sont repris automatiquement au premier lancement.

### Fonctionnalités

- **Téléviseur** (nouvelle page) : allège un téléviseur ou un boîtier Android TV ou Google TV depuis le PC. Recherche des appareils sur le réseau local, connexion guidée, puis un plan classé par groupes (publicités, pistage, extras du fabricant, applications imposées, assistant vocal). Les applications sont désactivées, jamais désinstallées, et la liste est mémorisée avant chaque changement : tout se réactive un par un ou d'un coup.
- **Téléviseur** : vidage des caches avec l'espace gagné, fermeture des applications en arrière-plan, animations accélérées (réversible), redémarrage, mémoire disponible avant et après. Le lanceur en service, la diffusion, les mises à jour, les entrées HDMI et les services Google ne sont jamais proposés.
- **Mises à jour depuis GitHub** : une nouvelle version est annoncée dans la barre latérale, téléchargée en HTTPS, contrôlée par son empreinte SHA-256, puis installée avec redémarrage de l'application. Recherche automatique une fois par jour au plus, désactivable, et bouton de recherche dans la page Outils.
- L'ancienne tâche d'entretien hebdomadaire créée par OptiWin est reconnue et remplacée proprement.

### Visuel

- **Verre dépoli partout** : cartes et panneaux translucides à liseré lumineux, halos de couleur en arrière-plan, fond acrylique de Windows 11 quand il est disponible.
- Le contenu se floute derrière les dialogues.
- Nouveau logo : pastille de verre en dégradé turquoise, bleu et violet. Boutons, interrupteurs, jauge et barres de progression reprennent ce dégradé.
- Coins plus ronds, page active soulignée d'un liseré de verre.

### Technique

- 13 auto-tests de plus (126 au total) : lecture des releases GitHub, empreintes, échange des exécutables, migration des données, catalogue et plan du téléviseur, validation de tout ce qui entre dans une commande adb.
- L'icône est produite par `tools/make-icon.py`.

## 26.11.1

### Fonctionnalités

- **Optimiser** : 8 réglages de plus (58 au total), tous réversibles : cache NTFS élargi, optimisations plein écran, contenus promotionnels de Windows, rapports d'erreurs, secondes dans l'horloge, Explorateur compact, fichiers récents, bouton Chat. Les réglages contestés restent hors de tout profil.
- **Optimiser** : filtre par état (appliqués / non appliqués), recherche qui couvre aussi la catégorie, compteur « N affichés · N appliqués », message quand rien ne correspond, et le profil conseillé pour ce PC est signalé sur sa carte.
- **Démarrage** : filtre par nom ou éditeur, bouton « Couper les superflus » qui désactive d'un coup tout ce qui est marqué comme tel, et un bouton pour ouvrir l'emplacement de chaque programme.
- **Nettoyer** : « Tout cocher » et « Tout décocher » (les choix définitifs ne se cochent jamais d'un bloc), progression catégorie par catégorie pendant l'analyse, date du dernier nettoyage.
- **Applications** : recherche dans les logiciels à installer, 10 logiciels de plus (46 au total : Spotify, Telegram, GIMP, Inkscape, Obsidian, Acrobat Reader, GOG Galaxy, qBittorrent, Windows Terminal, VirtualBox), 4 applications Windows de plus proposées au retrait, jamais cochées d'office.
- **Diagnostic** : nouvelle carte « Ce qui occupe la mémoire en ce moment », instances regroupées par programme.
- **Outils** : test de la mémoire vive (Diagnostic de mémoire Windows, programmé pour le prochain redémarrage), rapport d'énergie, réparation du Microsoft Store. La carte de l'entretien automatique dit s'il est actif.
- **Accueil** : signale un redémarrage en attente après une mise à jour, et rappelle qu'un SSD reste la vraie amélioration d'un PC sur disque dur. La mémoire s'affiche aussi en pourcentage.
- **Historique** : filtre du journal, export dans un fichier texte, accès au dossier des journaux détaillés.
- **Raccourcis clavier** : Ctrl+1 à Ctrl+0 pour changer de page, F5 pour actualiser, Ctrl+F pour chercher, Ctrl+T pour le thème, Échap pour fermer un dialogue. La liste est rappelée en survolant le logo.
- La fenêtre retrouve sa taille, sa position et son état d'une session à l'autre, et une seule fenêtre d'OptiWin s'ouvre à la fois.

### Visuel

- Navigation regroupée en trois sections (Entretenir, Installer, Comprendre), icône de la page active en couleur d'accent.
- Halo de couleur derrière le score de santé, icônes sur les mesures en direct, pastilles d'icônes sur les cartes d'outils.
- Dialogues qui s'ouvrent en douceur, messages éphémères qui glissent depuis le bas et restent plus longtemps quand ils sont longs, lignes qui réagissent au survol, interrupteurs qui répondent sous la souris.
- États vides explicites pour chaque liste, texte d'aide sur les boutons.

### Optimisations et correctifs

- La recherche de la page Optimiser ne reconstruit la liste qu'une fois la frappe terminée.
- Les objets processus de l'accueil sont libérés après comptage, et le compteur de réglages se met à jour sans reconstruire la liste.
- Téléchargement de Windows : un emplacement d'ISO choisi à la main n'est plus écrasé quand on change de langue ou d'architecture.
- Le survol du bouton Agrandir ne peut plus déborder sur un message de fenêtre 64 bits.
- 9 auto-tests de plus (113 au total), dont la vérification du numéro de version compilé.

## 26.3

Première version publique.
