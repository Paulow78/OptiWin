<p align="center">
  <img src="docs/img/logo.svg" width="72" alt="">
</p>

<h1 align="center">OptiTech</h1>

<p align="center">
  Optimisation de Windows, des téléviseurs Android TV et des smartphones Android, nettoyage automatisé et clés USB bootables.<br>
  Exécutable natif Rust autonome, sans installation. Tout est réversible.
</p>

<p align="center">
  <a href="https://github.com/Paulow78/OptiWin/releases/latest/download/OptiTech.exe"><b>Télécharger OptiTech.exe</b></a>
  ·
  <a href="https://paulow78.github.io/OptiWin/">Site</a>
  ·
  <a href="https://github.com/Paulow78/OptiWin/releases">Toutes les versions</a>
</p>

<p align="center">
  <img src="docs/img/accueil.png" alt="Page d'accueil d'OptiTech : score de santé, mesures en direct et profil conseillé" width="860">
</p>

## Ce qu'il fait

| Page | Contenu |
|---|---|
| **Accueil** | Score de santé calculé sur des faits mesurés, processeur et mémoire en direct, batteries des périphériques sans fil, actions rapides et profil conseillé |
| **Optimiser** | 80+ réglages réversibles (Win11Debloat & WinUtil), 5 profils : Vieux PC, Fraîchement installé, Jeux, Portable, Confidentialité. Recherche et filtre par état |
| **Personnalisation** | **Optimisation visuelle pour la productivité** (préréglages Zen / Dev / Classique), **glassmorphisme adaptatif au fond d'écran**, modules Windows en 1 clic (PowerToys, TranslucentTB, Windhawk, ExplorerPatcher, BatteryHub, UniGetUI, Flyoobe, LocalSend) et assistant post-installation |
| **Nettoyer** | Caches système, navigateurs et applications, analyse de l'espace disque, **automatisation personnalisable** (rythme et catégories au choix) et **détecteur de doublons SHA-256** |
| **Démarrage** | Activer ou couper les programmes, avec le mécanisme du Gestionnaire des tâches. Les superflus se coupent d'un coup |
| **Applications** | Retirer les applications préinstallées (Win11Debloat), packs rapides, installer des logiciels courants, **recherche winget en direct (UniGetUI)** et mises à jour groupées |
| **Téléviseur** | Android TV, Google TV & **NVIDIA Shield TV** : débloatage (75+ paquets Shield Optimizer & CleanYourTV), **scrcpy**, gel des apps en cache, **Boutique TV libre** (SmartTube, Jellyfin, LocalSend), DNS privé anti-pub, ART/DEX et télécommande |
| **Téléphone** | Smartphone Android (USB, Wi-Fi, appairage Android 11+) : débloatage **UAD-NG** par niveaux (130+ paquets), **scrcpy** (normal / écran éteint), démarrage **Shizuku** 1 clic, **Apps libres** (Shizuku, Canta, Obtainium, ReVanced Manager, LocalSend), caches, DNS privé et ART/DEX |
| **Réinstaller** | Exporter réglages et logiciels dans un fichier, puis tout retrouver sur un Windows neuf |
| **USB et ISO** | Clé bootable Windows ou Linux, clé multiboot, création d'ISO, ISO allégée, téléchargement de Windows, vérification SHA-256 et **Linux sans clé USB (Hop)** |
| **Diagnostic** | Mesures avant/après, **batteries sans fil (Bluetooth / XInput + BatteryHub)**, programmes gourmands, réseau actif, arrêts imprévus (30 jours), santé des disques |
| **Outils** | Réparation DISM/SFC, réseau, Windows Update, Store, file d'impression, test de la mémoire, rapport d'énergie, **modes d'alimentation Windows**, sauvegarde des pilotes, kit de secours, test DNS, compatibilité Windows 11 |
| **Historique** | Tout ce qui a été changé, annulable un par un ou d'un coup, journal filtrable et exportable |

Raccourcis clavier : `Ctrl+K` pour la palette de commandes, `Ctrl+1` à `Ctrl+0` pour changer de page, `F5` pour actualiser, `Ctrl+F` pour chercher, `Ctrl+T` pour le thème, `Échap` pour fermer un dialogue. Interface **Liquid Glass adaptative au fond d'écran du PC**, avec **mode léger** automatique ou manuel. Les nouveautés de chaque version sont dans [CHANGELOG.md](CHANGELOG.md).

> **OptiTech s'appelait OptiWin** jusqu'à la version 26.11.1. Vos réglages, sauvegardes et historique sont repris automatiquement au premier lancement.

## Mises à jour

OptiTech cherche une nouvelle version sur GitHub au lancement, une fois par jour au plus, et l'annonce dans la barre latérale. Rien ne s'installe sans votre accord. La mise à jour est téléchargée en HTTPS depuis GitHub, et l'exécutable n'est remplacé que si son empreinte SHA-256 correspond à celle publiée avec la version. La recherche automatique se coupe dans la page Outils, où un bouton permet aussi de chercher à la demande.

## Téléviseur

Pour un téléviseur ou un boîtier Android TV ou Google TV, sur le même réseau que le PC (ou branché en USB) :

1. Sur le téléviseur, activez les options pour les développeurs (7 validations sur « Build » dans À propos), puis le débogage USB ou réseau.
2. Dans OptiTech, page Téléviseur : « Chercher » trouve les appareils du réseau local, « Connecter » établit la liaison. Le téléviseur demande une fois s'il fait confiance au PC.
3. OptiTech lit le téléviseur et propose un plan, classé par groupes : publicités, pistage, extras du fabricant, applications imposées, assistant vocal. Rien ne change avant votre accord.

