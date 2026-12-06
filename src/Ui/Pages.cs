using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Data;
using System.Windows.Input;
using System.Windows.Threading;

namespace OptiTech
{
    // ─────────────────────────── Accueil ───────────────────────────
    public sealed class HomePage : Page
    {
        readonly RingGauge ring; readonly Sparkline cpu, ram;
        readonly TextBlock ramLabel, scoreText, verdict, verdictSub, cpuVal, ramVal, diskVal, diskSub, diskLabel, uptimeVal, procSub, startupSub, profName, profReason;
        readonly ProgressBar diskBar;
        readonly ItemsControl insights, facts;
        readonly DispatcherTimer timer;
        Prof recommended = Prof.Fresh;
        int tick;
        bool slowSampling;

        public HomePage()
        {
            View = (FrameworkElement)Ui.Load("PageHome.xaml");
            ring = F<RingGauge>("Ring"); cpu = F<Sparkline>("CpuSpark"); ram = F<Sparkline>("RamSpark");
            scoreText = F<TextBlock>("ScoreText"); verdict = F<TextBlock>("Verdict"); verdictSub = F<TextBlock>("VerdictSub");
            ramLabel = F<TextBlock>("RamLabel"); cpuVal = F<TextBlock>("CpuVal"); ramVal = F<TextBlock>("RamVal"); diskVal = F<TextBlock>("DiskVal"); diskSub = F<TextBlock>("DiskSub"); diskLabel = F<TextBlock>("DiskLabel");
            uptimeVal = F<TextBlock>("UptimeVal"); procSub = F<TextBlock>("ProcSub"); startupSub = F<TextBlock>("StartupSub");
            profName = F<TextBlock>("ProfileName"); profReason = F<TextBlock>("ProfileReason");
            diskBar = F<ProgressBar>("DiskBar"); insights = F<ItemsControl>("Insights"); facts = F<ItemsControl>("Facts");
            F<Button>("BtnOptimize").Click += delegate { Shell.I.ShowProfile(recommended); };
            F<Button>("QaClean").Click += delegate { Shell.I.Go("clean"); };
            F<Button>("QaUpgrades").Click += delegate { Shell.I.PageOf<AppsPage>("apps").ShowTab(2); };
            F<Button>("QaDns").Click += delegate { Shell.I.Go("tools"); };
            F<Button>("QaDiag").Click += delegate { Shell.I.Go("diagnostic"); };
            timer = new DispatcherTimer { Interval = TimeSpan.FromSeconds(1) };
            timer.Tick += delegate { Sample(); };
            SysInfo.CpuLoad();
            RefreshAnalysis();
        }

        public override void OnShow() { timer.Start(); Sample(); }
        public override void OnHide() { timer.Stop(); }
        public override void OnRefresh() { RefreshAnalysis(); }

        static int ProcessCount()
        {
            var all = Process.GetProcesses();
            foreach (var p in all) p.Dispose();
            return all.Length;
        }

        void Sample()
        {
            var c = SysInfo.CpuLoad();
            int r; long used, total;
            SysInfo.ReadMemory(out r, out used, out total);
            cpu.Push(c); ram.Push(r);
            cpuVal.Text = Fmt.Num(c, "0") + " %";
            ramVal.Text = Fmt.Size(used);
            ramLabel.Text = "Mémoire · " + r + " %";
            if (tick++ % 5 == 0)
            {
                uptimeVal.Text = Fmt.Span(SysInfo.Uptime);
                if (!slowSampling)
                {
                    slowSampling = true;
                    // Compte des processus et lecture du disque hors du thread UI : zéro micro-saccade.
                    Task.Factory.StartNew(() =>
                    {
                        var procs = ProcessCount();
                        string drive = null; long free = -1, tot = -1;
                        try
                        {
                            var d = SysInfo.SystemDrive;
                            drive = d.Name.TrimEnd('\\');
                            free = d.AvailableFreeSpace;
                            tot = d.TotalSize;
                        }
                        catch { }
                        return new { procs, drive, free, tot };
                    }).ContinueWith(t =>
                    {
                        slowSampling = false;
                        if (t.IsFaulted) return;
                        var res = t.Result;
                        procSub.Text = res.procs + " processus";
                        if (res.drive != null && res.tot > 0)
                        {
                            diskLabel.Text = "Disque système (" + res.drive + ")";
                            diskVal.Text = Fmt.Size(res.free);
                            diskBar.Value = 100.0 * (res.tot - res.free) / res.tot;
                            diskSub.Text = "libres sur " + Fmt.Size(res.tot);
                        }
                    }, TaskScheduler.FromCurrentSynchronizationContext());
                }
            }
        }

        /// <summary>Recalcule le score en arrière-plan : l'interface reste réactive même sur un vieux disque.</summary>
        public void RefreshAnalysis()
        {
            verdictSub.Text = "Mesure de l'espace récupérable et des réglages…";
            Func<string, ICommand> go = page => new RelayCommand(() => Shell.I.Go(page));
            Task.Factory.StartNew(() =>
            {
                var s = SysInfo.Current;
                var prof = SysInfo.RecommendedProfile(s);
                var clean = Cleaner.QuickEstimate();
                var startup = StartupManager.List().Count(i => i.IsOn);
                var plan = TweakCatalog.ForProfile(prof).ToList();
                foreach (var t in plan) t.RefreshState();
                var missing = plan.Count(t => !t.IsApplied);
                var health = Health.Compute(s, clean, startup, missing, go);
                var last = Cleaner.LastCleanup();
                var wireless = WirelessBattery.ReadAll();
                return new { s, prof, health, startup, last, wireless };
            }).ContinueWith(t =>
            {
                if (t.IsFaulted) { Logger.Error("Analyse", t.Exception); verdict.Text = "Analyse incomplète"; verdictSub.Text = t.Exception.GetBaseException().Message; return; }
                var r = t.Result;
                recommended = r.prof;
                scoreText.Text = r.health.Score.ToString();
                ring.AnimateTo(r.health.Score);
                ring.SetResourceReference(RingGauge.StrokeProperty, r.health.Score >= 65 ? "AccentGradient" : r.health.Score >= 45 ? "Warn" : "Danger");
                verdict.Text = r.health.Verdict;
                var n = r.health.Insights.Count(i => i.Level != "ok");
                verdictSub.Text = n == 0 ? "Aucune action nécessaire pour le moment." : n + " point" + (n > 1 ? "s" : "") + " à améliorer, détaillé" + (n > 1 ? "s" : "") + " ci-dessous.";
                insights.ItemsSource = r.health.Insights;
                profName.Text = "Profil conseillé : " + SysInfo.ProfileName(r.prof);
                profReason.Text = SysInfo.ProfileReason(r.s, r.prof);
                startupSub.Text = r.startup + (r.startup > 1 ? " programmes" : " programme") + " au démarrage";
                var f = new List<KeyValuePair<string, string>>
                {
                    new KeyValuePair<string,string>("Système", r.s.OsName + " " + r.s.OsVersion + " (build " + r.s.Build + ")"),
                    new KeyValuePair<string,string>("Processeur", r.s.Cpu + " — " + r.s.Cores + " cœurs, " + r.s.Threads + " threads"),
                    new KeyValuePair<string,string>("Mémoire", Fmt.Size(r.s.Ram)),
                    new KeyValuePair<string,string>("Carte graphique", r.s.Gpu),
                    new KeyValuePair<string,string>("Disque système", r.s.DiskModel + " (" + r.s.DiskType + "), santé : " + r.s.DiskHealth),
                    new KeyValuePair<string,string>("Démarrage", (r.s.IsUefi ? "UEFI" : "BIOS") + ", Secure Boot " + (r.s.SecureBoot ? "actif" : "inactif")),
                };
                int batPct; bool ac, chg;
                if (SysInfo.ReadBattery(out batPct, out ac, out chg))
                    f.Add(new KeyValuePair<string, string>("Batterie", batPct + " % (" + (chg ? "en charge" : ac ? "sur secteur" : "sur batterie") + ")"));
                if (r.wireless != null && r.wireless.Count > 0)
                {
                    var low = r.wireless[0];
                    f.Add(new KeyValuePair<string, string>("Périphériques sans fil",
                        r.wireless.Count == 1 ? low.Name + " (" + low.PercentText + ")"
                        : Fmt.N(r.wireless.Count, "appareil") + " · plus bas : " + low.Name + " (" + low.PercentText + ")"));
                }
                if (r.s.InstalledOn.HasValue) f.Add(new KeyValuePair<string, string>("Windows installé le", Fmt.Date(r.s.InstalledOn.Value)));
                if (r.last != null) f.Add(new KeyValuePair<string, string>("Dernier nettoyage", Fmt.When(r.last.When) + " — " + r.last.Action));
                facts.ItemsSource = f;
            }, TaskScheduler.FromCurrentSynchronizationContext());
        }
    }

    // ─────────────────────────── Optimiser ───────────────────────────
    public sealed class OptimizePage : Page
    {
        readonly ItemsControl list; readonly TextBox search; readonly Panel cats; readonly ComboBox stateFilter;
        readonly Border pendingBar; readonly TextBlock pendingText, countText, emptyText; readonly Button btnExplorer;
        readonly FrameworkElement emptyBox;
        readonly RadioButton catAll;
        string cat = "Tous";
        bool needExplorer, needLogoff, needReboot;

        public OptimizePage()
        {
            View = (FrameworkElement)Ui.Load("PageOptimize.xaml");
            list = F<ItemsControl>("List"); search = F<TextBox>("Search"); cats = F<Panel>("Cats"); stateFilter = F<ComboBox>("StateFilter");
            pendingBar = F<Border>("PendingBar"); pendingText = F<TextBlock>("PendingText"); btnExplorer = F<Button>("BtnRestartExplorer");
            countText = F<TextBlock>("CountText"); emptyText = F<TextBlock>("EmptyText"); emptyBox = F<FrameworkElement>("EmptyBox");

            F<Button>("ProfOld").Click += delegate { Shell.I.ShowProfile(Prof.OldPc); };
            F<Button>("ProfFresh").Click += delegate { Shell.I.ShowProfile(Prof.Fresh); };
            F<Button>("ProfGame").Click += delegate { Shell.I.ShowProfile(Prof.Gaming); };
            F<Button>("ProfLaptop").Click += delegate { Shell.I.ShowProfile(Prof.Laptop); };
            F<Button>("ProfPrivacy").Click += delegate { Shell.I.ShowProfile(Prof.Privacy); };

            var style = (Style)Application.Current.Resources["Pill"];
            foreach (var c in new[] { "Tous" }.Concat(TweakCatalog.Categories))
            {
                var label = c;
                var r = new RadioButton { Content = label, Style = style, GroupName = "TweakCats", IsChecked = label == "Tous" };
                if (label == "Tous") catAll = r;
                r.Checked += delegate { cat = label; Refresh(); };
                cats.Children.Add(r);
            }
            stateFilter.ItemsSource = new[] { "Tous les états", "Appliqués", "Non appliqués" };
            stateFilter.SelectedIndex = 0;
            stateFilter.SelectionChanged += delegate { Refresh(); };
            Ui.Debounce(search, 140, Refresh);
            F<Button>("BtnResetFilter").Click += delegate { ResetFilters(); };
            btnExplorer.Click += async delegate
            {
                btnExplorer.IsEnabled = false;
                await Task.Factory.StartNew(TweakEngine.RestartExplorer);
                btnExplorer.IsEnabled = true;
                needExplorer = false;
                UpdatePending();
                Shell.I.Toast("Explorateur redémarré.");
            };
            MarkRecommended();
        }

        void ResetFilters()
        {
            cat = "Tous";
            if (catAll != null) catAll.IsChecked = true;
            stateFilter.SelectedIndex = 0;
            search.Text = "";
            Refresh();
        }

        /// <summary>Appelé par la palette de commandes (Ctrl+K) pour afficher directement un réglage.</summary>
        public void FocusSearch(string query)
        {
            cat = "Tous";
            if (catAll != null) catAll.IsChecked = true;
            stateFilter.SelectedIndex = 0;
            search.Text = query ?? "";
            Refresh();
            search.Focus();
            search.SelectAll();
        }

