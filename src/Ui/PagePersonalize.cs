using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;

namespace OptiTech
{
    public sealed class WinModuleItem : Bindable
    {
        public string Id;
        public string Name { get; set; }
        public string Repo { get; set; }
        public string Tag { get; set; }
        public string Desc { get; set; }
        public string Icon { get; set; }
        public object IconGeo { get { return Application.Current != null ? Application.Current.Resources[Icon] : null; } }

        public string FolderName;
        public string ExeName;
        public string AssetFilter;
        public string WingetId;
        public bool IsPortableZip;
        public bool IsSetupExe;

        string statusText = "Prêt à installer";
        public string StatusText { get { return statusText; } set { Set(ref statusText, value); } }

        string actionLabel = "Installer";
        public string ActionLabel { get { return actionLabel; } set { Set(ref actionLabel, value); } }

        public ICommand ActionCmd { get; set; }
        public ICommand OpenRepo { get; set; }

        public void RefreshStatus()
        {
            if (IsPortableZip)
            {
                var p = GitHubTools.FindPortableTool(FolderName, ExeName);
                StatusText = p != null ? "Installé (portable)" : "Portable · GitHub";
                ActionLabel = p != null ? "Lancer" : "Installer & lancer";
            }
            else if (IsSetupExe)
            {
                var p = GitHubTools.FindPortableTool(FolderName, ExeName);
                StatusText = p != null ? "Installateur prêt" : "Setup officiel · GitHub";
                ActionLabel = p != null ? "Lancer le setup" : "Télécharger & lancer";
            }
            else
            {
                StatusText = "Officiel · winget";
                ActionLabel = "Installer";
            }
        }
    }

    public sealed class PersonalizePage : Page
    {
        readonly List<Tweak> visualTweaks = new List<Tweak>();
        readonly List<WinModuleItem> modules = new List<WinModuleItem>();
        bool syncingMode;

        static readonly string[] ZenPreset = { "ui.searchhide", "ui.taskview", "ui.nobadges", "perf.widgets", "ui.alttab_windows", "ui.snap_clean", "ui.shake", "ui.chat", "priv.startrecs" };
        static readonly string[] DevPreset = { "ui.ext", "ui.hidden", "ui.thispc", "ui.classic", "ui.compact", "ui.fullpath_title", "ui.expand_folder", "ui.alttab_windows", "ui.endtask", "ui.clipboard_history", "ui.fast_keyboard", "ui.longpaths", "perf.menudelay", "ui.sync_ads" };
        static readonly string[] ClassicPreset = { "ui.left", "ui.classic", "ui.compact", "ui.thispc", "ui.nocombine", "ui.gallery", "ui.hide_home", "ui.seconds", "ui.sync_ads" };

        static readonly string[] WizardDebloatIds = { "priv.copilot", "priv.recall", "priv.suggest", "priv.startrecs", "priv.bing", "priv.spotlight", "priv.edge_ai", "priv.edge_extras", "priv.consumer", "ui.nag", "perf.widgets" };
        static readonly string[] WizardDesktopIds = { "ui.ext", "ui.thispc", "ui.classic", "ui.alttab_windows", "ui.endtask", "ui.sync_ads", "ui.clipboard_history", "ui.longpaths", "perf.menudelay" };
        static readonly string[] WizardUpdateIds = { "net.defer_features", "net.noreboot", "net.p2p" };