Les applications sont désactivées, jamais désinstallées, et la liste est mémorisée avant chaque changement : tout se réactive un par un ou d'un coup. Le lanceur en service, la diffusion (Chromecast), les mises à jour, les entrées HDMI et les services Google ne sont jamais proposés. La liaison passe par `adb`, l'outil officiel de Google, téléchargé directement en HTTPS depuis `dl.google.com` à la première utilisation. La démarche s'inspire de [Clean Your TV](https://github.com/Gathin23/cleanyourtv) et de [Shield Optimizer](https://github.com/bryanroscoe/shield_optimizer).

## Ses règles

- **Tout est réversible.** La valeur d'origine est mémorisée avant chaque changement, et un réglage qui échoue en cours de route est défait entièrement.
- **Pas de gadgets.** Pas de nettoyeur de registre ni de « booster de RAM » : leur efficacité n'a jamais été démontrée.
- **La sécurité reste en place.** Defender, Windows Update et les protections Spectre ne sont jamais touchés. Le seul réglage qui réduit la sécurité est hors de tout profil et demande une confirmation.
- **Vos fichiers ne sont pas concernés.** Le nettoyage ne touche ni aux documents ni aux téléchargements, et ne suit jamais un lien symbolique.
- **Le disque système est intouchable.** Seuls les périphériques prouvés USB ou SD sont proposés, le disque est revérifié juste avant l'effacement, et il faut taper `EFFACER`.
- **Windows a le dernier mot.** Quand Windows protège un réglage contre les programmes, OptiTech le signale et ouvre la bonne page des Paramètres, sans contourner la protection.

## Premier lancement

1. Téléchargez [`OptiTech.exe`](https://github.com/Paulow78/OptiWin/releases/latest/download/OptiTech.exe). Il fonctionne sur Windows 10 et 11 (WebView2), sans installation.
2. Windows SmartScreen affichera sans doute « Windows a protégé votre ordinateur », car le programme n'est pas signé numériquement. Cliquez sur **Informations complémentaires**, puis sur **Exécuter quand même**.
3. Acceptez la demande d'administrateur. Si vous la refusez, OptiTech s'ouvre en mode limité, surtout en lecture seule.

Pour vérifier que le fichier est bien celui publié ici, comparez son empreinte avec `SHA256SUMS.txt`, joint à chaque version :

```bash
certutil -hashfile OptiTech.exe SHA256
```

**Désinstaller :** supprimez `OptiTech.exe`. Ses sauvegardes et son journal se trouvent dans `%LOCALAPPDATA%\OptiTech`. Annulez d'abord vos réglages depuis la page Historique si vous voulez revenir à l'état d'origine.

## Clés USB

| Mode | Format | Usage |
|---|---|---|
| Windows : UEFI et BIOS | MBR + FAT32 | Presque tous les PC, vieux compris |
| Windows : UEFI | GPT + FAT32 | PC récents |
| Image brute (DD) | Copie secteur par secteur, relue ensuite | Linux et outils de secours |
| Multiboot | Ventoy, logiciel libre tiers récupéré à la demande | Plusieurs images sur une clé, avec un menu au démarrage |

Un `install.wim` de plus de 4 Go est découpé automatiquement. Chaque clé Windows peut recevoir un **kit de secours** : à lancer depuis l'installateur avec Maj+F10, il copie vos fichiers et répare le démarrage d'un PC en panne.

## Ce qui est vérifié, et ce qui ne l'est pas encore

**Vérifié en conditions réelles et en intégration continue sur Windows :**

- auto-tests complets (`cargo test` et `OptiTech.exe --selftest`) sans effet sur le système : retour arrière des réglages, protection contre les liens symboliques, détection de doublons SHA-256, catalogues Windows / TV / Android, validations anti-injection, profils piégés, DNS, planificateur et mise à jour ;
- captures d'écran automatiques en thèmes sombre et clair sur toutes les pages via WebView2 (`--screenshot`) ;
- l'application de réglages, le nettoyage et le retrait d'applications, lors d'un usage normal ;
- une vraie clé USB créée en mode « UEFI et BIOS » avec kit de secours.

**Pas encore vérifié :** le démarrage en BIOS, les modes GPT, image brute et multiboot, l'ISO allégée, le téléchargement complet d'une image Windows, une installation avec les réponses automatiques, l'optimiseur de téléviseur/smartphone sur tous les modèles constructeurs, et le remplacement de l'exécutable par une vraie mise à jour en direct.

Faites vos premiers essais avec une clé vide, et testez une ISO allégée dans une machine virtuelle avant de vous y fier.

## Galerie

| | |
|---|---|
| ![Optimiser](docs/img/optimiser-clair.png) | ![Clé bootable](docs/img/usb.png) |
| ![Réinstaller](docs/img/reinstaller.png) | ![Diagnostic](docs/img/diagnostic.png) |
| ![Téléviseur](docs/img/televiseur.png) | ![Accueil, thème clair](docs/img/accueil-clair.png) |

## Compiler

Installez la chaîne [Rust](https://rustup.rs) (MSVC Windows), puis compilez :

```powershell
powershell -ExecutionPolicy Bypass -File build.ps1
```

Ou directement avec Cargo :

```bash
cargo build --release
cargo test
```

L'exécutable est créé dans `dist\OptiTech.exe` (via `build.ps1`) ou `target\release\OptiTech.exe`. L'interface repose sur `tao` + `wry` (WebView2) avec tout le frontend Liquid Glass embarqué dans le binaire. Les icônes reprennent des tracés de Feather et de Lucide : voir [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).

## Licence

[MIT](LICENSE). Le logiciel est fourni tel quel, sans garantie : sauvegardez vos données avant de modifier votre système ou d'effacer une clé.