        /// <summary>Signale, sur sa carte, le profil que l'accueil conseille pour ce PC.</summary>
        void MarkRecommended()
        {
            Task.Factory.StartNew(() => SysInfo.RecommendedProfile(SysInfo.Current)).ContinueWith(t =>
            {
                if (t.IsFaulted) return;
                var chips = new Dictionary<Prof, string> { { Prof.OldPc, "RecOld" }, { Prof.Fresh, "RecFresh" }, { Prof.Gaming, "RecGame" }, { Prof.Laptop, "RecLaptop" }, { Prof.Privacy, "RecPrivacy" } };
                string name;
                if (chips.TryGetValue(t.Result, out name)) F<FrameworkElement>(name).Visibility = Visibility.Visible;
            }, TaskScheduler.FromCurrentSynchronizationContext());
        }

        public override void OnShow()
        {
            Task.Factory.StartNew(() => { foreach (var t in TweakCatalog.All) if (t.IsSupported) t.RefreshState(); })
                .ContinueWith(_ => Refresh(), TaskScheduler.FromCurrentSynchronizationContext());
        }
        public override void OnRefresh() { OnShow(); }
        public override bool OnFind() { search.Focus(); search.SelectAll(); return true; }

        void Refresh()
        {
            var q = (search.Text ?? "").Trim();
            var state = stateFilter.SelectedIndex;
            var shown = TweakCatalog.All.Where(t => t.IsSupported
                && (cat == "Tous" || t.Cat == cat)
                && (state <= 0 || (state == 1) == t.IsApplied)
                && TweakCatalog.Matches(t, q)).ToList();
            list.ItemsSource = shown;
            emptyBox.Visibility = shown.Count == 0 ? Visibility.Visible : Visibility.Collapsed;
            emptyText.Text = q.Length > 0 ? "Aucun réglage ne correspond à « " + q + " »." : "Aucun réglage dans cette sélection.";
            UpdateCount(shown.Count);
        }

        int shownCount = -1;
        /// <summary>Compteur sous la liste, recalculé sans reconstruire les lignes.</summary>
        public void UpdateCount(int shown = -1)
        {
            if (shown >= 0) shownCount = shown;
            var applied = TweakCatalog.All.Count(t => t.IsSupported && t.IsApplied);
            var total = TweakCatalog.All.Count(t => t.IsSupported);
            countText.Text = (shownCount >= 0 ? Fmt.N(shownCount, "réglage", "affiché", "affichés") + "  ·  " : "") + applied + " sur " + total + " appliqué" + (applied > 1 ? "s" : "");
        }

        public void NotePending(Effect e)
        {
            if (e == Effect.Explorer) needExplorer = true;
            if (e == Effect.Logoff) needLogoff = true;
            if (e == Effect.Reboot) needReboot = true;
            UpdatePending();
        }

        void UpdatePending()
        {
            var any = needExplorer || needLogoff || needReboot;
            pendingBar.Visibility = any ? Visibility.Visible : Visibility.Collapsed;
            btnExplorer.Visibility = needExplorer ? Visibility.Visible : Visibility.Collapsed;
            pendingText.Text = needReboot ? "Certains réglages prendront effet au prochain redémarrage du PC."
                : needLogoff ? "Certains réglages prendront effet à votre prochaine connexion."
                : "Redémarrez l'Explorateur pour voir ces changements.";
        }
    }

    // ─────────────────────────── Nettoyer ───────────────────────────
    public sealed class AutoCleanCatRow : Bindable
    {
        public string Id;
        public string Title { get; set; }
        public string Desc { get; set; }
        bool sel;
        public bool Selected { get { return sel; } set { Set(ref sel, value); } }
    }

    public sealed class CleanPage : Page
    {
        readonly List<CleanCat> catsAll = Cleaner.BuildCatalog();
        readonly List<AutoCleanCatRow> autoCats = new List<AutoCleanCatRow>();
        readonly TextBlock total, sub, analyzePath, topFilesLabel, autoStateText, autoSummary, dupSummary, dupFolderText, dupEmpty;
        readonly Border autoStateBadge;
        readonly Button btnScan, btnClean, btnAnalyze, btnUp, btnTopFiles, btnAutoSave, btnAutoDisable, btnDupScan;
        readonly ItemsControl analyzeList, dupList;
        readonly ComboBox driveCombo, autoFreq, autoDow, autoDom, autoHour, dupMinSize;
        readonly CheckBox autoMissed, autoBattery;
        readonly FrameworkElement panelClean, panelAnalyze, panelAuto, panelDup, autoWhenGrid, autoDowBox, autoDomBox, autoHourBox;
        readonly ProgressBar analyzeBar, dupBar;
        bool scanned, scanning, showingTop;
        DirNode scanRoot, node;
        CancellationTokenSource analyzeCts, dupCts;
        HistoryEntry lastCleanup;
        string dupFolder;

        public ICommand Open { get; private set; }
        public ICommand Reveal { get; private set; }
        public ICommand RevealDup { get; private set; }