        public PersonalizePage()
        {
            View = (FrameworkElement)Ui.Load("PagePersonalize.xaml");

            F<RadioButton>("TabProd").Checked += delegate { ShowTab(0); };
            F<RadioButton>("TabModules").Checked += delegate { ShowTab(1); };
            F<RadioButton>("TabWizard").Checked += delegate { ShowTab(2); };

            F<Button>("BtnRestartExp").Click += async delegate
            {
                await Task.Factory.StartNew(TweakEngine.RestartExplorer);
                Shell.I.Toast("Explorateur redémarré.");
            };

            // ──────── Glassmorphisme adaptatif ────────
            WireModePill("ModeWallpaper", "wallpaper");
            WireModePill("ModeNebula", "nebula");
            WireModePill("ModeEmerald", "emerald");
            WireModePill("ModeSapphire", "sapphire");
            WireModePill("ModeAmethyst", "amethyst");

            F<Button>("BtnGlassRefresh").Click += delegate
            {
                WallpaperTheme.Mode = "wallpaper";
                Shell.I.RefreshGlassTheme();
                RefreshGlassUi();
                Shell.I.Toast("Palette synchronisée : " + Themes.ActivePalette.SourceLabel + ".");
            };
            F<Button>("BtnGlassTheme").Click += delegate
            {
                Shell.I.SetTheme(!Themes.IsDark);
                RefreshGlassUi();
            };
            F<Button>("BtnGlassLight").Click += delegate
            {
                Shell.I.SetLightweight(!Ui.Lightweight);
                RefreshGlassUi();
            };

            // ──────── Préréglages productivité ────────
            F<Button>("PresetZen").Click += delegate { ApplyBatch("Préréglage Focus Zen", ZenPreset); };
            F<Button>("PresetDev").Click += delegate { ApplyBatch("Préréglage Productivité & Dev", DevPreset); };
            F<Button>("PresetClassic").Click += delegate { ApplyBatch("Préréglage Windows 10 Classique", ClassicPreset); };
            F<Button>("PresetReset").Click += delegate { RevertVisualTweaks(); };

            BuildGroups();
            BuildModules();

            // ──────── Assistant post-installation ────────
            F<Button>("BtnWizDebloat").Click += delegate { ApplyBatch("Nettoyage IA, Copilot et publicités", WizardDebloatIds); };
            F<Button>("BtnWizApps").Click += delegate { Shell.I.PageOf<AppsPage>("apps").ShowTab(0); };
            F<Button>("BtnWizDesktop").Click += delegate { ApplyBatch("Bureau productif", WizardDesktopIds); };
            F<Button>("BtnWizUpdates").Click += delegate { ApplyBatch("Mises à jour sécurité prioritaire (365 j)", WizardUpdateIds); };
            F<Button>("BtnWizPackEss").Click += delegate { Shell.I.PageOf<AppsPage>("apps").SelectQuickPack("essentials"); };
            F<Button>("BtnWizPackProd").Click += delegate { Shell.I.PageOf<AppsPage>("apps").SelectQuickPack("productivity"); };
            F<Button>("BtnLaunchFlyoobe").Click += delegate
            {
                var fly = modules.FirstOrDefault(m => m.Id == "flyoobe");
                if (fly != null) RunModule(fly);
            };
        }

        void WireModePill(string controlName, string mode)
        {
            F<RadioButton>(controlName).Checked += delegate
            {
                if (syncingMode) return;
                WallpaperTheme.Mode = mode;
                Shell.I.RefreshGlassTheme();
                RefreshGlassUi();
            };
        }

        public void ShowTab(int index)
        {
            F<ScrollViewer>("PanelProd").Visibility = index == 0 ? Visibility.Visible : Visibility.Collapsed;
            F<ScrollViewer>("PanelModules").Visibility = index == 1 ? Visibility.Visible : Visibility.Collapsed;
            F<ScrollViewer>("PanelWizard").Visibility = index == 2 ? Visibility.Visible : Visibility.Collapsed;
            var radios = new[] { F<RadioButton>("TabProd"), F<RadioButton>("TabModules"), F<RadioButton>("TabWizard") };
            if (index >= 0 && index < radios.Length && radios[index].IsChecked != true) radios[index].IsChecked = true;
            if (index == 1) foreach (var m in modules) m.RefreshStatus();
        }

        void BuildGroups()
        {
            var defs = new[]
            {
                new KeyValuePair<string, string[]>("Barre des tâches et menu Démarrer",
                    new[] { "ui.left", "ui.searchhide", "ui.searchicon", "ui.taskview", "ui.nobadges", "ui.nocombine", "ui.start_morepins", "ui.endtask", "ui.seconds", "perf.widgets", "ui.chat", "priv.startrecs" }),
                new KeyValuePair<string, string[]>("Explorateur de fichiers",
                    new[] { "ui.ext", "ui.hidden", "ui.thispc", "ui.classic", "ui.compact", "ui.fullpath_title", "ui.expand_folder", "ui.sync_ads", "ui.gallery", "ui.hide_home", "ui.recent" }),
                new KeyValuePair<string, string[]>("Fenêtres, focus et confort de saisie",
                    new[] { "ui.dark", "ui.accent_titlebar", "ui.alttab_windows", "ui.clipboard_history", "ui.fast_keyboard", "ui.snap_clean", "ui.shake", "perf.menudelay", "perf.transparency", "perf.visual", "ui.sticky", "ui.longpaths" }),
            };

            var groups = new List<KeyValuePair<string, List<Tweak>>>();
            visualTweaks.Clear();
            foreach (var d in defs)
            {
                var list = new List<Tweak>();
                foreach (var id in d.Value)
                {
                    var t = TweakCatalog.ById(id);
                    if (t != null && t.IsSupported)
                    {
                        list.Add(t);
                        if (!visualTweaks.Contains(t)) visualTweaks.Add(t);
                    }
                }
                if (list.Count > 0) groups.Add(new KeyValuePair<string, List<Tweak>>(d.Key, list));
            }
            F<ItemsControl>("ProdGroups").ItemsSource = groups;
        }

        void BuildModules()
        {
            Action<WinModuleItem> add = m =>
            {
                var item = m;
                item.ActionCmd = new RelayCommand(() => RunModule(item));
                item.OpenRepo = new RelayCommand(() =>
                {
                    try { Process.Start("https://github.com/" + item.Repo); } catch { }
                });
                item.RefreshStatus();
                modules.Add(item);
            };

            add(new WinModuleItem
            {
                Id = "powertoys", Name = "Microsoft PowerToys", Repo = "microsoft/PowerToys", Tag = "Productivité", Icon = "IcoZap",
                Desc = "FancyZones (fenêtres sur mesure), Command Palette, Color Picker, Text Extractor, Peek et renommage en masse par Microsoft.",
                WingetId = "Microsoft.PowerToys"
            });
            add(new WinModuleItem
            {
                Id = "translucenttb", Name = "TranslucentTB", Repo = "TranslucentTB/TranslucentTB", Tag = "Barre des tâches", Icon = "IcoLayers",
                Desc = "Rend la barre des tâches transparente, acrylique ou floutée selon le contexte (bureau, fenêtre maximisée, Démarrer) en quelques Mo de RAM.",
                FolderName = "translucenttb", ExeName = "TranslucentTB.exe", AssetFilter = "portable;x64;!arm64", IsPortableZip = true
            });
            add(new WinModuleItem
            {
                Id = "windhawk", Name = "Windhawk", Repo = "ramensoftware/windhawk", Tag = "Mods Windows", Icon = "IcoPalette",
                Desc = "Marketplace de mods légers pour Windows 11 : styliser la barre des tâches, le menu Démarrer, l'horloge et l'Explorateur.",
                FolderName = "windhawk", ExeName = "windhawk_setup.exe", AssetFilter = "setup", IsSetupExe = true
            });
            add(new WinModuleItem
            {
                Id = "explorerpatcher", Name = "ExplorerPatcher", Repo = "valinet/ExplorerPatcher", Tag = "Interface classique", Icon = "IcoGrid",
                Desc = "Restaure un environnement familier sur Windows 11 : barre des tâches classique, Alt+Tab, menu Démarrer et ruban de l'Explorateur.",
                FolderName = "explorerpatcher", ExeName = "ep_setup.exe", AssetFilter = "ep_setup", IsSetupExe = true
            });
            add(new WinModuleItem
            {
                Id = "batteryhub", Name = "Wireless Device Battery Monitor", Repo = "krisgfx9/Wireless-Device-Battery-Monitor", Tag = "Batteries 2,4 GHz", Icon = "IcoBluetooth",
                Desc = "Affiche en barre des tâches la batterie de vos souris, claviers, casques et manettes (dongles Logitech, Razer, SteelSeries, Corsair, AirPods, DualSense).",
                FolderName = "batteryhub", ExeName = "BatteryHub.exe", AssetFilter = "portable", IsPortableZip = true
            });
            add(new WinModuleItem
            {
                Id = "unigetui", Name = "UniGetUI", Repo = "Devolutions/UniGetUI", Tag = "Paquets", Icon = "IcoPackage",
                Desc = "Interface graphique complète pour gérer winget, Scoop, Chocolatey et automatiser les mises à jour de tous vos logiciels.",
                FolderName = "unigetui", ExeName = "UniGetUI.exe", AssetFilter = "x64;!arm64", IsPortableZip = true
            });
            add(new WinModuleItem
            {
                Id = "flyoobe", Name = "Flyoobe", Repo = "builtbybel/Flyoobe", Tag = "Post-installation", Icon = "IcoSpark",
                Desc = "Assistant post-installation léger pour configurer Windows 11 sans compte forcé, retirer les fonctions IA et choisir vos apps.",
                FolderName = "flyoobe", ExeName = "Flyoobe.exe", AssetFilter = "FlyoobeApp", IsPortableZip = true
            });
            add(new WinModuleItem
            {
                Id = "localsend", Name = "LocalSend", Repo = "localsend/localsend", Tag = "Partage local", Icon = "IcoCast",
                Desc = "Partagez des fichiers entre ce PC, votre smartphone et votre téléviseur en Wi-Fi local (façon AirDrop), sans cloud ni compte.",
                FolderName = "localsend", ExeName = "localsend_app.exe", AssetFilter = "LocalSend-;windows-x86-64;!CLI;!arm", IsPortableZip = true
            });

            F<ItemsControl>("ModuleList").ItemsSource = modules;
        }