        public CleanPage()
        {
            View = (FrameworkElement)Ui.Load("PageClean.xaml");
            total = F<TextBlock>("CleanTotal"); sub = F<TextBlock>("CleanSub");
            btnScan = F<Button>("BtnScan"); btnClean = F<Button>("BtnClean");
            var cv = new ListCollectionView(catsAll);
            cv.GroupDescriptions.Add(new PropertyGroupDescription("Group"));
            F<ItemsControl>("CleanList").ItemsSource = cv;
            foreach (var c in catsAll) c.PropertyChanged += OnCatChanged;
            btnScan.Click += delegate { Scan(); };
            btnClean.Click += delegate { Clean(); };
            // Sélection rapide : les choix définitifs (corbeille, Windows.old) ne se cochent jamais d'un bloc.
            F<Button>("BtnSelectAll").Click += delegate { foreach (var c in catsAll) if (c.Available && !c.Permanent) c.Selected = true; };
            F<Button>("BtnSelectNone").Click += delegate { foreach (var c in catsAll) c.Selected = false; };
            lastCleanup = Cleaner.LastCleanup();

            panelClean = F<FrameworkElement>("PanelClean"); panelAnalyze = F<FrameworkElement>("PanelAnalyze");
            panelAuto = F<FrameworkElement>("PanelAuto"); panelDup = F<FrameworkElement>("PanelDup");
            F<RadioButton>("TabClean").Checked += delegate { ShowTab(0); };
            F<RadioButton>("TabAnalyze").Checked += delegate { ShowTab(1); };
            F<RadioButton>("TabAuto").Checked += delegate { ShowTab(2); };
            F<RadioButton>("TabDup").Checked += delegate { ShowTab(3); };

            analyzeList = F<ItemsControl>("AnalyzeList"); driveCombo = F<ComboBox>("DriveCombo"); analyzePath = F<TextBlock>("AnalyzePath");
            btnAnalyze = F<Button>("BtnAnalyze"); btnUp = F<Button>("BtnUp"); btnTopFiles = F<Button>("BtnTopFiles"); topFilesLabel = F<TextBlock>("TopFilesLabel");
            analyzeBar = F<ProgressBar>("AnalyzeBar");
            Open = new RelayCommand(o => OpenNode(o as DirNode));
            Reveal = new RelayCommand(o => RevealNode(o as DirNode));
            RevealDup = new RelayCommand(o => RevealDupRow(o as DuplicateRow));
            analyzeList.DataContext = this;
            driveCombo.ItemsSource = DriveInfo.GetDrives().Where(d => d.DriveType == DriveType.Fixed && d.IsReady).Select(d => d.Name).ToList();
            driveCombo.SelectedIndex = 0;
            btnAnalyze.Click += delegate { Analyze(); };
            btnUp.Click += delegate { if (showingTop && node != null) ShowNode(node); else if (node != null && node.Parent != null) ShowNode(node.Parent); };
            btnTopFiles.Click += delegate { ToggleTopFiles(); };

            // Onglet 3 : Automatisation du nettoyage
            autoStateBadge = F<Border>("AutoStateBadge"); autoStateText = F<TextBlock>("AutoStateText"); autoSummary = F<TextBlock>("AutoSummary");
            autoFreq = F<ComboBox>("AutoFreq"); autoDow = F<ComboBox>("AutoDow"); autoDom = F<ComboBox>("AutoDom"); autoHour = F<ComboBox>("AutoHour");
            autoWhenGrid = F<FrameworkElement>("AutoWhenGrid"); autoDowBox = F<FrameworkElement>("AutoDowBox"); autoDomBox = F<FrameworkElement>("AutoDomBox"); autoHourBox = F<FrameworkElement>("AutoHourBox");
            autoMissed = F<CheckBox>("AutoMissed"); autoBattery = F<CheckBox>("AutoBattery");
            btnAutoSave = F<Button>("BtnAutoSave"); btnAutoDisable = F<Button>("BtnAutoDisable");
            for (int h = 0; h < 24; h++) autoHour.Items.Add(new ComboBoxItem { Content = h.ToString("00") + " h 00", Tag = h.ToString() });
            foreach (var c in catsAll.Where(x => MaintenanceSchedule.AllowedAutoCategories.Contains(x.Id)))
                autoCats.Add(new AutoCleanCatRow { Id = c.Id, Title = c.Title, Desc = c.Desc });
            F<ItemsControl>("AutoCatList").ItemsSource = autoCats;
            autoFreq.SelectionChanged += delegate { UpdateAutoFields(); };
            F<Button>("BtnAutoCatAll").Click += delegate { foreach (var r in autoCats) r.Selected = true; };
            F<Button>("BtnAutoCatDef").Click += delegate { foreach (var r in autoCats) r.Selected = MaintenanceSchedule.SafeDefaultCategories.Contains(r.Id); };
            btnAutoSave.Click += delegate { SaveAutoSchedule(); };
            btnAutoDisable.Click += delegate { DisableAutoSchedule(); };
            F<Button>("BtnAutoRunNow").Click += delegate { RunAutoNow(); };
            LoadAutoScheduleUi();

            // Onglet 4 : Détecteur de fichiers en double
            dupMinSize = F<ComboBox>("DupMinSize"); btnDupScan = F<Button>("BtnDupScan");
            dupSummary = F<TextBlock>("DupSummary"); dupFolderText = F<TextBlock>("DupFolderText"); dupEmpty = F<TextBlock>("DupEmpty");
            dupBar = F<ProgressBar>("DupBar"); dupList = F<ItemsControl>("DupList");
            dupList.DataContext = this;
            dupFolder = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.UserProfile), "Downloads");
            if (!Directory.Exists(dupFolder)) dupFolder = Environment.GetFolderPath(Environment.SpecialFolder.MyDocuments);
            dupFolderText.Text = "Dossier ciblé : " + dupFolder + " (lecture seule, aucune suppression automatique).";
            F<Button>("BtnDupPick").Click += delegate
            {
                var p = Dialogs.PickFolder("Choisir un dossier à analyser pour les doublons");
                if (p != null) { dupFolder = p; dupFolderText.Text = "Dossier ciblé : " + dupFolder + " (lecture seule)."; }
            };
            btnDupScan.Click += delegate { ScanDuplicates(); };
        }

        public void ShowTab(int index)
        {
            var tabs = new[] { F<RadioButton>("TabClean"), F<RadioButton>("TabAnalyze"), F<RadioButton>("TabAuto"), F<RadioButton>("TabDup") };
            if (index >= 0 && index < tabs.Length && tabs[index].IsChecked != true) tabs[index].IsChecked = true;
            panelClean.Visibility = index == 0 ? Visibility.Visible : Visibility.Collapsed;
            panelAnalyze.Visibility = index == 1 ? Visibility.Visible : Visibility.Collapsed;
            panelAuto.Visibility = index == 2 ? Visibility.Visible : Visibility.Collapsed;
            panelDup.Visibility = index == 3 ? Visibility.Visible : Visibility.Collapsed;
            if (index == 2) RefreshAutoStatus();
        }

        public override void OnShow() { if (!scanned && !scanning) Scan(); RefreshAutoStatus(); }
        public override void OnRefresh() { if (!scanning) Scan(); RefreshAutoStatus(); }

        void LoadAutoScheduleUi()
        {
            var s = MaintenanceSchedule.Load();
            SelectTag(autoFreq, s.Frequency);
            SelectTag(autoDow, s.DayOfWeek.ToString());
            SelectTag(autoDom, s.DayOfMonth.ToString());
            SelectTag(autoHour, s.Hour.ToString());
            autoMissed.IsChecked = s.StartWhenAvailable;
            autoBattery.IsChecked = s.SkipOnBattery;
            var chosen = s.SafeCategories();
            foreach (var r in autoCats) r.Selected = chosen.Contains(r.Id);
            UpdateAutoFields();
            RefreshAutoStatus();
        }

        static void SelectTag(ComboBox box, string tag)
        {
            for (int i = 0; i < box.Items.Count; i++)
            {
                var it = box.Items[i] as ComboBoxItem;
                if (it != null && string.Equals(it.Tag as string, tag, StringComparison.OrdinalIgnoreCase)) { box.SelectedIndex = i; return; }
            }
            if (box.Items.Count > 0) box.SelectedIndex = 0;
        }

        static string SelectedTag(ComboBox box, string fallback)
        {
            var it = box.SelectedItem as ComboBoxItem;
            return it != null && it.Tag is string ? (string)it.Tag : fallback;
        }

        void UpdateAutoFields()
        {
            var f = SelectedTag(autoFreq, "weekly");
            autoWhenGrid.Visibility = f == "logon" ? Visibility.Collapsed : Visibility.Visible;
            autoDowBox.Visibility = f == "weekly" || f == "biweekly" ? Visibility.Visible : Visibility.Collapsed;
            autoDomBox.Visibility = f == "monthly" ? Visibility.Visible : Visibility.Collapsed;
            autoHourBox.Visibility = f == "logon" ? Visibility.Collapsed : Visibility.Visible;
        }

        MaintenanceSchedule ReadAutoScheduleFromUi()
        {
            int dow = 0; int.TryParse(SelectedTag(autoDow, "0"), out dow);
            int dom = 1; int.TryParse(SelectedTag(autoDom, "1"), out dom);
            int hr = 12; int.TryParse(SelectedTag(autoHour, "12"), out hr);
            return new MaintenanceSchedule
            {
                Frequency = SelectedTag(autoFreq, "weekly"),
                DayOfWeek = dow,
                DayOfMonth = dom,
                Hour = hr,
                Minute = 0,
                StartWhenAvailable = autoMissed.IsChecked == true,
                SkipOnBattery = autoBattery.IsChecked == true,
                Categories = autoCats.Where(r => r.Selected).Select(r => r.Id).ToList()
            };
        }

        void RefreshAutoStatus()
        {
            var active = Tools.WeeklyInstalled();
            var sched = MaintenanceSchedule.Load();
            autoStateText.Text = active ? "Actif" : "Inactif";
            autoStateBadge.Background = (System.Windows.Media.Brush)Application.Current.Resources[active ? "OkSoft" : "HoverLayer"];
            autoStateText.Foreground = (System.Windows.Media.Brush)Application.Current.Resources[active ? "Ok" : "TextMuted"];
            btnAutoDisable.IsEnabled = active && Os.IsAdmin;
            btnAutoSave.IsEnabled = Os.IsAdmin;
            var lastAuto = Store.History().LastOrDefault(h => h.Id == "maintenance");
            var lastTxt = lastAuto != null ? "  ·  Dernier passage : " + Fmt.When(lastAuto.When) + " (" + lastAuto.Action + ")" : "";
            autoSummary.Text = active
                ? "Actif : " + sched.SummaryText() + "." + lastTxt
                : (Os.IsAdmin ? "Désactivé. Choisissez votre rythme et vos catégories puis cliquez sur « Enregistrer et activer »." : "Activer la tâche planifiée demande le mode administrateur.");
        }

        async void SaveAutoSchedule()
        {
            if (!Os.IsAdmin) { Shell.I.Toast("Activer le nettoyage automatique demande le mode administrateur.", "warn"); return; }
            var s = ReadAutoScheduleFromUi();
            if (s.Categories.Count == 0) { Shell.I.Toast("Cochez au moins une catégorie à nettoyer.", "warn"); return; }
            var ok = await Shell.I.RunJob("Programmation du nettoyage automatique", false, job =>
            {
                Tools.ApplyMaintenance(s, job);
                job.Summary = "Nettoyage automatique activé : " + s.SummaryText() + ".";
            });
            if (ok) RefreshAutoStatus();
        }

        async void DisableAutoSchedule()
        {
            if (!Os.IsAdmin) { Shell.I.Toast("Modifier la tâche planifiée demande le mode administrateur.", "warn"); return; }
            var ok = await Shell.I.RunJob("Désactivation du nettoyage automatique", false, job => Tools.RemoveMaintenance(job));
            if (ok) RefreshAutoStatus();
        }

        async void RunAutoNow()
        {
            var s = ReadAutoScheduleFromUi();
            if (s.Categories.Count == 0) { Shell.I.Toast("Cochez au moins une catégorie à nettoyer.", "warn"); return; }
            s.Save();
            await Shell.I.RunJob("Test du nettoyage automatique", true, job =>
            {
                var freed = Cleaner.Maintenance(job);
                Store.AddHistory("maintenance", "Entretien automatique", Fmt.Size(freed) + " libérés");
                job.Summary = Fmt.Size(freed) + " libérés (" + Fmt.N(s.SafeCategories().Count, "catégorie") + ").";
            }, delegate { RefreshAutoStatus(); Scan(); });
        }

        void ScanDuplicates()
        {
            if (dupCts != null) { dupCts.Cancel(); return; }
            if (string.IsNullOrEmpty(dupFolder) || !Directory.Exists(dupFolder)) { Shell.I.Toast("Choisissez d'abord un dossier valide.", "warn"); return; }
            long minBytes = 1048576;
            long.TryParse(SelectedTag(dupMinSize, "1048576"), out minBytes);
            dupCts = new CancellationTokenSource();
            var ct = dupCts.Token;
            btnDupScan.Content = "Arrêter";
            dupBar.Visibility = Visibility.Visible;
            dupEmpty.Visibility = Visibility.Collapsed;
            dupList.ItemsSource = null;
            DateTime last = DateTime.MinValue;
            var folder = dupFolder;
            Task.Factory.StartNew(() => DuplicateFinder.Scan(folder, minBytes, ct, msg =>
            {
                if ((DateTime.UtcNow - last).TotalMilliseconds < 150) return;
                last = DateTime.UtcNow;
                dupFolderText.Dispatcher.BeginInvoke(new Action(() => dupFolderText.Text = msg));
            }), ct, TaskCreationOptions.LongRunning, TaskScheduler.Default).ContinueWith(t =>
            {
                dupCts = null;
                btnDupScan.Content = "Chercher les doublons";
                dupBar.Visibility = Visibility.Collapsed;
                if (t.IsCanceled || t.IsFaulted) { dupFolderText.Text = t.IsFaulted ? t.Exception.GetBaseException().Message : "Recherche arrêtée."; return; }
                var r = t.Result;
                dupSummary.Text = r.GroupCount == 0 ? "Aucun doublon détecté" : Fmt.N(r.GroupCount, "groupe de doublons", "groupes de doublons") + " — " + Fmt.Size(r.WastedBytes) + " en double";
                dupFolderText.Text = Fmt.N(r.FilesScanned, "fichier analysé", "fichiers analysés") + " dans " + folder + ". Cliquez sur l'icône à droite pour ouvrir un fichier dans l'Explorateur.";
                var cv = new ListCollectionView(r.Rows);
                cv.GroupDescriptions.Add(new PropertyGroupDescription("GroupLabel"));
                dupList.ItemsSource = cv;
                dupEmpty.Visibility = r.Rows.Count == 0 ? Visibility.Visible : Visibility.Collapsed;
            }, TaskScheduler.FromCurrentSynchronizationContext());
        }

        void RevealDupRow(DuplicateRow row)
        {
            if (row == null || string.IsNullOrEmpty(row.FullPath)) return;
            try
            {
                if (File.Exists(row.FullPath)) Process.Start("explorer.exe", "/select,\"" + row.FullPath + "\"");
                else if (Directory.Exists(row.Folder)) Process.Start("explorer.exe", "\"" + row.Folder + "\"");
            }
            catch { }
        }

        // L'analyse tourne en arrière-plan : la mise à jour de l'écran doit revenir sur le thread de l'interface.
        void OnCatChanged(object s, PropertyChangedEventArgs e) { if (e.PropertyName == "Selected" || e.PropertyName == "Size") View.Dispatcher.BeginInvoke(new Action(UpdateTotal)); }

        void UpdateTotal()
        {
            var sel = catsAll.Where(c => c.Selected).ToList();
            var bytes = sel.Where(c => c.Size > 0).Sum(c => c.Size);
            total.Text = scanned || scanning ? Fmt.Size(bytes) + " récupérables" : "—";
            var last = lastCleanup != null ? "  ·  Dernier nettoyage : " + Fmt.When(lastCleanup.When) + " (" + lastCleanup.Action + ")" : "";
            sub.Text = scanning ? "Analyse en cours…" : Fmt.N(sel.Count, "catégorie", "sélectionnée", "sélectionnées") + "." + last;
            btnClean.IsEnabled = scanned && !scanning && sel.Count > 0;
        }

        void Scan()
        {
            scanning = true;
            btnScan.IsEnabled = false;
            foreach (var c in catsAll) { c.Status = ""; c.Size = -1; }
            UpdateTotal();
            Task.Factory.StartNew(() =>
            {
                // Sur SSD : jusqu'à 4 analyses en parallèle pour un résultat quasi-instantané ; sur HDD : 1 à la fois.
                var dop = SysInfo.Current.SystemDiskIsHdd ? 1 : Math.Min(4, Math.Max(1, Environment.ProcessorCount));
                Parallel.ForEach(catsAll, new ParallelOptions { MaxDegreeOfParallelism = dop }, c =>
                {
                    if (!c.SizeUnknown) c.Status = "Analyse…";
                    long n = 0;
                    try { n = c.Scanner(CancellationToken.None); } catch (Exception e) { Logger.Error("Analyse " + c.Id, e); }
                    c.Size = n;
                    c.Status = "";
                });
            }).ContinueWith(_ =>
            {
                scanning = false; scanned = true;
                btnScan.IsEnabled = true;
                lastCleanup = Cleaner.LastCleanup();
                UpdateTotal();
            }, TaskScheduler.FromCurrentSynchronizationContext());
        }

        async void Clean()
        {
            var sel = catsAll.Where(c => c.Selected && c.Available).ToList();
            if (sel.Count == 0) return;
            var perm = sel.Where(c => c.Permanent).ToList();
            if (perm.Count > 0)
            {
                var ok = await Shell.I.Confirm("Suppression définitive",
                    "Ces éléments ne pourront pas être récupérés : " + string.Join(", ", perm.Select(c => c.Title)) + ".", "Supprimer définitivement", true);
                if (!ok) return;
            }
            await Shell.I.RunJob("Nettoyage", true, job =>
            {
                long freed = 0;
                for (int i = 0; i < sel.Count; i++)
                {
                    job.Token.ThrowIfCancellationRequested();
                    var c = sel[i];
                    job.Status(c.Title);
                    job.Progress(100.0 * i / sel.Count);
                    try
                    {
                        var n = c.Cleaner(job);
                        freed += n;
                        job.Log("  " + Fmt.Size(n) + " libérés");
                        c.Status = Fmt.Size(n) + " libérés";
                    }
                    catch (OperationCanceledException) { throw; }
                    catch (Exception e) { job.Log("  " + e.Message); c.Status = "Partiel : " + e.Message; }
                }
                job.Progress(100);
                job.Summary = Fmt.Size(freed) + " libérés.";
                Store.AddHistory("clean", "Nettoyage", Fmt.Size(freed) + " libérés");
            }, delegate { Scan(); });
        }

        void Analyze()
        {
            if (analyzeCts != null) { analyzeCts.Cancel(); return; }
            var root = driveCombo.SelectedItem as string;
            if (root == null) return;
            analyzeCts = new CancellationTokenSource();
            var ct = analyzeCts.Token;
            btnAnalyze.Content = "Arrêter";
            btnTopFiles.IsEnabled = false;
            showingTop = false;
            topFilesLabel.Text = "Plus gros fichiers";
            analyzeBar.Visibility = Visibility.Visible;
            analyzeList.ItemsSource = null;
            DateTime last = DateTime.MinValue;
            Task.Factory.StartNew(() => DiskAnalyzer.Scan(root, ct, d =>
            {
                if ((DateTime.UtcNow - last).TotalMilliseconds < 150) return;
                last = DateTime.UtcNow;
                analyzePath.Dispatcher.BeginInvoke(new Action(() => analyzePath.Text = d));
            }), ct, TaskCreationOptions.LongRunning, TaskScheduler.Default).ContinueWith(t =>
            {
                analyzeCts = null;
                btnAnalyze.Content = "Analyser";
                analyzeBar.Visibility = Visibility.Collapsed;
                if (t.IsCanceled || t.IsFaulted) { analyzePath.Text = t.IsFaulted ? t.Exception.GetBaseException().Message : "Analyse arrêtée."; return; }
                scanRoot = t.Result;
                btnTopFiles.IsEnabled = true;
                ShowNode(scanRoot);
            }, TaskScheduler.FromCurrentSynchronizationContext());
        }

        void ShowNode(DirNode n)
        {
            showingTop = false;
            topFilesLabel.Text = "Plus gros fichiers";
            node = n;
            analyzeList.ItemsSource = n.Kids.Take(200).ToList();
            analyzePath.Text = n.FullPath + " — " + Fmt.Size(n.Size) + (Os.IsAdmin ? "" : " (dossiers protégés non comptés hors mode administrateur)");
            btnUp.IsEnabled = n.Parent != null;
        }

        void ToggleTopFiles()
        {
            if (scanRoot == null) return;
            if (showingTop) { ShowNode(node ?? scanRoot); return; }
            showingTop = true;
            topFilesLabel.Text = "Vue dossiers";
            var top = DiskAnalyzer.TopFiles(scanRoot, 100);
            analyzeList.ItemsSource = top;
            analyzePath.Text = top.Count == 0
                ? "Aucun fichier de plus de 50 Mo repéré sur " + scanRoot.FullPath + "."
                : Fmt.N(top.Count, "gros fichier") + " (> 50 Mo) sur " + scanRoot.FullPath + " — total " + Fmt.Size(top.Sum(f => f.Size));
            btnUp.IsEnabled = true;
        }

        void OpenNode(DirNode n)
        {
            if (n == null) return;
            if (n.IsFile) { RevealNode(n); return; }
            if (n.Kids.Count > 0) ShowNode(n);
        }

        void RevealNode(DirNode n)
        {
            if (n == null || string.IsNullOrEmpty(n.FullPath)) return;
            try
            {
                if (File.Exists(n.FullPath)) Process.Start("explorer.exe", "/select,\"" + n.FullPath + "\"");
                else if (Directory.Exists(n.FullPath)) Process.Start("explorer.exe", "\"" + n.FullPath + "\"");
            }
            catch { }
        }
    }

    // ─────────────────────────── Démarrage ───────────────────────────
    public sealed class StartupPage : Page
    {
        readonly ItemsControl list; readonly TextBlock sub, emptyText; readonly TextBox search; readonly Button btnUseless;
        List<StartupItem> items = new List<StartupItem>();

        public StartupPage()
        {
            View = (FrameworkElement)Ui.Load("PageStartup.xaml");
            list = F<ItemsControl>("List"); sub = F<TextBlock>("Sub"); emptyText = F<TextBlock>("EmptyText");
            search = F<TextBox>("Search"); btnUseless = F<Button>("BtnUseless");
            F<Button>("BtnRefresh").Click += delegate { Load(); };
            Ui.Debounce(search, 120, Filter);
            btnUseless.Click += delegate { CutUseless(); };
        }

        public override void OnShow() { Load(); }
        public override void OnRefresh() { Load(); }
        public override bool OnFind() { search.Focus(); search.SelectAll(); return true; }

        void Load()
        {
            Task.Factory.StartNew(() => StartupManager.List()).ContinueWith(t =>
            {
                if (t.IsFaulted) { Shell.I.Toast(t.Exception.GetBaseException().Message, "bad"); return; }
                items = t.Result;
                foreach (var i in items)
                {
                    var it = i;
                    it.RevealCmd = new RelayCommand(() => StartupManager.Reveal(it));
                    it.PropertyChanged += delegate { UpdateSub(); };
                }
                Filter();
            }, TaskScheduler.FromCurrentSynchronizationContext());
        }

        void Filter()
        {
            var q = search.Text;
            var shown = items.Where(i => i.Matches(q)).ToList();
            list.ItemsSource = shown;
            emptyText.Visibility = shown.Count == 0 ? Visibility.Visible : Visibility.Collapsed;
            emptyText.Text = items.Count == 0 ? "Aucun programme ne se lance avec Windows sur ce compte." : "Aucun programme ne correspond à « " + (q ?? "").Trim() + " ».";
            UpdateSub();
        }

        void UpdateSub()
        {
            var on = items.Count(i => i.IsOn);
            var useless = items.Count(i => i.IsOn && i.OftenUseless && i.CanToggle);
            sub.Text = on + " sur " + items.Count + " actifs. Même mécanisme que le Gestionnaire des tâches : rien n'est supprimé, tout se réactive d'un clic.";
            btnUseless.IsEnabled = useless > 0;
            btnUseless.Content = useless > 0 ? "Couper " + Fmt.N(useless, "programme superflu", "programmes superflus") : "Couper les superflus";
        }

        /// <summary>Coupe d'un coup tout ce qui porte l'étiquette « souvent superflu » : réactivable ligne par ligne.</summary>
        async void CutUseless()
        {
            var sel = items.Where(i => i.IsOn && i.OftenUseless && i.CanToggle).ToList();
            if (sel.Count == 0) return;
            var ok = await Shell.I.Confirm("Couper " + Fmt.N(sel.Count, "programme") + " au démarrage ?",
                string.Join(", ", sel.Select(i => i.Name)) + ".\n\nIls ne se lanceront plus avec Windows, mais restent installés et se réactivent d'un clic.", "Couper", false);
            if (!ok) return;
            foreach (var i in sel) i.IsOn = false;
            var done = sel.Count(i => !i.IsOn);
            UpdateSub();
            Shell.I.Toast(Fmt.N(done, "programme coupé", "programmes coupés") + " au démarrage.");
        }
    }

    // ─────────────────────────── Applications ───────────────────────────
    public sealed class AppsPage : Page
    {
        readonly ItemsControl removeList, installGroups, upgradeList, searchList;
        readonly TextBlock removeInfo, installInfo, installNote, upgradeInfo, upgradeNote, upgradeEmpty, searchInfo, searchEmpty;
        readonly Button btnRemove, btnInstall, btnInstallNone, btnUpgradeScan, btnUpgradeRun, btnWingetSearch;
        readonly TextBox installSearch, wingetSearchBox;
        readonly Grid panelRemove, panelInstall, panelUpgrade, panelSearch;
        readonly RadioButton tabRemove, tabInstall, tabUpgrade, tabSearch;
        List<BloatApp> bloat = new List<BloatApp>();
        List<UpgradeApp> upgrades = new List<UpgradeApp>();
        readonly List<SoftApp> soft = AppsCatalog.Software();
        bool loaded, wingetChecked, wingetOk, upgradeBusy, upgradeScanned, searchBusy;

        public AppsPage()
        {
            View = (FrameworkElement)Ui.Load("PageApps.xaml");
            removeList = F<ItemsControl>("RemoveList"); installGroups = F<ItemsControl>("InstallGroups");
            upgradeList = F<ItemsControl>("UpgradeList"); searchList = F<ItemsControl>("WingetSearchList");
            removeInfo = F<TextBlock>("RemoveInfo"); installInfo = F<TextBlock>("InstallInfo"); installNote = F<TextBlock>("InstallNote");
            upgradeInfo = F<TextBlock>("UpgradeInfo"); upgradeNote = F<TextBlock>("UpgradeNote"); upgradeEmpty = F<TextBlock>("UpgradeEmpty");
            searchInfo = F<TextBlock>("WingetSearchInfo"); searchEmpty = F<TextBlock>("WingetSearchEmpty");
            btnRemove = F<Button>("BtnRemove"); btnInstall = F<Button>("BtnInstall"); btnInstallNone = F<Button>("BtnInstallNone");
            btnUpgradeScan = F<Button>("BtnUpgradeScan"); btnUpgradeRun = F<Button>("BtnUpgradeRun"); btnWingetSearch = F<Button>("BtnWingetSearch");
            installSearch = F<TextBox>("InstallSearch"); wingetSearchBox = F<TextBox>("WingetSearchBox");
            panelRemove = F<Grid>("PanelRemove"); panelInstall = F<Grid>("PanelInstall");
            panelUpgrade = F<Grid>("PanelUpgrade"); panelSearch = F<Grid>("PanelSearch");
            tabRemove = F<RadioButton>("TabRemove"); tabInstall = F<RadioButton>("TabInstall");
            tabUpgrade = F<RadioButton>("TabUpgrade"); tabSearch = F<RadioButton>("TabSearch");

            tabRemove.Checked += delegate { ShowTab(0); };
            tabInstall.Checked += delegate { ShowTab(1); };
            tabUpgrade.Checked += delegate { ShowTab(2); };
            tabSearch.Checked += delegate { ShowTab(3); };
            FilterInstall();
            Ui.Debounce(installSearch, 120, FilterInstall);
            foreach (var s in soft) s.PropertyChanged += delegate { UpdateInstall(); };
            btnRemove.Click += delegate { Remove(); };
            btnInstall.Click += delegate { Install(); };
            btnInstallNone.Click += delegate { foreach (var s in soft) s.Selected = false; };
            F<Button>("BtnPackEss").Click += delegate { SelectQuickPack("essentials"); };
            F<Button>("BtnPackProd").Click += delegate { SelectQuickPack("productivity"); };
            F<Button>("BtnPackPerso").Click += delegate { SelectQuickPack("personalize"); };
            F<Button>("BtnPackDev").Click += delegate { SelectQuickPack("dev"); };

            F<Button>("BtnUpgradeAll").Click += delegate { foreach (var u in upgrades) u.Selected = true; };
            F<Button>("BtnUpgradeNone").Click += delegate { foreach (var u in upgrades) u.Selected = false; };
            btnUpgradeScan.Click += delegate { ScanUpgrades(); };
            btnUpgradeRun.Click += delegate { RunUpgrades(); };

            btnWingetSearch.Click += delegate { SearchWingetLive(); };
            wingetSearchBox.KeyDown += delegate(object s, KeyEventArgs e)
            {
                if (e.Key == Key.Enter) { SearchWingetLive(); e.Handled = true; }
            };
            F<Button>("BtnLaunchUniGet").Click += delegate { LaunchUniGetUi(); };
        }

        public void SelectQuickPack(string pack)
        {
            ShowTab(1);
            installSearch.Text = "";
            var ids = new HashSet<string>(AppsCatalog.QuickPackIds(pack), StringComparer.OrdinalIgnoreCase);
            foreach (var s in soft) s.Selected = ids.Contains(s.Id);
            UpdateInstall();
            Shell.I.Toast(Fmt.N(ids.Count, "logiciel présélectionné") + " dans le pack.");
        }

        public void ShowTab(int idx)
        {
            panelRemove.Visibility = idx == 0 ? Visibility.Visible : Visibility.Collapsed;
            panelInstall.Visibility = idx == 1 ? Visibility.Visible : Visibility.Collapsed;
            panelUpgrade.Visibility = idx == 2 ? Visibility.Visible : Visibility.Collapsed;
            panelSearch.Visibility = idx == 3 ? Visibility.Visible : Visibility.Collapsed;
            if (idx == 0 && tabRemove.IsChecked != true) tabRemove.IsChecked = true;
            else if (idx == 1 && tabInstall.IsChecked != true) tabInstall.IsChecked = true;
            else if (idx == 2 && tabUpgrade.IsChecked != true) tabUpgrade.IsChecked = true;
            else if (idx == 3 && tabSearch.IsChecked != true) tabSearch.IsChecked = true;
            if (idx == 1 || idx == 2 || idx == 3) CheckWinget(idx == 2);
        }

        public override void OnShow() { if (!loaded) LoadBloat(); }
        public override void OnRefresh()
        {
            if (panelUpgrade.IsVisible) ScanUpgrades();
            else if (panelSearch.IsVisible) SearchWingetLive();
            else LoadBloat();
        }
        public override bool OnFind()
        {
            if (panelInstall.IsVisible) { installSearch.Focus(); installSearch.SelectAll(); return true; }
            if (panelSearch.IsVisible) { wingetSearchBox.Focus(); wingetSearchBox.SelectAll(); return true; }
            return false;
        }

        void FilterInstall()
        {
            var q = (installSearch.Text ?? "").Trim();
            var cmp = StringComparison.CurrentCultureIgnoreCase;
            var shown = soft.Where(s => q.Length == 0 || s.Label.IndexOf(q, cmp) >= 0 || (s.Note ?? "").IndexOf(q, cmp) >= 0 || s.Group.IndexOf(q, cmp) >= 0 || s.Id.IndexOf(q, StringComparison.OrdinalIgnoreCase) >= 0);
            installGroups.ItemsSource = shown.GroupBy(s => s.Group).Select(g => new KeyValuePair<string, List<SoftApp>>(g.Key, g.ToList())).ToList();
        }

        void LoadBloat()
        {
            loaded = true;
            removeInfo.Text = "Recherche des applications installées…";
            Task.Factory.StartNew(() => { string err; var l = AppsCatalog.ListInstalled(out err); return l; }).ContinueWith(t =>
            {
                if (t.IsFaulted) { removeInfo.Text = "Lecture impossible : " + t.Exception.GetBaseException().Message; return; }
                bloat = t.Result;
                removeList.ItemsSource = bloat;
                foreach (var a in bloat) a.PropertyChanged += delegate { UpdateRemove(); };
                UpdateRemove();
            }, TaskScheduler.FromCurrentSynchronizationContext());
        }

        void UpdateRemove()
        {
            var n = bloat.Count(a => a.Selected);
            removeInfo.Text = bloat.Count == 0 ? "Aucune application superflue connue sur ce PC." : n + " sélectionnée" + (n > 1 ? "s" : "") + " sur " + bloat.Count + " repérées.";
            btnRemove.IsEnabled = n > 0;
        }

        async void Remove()
        {
            var sel = bloat.Where(a => a.Selected).ToList();
            var ok = await Shell.I.Confirm("Retirer " + sel.Count + " application" + (sel.Count > 1 ? "s" : "") + " ?",
                string.Join(", ", sel.Select(a => a.Label)) + ".\n\nVous pourrez les réinstaller depuis le Microsoft Store.", "Retirer", false);
            if (!ok) return;
            await Shell.I.RunJob("Retrait des applications", true, job =>
            {
                for (int i = 0; i < sel.Count; i++)
                {
                    job.Token.ThrowIfCancellationRequested();
                    job.Status(sel[i].Label);
                    job.Progress(100.0 * i / sel.Count);
                    AppsCatalog.Remove(sel[i], true, job);
                }
                job.Progress(100);
                job.Summary = sel.Count + " application" + (sel.Count > 1 ? "s" : "") + " traitée" + (sel.Count > 1 ? "s" : "") + ".";
            }, delegate { LoadBloat(); });
        }

        void CheckWinget(bool autoScanUpgrades)
        {
            if (wingetChecked)
            {
                if (autoScanUpgrades && wingetOk && !upgradeScanned && !upgradeBusy) ScanUpgrades();
                return;
            }
            wingetChecked = true;
            Task.Factory.StartNew(() => AppsCatalog.WingetAvailable()).ContinueWith(t =>
            {
                wingetOk = !t.IsFaulted && t.Result;
                if (!wingetOk)
                {
                    installInfo.Text = "winget n'est pas disponible sur ce PC";
                    installNote.Text = "Installez ou mettez à jour « Programme d'installation d'application » depuis le Microsoft Store, puis relancez OptiTech.";
                    upgradeInfo.Text = "winget n'est pas disponible sur ce PC";
                    upgradeNote.Text = installNote.Text;
                    searchInfo.Text = "winget n'est pas disponible sur ce PC : vous pouvez utiliser UniGetUI complet à droite.";
                }
                else if (autoScanUpgrades && !upgradeScanned && !upgradeBusy) ScanUpgrades();
                UpdateInstall();
                UpdateUpgrades();
            }, TaskScheduler.FromCurrentSynchronizationContext());
        }

        void UpdateInstall()
        {
            var n = soft.Count(s => s.Selected);
            if (wingetOk || !wingetChecked) installInfo.Text = n == 0 ? "Choisissez vos logiciels" : n + " logiciel" + (n > 1 ? "s" : "") + " à installer";
            btnInstall.IsEnabled = n > 0 && wingetOk;
            btnInstallNone.Visibility = n > 0 ? Visibility.Visible : Visibility.Collapsed;
        }

        async void Install()
        {
            var sel = soft.Where(s => s.Selected).ToList();
            await Shell.I.RunJob("Installation de " + sel.Count + " logiciel" + (sel.Count > 1 ? "s" : ""), true, job =>
            {
                var failed = new List<string>();
                for (int i = 0; i < sel.Count; i++)
                {
                    job.Token.ThrowIfCancellationRequested();
                    job.Progress(100.0 * i / sel.Count);
                    var code = AppsCatalog.Install(sel[i], job);
                    if (code != 0 && code != -1978335189) failed.Add(sel[i].Label); // déjà installé et à jour : pas une erreur
                    else Store.AddHistory("soft:" + sel[i].Id, "Logiciel : " + sel[i].Label, "Installé");
                }
                job.Progress(100);
                job.Summary = failed.Count == 0 ? "Tout est installé." : "Échec pour : " + string.Join(", ", failed) + ".";
            });
        }

        void ScanUpgrades()
        {
            if (upgradeBusy) return;
            if (wingetChecked && !wingetOk) { Shell.I.Toast("winget n'est pas disponible sur ce PC.", "warn"); return; }
            upgradeBusy = true;
            upgradeScanned = true;
            btnUpgradeScan.IsEnabled = false;
            btnUpgradeRun.IsEnabled = false;
            upgradeInfo.Text = "Recherche des mises à jour disponibles…";
            upgradeEmpty.Visibility = Visibility.Collapsed;
            Task.Factory.StartNew(() => AppsCatalog.ListUpgrades(CancellationToken.None)).ContinueWith(t =>
            {
                upgradeBusy = false;
                btnUpgradeScan.IsEnabled = true;
                if (t.IsFaulted)
                {
                    upgradeInfo.Text = "Recherche impossible : " + t.Exception.GetBaseException().Message;
                    return;
                }
                upgrades = t.Result;
                foreach (var u in upgrades) u.PropertyChanged += delegate { UpdateUpgrades(); };
                upgradeList.ItemsSource = upgrades;
                UpdateUpgrades();
            }, TaskScheduler.FromCurrentSynchronizationContext());
        }

        void UpdateUpgrades()
        {
            if (upgradeBusy || (wingetChecked && !wingetOk)) return;
            var n = upgrades.Count(u => u.Selected);
            upgradeEmpty.Visibility = upgradeScanned && upgrades.Count == 0 ? Visibility.Visible : Visibility.Collapsed;
            upgradeEmpty.Text = "Tous vos logiciels suivis par winget sont à jour.";
            upgradeInfo.Text = !upgradeScanned ? "Cliquez sur Rechercher pour vérifier vos logiciels"
                : upgrades.Count == 0 ? "Aucune mise à jour disponible"
                : n + " sur " + Fmt.N(upgrades.Count, "mise à jour", "mises à jour") + " sélectionnée" + (n > 1 ? "s" : "");
            btnUpgradeRun.IsEnabled = n > 0 && wingetOk;
        }

        async void RunUpgrades()
        {
            var sel = upgrades.Where(u => u.Selected).ToList();
            if (sel.Count == 0) return;
            await Shell.I.RunJob("Mise à jour de " + Fmt.N(sel.Count, "logiciel"), true, job =>
            {
                var failed = new List<string>();
                for (int i = 0; i < sel.Count; i++)
                {
                    job.Token.ThrowIfCancellationRequested();
                    job.Progress(100.0 * i / sel.Count);
                    var code = AppsCatalog.Upgrade(sel[i], job);
                    if (code != 0 && code != -1978335189) failed.Add(sel[i].Name);
                    else Store.AddHistory("upgrade:" + sel[i].Id, "Mise à jour : " + sel[i].Name, sel[i].VersionSummary);
                }
                job.Progress(100);
                job.Summary = failed.Count == 0 ? "Logiciels mis à jour." : "Échec pour : " + string.Join(", ", failed) + ".";
            }, delegate { ScanUpgrades(); });
        }

        void SearchWingetLive()
        {
            var q = (wingetSearchBox.Text ?? "").Trim();
            if (q.Length < 2) { Shell.I.Toast("Saisissez au moins 2 caractères à rechercher.", "warn"); return; }
            if (wingetChecked && !wingetOk) { Shell.I.Toast("winget n'est pas disponible sur ce PC.", "warn"); return; }
            if (searchBusy) return;
            searchBusy = true;
            btnWingetSearch.IsEnabled = false;
            searchInfo.Text = "Recherche de « " + q + " » dans le catalogue officiel winget…";
            searchEmpty.Visibility = Visibility.Collapsed;
            Task.Factory.StartNew(() => AppsCatalog.SearchWinget(q, CancellationToken.None)).ContinueWith(t =>
            {
                searchBusy = false;
                btnWingetSearch.IsEnabled = true;
                if (t.IsFaulted)
                {
                    searchInfo.Text = "Recherche impossible : " + t.Exception.GetBaseException().Message;
                    return;
                }
                var hits = t.Result;
                foreach (var h in hits)
                {
                    var item = h;
                    item.InstallCmd = new RelayCommand(() => InstallWingetHit(item));
                }
                searchList.ItemsSource = hits;
                searchInfo.Text = hits.Count == 0 ? "Aucun paquet trouvé pour « " + q + " »." : Fmt.N(hits.Count, "résultat") + " dans winget pour « " + q + " ».";
                searchEmpty.Text = "Aucun paquet ne correspond à « " + q + " ».";
                searchEmpty.Visibility = hits.Count == 0 ? Visibility.Visible : Visibility.Collapsed;
            }, TaskScheduler.FromCurrentSynchronizationContext());
        }

        async void InstallWingetHit(WingetSearchHit hit)
        {
            await Shell.I.RunJob("Installation : " + hit.Name, true, job =>
            {
                var code = AppsCatalog.InstallById(hit.Id, hit.Name, job);
                job.Progress(100);
                if (code != 0 && code != -1978335189) throw new InvalidOperationException("winget a renvoyé le code " + code + ".");
                Store.AddHistory("soft:" + hit.Id, "Logiciel : " + hit.Name, "Installé via winget");
                job.Summary = hit.Name + " installé avec succès.";
            });
        }

        async void LaunchUniGetUi()
        {
            var existing = GitHubTools.FindPortableTool("unigetui", "UniGetUI.exe");
            if (existing != null)
            {
                try { Process.Start(new ProcessStartInfo(existing) { UseShellExecute = true, WorkingDirectory = Path.GetDirectoryName(existing) }); }
                catch (Exception e) { Shell.I.Toast(e.Message, "bad"); }
                return;
            }
            string exe = null;
            var ok = await Shell.I.RunJob("Installation portable : UniGetUI", true, job =>
            {
                exe = GitHubTools.EnsurePortableZip("Devolutions/UniGetUI", "unigetui", "UniGetUI.exe", "x64;!arm64", job);
                job.Summary = "UniGetUI portable prêt.";
            });
            if (ok && exe != null)
                try { Process.Start(new ProcessStartInfo(exe) { UseShellExecute = true, WorkingDirectory = Path.GetDirectoryName(exe) }); }
                catch (Exception e) { Shell.I.Toast(e.Message, "bad"); }
        }
    }

    // ─────────────────────────── USB et ISO ───────────────────────────
    public sealed class DownloadLink
    {
        public string Name { get; set; }
        public string Note { get; set; }
        public ICommand Open { get; set; }
    }

    public sealed class UsbPage : Page
    {
        readonly TextBox imagePath, txtLocal, isoSrc, isoOut, isoLabel, custSrc, custOut, custWork, hashFile, hashExpected;
        readonly TextBlock imageInfo, diskInfo, hashResult;
        readonly ComboBox diskCombo, custEdition;
        readonly CheckBox chkExternal, chkBypassHw, chkBypassAcct, chkLocal, chkNoBitlocker, chkPrivacy, chkCopyOpti, chkVerify, chkNoPrompt;
        readonly RadioButton modeMbr, modeGpt, modeRaw;
        readonly Border winOptions;
        readonly FrameworkElement[] panels;
        readonly RadioButton[] tabRadios;
        readonly MultibootPanel multi;
        readonly WinDownloadPanel download;
        IsoInfo image;
        bool loaded;

        public UsbPage()
        {
            View = (FrameworkElement)Ui.Load("PageUsb.xaml");
            imagePath = F<TextBox>("ImagePath"); txtLocal = F<TextBox>("TxtLocal"); isoSrc = F<TextBox>("IsoSrc"); isoOut = F<TextBox>("IsoOut"); isoLabel = F<TextBox>("IsoLabel");
            custSrc = F<TextBox>("CustSrc"); custOut = F<TextBox>("CustOut"); custWork = F<TextBox>("CustWork"); hashFile = F<TextBox>("HashFile"); hashExpected = F<TextBox>("HashExpected");
            imageInfo = F<TextBlock>("ImageInfo"); diskInfo = F<TextBlock>("DiskInfo"); hashResult = F<TextBlock>("HashResult");
            diskCombo = F<ComboBox>("DiskCombo"); custEdition = F<ComboBox>("CustEdition");
            chkExternal = F<CheckBox>("ChkExternal"); chkBypassHw = F<CheckBox>("ChkBypassHw"); chkBypassAcct = F<CheckBox>("ChkBypassAcct"); chkLocal = F<CheckBox>("ChkLocal");
            chkNoBitlocker = F<CheckBox>("ChkNoBitlocker"); chkPrivacy = F<CheckBox>("ChkPrivacy"); chkCopyOpti = F<CheckBox>("ChkCopyOpti"); chkVerify = F<CheckBox>("ChkVerify"); chkNoPrompt = F<CheckBox>("ChkNoPrompt");
            modeMbr = F<RadioButton>("ModeMbr"); modeGpt = F<RadioButton>("ModeGpt"); modeRaw = F<RadioButton>("ModeRaw");
            winOptions = F<Border>("WinOptions");

            panels = new FrameworkElement[] { F<FrameworkElement>("PanelFlash"), F<FrameworkElement>("PanelIso"), F<FrameworkElement>("PanelCustom"), F<FrameworkElement>("PanelMulti"), F<FrameworkElement>("PanelDownload"), F<FrameworkElement>("PanelHash"), F<FrameworkElement>("PanelHop") };
            var tabNames = new[] { "TabFlash", "TabIso", "TabCustom", "TabMulti", "TabDownload", "TabHash", "TabHop" };
            tabRadios = new RadioButton[tabNames.Length];
            for (int i = 0; i < tabNames.Length; i++)
            {
                var idx = i;
                tabRadios[i] = F<RadioButton>(tabNames[i]);
                tabRadios[i].Checked += delegate { ShowTab(idx); };
            }

            // Clé bootable
            F<Button>("BtnPickImage").Click += delegate
            {
                var p = Dialogs.PickOpen("Choisir une image", "Images disque (*.iso;*.img)|*.iso;*.img|Tous les fichiers (*.*)|*.*");
                if (p != null) SetImage(p);
            };
            F<Button>("BtnRefreshDisks").Click += delegate { LoadDisks(); };
            chkExternal.Checked += delegate { LoadDisks(); };
            chkExternal.Unchecked += delegate { LoadDisks(); };
            diskCombo.SelectionChanged += delegate { UpdateDiskInfo(); };
            modeRaw.Checked += delegate { winOptions.Visibility = Visibility.Collapsed; };
            modeMbr.Checked += delegate { winOptions.Visibility = Visibility.Visible; };
            modeGpt.Checked += delegate { winOptions.Visibility = Visibility.Visible; };
            chkLocal.Checked += delegate { txtLocal.IsEnabled = true; };
            chkLocal.Unchecked += delegate { txtLocal.IsEnabled = false; };
            F<Button>("BtnFlash").Click += delegate { Flash(); };
            txtLocal.Text = Environment.UserName;

            // Créer une ISO
            F<Button>("BtnIsoSrc").Click += delegate { var p = Dialogs.PickFolder("Dossier ou clé à transformer en ISO"); if (p != null) isoSrc.Text = p; };
            F<Button>("BtnIsoOut").Click += delegate { var p = Dialogs.PickSave("Enregistrer l'ISO", "Image ISO (*.iso)|*.iso", (isoLabel.Text.Length > 0 ? isoLabel.Text : "image") + ".iso"); if (p != null) isoOut.Text = p; };
            F<Button>("BtnMakeIso").Click += delegate { MakeIso(); };

            // ISO personnalisée
            custWork.Text = Path.GetTempPath();
            F<Button>("BtnCustSrc").Click += delegate { var p = Dialogs.PickOpen("ISO officielle de Windows", "Image ISO (*.iso)|*.iso"); if (p != null) { custSrc.Text = p; custEdition.ItemsSource = null; ReadEditions(); } };
            F<Button>("BtnCustRead").Click += delegate { ReadEditions(); };
            F<Button>("BtnCustOut").Click += delegate { var p = Dialogs.PickSave("Enregistrer l'ISO personnalisée", "Image ISO (*.iso)|*.iso", "Windows-OptiTech.iso"); if (p != null) custOut.Text = p; };
            F<Button>("BtnCustWork").Click += delegate { var p = Dialogs.PickFolder("Dossier de travail temporaire"); if (p != null) custWork.Text = p; };
            F<Button>("BtnCustGo").Click += delegate { Customize(); };

            // Téléchargements
            Func<string, string, string, DownloadLink> L = (n, note, url) => new DownloadLink { Name = n, Note = note, Open = new RelayCommand(() => { try { Process.Start(url); } catch (Exception e) { Shell.I.Toast(e.Message, "bad"); } }) };
            F<ItemsControl>("LinkList").ItemsSource = new List<DownloadLink>
            {
                L("Windows 11", "ISO officielle Microsoft", "https://www.microsoft.com/software-download/windows11"),
                L("Windows 10", "ISO officielle Microsoft", "https://www.microsoft.com/software-download/windows10ISO"),
                L("Ubuntu", "Distribution Linux la plus répandue", "https://ubuntu.com/download/desktop"),
                L("Linux Mint", "Idéale pour redonner vie à un vieux PC", "https://linuxmint.com/download.php"),
                L("Fedora Workstation", "Linux moderne", "https://fedoraproject.org/workstation/download"),
                L("Clonezilla Live", "Cloner et sauvegarder un disque entier", "https://clonezilla.org/downloads.php"),
                L("GParted Live", "Partitionner un disque depuis une clé", "https://gparted.org/download.php"),
                L("Memtest86+", "Tester la mémoire vive", "https://www.memtest.org/"),
            };

            // Vérifier
            F<Button>("BtnHashFile").Click += delegate { var p = Dialogs.PickOpen("Fichier à vérifier", "Tous les fichiers (*.*)|*.*"); if (p != null) hashFile.Text = p; };
            F<Button>("BtnHashGo").Click += delegate { HashNow(); };

            // Linux sans clé USB (Hop — Arjun-Ingole/hop)
            F<Button>("BtnHopDiskMgmt").Click += delegate
            {
                try { Process.Start(new ProcessStartInfo("diskmgmt.msc") { UseShellExecute = true }); }
                catch (Exception e) { Shell.I.Toast(e.Message, "bad"); }
            };
            F<Button>("BtnHopGitHub").Click += delegate
            {
                try { Process.Start("https://github.com/Arjun-Ingole/hop"); } catch { }
            };
            F<Button>("BtnHopLaunch").Click += delegate { LaunchHop(); };

            multi = new MultibootPanel(View);
            download = new WinDownloadPanel(View, iso =>
            {
                // L'ISO fraîchement créée est prête à être mise sur une clé.
                SetImage(iso);
                Shell.I.Toast("ISO prête : elle est déjà sélectionnée dans « Clé bootable ».");
            });
        }

        public override void OnShow()
        {
            if (!loaded) { loaded = true; LoadDisks(); multi.Refresh(); }
            RefreshHopPanel();
            F<Button>("BtnFlash").IsEnabled = Os.IsAdmin;
            F<Button>("BtnCustGo").IsEnabled = Os.IsAdmin;
            F<Button>("BtnCustRead").IsEnabled = Os.IsAdmin;
            if (!Os.IsAdmin) diskInfo.Text = "Écrire sur une clé demande le mode administrateur (bouton en bas à gauche).";
        }
        public override void OnRefresh() { LoadDisks(); multi.Refresh(); RefreshHopPanel(); }

        public void ShowTab(int idx)
        {
            for (int i = 0; i < panels.Length; i++) panels[i].Visibility = i == idx ? Visibility.Visible : Visibility.Collapsed;
            if (idx >= 0 && idx < tabRadios.Length && tabRadios[idx].IsChecked != true) tabRadios[idx].IsChecked = true;
            if (idx == 6) RefreshHopPanel();
        }

        void RefreshHopPanel()
        {
            var s = SysInfo.Current;
            long freeBytes = 0;
            try { freeBytes = SysInfo.SystemDrive.AvailableFreeSpace; } catch { }
            var checks = new List<Insight>
            {
                new Insight { Level = s.IsUefi ? "ok" : "bad", Title = s.IsUefi ? "Mode UEFI détecté" : "BIOS hérité (Legacy)", Detail = s.IsUefi ? "Compatible avec la partition d'amorçage UEFI créée par Hop." : "Hop nécessite un système démarré en UEFI." },
                new Insight { Level = s.SecureBoot ? "warn" : "ok", Title = s.SecureBoot ? "Secure Boot actif" : "Secure Boot inactif", Detail = s.SecureBoot ? "Certaines distributions Linux demandent de désactiver Secure Boot dans le BIOS/UEFI." : "Aucune restriction Secure Boot pour le démarrage Linux." },
                new Insight { Level = freeBytes >= (40L << 30) ? "ok" : "warn", Title = "Espace libre sur le disque système : " + Fmt.Size(freeBytes), Detail = freeBytes >= (40L << 30) ? "Suffisant pour réduire le volume et réserver 30 Go à Linux." : "Prévoyez au moins 30 à 40 Go libres avant de créer un dual-boot." },
                new Insight { Level = Os.IsAdmin ? "ok" : "warn", Title = Os.IsAdmin ? "Droits administrateur actifs" : "Mode administrateur requis", Detail = Os.IsAdmin ? "Prêt à lancer Hop avec accès aux partitions EFI." : "Passez OptiTech en administrateur pour créer la partition de démarrage." },
            };
            F<ItemsControl>("HopChecks").ItemsSource = checks;
            var existing = GitHubTools.FindPortableTool("hop", "hop.exe");
            F<TextBlock>("HopBtnText").Text = existing != null ? "Lancer Hop" : "Télécharger & lancer Hop";
            F<TextBlock>("HopStatus").Text = existing != null ? "Hop est déjà prêt sur ce PC (" + existing + ")." : "Hop sera téléchargé en HTTPS depuis github.com/Arjun-Ingole/hop (environ 10 Mo).";
        }

        async void LaunchHop()
        {
            var existing = GitHubTools.FindPortableTool("hop", "hop.exe");
            if (existing != null)
            {
                try { Process.Start(new ProcessStartInfo(existing) { UseShellExecute = true, Verb = "runas", WorkingDirectory = Path.GetDirectoryName(existing) }); }
                catch (Exception e) { Shell.I.Toast(e.Message, "bad"); }
                return;
            }
            string exe = null;
            var ok = await Shell.I.RunJob("Téléchargement de Hop (Arjun-Ingole/hop)", true, job =>
            {
                exe = GitHubTools.EnsurePortableExe("Arjun-Ingole/hop", "hop", "hop.exe", "hop", job);
                job.Summary = "Hop téléchargé et prêt à être lancé.";
            });
            RefreshHopPanel();
            if (ok && exe != null)
                try { Process.Start(new ProcessStartInfo(exe) { UseShellExecute = true, Verb = "runas", WorkingDirectory = Path.GetDirectoryName(exe) }); }
                catch (Exception e) { Shell.I.Toast(e.Message, "bad"); }
        }

        void LoadDisks()
        {
            var ext = chkExternal.IsChecked == true;
            diskInfo.Text = "Recherche des clés USB…";
            Task.Factory.StartNew(() => Disks.List(ext)).ContinueWith(t =>
            {
                if (t.IsFaulted) { diskInfo.Text = t.Exception.GetBaseException().Message; return; }
                diskCombo.ItemsSource = t.Result;
                diskCombo.SelectedIndex = t.Result.Count > 0 ? 0 : -1;
                UpdateDiskInfo();
            }, TaskScheduler.FromCurrentSynchronizationContext());
        }

        void UpdateDiskInfo()
        {
            var d = diskCombo.SelectedItem as UsbDisk;
            if (d == null) { diskInfo.Text = "Aucune clé USB détectée. Branchez-en une puis actualisez."; return; }
            var usable = d.Size > 32000L * 1000 * 1000 ? " En mode Windows, 32 Go seront utilisés : c'est la limite de formatage FAT32 de Windows." : "";
            diskInfo.Text = "Disque " + d.Index + ", bus " + d.Bus + "." + usable;
        }

        void SetImage(string path)
        {
            imagePath.Text = path;
            try
            {
                image = IsoProbe.Inspect(path);
                imageInfo.Text = image.Describe();
                // Le mode conseillé suit le contenu réel de l'image.
                if (image.Kind == IsoKind.Hybrid || !path.EndsWith(".iso", StringComparison.OrdinalIgnoreCase)) modeRaw.IsChecked = true;
                else if (modeRaw.IsChecked == true) modeMbr.IsChecked = true;
            }
            catch (Exception e) { imageInfo.Text = "Lecture impossible : " + e.Message; image = null; }
        }

        UnattendOptions ReadUnattend(CheckBox hw, CheckBox acct, CheckBox bl, CheckBox priv, string account)
        {
            return new UnattendOptions
            {
                BypassHardware = hw.IsChecked == true, BypassOnlineAccount = acct.IsChecked == true, NoBitLocker = bl.IsChecked == true, SkipPrivacy = priv.IsChecked == true,
                LocalAccount = account
            };
        }

        async void Flash()
        {
            var d = diskCombo.SelectedItem as UsbDisk;
            if (image == null) { Shell.I.Toast("Choisissez d'abord une image.", "warn"); return; }
            if (d == null) { Shell.I.Toast("Choisissez une clé USB.", "warn"); return; }
            var account = chkLocal.IsChecked == true ? txtLocal.Text.Trim() : "";
            if (account.Length > 0 && !Unattend.IsValidAccountName(account)) { Shell.I.Toast("Ce nom de compte n'est pas valide pour Windows.", "warn"); return; }
            var raw = modeRaw.IsChecked == true;
            var opts = new FlashOptions
            {
                Image = image.Path, Disk = d, Verify = chkVerify.IsChecked == true,
                Mode = raw ? FlashMode.Raw : modeGpt.IsChecked == true ? FlashMode.WindowsGpt : FlashMode.WindowsMbr,
                CopyOptiTech = chkCopyOpti.IsChecked == true && !raw,
                Unattend = raw ? new UnattendOptions() : ReadUnattend(chkBypassHw, chkBypassAcct, chkNoBitlocker, chkPrivacy, account)
            };
            var letters = d.Letters.Count > 0 ? " (lecteur " + string.Join(", ", d.Letters) + ")" : "";
            var rawWarn = raw && image.Kind != IsoKind.Hybrid && image.Path.EndsWith(".iso", StringComparison.OrdinalIgnoreCase) ? "\n\nAttention : cette image ne semble pas prévue pour une copie brute, la clé risque de ne pas démarrer." : "";
            var ok = await Shell.I.Confirm("Effacer " + d.Model + " ?",
                "Tout le contenu de ce périphérique de " + Fmt.Size(d.Size) + letters + " sera définitivement effacé, puis remplacé par « " + Path.GetFileName(image.Path) + " »." + rawWarn,
                "Effacer et créer la clé", true, "EFFACER");
            if (!ok) return;
            await Shell.I.RunJob("Création de la clé bootable", true, job => BootableWriter.Run(opts, job), delegate { LoadDisks(); });
        }

        async void MakeIso()
        {
            var src = isoSrc.Text.Trim(); var dst = isoOut.Text.Trim(); var label = isoLabel.Text.Trim();
            if (!Directory.Exists(src)) { Shell.I.Toast("Le dossier source est introuvable.", "warn"); return; }
            if (dst.Length == 0) { Shell.I.Toast("Indiquez où enregistrer l'ISO.", "warn"); return; }
            if (!dst.EndsWith(".iso", StringComparison.OrdinalIgnoreCase)) dst += ".iso";
            var noPrompt = chkNoPrompt.IsChecked == true;
            await Shell.I.RunJob("Création de l'ISO", true, job =>
            {
                IsoBuilder.Create(src, dst, label, noPrompt, job);
                job.Summary = "ISO créée : " + dst;
            });
        }

        async void ReadEditions()
        {
            var iso = custSrc.Text;
            if (!File.Exists(iso)) { Shell.I.Toast("Choisissez d'abord une ISO.", "warn"); return; }
            if (!Os.IsAdmin) { Shell.I.Toast("Lire l'image demande le mode administrateur.", "warn"); return; }
            List<WimEdition> eds = null;
            var ok = await Shell.I.RunJob("Lecture des éditions", false, job =>
            {
                eds = ImageCustomizer.ReadEditions(iso, job);
                job.Summary = eds.Count + " édition" + (eds.Count > 1 ? "s" : "") + " trouvée" + (eds.Count > 1 ? "s" : "") + ".";
            });
            if (ok && eds != null)
            {
                custEdition.ItemsSource = eds;
                var pro = eds.FirstOrDefault(e => e.Name.EndsWith(" Pro", StringComparison.OrdinalIgnoreCase));
                custEdition.SelectedItem = pro ?? eds.FirstOrDefault();
            }
        }

        async void Customize()
        {
            var ed = custEdition.SelectedItem as WimEdition;
            if (!File.Exists(custSrc.Text)) { Shell.I.Toast("Choisissez d'abord une ISO.", "warn"); return; }
            if (ed == null) { Shell.I.Toast("Lisez les éditions et choisissez-en une.", "warn"); return; }
            if (custOut.Text.Trim().Length == 0) { Shell.I.Toast("Indiquez où enregistrer l'ISO.", "warn"); return; }
            if (!Directory.Exists(custWork.Text)) { Shell.I.Toast("Le dossier de travail est introuvable.", "warn"); return; }
            var o = new CustomIsoOptions
            {
                SourceIso = custSrc.Text, OutIso = custOut.Text.Trim(), WorkDir = custWork.Text, EditionIndex = ed.Index,
                RemoveBloat = F<CheckBox>("CustBloat").IsChecked == true, InjectDrivers = F<CheckBox>("CustDrivers").IsChecked == true, CopyOptiTech = F<CheckBox>("CustOpti").IsChecked == true,
                Unattend = ReadUnattend(F<CheckBox>("CustBypass"), F<CheckBox>("CustAcct"), F<CheckBox>("CustNoBitlocker"), F<CheckBox>("CustPrivacy"), "")
            };
            await Shell.I.RunJob("ISO personnalisée : " + ed.Name, true, job => ImageCustomizer.Run(o, job));
        }

        async void HashNow()
        {
            var path = hashFile.Text;
            if (!File.Exists(path)) { Shell.I.Toast("Choisissez un fichier.", "warn"); return; }
            var expected = new string(hashExpected.Text.Where(Uri.IsHexDigit).ToArray()).ToUpperInvariant();
            string hash = null;
            var ok = await Shell.I.RunJob("Calcul de l'empreinte SHA-256", true, job =>
            {
                job.Status(Path.GetFileName(path));
                hash = Hashing.Sha256(path, job);
                job.Log(hash);
                job.Summary = expected.Length == 0 ? "Empreinte calculée." : expected == hash ? "Identique à l'empreinte attendue : le fichier est intact." : "DIFFÉRENTE de l'empreinte attendue : ne faites pas confiance à ce fichier.";
            });
            if (ok && hash != null)
            {
                hashResult.Text = hash;
                hashResult.SetResourceReference(TextBlock.ForegroundProperty, expected.Length == 0 ? "Text" : expected == hash ? "Ok" : "Danger");
            }
        }

        public void DemoSetTab(int idx) { ShowTab(idx); }
    }

    // ─────────────────────────── Outils ───────────────────────────
    public sealed class ToolsPage : Page
    {
        readonly ItemsControl dnsList, powerPlanList;
        readonly TextBlock dnsCurrent;
        readonly CheckBox chkLight;
        readonly List<DnsResult> dns = Dns.Candidates();
        List<ToolAction> tools = new List<ToolAction>();

        public ToolsPage()
        {
            View = (FrameworkElement)Ui.Load("PageTools.xaml");
            LoadTools();
            dnsList = F<ItemsControl>("DnsList"); dnsCurrent = F<TextBlock>("DnsCurrent");
            powerPlanList = F<ItemsControl>("PowerPlanList");
            chkLight = F<CheckBox>("ChkLightweight");
            foreach (var d in dns)
            {
                var item = d;
                item.Use = new RelayCommand(() => ApplyDns(item));
            }
            dnsList.ItemsSource = dns;
            F<Button>("BtnDnsTest").Click += delegate { TestDns(); };
            F<Button>("BtnPowerRefresh").Click += delegate { RefreshPowerPlans(); };
            F<Button>("BtnPowerUltimate").Click += delegate { UnlockUltimatePower(); };
            F<TextBlock>("AboutVersion").Text = "OptiTech " + Updater.Text(Updater.Current);
            F<Button>("BtnCheckUpdate").Click += delegate { Shell.I.CheckUpdates(true); };
            F<Button>("BtnReleases").Click += delegate { try { Process.Start(Updater.ReleasesPage); } catch (Exception e) { Shell.I.Toast(e.Message, "bad"); } };
            var auto = F<CheckBox>("ChkAutoUpdate");
            auto.IsChecked = Updater.Auto;
            auto.Click += delegate { Updater.Auto = auto.IsChecked == true; };
            chkLight.IsChecked = Ui.Lightweight;
            chkLight.Click += delegate { Shell.I.SetLightweight(chkLight.IsChecked == true); };
            F<Button>("BtnDnsRestore").Click += async delegate
            {
                if (!Os.IsAdmin) { Shell.I.Toast("Modifier le DNS demande le mode administrateur.", "warn"); return; }
                await Shell.I.RunJob("Restauration du DNS", false, job => { Dns.RestoreOriginal(job); job.Summary = "Réglage d'origine restauré."; }, delegate { RefreshDns(); });
            };
        }

        /// <summary>La liste est refaite après chaque outil : l'entretien automatique change de libellé selon son état.</summary>
        void LoadTools()
        {
            tools = Tools.Catalog().Where(t => t.Id != "battery" || SysInfo.Current.IsLaptop).ToList();
            foreach (var t in tools)
            {
                var tool = t;
                tool.Cmd = new RelayCommand(() => Launch(tool));
            }
            F<ItemsControl>("ToolList").ItemsSource = tools;
        }

        /// <summary>Appelé depuis la palette de commandes (Ctrl+K) pour lancer un outil directement.</summary>
        public void LaunchById(string id)
        {
            var t = tools.FirstOrDefault(x => x.Id == id);
            if (t == null) return;
            if (!t.CanRun) { Shell.I.Toast(t.Title + " demande le mode administrateur.", "warn"); return; }
            Launch(t);
        }

        public override void OnShow()
        {
            chkLight.IsChecked = Ui.Lightweight;
            RefreshDns();
            RefreshPowerPlans();
            var list = F<ItemsControl>("Win11List");
            if (list.ItemsSource == null)
                Task.Factory.StartNew(() => Win11Check.Run(SysInfo.Current)).ContinueWith(t => { if (!t.IsFaulted) list.ItemsSource = t.Result; }, TaskScheduler.FromCurrentSynchronizationContext());
        }
        public override void OnRefresh() { LoadTools(); RefreshDns(); RefreshPowerPlans(); }

        void RefreshDns()
        {
            Task.Factory.StartNew(() => Dns.CurrentSummary()).ContinueWith(t => { dnsCurrent.Text = t.IsFaulted ? "" : "Actuel : " + t.Result; }, TaskScheduler.FromCurrentSynchronizationContext());
        }

        void RefreshPowerPlans()
        {
            Task.Factory.StartNew(() => PowerPlans.List()).ContinueWith(t =>
            {
                if (t.IsFaulted) return;
                foreach (var p in t.Result)
                {
                    var row = p;
                    row.Activate = new RelayCommand(() => ActivatePowerPlan(row));
                }
                powerPlanList.ItemsSource = t.Result;
            }, TaskScheduler.FromCurrentSynchronizationContext());
        }

        void ActivatePowerPlan(PowerPlanRow row)
        {
            if (row == null) return;
            Task.Factory.StartNew(() => PowerPlans.SetActive(row.Guid, row.Name)).ContinueWith(t =>
            {
                if (t.IsFaulted) Shell.I.Toast("Impossible d'activer ce mode : " + t.Exception.GetBaseException().Message, "warn");
                else { Shell.I.Toast("Mode d'alimentation activé : " + row.Name); RefreshPowerPlans(); }
            }, TaskScheduler.FromCurrentSynchronizationContext());
        }

        void UnlockUltimatePower()
        {
            Task.Factory.StartNew(() => PowerPlans.UnlockUltimate()).ContinueWith(t =>
            {
                if (!t.IsFaulted && t.Result) { Shell.I.Toast("Mode « Performances optimales » ajouté : vous pouvez maintenant l'activer."); RefreshPowerPlans(); }
                else Shell.I.Toast("Ce PC (veille moderne S0ix) ou Windows n'expose pas le mode Performances optimales.", "warn");
            }, TaskScheduler.FromCurrentSynchronizationContext());
        }

        async void Launch(ToolAction t)
        {
            if (t.Confirm != null && !await Shell.I.Confirm(t.Title, t.Confirm, "Continuer", false)) return;
            string folder = null;
            if (t.PickFolder)
            {
                folder = Dialogs.PickFolder(t.Title);
                if (folder == null) return;
            }
            await Shell.I.RunJob(t.Title, true, job => t.Run(job, folder));
            if (t.Id == "weekly") LoadTools();
        }

        void TestDns()
        {
            var btn = F<Button>("BtnDnsTest");
            btn.IsEnabled = false;
            foreach (var d in dns) { d.Ms = -1; d.IsBest = false; }
            // Les 5 serveurs DNS sont interrogés en parallèle : résultat ~5x plus rapide.
            var tasks = dns.Select(d => Task.Factory.StartNew(() =>
            {
                var ms = Dns.Measure(d.Primary, CancellationToken.None);
                View.Dispatcher.BeginInvoke(new Action(() => d.Ms = ms));
            })).ToArray();
            Task.Factory.ContinueWhenAll(tasks, _ =>
            {
                btn.IsEnabled = true;
                var best = dns.Where(d => !double.IsInfinity(d.Ms) && d.Ms >= 0).OrderBy(d => d.Ms).FirstOrDefault();
                if (best != null) best.IsBest = true;
                else Shell.I.Toast("Aucun serveur n'a répondu : pare-feu ou connexion ?", "warn");
            }, CancellationToken.None, TaskContinuationOptions.None, TaskScheduler.FromCurrentSynchronizationContext());
        }

        async void ApplyDns(DnsResult d)
        {
            if (!Os.IsAdmin) { Shell.I.Toast("Modifier le DNS demande le mode administrateur.", "warn"); return; }
            await Shell.I.RunJob("DNS : " + d.Name, false, job => { Dns.Apply(d.Primary, d.Secondary, job); job.Summary = "DNS réglé sur " + d.Name + "."; }, delegate { RefreshDns(); });
        }
    }

    // ─────────────────────────── Historique ───────────────────────────
    public sealed class ActiveTweak
    {
        public string Title { get; set; }
        public string Cat { get; set; }
        public ICommand Undo { get; set; }
    }
    public sealed class LogRow
    {
        public string When { get; set; }
        public string Title { get; set; }
        public string Action { get; set; }
    }

    public sealed class HistoryPage : Page
    {
        readonly ItemsControl activeList, logList;
        readonly TextBlock count, none, logEmpty;
        readonly TextBox logSearch;
        List<LogRow> allRows = new List<LogRow>();

        public HistoryPage()
        {
            View = (FrameworkElement)Ui.Load("PageHistory.xaml");
            activeList = F<ItemsControl>("ActiveList"); logList = F<ItemsControl>("LogList");
            count = F<TextBlock>("ActiveCount"); none = F<TextBlock>("NoneText"); logEmpty = F<TextBlock>("LogEmpty");
            logSearch = F<TextBox>("LogSearch");
            Ui.Debounce(logSearch, 120, FilterLog);
            F<Button>("BtnExport").Click += delegate { Export(); };
            F<Button>("BtnOpenLogs").Click += delegate { try { Process.Start("explorer.exe", "\"" + Paths.Logs + "\""); } catch (Exception e) { Shell.I.Toast(e.Message, "bad"); } };
            F<Button>("BtnRstrui").Click += delegate { try { Process.Start("rstrui.exe"); } catch (Exception e) { Shell.I.Toast(e.Message, "bad"); } };
            F<Button>("BtnRestorePoint").IsEnabled = Os.IsAdmin;
            F<Button>("BtnRestorePoint").Click += async delegate
            {
                await Shell.I.RunJob("Point de restauration", false, job =>
                {
                    job.Status("Création en cours");
                    var ok = TweakEngine.CreateRestorePoint("Point manuel OptiTech", job.Log);
                    if (!ok) throw new InvalidOperationException("Windows a refusé de créer le point. La protection du système est peut-être désactivée.");
                    job.Summary = "Point de restauration créé.";
                });
            };
            F<Button>("BtnUndoAll").Click += delegate { UndoAll(); };
        }

        public override void OnShow() { Reload(); }
        public override void OnRefresh() { Reload(); }
        public override bool OnFind() { logSearch.Focus(); logSearch.SelectAll(); return true; }

        void Reload()
        {
            var active = Store.BackupIds().Select(TweakCatalog.ById).Where(t => t != null).OrderBy(t => t.Cat).ThenBy(t => t.Title).ToList();
            activeList.ItemsSource = active.Select(t => new ActiveTweak
            {
                Title = t.Title, Cat = t.Cat,
                Undo = new RelayCommand(() => UndoOne(t))
            }).ToList();
            count.Text = active.Count.ToString();
            none.Visibility = active.Count == 0 ? Visibility.Visible : Visibility.Collapsed;
            F<Button>("BtnUndoAll").IsEnabled = active.Count > 0;
            allRows = Store.History().AsEnumerable().Reverse().Take(400)
                .Select(h => new LogRow { When = Fmt.When(h.When), Title = h.Title, Action = h.Action }).ToList();
            FilterLog();
        }

        void FilterLog()
        {
            var q = (logSearch.Text ?? "").Trim();
            var cmp = StringComparison.CurrentCultureIgnoreCase;
            var shown = allRows.Where(r => q.Length == 0 || (r.Title ?? "").IndexOf(q, cmp) >= 0 || (r.Action ?? "").IndexOf(q, cmp) >= 0 || (r.When ?? "").IndexOf(q, cmp) >= 0).ToList();
            logList.ItemsSource = shown;
            logEmpty.Visibility = shown.Count == 0 ? Visibility.Visible : Visibility.Collapsed;
            logEmpty.Text = allRows.Count == 0 ? "Le journal est vide : OptiTech n'a encore rien changé sur ce PC." : "Aucune entrée ne correspond à « " + q + " ».";
        }

        /// <summary>Le journal complet dans un fichier texte, à joindre à une demande d'aide.</summary>
        void Export()
        {
            var path = Dialogs.PickSave("Exporter le journal", "Fichier texte (*.txt)|*.txt", "OptiTech-journal-" + DateTime.Now.ToString("yyyy-MM-dd") + ".txt");
            if (path == null) return;
            try
            {
                var b = new System.Text.StringBuilder();
                b.AppendLine("Journal OptiTech — " + Environment.MachineName + " — exporté le " + Fmt.DateTimeText(DateTime.Now));
                b.AppendLine();
                foreach (var h in Store.History()) b.AppendLine(Fmt.When(h.When).PadRight(22) + h.Title + "  —  " + h.Action);
                File.WriteAllText(path, b.ToString(), System.Text.Encoding.UTF8);
                Shell.I.Toast("Journal exporté : " + Path.GetFileName(path));
            }
            catch (Exception e) { Shell.I.Toast("Export impossible : " + e.Message, "bad"); }
        }

        async void UndoOne(Tweak t)
        {
            try
            {
                await Task.Factory.StartNew(() => TweakEngine.Revert(t));
                Shell.I.Toast("Annulé : " + t.Title + Shell.EffectHint(t.Effect));
            }
            catch (Exception e) { Shell.I.Toast("Échec : " + e.Message, "bad"); }
            Reload();
        }

        async void UndoAll()
        {
            var ok = await Shell.I.Confirm("Tout annuler ?", "Tous les réglages appliqués par OptiTech reviendront à leur valeur d'origine.", "Tout annuler", true);
            if (!ok) return;
            await Shell.I.RunJob("Annulation des réglages", true, job =>
            {
                var ids = Store.BackupIds();
                int fails = 0;
                Store.BeginBatch();
                try
                {
                    for (int i = 0; i < ids.Length; i++)
                    {
                        job.Token.ThrowIfCancellationRequested();
                        var t = TweakCatalog.ById(ids[i]);
                        if (t == null) continue;
                        job.Status(t.Title);
                        job.Progress(100.0 * i / ids.Length);
                        try { TweakEngine.Revert(t); }
                        catch (Exception e) { fails++; job.Log("  " + e.Message); }
                    }
                }
                finally { Store.EndBatch(); }
                job.Progress(100);
                job.Summary = fails == 0 ? "Tout est revenu à l'état d'origine. Redémarrez pour finaliser." : fails + " réglage(s) n'ont pas pu être annulés : voir le journal.";
            }, delegate { Reload(); });
        }
    }
}