        async void RunModule(WinModuleItem m)
        {
            if (m.IsPortableZip)
            {
                var existing = GitHubTools.FindPortableTool(m.FolderName, m.ExeName);
                if (existing != null)
                {
                    LaunchExe(existing, m.Name);
                    return;
                }
                string exe = null;
                var ok = await Shell.I.RunJob("Installation portable : " + m.Name, true, job =>
                {
                    exe = GitHubTools.EnsurePortableZip(m.Repo, m.FolderName, m.ExeName, m.AssetFilter, job);
                    job.Summary = m.Name + " prêt dans " + Path.GetDirectoryName(exe) + ".";
                });
                m.RefreshStatus();
                if (ok && exe != null) LaunchExe(exe, m.Name);
                return;
            }

            if (m.IsSetupExe)
            {
                var existing = GitHubTools.FindPortableTool(m.FolderName, m.ExeName);
                if (existing != null)
                {
                    LaunchExe(existing, m.Name);
                    return;
                }
                string exe = null;
                var ok = await Shell.I.RunJob("Téléchargement : " + m.Name, true, job =>
                {
                    exe = GitHubTools.EnsurePortableExe(m.Repo, m.FolderName, m.ExeName, m.AssetFilter, job);
                    job.Summary = "Installateur officiel téléchargé.";
                });
                m.RefreshStatus();
                if (ok && exe != null) LaunchExe(exe, m.Name);
                return;
            }

            if (!string.IsNullOrEmpty(m.WingetId))
            {
                if (!AppsCatalog.WingetAvailable())
                {
                    Shell.I.Toast("winget est absent : ouverture de la page GitHub officielle.", "warn");
                    try { Process.Start("https://github.com/" + m.Repo + "/releases/latest"); } catch { }
                    return;
                }
                await Shell.I.RunJob("Installation : " + m.Name, true, job =>
                {
                    var code = AppsCatalog.InstallById(m.WingetId, m.Name, job);
                    job.Progress(100);
                    if (code != 0) throw new InvalidOperationException("winget a renvoyé le code " + code + ".");
                    Store.AddHistory("soft:" + m.WingetId, "Module : " + m.Name, "Installé via winget");
                    job.Summary = m.Name + " installé avec succès.";
                });
            }
        }

        static void LaunchExe(string path, string label)
        {
            try
            {
                Process.Start(new ProcessStartInfo(path)
                {
                    UseShellExecute = true,
                    WorkingDirectory = Path.GetDirectoryName(path)
                });
                Shell.I.Toast(label + " lancé.");
            }
            catch (Exception e) { Shell.I.Toast("Impossible de lancer " + label + " : " + e.Message, "bad"); }
        }

        async void ApplyBatch(string title, string[] ids)
        {
            var targets = ids.Select(id => TweakCatalog.ById(id))
                .Where(t => t != null && t.IsSupported && t.CanToggle).ToList();
            foreach (var t in targets) t.RefreshState();
            var todo = targets.Where(t => !t.IsApplied).ToList();
            if (todo.Count == 0) { Shell.I.Toast("Tous les réglages de « " + title + " » sont déjà appliqués."); return; }

            var needExplorer = false;
            await Shell.I.RunJob(title, true, job =>
            {
                int ok = 0, ko = 0;
                Store.BeginBatch();
                try
                {
                    for (int i = 0; i < todo.Count; i++)
                    {
                        job.Token.ThrowIfCancellationRequested();
                        var t = todo[i];
                        job.Status(t.Title);
                        job.Progress(100.0 * i / todo.Count);
                        try
                        {
                            TweakEngine.Apply(t);
                            ok++;
                            if (t.Effect == Effect.Explorer) needExplorer = true;
                        }
                        catch (Exception e) { ko++; job.Log("  " + t.Title + " : " + e.Message); }
                    }
                }
                finally { Store.EndBatch(); }
                job.Progress(100);
                job.Summary = Fmt.N(ok, "réglage appliqué") + (ko > 0 ? ", " + ko + " ignoré(s)" : "")
                    + (needExplorer ? ". Cliquez sur « Redémarrer l'Explorateur » pour tout voir immédiatement." : ".");
            });
            RefreshStates();
        }

        async void RevertVisualTweaks()
        {
            foreach (var t in visualTweaks) t.RefreshState();
            var applied = visualTweaks.Where(t => t.IsApplied && t.CanToggle && Store.HasBackup(t.Id)).ToList();
            if (applied.Count == 0) { Shell.I.Toast("Aucun réglage visuel appliqué par OptiTech à rétablir."); return; }
            if (!await Shell.I.Confirm("Rétablir l'apparence d'origine",
                "Annuler " + Fmt.N(applied.Count, "réglage visuel") + " appliqué(s) par OptiTech et retrouver l'apparence d'origine de Windows ?",
                "Rétablir", false)) return;

            await Shell.I.RunJob("Rétablissement de l'apparence", true, job =>
            {
                int ok = 0;
                Store.BeginBatch();
                try
                {
                    for (int i = 0; i < applied.Count; i++)
                    {
                        job.Token.ThrowIfCancellationRequested();
                        job.Status(applied[i].Title);
                        job.Progress(100.0 * i / applied.Count);
                        try { TweakEngine.Revert(applied[i]); ok++; }
                        catch (Exception e) { job.Log("  " + applied[i].Title + " : " + e.Message); }
                    }
                }
                finally { Store.EndBatch(); }
                job.Progress(100);
                job.Summary = Fmt.N(ok, "réglage rétabli") + ".";
            });
            RefreshStates();
        }

        void RefreshGlassUi()
        {
            var pal = Themes.ActivePalette ?? WallpaperTheme.Resolve(Themes.IsDark);
            F<TextBlock>("GlassSource").Text = pal.SourceLabel;
            F<Border>("Swatch1").Background = new SolidColorBrush(pal.Accent);
            F<Border>("Swatch2").Background = new SolidColorBrush(pal.Secondary);
            F<Border>("Swatch3").Background = new SolidColorBrush(pal.GlowB);
            F<Border>("Swatch4").Background = new SolidColorBrush(pal.GlowD);

            F<Button>("BtnGlassTheme").Content = Themes.IsDark ? "Passer en clair" : "Passer en sombre";
            F<Button>("BtnGlassLight").Content = Ui.Lightweight ? "Mode verre liquide" : "Mode léger";

            syncingMode = true;
            var mode = WallpaperTheme.Mode;
            F<RadioButton>("ModeWallpaper").IsChecked = mode == "wallpaper";
            F<RadioButton>("ModeNebula").IsChecked = mode == "nebula";
            F<RadioButton>("ModeEmerald").IsChecked = mode == "emerald";
            F<RadioButton>("ModeSapphire").IsChecked = mode == "sapphire";
            F<RadioButton>("ModeAmethyst").IsChecked = mode == "amethyst";
            syncingMode = false;
        }

        void RefreshStates()
        {
            foreach (var t in visualTweaks) t.RefreshState();
            foreach (var m in modules) m.RefreshStatus();
        }

        public override void OnShow()
        {
            RefreshGlassUi();
            RefreshStates();
        }

        public override void OnRefresh()
        {
            Shell.I.RefreshGlassTheme();
            RefreshGlassUi();
            RefreshStates();
            Shell.I.Toast("Personnalisation actualisée.");
        }
    }
}
