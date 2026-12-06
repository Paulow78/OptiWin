using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Net;
using System.Net.Sockets;
using System.Security.Cryptography;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading;
using System.Web.Script.Serialization;
using System.Security.AccessControl;
using System.Security.Principal;
using Microsoft.Win32;

namespace OptiTech
{
    public static partial class SelfTest
    {
        /// <summary>Lit le vrai catalogue de Windows 11 avec le code de l'application. L'image elle-même n'est pas téléchargée.</summary>
        static void OnlineCatalog()
        {
            Line("Catalogue réel de Microsoft (Windows 11)");
            List<EsdFile> files = null;
            T("téléchargement en HTTPS, extraction et lecture", () =>
            {
                files = WinDownload.FetchCatalog(WinDownload.Products[0], new Job());
                Is(files.Count > 0, "catalogue vide");
                Line("        " + files.Count + " images, builds : " + string.Join(", ", files.Select(f => f.Build).Distinct()));
                Line("        éditions : " + string.Join(", ", files.Select(f => f.Edition).Distinct()));
                Line("        architectures : " + string.Join(", ", files.Select(f => f.Arch).Distinct()));
                Line("        langues : " + files.Select(f => f.LanguageCode).Distinct().Count());
            });
            if (files == null) return;
            T("chaque entrée est complète et pointe vers Microsoft", () =>
            {
                foreach (var f in files)
                {
                    Is(f.FileName.EndsWith(".esd", StringComparison.OrdinalIgnoreCase), "nom : " + f.FileName);
                    Is(f.Size > 1L << 30, "taille de " + f.FileName + " : " + f.Size);
                    Is(Regex.IsMatch(f.Sha1, "^[0-9a-f]{40}$"), "empreinte de " + f.FileName + " : " + f.Sha1);
                    Is(WinDownload.IsTrustedHost(new Uri(f.Url)), "adresse : " + f.Url);
                    Is(f.LanguageCode.Length > 0 && f.Arch.Length > 0, "langue ou architecture de " + f.FileName);
                }
            });
            EsdFile fr = null;
            T("image française x64 trouvée", () =>
            {
                Is(WinDownload.Languages(files).Any(l => l.Code == "fr-fr"), "français absent");
                Is(WinDownload.Architectures(files, "fr-fr").FirstOrDefault() == "x64", "x64 pas en premier : " + string.Join(",", WinDownload.Architectures(files, "fr-fr")));
                fr = WinDownload.Choose(files, "fr-fr", "x64");
                Is(fr != null, "aucune image");
                Line("        " + fr.FileName + " | " + fr.Edition + " | " + Fmt.Size(fr.Size) + " | " + new Uri(fr.Url).Host);
            });
            if (fr == null) return;
            Action<string> head = url =>
            {
                var req = (HttpWebRequest)WebRequest.Create(url);
                req.Method = "HEAD";
                req.Timeout = 30000;
                req.UserAgent = "OptiTech";
                using (var r = (HttpWebResponse)req.GetResponse())
                {
                    Line("        " + new Uri(url).Scheme + " : statut " + (int)r.StatusCode + ", " + r.ContentLength + " octets, hôte final " + r.ResponseUri.Host + ", reprise : " + r.Headers["Accept-Ranges"]);
                    Is(r.StatusCode == HttpStatusCode.OK, "statut " + r.StatusCode);
                    Is(r.ContentLength == fr.Size, "taille annoncée " + r.ContentLength + " au lieu de " + fr.Size);
                }
            };
            T("le lien de l'image répond, et sa taille correspond (sans la télécharger)", () => head(fr.Url));
        }

        static void EngineProtection()
        {
            Line("Réglages protégés par Windows");
            T("échec à la première écriture : la clé créée est retirée", () =>
            {
                var t = new Tweak { Id = "test.c", Title = "Test C", Desc = "d", Cat = TweakCatalog.CatPerf,
                    Ops = new List<TweakOp> { new RegOp(RegistryHive.CurrentUser, SandboxKey + @"\Z1\Z2", "V", RegistryValueKind.DWord, "pas un nombre", null) } };
                Throws<ArgumentException>(() => TweakEngine.Apply(t), "écriture invalide");
                Is(!Reg.KeyExists(RegistryHive.CurrentUser, SandboxKey + @"\Z1"), "clé vide restée");
                Is(!Store.HasBackup("test.c"), "sauvegarde orpheline");
            });
            T("écriture refusée : reconnue comme protection de Windows, mémorisée", () =>
            {
                // Reproduit un refus d'écriture malgré les droits, comme celui du pilote UCPD.
                var path = SandboxKey + @"\Verrou";
                var me = WindowsIdentity.GetCurrent().User;
                var rule = new RegistryAccessRule(me, RegistryRights.SetValue, AccessControlType.Deny);
                using (var r = Reg.Root(RegistryHive.CurrentUser))
                using (var k = r.CreateSubKey(path))
                {
                    var sec = k.GetAccessControl();
                    sec.AddAccessRule(rule);
                    k.SetAccessControl(sec);
                }
                try
                {
                    var t = new Tweak { Id = "test.lock", Title = "Test verrou", Desc = "d", Cat = TweakCatalog.CatPerf, SettingsUri = "ms-settings:taskbar",
                        Ops = new List<TweakOp> { new RegOp(RegistryHive.CurrentUser, path, "V", RegistryValueKind.DWord, 1, null) } };
                    SettingProtectedException ex = null;
                    try { TweakEngine.Apply(t); } catch (SettingProtectedException e) { ex = e; }
                    Is(ex != null, "refus non reconnu");
                    Is(ex.Message.Contains("Paramètres"), ex.Message);
                    Is(t.Blocked, "refus non mémorisé");
                    Is(!Store.HasBackup("test.lock"), "sauvegarde orpheline");
                }
                finally
                {
                    // Le verrou est retiré, sinon la clé de test ne pourrait plus être supprimée.
                    using (var r = Reg.Root(RegistryHive.CurrentUser))
                    using (var k = r.OpenSubKey(path, RegistryKeyPermissionCheck.ReadWriteSubTree, RegistryRights.ChangePermissions | RegistryRights.ReadKey))
                    {
                        var sec = k.GetAccessControl();
                        sec.RemoveAccessRuleSpecific(rule);
                        k.SetAccessControl(sec);
                    }
                    using (var r = Reg.Root(RegistryHive.CurrentUser)) r.DeleteSubKeyTree(path, false);
                }
                Is(!Reg.KeyExists(RegistryHive.CurrentUser, path), "clé de test restée");
            });
            T("un réglage protégé n'est plus proposé par les profils", () =>
            {
                var w = TweakCatalog.ById("perf.widgets");
                Is(w.SettingsUri == "ms-settings:taskbar", "page des Paramètres absente");
                if (!w.IsSupported || !w.FitsThisPc) return;
                Store.SetSetting("blocked.perf.widgets", "test");
                try { Is(!TweakCatalog.ForProfile(Prof.OldPc).Contains(w), "encore proposé"); }
                finally { Store.SetSetting("blocked.perf.widgets", null); }
                Is(TweakCatalog.ForProfile(Prof.OldPc).Contains(w), "plus jamais proposé");
            });
        }

        static void Throws<TEx>(Action a, string what) where TEx : Exception
        {
            try { a(); }
            catch (TEx) { return; }
            throw new Exception(what + " : aucune erreur levée");
        }

        static void Profiles(string tmp)
        {
            Line("Profil de réinstallation");
            T("export winget lu correctement", () =>
            {
                var l = PcProfiles.ParseWingetExport("{\"Sources\":[{\"Packages\":[{\"PackageIdentifier\":\"VideoLAN.VLC\"},{\"PackageIdentifier\":\"Git.Git\"}],\"SourceDetails\":{\"Name\":\"winget\"}}]}");
                Is(l.Count == 2 && l[0] == "VideoLAN.VLC", "paquets");
                Is(PcProfiles.ParseWingetExport("{}").Count == 0, "vide");
            });
            T("composants système écartés, identifiants dangereux refusés", () =>
            {
                var f = PcProfiles.FilterSoftware(new[] { "VideoLAN.VLC", "Microsoft.VCRedist.2015+.x64", "x\" --force --override \"calc", "a b", "--source", "videolan.vlc" });
                Is(f.Count == 1 && f[0] == "VideoLAN.VLC", string.Join("|", f));
            });
            T("un profil relu ne garde que ce qui est reconnu", () =>
            {
                var path = Path.Combine(tmp, "profil.json");
                var evil = new PcProfile { Machine = "A" };
                evil.Tweaks.AddRange(new[] { "ui.ext", "n.existe.pas" });
                evil.RemoveApps.AddRange(new[] { "Microsoft.BingNews", "Microsoft.WindowsStore", "Microsoft.DesktopAppInstaller" });
                evil.Software.AddRange(new[] { "Git.Git", "x\" & calc & \"" });
                evil.StartupOff.AddRange(new[] { "Discord", " " });
                PcProfiles.Save(evil, path);
                var p = PcProfiles.Load(path);
                Is(p.Tweaks.SequenceEqual(new[] { "ui.ext" }), "réglages");
                Is(p.RemoveApps.SequenceEqual(new[] { "Microsoft.BingNews" }), "le Store ou winget accepté au retrait !");
                Is(p.Software.SequenceEqual(new[] { "Git.Git" }), "logiciels");
                Is(p.StartupOff.SequenceEqual(new[] { "Discord" }), "démarrage");
            });
            T("fichiers invalides refusés", () =>
            {
                var a = Path.Combine(tmp, "pasjson.json"); File.WriteAllText(a, "pas du json");
                Throws<InvalidDataException>(() => PcProfiles.Load(a), "texte");
                var b = Path.Combine(tmp, "format.json"); File.WriteAllText(b, "{\"Format\":99}");
                Throws<InvalidDataException>(() => PcProfiles.Load(b), "format inconnu");
                var c = Path.Combine(tmp, "gros.json"); using (var f = File.Create(c)) f.SetLength(3L << 20);
                Throws<InvalidDataException>(() => PcProfiles.Load(c), "trop gros");
            });
            T("un profil vide ne propose rien", () => Is(PcProfiles.BuildPlan(new PcProfile(), new Job()).Count == 0, "lignes"));
            T("le profil de ce PC, comparé à ce PC : rien à changer", () =>
            {
                var job = new Job();
                var p = PcProfiles.Capture(job);
                Line("        " + p.Summary);
                var path = Path.Combine(tmp, "moi.json");
                PcProfiles.Save(p, path);
                var rows = PcProfiles.BuildPlan(PcProfiles.Load(path), job);
                Is(rows.Count == 0, rows.Count + " changements proposés : " + string.Join(", ", rows.Select(r => r.Label).Take(5)));
            });
            T("un réglage qui réduit la sécurité n'est jamais présélectionné", () =>
            {
                var t = TweakCatalog.ById("game.hvci");
                Is(t.Risk == Risk.Advanced, "risque");
                t.RefreshState();
                if (t.IsSupported && !t.IsApplied)
                {
                    var p = new PcProfile(); p.Tweaks.Add(t.Id);
                    var r = PcProfiles.BuildPlan(p, new Job()).Single();
                    Is(!r.Selected, "présélectionné");
                    Is(r.Note.Contains("sécurité"), "avertissement absent");
                }
            });
            T("un échec n'arrête pas le reste, et tout est résumé", () =>
            {
                var ran = new List<string>();
                var rows = new List<PlanRow>
                {
                    new PlanRow { Group = "G", Label = "A", Available = true, Selected = true, Run = j => ran.Add("A") },
                    new PlanRow { Group = "G", Label = "B", Available = true, Selected = true, Run = j => { throw new InvalidOperationException("x"); } },
                    new PlanRow { Group = "G", Label = "C", Available = true, Selected = true, Run = j => ran.Add("C") },
                    new PlanRow { Group = "G", Label = "D", Available = true, Selected = false, Run = j => ran.Add("D") },
                    new PlanRow { Group = "G", Label = "E", Available = false, Selected = true, Run = j => ran.Add("E") },
                };
                var job = new Job();
                PcProfiles.Apply(rows, false, job);
                Is(ran.SequenceEqual(new[] { "A", "C" }), string.Join("", ran));
                Is(job.Summary.Contains("2 sur 3") && job.Summary.Contains("B"), job.Summary);
            });
        }

        static MetricSnapshot Snap(long ram, int proc, long free, long boot, double up)
        {
            return new MetricSnapshot { Ram = ram, Processes = proc, Services = 100, Startup = 5, Cpu = 2, Free = free, BootMs = boot, UptimeMin = up, When = DateTime.Now.ToString("o"), Label = "T" };
        }

        static void MetricsAndDisks()
        {
            Line("Mesures et santé des disques");
            T("mesure réelle", () =>
            {
                var s = Metrics.Capture("Test", CancellationToken.None);
                Is(s.Ram > 0 && s.Processes > 0 && s.Free > 0 && s.Cpu >= 0 && s.Cpu <= 100, "valeurs");
                Is(s.Services > 0, "services");
                Line("        " + s.Processes + " processus, " + s.Services + " services, " + Fmt.Size(s.Ram) + " utilisés, démarrage : " + (s.BootMs < 0 ? "réservé à l'administrateur" : s.BootMs + " ms"));
                Store.AddMetric(s);
                Is(Store.Metrics().Last().Label == "Test", "non conservée");
            });
            T("lecture de l'événement de démarrage de Windows", () =>
            {
                var xml = "<Event xmlns='http://schemas.microsoft.com/win/2004/08/events/event'><System><EventID>100</EventID></System><EventData><Data Name='BootTsVersion'>2</Data><Data Name='BootTime'>41234</Data><Data Name='MainPathBootTime'>20000</Data></EventData></Event>";
                Is(Metrics.ParseBootEvent(xml) == 41234, "valeur");
                Is(Metrics.ParseBootEvent("<Event xmlns='http://schemas.microsoft.com/win/2004/08/events/event'/>") == -1, "absent");
            });
            T("un écart sous le bruit de mesure n'est pas présenté comme un gain", () =>
            {
                var r = Metrics.Compare(Snap(1000L << 20, 200, 50L << 30, 30000, 60), Snap(1010L << 20, 201, 50L << 30, 30000, 60));
                Is(r.First(x => x.Name == "Mémoire utilisée").Level == "info", "mémoire");
                Is(r.First(x => x.Name == "Processus").Delta == "Stable", "processus");
            });
            T("gains et pertes dans le bon sens", () =>
            {
                var r = Metrics.Compare(Snap(4000L << 20, 200, 50L << 30, 60000, 60), Snap(3000L << 20, 260, 40L << 30, 30000, 60));
                Is(r.First(x => x.Name == "Mémoire utilisée").Level == "ok", "moins de mémoire");
                Is(r.First(x => x.Name == "Processus").Level == "warn", "plus de processus");
                Is(r.First(x => x.Name == "Espace libre").Level == "warn", "moins d'espace");
                Is(r.First(x => x.Name.StartsWith("Dernier démarrage")).Level == "ok", "démarrage plus court");
            });
            T("un temps de démarrage inconnu reste inconnu", () =>
            {
                var r = Metrics.Compare(Snap(1, 1, 1, -1, 60), Snap(1, 1, 1, 30000, 60)).First(x => x.Name.StartsWith("Dernier démarrage"));
                Is(r.Before == "Admin requis" && r.Delta == "—" && r.Level == "info", r.Before + " " + r.Delta);
            });
            T("une comparaison faussée est signalée", () =>
            {
                Is(Metrics.FairnessNote(Snap(1, 1, 1, 30000, 2), Snap(1, 1, 1, 25000, 60)).Contains("moins de 5 minutes"), "juste après démarrage");
                Is(Metrics.FairnessNote(Snap(1, 1, 1, 30000, 60), Snap(1, 1, 1, 30000, 90)).Contains("Pas de redémarrage"), "sans redémarrage");
                Is(Metrics.FairnessNote(Snap(1, 1, 1, 30000, 600), Snap(1, 1, 1, 25000, 60)).Contains("comparables"), "comparables");
            });
            T("santé réelle des disques", () =>
            {
                string err;
                var l = DiskHealthReader.Read(out err);
                Is(l.Count > 0, "aucun disque lu. " + err);
                foreach (var d in l) Line("        " + d.Name + " (" + d.Sub + ") : " + d.Verdict);
            });
            T("seuils de santé d'un disque", () =>
            {
                Func<string, DiskHealth> one = j => DiskHealthReader.Parse(j).Single();
                Is(one("{\"Name\":\"A\",\"Media\":\"SSD\",\"Bus\":\"NVMe\",\"Health\":\"Healthy\",\"HasCounters\":true,\"Temp\":40,\"Wear\":3,\"Hours\":100}").Level == "ok", "sain");
                Is(one("{\"Name\":\"A\",\"Media\":\"SSD\",\"Health\":\"Healthy\",\"HasCounters\":true,\"Wear\":75}").Level == "warn", "usure 75");
                Is(one("{\"Name\":\"A\",\"Media\":\"SSD\",\"Health\":\"Healthy\",\"HasCounters\":true,\"Wear\":95}").Level == "bad", "usure 95");
                Is(one("{\"Name\":\"A\",\"Media\":\"HDD\",\"Health\":\"Healthy\",\"HasCounters\":true,\"Temp\":60}").Level == "warn", "HDD chaud");
                Is(one("{\"Name\":\"A\",\"Media\":\"SSD\",\"Health\":\"Healthy\",\"HasCounters\":true,\"Temp\":60}").Level == "ok", "SSD tiède");
                Is(one("{\"Name\":\"A\",\"Media\":\"HDD\",\"Health\":\"Unhealthy\",\"HasCounters\":false}").Level == "bad", "défaillant");
                Is(one("{\"Name\":\"A\",\"Media\":\"HDD\",\"Health\":\"Healthy\",\"HasCounters\":true,\"ReadErr\":3}").Level == "warn", "erreurs");
                Is(one("{\"Name\":\"A\",\"Media\":\"HDD\",\"Health\":\"Warning\",\"HasCounters\":true,\"Wear\":99}").Facts.All(f => f.Key != "Usure"), "usure sur un HDD");
                Is(DiskHealthReader.Parse("[{\"Name\":\"A\"},{\"Name\":\"B\"}]").Count == 2, "tableau");
                Is(DiskHealthReader.Parse("").Count == 0, "vide");
            });
        }

        /// <summary>Petit serveur HTTP local, pour éprouver le téléchargement sans toucher à Internet.</summary>
        sealed class TinyServer : IDisposable
        {
            readonly TcpListener l = new TcpListener(IPAddress.Loopback, 0);
            readonly byte[] data;
            readonly Thread t;
            public bool HonorRange = true;
            public int CutFirstAfter = -1;
            public long LastRange = -1;
            public int Requests;
            public int Port { get { return ((IPEndPoint)l.LocalEndpoint).Port; } }
            public string Url { get { return "http://127.0.0.1:" + Port + "/image.esd"; } }

            public TinyServer(byte[] data)
            {
                this.data = data;
                l.Start();
                t = new Thread(Loop) { IsBackground = true };
                t.Start();
            }

            void Loop()
            {
                try
                {
                    while (true)
                    {
                        using (var c = l.AcceptTcpClient())
                        using (var s = c.GetStream())
                        {
                            var req = new StringBuilder();
                            var b = new byte[1];
                            while (!req.ToString().EndsWith("\r\n\r\n") && s.Read(b, 0, 1) == 1) req.Append((char)b[0]);
                            Requests++;
                            long from = 0;
                            var m = Regex.Match(req.ToString(), @"Range: bytes=(\d+)-", RegexOptions.IgnoreCase);
                            if (m.Success) LastRange = long.Parse(m.Groups[1].Value);
                            var partial = m.Success && HonorRange;
                            if (partial) from = LastRange;
                            var head = (partial ? "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes " + from + "-" + (data.Length - 1) + "/" + data.Length + "\r\n" : "HTTP/1.1 200 OK\r\n")
                                + "Content-Length: " + (data.Length - from) + "\r\nConnection: close\r\n\r\n";
                            var hb = Encoding.ASCII.GetBytes(head);
                            s.Write(hb, 0, hb.Length);
                            var n = (int)(data.Length - from);
                            if (CutFirstAfter >= 0) { n = Math.Min(n, CutFirstAfter); CutFirstAfter = -1; }
                            s.Write(data, (int)from, n);
                            s.Flush();
                        }
                    }
                }
                catch { }
            }

            public void Dispose() { try { l.Stop(); } catch { } }
        }

        static string Sha1Hex(byte[] d)
        {
            using (var s = SHA1.Create()) return BitConverter.ToString(s.ComputeHash(d)).Replace("-", "").ToLowerInvariant();
        }

        static void DownloadTests(string tmp)
        {
            Line("Téléchargement de Windows (serveur local, aucun accès à Internet)");
            var data = new byte[3 << 20];
            new Random(7).NextBytes(data);
            var sha = Sha1Hex(data);
            Func<Uri, bool> local = u => true;
            var dir = Path.Combine(tmp, "dl");
            Directory.CreateDirectory(dir);

            T("seules les adresses de Microsoft sont acceptées", () =>
            {
                Is(WinDownload.IsTrustedHost(new Uri("https://dl.delivery.mp.microsoft.com/x.esd")), "delivery");
                Is(WinDownload.IsTrustedHost(new Uri("http://b1.download.windowsupdate.com/x.esd")), "windowsupdate");
                Is(!WinDownload.IsTrustedHost(new Uri("https://microsoft.com.exemple.org/x.esd")), "sous-domaine piégé");
                Is(!WinDownload.IsTrustedHost(new Uri("https://faux-microsoft.com/x.esd")), "nom proche");
                Is(!WinDownload.IsTrustedHost(new Uri("ftp://dl.microsoft.com/x.esd")), "protocole");
                Is(!WinDownload.IsTrustedHost(new Uri("file:///C:/x.esd")), "fichier local");
                Throws<InvalidOperationException>(() => WinDownload.Download("https://exemple.org/x.esd", Path.Combine(dir, "x"), 1, "", new Job()), "hôte refusé");
            });
            T("téléchargement complet et empreinte contrôlée", () =>
            {
                using (var s = new TinyServer(data))
                {
                    var dst = Path.Combine(dir, "a.esd");
                    WinDownload.Download(s.Url, dst, data.Length, sha, new Job(), local);
                    Is(File.ReadAllBytes(dst).SequenceEqual(data), "contenu");
                    Is(!File.Exists(dst + ".part"), "fichier partiel resté");
                }
            });
            T("reprise après une interruption", () =>
            {
                using (var s = new TinyServer(data))
                {
                    var dst = Path.Combine(dir, "b.esd");
                    File.WriteAllBytes(dst + ".part", data.Take(1 << 20).ToArray());
                    WinDownload.Download(s.Url, dst, data.Length, sha, new Job(), local);
                    Is(s.LastRange == 1 << 20, "reprise demandée à " + s.LastRange);
                    Is(File.ReadAllBytes(dst).SequenceEqual(data), "contenu");
                }
            });
            T("serveur sans reprise : repart de zéro sans mélanger", () =>
            {
                using (var s = new TinyServer(data) { HonorRange = false })
                {
                    var dst = Path.Combine(dir, "c.esd");
                    File.WriteAllBytes(dst + ".part", new byte[1 << 20]);
                    WinDownload.Download(s.Url, dst, data.Length, sha, new Job(), local);
                    Is(File.ReadAllBytes(dst).SequenceEqual(data), "contenu mélangé");
                }
            });
            T("connexion coupée : nouvelle tentative et reprise", () =>
            {
                using (var s = new TinyServer(data) { CutFirstAfter = 1 << 20 })
                {
                    var dst = Path.Combine(dir, "d.esd");
                    var logs = new List<string>();
                    var j = new Job(); j.OnLog += x => logs.Add(x);
                    WinDownload.Download(s.Url, dst, data.Length, sha, j, local);
                    Is(s.Requests >= 2, "une seule requête");
                    Is(logs.Any(x => x.Contains("nouvelle tentative")), "pas de nouvel essai");
                    Is(File.ReadAllBytes(dst).SequenceEqual(data), "contenu");
                }
            });
            T("empreinte fausse : rien n'est conservé", () =>
            {
                using (var s = new TinyServer(data))
                {
                    var dst = Path.Combine(dir, "e.esd");
                    Throws<InvalidDataException>(() => WinDownload.Download(s.Url, dst, data.Length, new string('0', 40), new Job(), local), "empreinte");
                    Is(!File.Exists(dst) && !File.Exists(dst + ".part"), "fichier conservé");
                }
            });
            T("taille inattendue : rien n'est conservé", () =>
            {
                using (var s = new TinyServer(data))
                {
                    var dst = Path.Combine(dir, "f.esd");
                    Throws<InvalidDataException>(() => WinDownload.Download(s.Url, dst, data.Length - 10, "", new Job(), local), "taille");
                    Is(!File.Exists(dst), "fichier conservé");
                }
            });
            T("annulation : le fichier partiel reste pour reprendre", () =>
            {
                using (var s = new TinyServer(data))
                {
                    var dst = Path.Combine(dir, "g.esd");
                    var j = new Job(); j.Cancel();
                    Throws<OperationCanceledException>(() => WinDownload.Download(s.Url, dst, data.Length, sha, j, local), "annulation");
                    Is(!File.Exists(dst), "fichier final créé");
                }
            });

            const string Cat = "<MCT><Catalogs><Catalog><PublishedMedia><Files>" +
                "<File><FileName>26100.1.240331_CLIENTCONSUMER_RET_x64FRE_fr-fr.esd</FileName><LanguageCode>fr-fr</LanguageCode><Language>French</Language><Edition>Professional</Edition><Architecture>x64</Architecture><Size>4000000000</Size><Sha1>ABC</Sha1><FilePath>http://dl.delivery.mp.microsoft.com/a/x64.esd</FilePath></File>" +
                "<File><FileName>26100.1.240331_CLIENTBUSINESS_VOL_x64FRE_fr-fr.esd</FileName><LanguageCode>fr-fr</LanguageCode><Language>French</Language><Edition>Enterprise</Edition><Architecture>x64</Architecture><Size>1</Size><Sha1>D</Sha1><FilePath>http://dl.delivery.mp.microsoft.com/a/ent.esd</FilePath></File>" +
                "<File><FileName>a_ARM64FRE_en-us.esd</FileName><LanguageCode>en-us</LanguageCode><Language>English</Language><Edition>Professional</Edition><Architecture>ARM64</Architecture><Size>2</Size><Sha1>E</Sha1><FilePath>http://dl.delivery.mp.microsoft.com/a/arm.esd</FilePath></File>" +
                "<File><FileName>piege.esd</FileName><LanguageCode>fr-fr</LanguageCode><Language>French</Language><Edition>Professional</Edition><Architecture>x86</Architecture><Size>3</Size><Sha1>F</Sha1><FilePath>http://exemple.org/piege.esd</FilePath></File>" +
                "<File><FileName>setup.exe</FileName><LanguageCode>fr-fr</LanguageCode><Edition>Professional</Edition><Architecture>x64</Architecture><Size>4</Size><FilePath>https://dl.delivery.mp.microsoft.com/a/setup.exe</FilePath></File>" +
                "</Files></PublishedMedia></Catalog></Catalogs></MCT>";

            T("catalogue : lecture, adresses étrangères et non-images écartées", () =>
            {
                var l = WinDownload.ParseCatalog(Cat);
                Is(l.Count == 3, "nombre " + l.Count);
                Is(l[0].Build == "26100.1" && l[0].Size == 4000000000L && l[0].Sha1 == "abc", "champs");
                Is(!l.Any(f => f.FileName == "piege.esd"), "adresse étrangère acceptée");
            });
            T("catalogue : langues, architectures, image grand public", () =>
            {
                var l = WinDownload.ParseCatalog(Cat);
                Is(WinDownload.Languages(l).Count == 2, "langues");
                Is(WinDownload.Architectures(l, "fr-fr").SequenceEqual(new[] { "x64" }), "architectures");
                Is(WinDownload.Choose(l, "fr-fr", "x64").Edition == "Professional", "édition");
                Is(WinDownload.Choose(l, "de-de", "x64") == null, "langue absente");
            });
            T("catalogue accepté seulement en HTTPS depuis Microsoft", () =>
            {
                Is(WinDownload.IsCatalogSource(new Uri("https://download.microsoft.com/download/x/products.cab")), "source officielle");
                Is(!WinDownload.IsCatalogSource(new Uri("http://download.microsoft.com/download/x/products.cab")), "sans HTTPS");
                Is(!WinDownload.IsCatalogSource(new Uri("https://exemple.org/products.cab")), "autre site");
                Is(!WinDownload.IsCatalogSource(new Uri("https://download.microsoft.com.exemple.org/products.cab")), "sous-domaine piégé");
            });
            T("extraction d'une vraie archive, à côté de celle-ci", () =>
            {
                var d = Path.Combine(tmp, "cab"); Directory.CreateDirectory(d);
                var src = Path.Combine(d, "source.xml");
                File.WriteAllText(src, Cat, new UTF8Encoding(false));
                var cab = Path.Combine(d, "products.cab");
                // L'archive doit contenir un fichier nommé products.xml, comme celle de Microsoft.
                var inner = Path.Combine(d, "products.xml");
                File.Move(src, inner);
                var code = Proc.Run("makecab.exe", "\"" + inner + "\" \"" + cab + "\"", null, default(CancellationToken), d);
                Is(code == 0 && File.Exists(cab), "makecab, code " + code);
                File.Delete(inner);
                var xml = WinDownload.ExtractCatalog(cab, d, CancellationToken.None);
                Is(Path.GetFileName(xml) == "products.xml" && File.Exists(xml), "sortie");
                Is(WinDownload.ParseCatalog(File.ReadAllText(xml, Encoding.UTF8)).Count == 3, "contenu");
            });
            T("une image sans empreinte valide n'est jamais téléchargée", () =>
            {
                foreach (var bad in new[] { "", null, "abc", new string('z', 40) })
                {
                    var f = new EsdFile { FileName = "x.esd", Size = 1, Sha1 = bad, Url = "http://dl.delivery.mp.microsoft.com/x.esd" };
                    Throws<InvalidDataException>(() => WinDownload.DownloadAndBuild(f, Path.Combine(tmp, "x.iso"), "X", true, new Job()), "empreinte « " + bad + " »");
                }
            });
            T("espace requis suffisant pour l'image, le support et l'ISO", () =>
            {
                var need = WinDownload.SpaceNeeded(new EsdFile { Size = 4700000000L });
                Is(need >= 3 * 4700000000L, "trop juste : " + need);
            });
            T("catalogue piégé (entité externe) refusé", () =>
            {
                Throws<System.Xml.XmlException>(() => WinDownload.ParseCatalog("<!DOCTYPE x [<!ENTITY e SYSTEM \"file:///C:/Windows/win.ini\">]><MCT><File><FileName>&e;</FileName></File></MCT>"), "DTD");
            });
            T("éditions à conserver", () =>
            {
                var info = "Index : 1\nName : Windows 11 Setup Media\nIndex : 2\nName : Microsoft Windows PE (amd64)\nIndex : 3\nName : Microsoft Windows Setup (amd64)\nIndex : 4\nName : Windows 11 Home\nIndex : 5\nName : Windows 11 Home N\nIndex : 6\nName : Windows 11 Pro\nIndex : 7\nName : Windows 11 Pro N\nIndex : 8\nName : Windows 11 Education\n";
                var img = ImageCustomizer.ParseEditions(info);
                Is(img.Count == 8, "lecture " + img.Count);
                Is(WinDownload.EditionsToKeep(img, true).SequenceEqual(new[] { 4, 6 }), "Famille et Pro");
                Is(WinDownload.EditionsToKeep(img, false).SequenceEqual(new[] { 4, 5, 6, 7, 8 }), "toutes");
                var only = ImageCustomizer.ParseEditions("Index : 1\nName : a\nIndex : 2\nName : b\nIndex : 3\nName : c\nIndex : 4\nName : Windows 11 Education\n");
                Is(WinDownload.EditionsToKeep(only, true).SequenceEqual(new[] { 4 }), "repli si ni Famille ni Pro");
            });
        }

        static void MultibootTests(string tmp)
        {
            Line("Multiboot");
            T("la vérification USB de Ventoy n'est jamais désactivée", () =>
            {
                Is(Multiboot.InstallArgs(3, false) == "VTOYCLI /I /PhyDrive:3", Multiboot.InstallArgs(3, false));
                Is(Multiboot.InstallArgs(2, true) == "VTOYCLI /I /PhyDrive:2 /GPT", Multiboot.InstallArgs(2, true));
                Is(Multiboot.InstallArgs(1, true).IndexOf("NOUSBCheck", StringComparison.OrdinalIgnoreCase) < 0, "vérification coupée");
            });
            T("recherche de Ventoy et des clés existantes, sans rien installer", () =>
            {
                var exe = Multiboot.FindVentoy();
                var keys = Multiboot.ExistingKeys();
                Line("        Ventoy : " + (exe ?? "absent") + " ; clés : " + keys.Count);
                Is(keys.All(k => k[0] != (Environment.GetEnvironmentVariable("SystemDrive") ?? "C:")[0]), "disque système vu comme clé Ventoy");
            });
            var src = Path.Combine(tmp, "mb-src"); var dst = Path.Combine(tmp, "mb-dst");
            Directory.CreateDirectory(src); Directory.CreateDirectory(dst);
            var a = Path.Combine(src, "a.iso"); var b = Path.Combine(src, "b é.iso");
            var da = new byte[5 << 20]; new Random(1).NextBytes(da);
            File.WriteAllBytes(a, da); File.WriteAllBytes(b, new byte[1234]);
            T("copie de plusieurs images, tailles contrôlées", () =>
            {
                Multiboot.CopyImages(dst, new[] { a, b }, new Job());
                Is(File.ReadAllBytes(Path.Combine(dst, "a.iso")).SequenceEqual(da), "a");
                Is(new FileInfo(Path.Combine(dst, "b é.iso")).Length == 1234, "b");
            });
            T("place insuffisante : refus avant de copier", () =>
            {
                var d = Path.Combine(tmp, "mb-full"); Directory.CreateDirectory(d);
                Throws<IOException>(() => Multiboot.CopyImages(d, new[] { a }, new Job(), 10), "place");
                Is(!File.Exists(Path.Combine(d, "a.iso")), "copie commencée");
            });
            T("annulation : pas d'image tronquée sur la clé", () =>
            {
                var d = Path.Combine(tmp, "mb-can"); Directory.CreateDirectory(d);
                var cts = new Job();
                var big = Path.Combine(src, "c.iso"); File.WriteAllBytes(big, new byte[8 << 20]);
                cts.OnProgress += p => { if (p > 0) cts.Cancel(); };
                Throws<OperationCanceledException>(() => Multiboot.CopyImages(d, new[] { big }, cts), "annulation");
                Is(!File.Exists(Path.Combine(d, "c.iso")), "image tronquée restée");
            });
        }

        /// <summary>Ajouts de la version 26.11 : recherche, compteurs, catalogue étendu, mesures.</summary>
        static void Ergonomics()
        {
            Line("Ergonomie et catalogue 26.11");
            T("numéro de version lisible", () =>
            {
                Is(Shell.VersionText(new Version(26, 11, 1, 0)) == "26.11.1", "26.11.1");
                Is(Shell.VersionText(new Version(26, 3, 0, 0)) == "26.3", "26.3");
                var v = System.Reflection.Assembly.GetExecutingAssembly().GetName().Version;
                Is(v.Major == 26 && v.Minor == 12 && v.Build == 1, "version compilée : " + v);
            });
            T("accord du pluriel", () =>
            {
                Is(Fmt.N(1, "réglage") == "1 réglage" && Fmt.N(3, "réglage") == "3 réglages", "simple");
                Is(Fmt.N(2, "programme superflu", "programmes superflus") == "2 programmes superflus", "pluriel irrégulier");
                Is(Fmt.N(1, "réglage", "affiché", "affichés") == "1 réglage affiché" && Fmt.N(5, "réglage", "affiché", "affichés") == "5 réglages affichés", "adjectif");
                Is(Fmt.When("pas une date") == "pas une date" && Fmt.When(null) == "", "date illisible conservée");
            });
            T("recherche d'un réglage : titre, description, catégorie, identifiant", () =>
            {
                var t = TweakCatalog.ById("priv.bing");
                Is(TweakCatalog.Matches(t, "bing") && TweakCatalog.Matches(t, "BING") && TweakCatalog.Matches(t, "  web "), "titre et description");
                Is(TweakCatalog.Matches(t, "confidentialité") && TweakCatalog.Matches(t, "priv.bing"), "catégorie et identifiant");
                Is(!TweakCatalog.Matches(t, "xyzzy") && TweakCatalog.Matches(t, "") && TweakCatalog.Matches(t, null), "vide et absent");
            });
            T("nouveaux réglages présents, bornés et absents des profils quand ils sont contestés", () =>
            {
                foreach (var id in new[] { "perf.ntfsmem", "game.fso", "priv.consumer", "priv.wer", "ui.seconds", "ui.compact", "ui.recent", "ui.chat" })
                    Is(TweakCatalog.ById(id) != null, "absent : " + id);
                Is(TweakCatalog.ById("ui.chat").MaxBuild == 22630 && TweakCatalog.ById("ui.compact").MinBuild == 22000, "bornes de build");
                Is(TweakCatalog.ById("game.fso").Profiles == Prof.None && TweakCatalog.ById("perf.ntfsmem").Profiles == Prof.None, "réglages contestés hors profil");
                Is(TweakCatalog.All.Count >= 58, "catalogue : " + TweakCatalog.All.Count);
            });
            T("filtre des programmes de démarrage", () =>
            {
                var it = new StartupItem { Name = "Discord", Command = "\"C:\\Users\\x\\Discord\\Update.exe\" --processStart Discord.exe", Publisher = "Discord Inc." };
                Is(it.Matches("disc") && it.Matches("update.exe") && it.Matches("inc.") && it.Matches("") && !it.Matches("steam"), "correspondances");
                Is(!it.CanReveal, "programme inexistant signalé comme ouvrable");
            });
            T("programmes gourmands : classés, bornés, instances regroupées", () =>
            {
                var l = TopProcesses.Read(5);
                Is(l.Count > 0 && l.Count <= 5, "nombre " + l.Count);
                Is(l[0].Share == 100 && l.All(r => r.Share > 0 && r.Share <= 100), "part relative");
                for (int i = 1; i < l.Count; i++) Is(l[i].Bytes <= l[i - 1].Bytes, "ordre");
                Is(l.All(r => r.Count >= 1), "instances");
                Line("        " + string.Join(", ", l.Take(3).Select(r => r.Name + " " + r.MemText)));
            });
            T("nouveaux outils et libellé de l'entretien", () =>
            {
                var tools = Tools.Catalog();
                foreach (var id in new[] { "memtest", "energy", "store", "weekly" }) Is(tools.Any(t => t.Id == id), "outil absent : " + id);
                var w = tools.First(t => t.Id == "weekly");
                Is(Tools.WeeklyInstalled() ? w.Title.StartsWith("Retirer") : w.Title.StartsWith("Entretien"), "libellé : " + w.Title);
                Is(tools.First(t => t.Id == "memtest").Confirm != null, "le test mémoire demande confirmation");
            });
            T("dernier nettoyage lu dans l'historique", () =>
            {
                Is(Cleaner.LastCleanup() == null, "historique vide attendu");
                Store.AddHistory("clean", "Nettoyage", "12 Mo libérés");
                var last = Cleaner.LastCleanup();
                Is(last != null && last.Action == "12 Mo libérés", "entrée non retrouvée");
            });
            T("catalogue des logiciels : groupes connus, identifiants winget valides", () =>
            {
                var s = AppsCatalog.Software();
                Is(s.Count >= 46, "nombre " + s.Count);
                Is(s.All(x => PcProfiles.FilterSoftware(new[] { x.Id }).Count == 1 || x.Id.StartsWith("Microsoft.", StringComparison.Ordinal)), "identifiant refusé par le filtre");
                Is(s.Select(x => x.Group).Distinct().Count() >= 10, "groupes");
            });
        }

        /// <summary>Version 26.11.2 : mise à jour depuis GitHub et optimiseur de téléviseur. Aucun accès réseau, aucun téléviseur requis.</summary>
        static void TvAndUpdate(string tmp)
        {
            Line("Mise à jour depuis GitHub");
            T("numéros de version : lecture et comparaison", () =>
            {
                Is(Updater.ParseTag("v26.11.2").Equals(new Version(26, 11, 2, 0)) && Updater.ParseTag("26.3").Equals(new Version(26, 3, 0, 0)), "lecture");
                foreach (var bad in new[] { null, "", "latest", "v1", "v1.2.3.4", "v1.2-beta", "1.2.x", "v-1.2" }) Is(Updater.ParseTag(bad) == null, "accepté : " + bad);
                Is(Updater.IsNewer(new Version(26, 11, 3, 0), new Version(26, 11, 2, 0)) && Updater.IsNewer(new Version(26, 12, 0, 0), new Version(26, 11, 9, 0)), "plus récent");
                Is(!Updater.IsNewer(new Version(26, 11, 2, 0), new Version(26, 11, 2, 0)) && !Updater.IsNewer(new Version(26, 3, 0, 0), new Version(26, 11, 2, 0)) && !Updater.IsNewer(null, Updater.Current), "pas plus récent");
            });
            T("seul GitHub en HTTPS est accepté", () =>
            {
                Is(Updater.IsTrusted(new Uri("https://github.com/Paulow78/OptiWin/releases/download/v1.0.0/OptiTech.exe")), "github");
                Is(Updater.IsTrusted(new Uri("https://api.github.com/repos/x/y")) && Updater.IsTrusted(new Uri("https://release-assets.githubusercontent.com/x")), "api et fichiers");
                Is(!Updater.IsTrusted(new Uri("http://github.com/x")), "sans HTTPS");
                Is(!Updater.IsTrusted(new Uri("https://github.com.exemple.org/x")) && !Updater.IsTrusted(new Uri("https://fauxgithub.com/x")) && !Updater.IsTrusted(new Uri("https://githubusercontent.com.exemple.org/x")), "nom piégé");
            });
            const string Rel = "{\"tag_name\":\"v99.1.2\",\"name\":\"OptiTech 99.1.2\",\"draft\":false,\"prerelease\":false,\"html_url\":\"https://github.com/Paulow78/OptiWin/releases/tag/v99.1.2\","
                + "\"body\":\"## Dans cette version\\n- **Optimiser** : `mieux`\\n- Deux\\nTexte\\n- Trois\","
                + "\"assets\":[{\"name\":\"OptiTech.exe\",\"size\":700000,\"digest\":\"sha256:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA\",\"browser_download_url\":\"https://github.com/Paulow78/OptiWin/releases/download/v99.1.2/OptiTech.exe\"},"
                + "{\"name\":\"SHA256SUMS.txt\",\"size\":78,\"browser_download_url\":\"https://github.com/Paulow78/OptiWin/releases/download/v99.1.2/SHA256SUMS.txt\"}]}";
            T("release GitHub : lecture, fichiers, nouveautés", () =>
            {
                var u = Updater.ParseRelease(Rel);
                Is(u != null && u.VersionText == "99.1.2" && u.Size == 700000, "champs");
                Is(u.ExeUrl.EndsWith("/OptiTech.exe") && u.SumsUrl.EndsWith("/SHA256SUMS.txt") && u.Sha256 == new string('a', 64), "fichiers");
                Is(Updater.IsNewer(u.Version, Updater.Current), "plus récente");
                var h = Updater.Highlights(u.Notes, 2);
                Is(h == "•  Optimiser : mieux\n•  Deux", h);
            });
            T("release refusée : brouillon, préversion, fichier hébergé ailleurs, réponse illisible", () =>
            {
                Is(Updater.ParseRelease(Rel.Replace("\"draft\":false", "\"draft\":true")) == null, "brouillon");
                Is(Updater.ParseRelease(Rel.Replace("\"prerelease\":false", "\"prerelease\":true")) == null, "préversion");
                Is(Updater.ParseRelease(Rel.Replace("https://github.com/Paulow78/OptiWin/releases/download/v99.1.2/OptiTech.exe", "https://exemple.org/OptiTech.exe")) == null, "hôte étranger");
                Is(Updater.ParseRelease(Rel.Replace("v99.1.2\",\"name", "dernier\",\"name")) == null, "tag sans version");
                Is(Updater.ParseRelease("pas du json") == null && Updater.ParseRelease("[]") == null && Updater.ParseRelease("{}") == null, "illisible");
            });
            T("empreinte : lue dans SHA256SUMS.txt, exigée avant tout remplacement", () =>
            {
                var hash = new string('b', 64);
                Is(Updater.ParseSums(hash + "  OptiTech.exe\n", "OptiTech.exe") == hash, "format sha256sum");
                Is(Updater.ParseSums("x  autre.exe\r\n" + hash.ToUpperInvariant() + " *optitech.exe\r\n", "OptiTech.exe") == hash, "mode binaire, casse");
                Is(Updater.ParseSums("court  OptiTech.exe", "OptiTech.exe") == null && Updater.ParseSums("", "OptiTech.exe") == null && Updater.ParseSums(null, "x") == null, "invalide");
                var exe = Path.Combine(tmp, "maj.exe");
                var data = new byte[4096]; data[0] = (byte)'M'; data[1] = (byte)'Z';
                File.WriteAllBytes(exe, data);
                var good = Hashing.Sha256(exe, null);
                Updater.Verify(exe, good);
                Throws<InvalidDataException>(() => Updater.Verify(exe, new string('0', 64)), "empreinte fausse");
                var txt = Path.Combine(tmp, "pasexe.exe"); File.WriteAllBytes(txt, new byte[4096]);
                Throws<InvalidDataException>(() => Updater.Verify(txt, Hashing.Sha256(txt, null)), "pas un exécutable");
            });
            T("échange des exécutables : l'ancien est gardé, puis nettoyable", () =>
            {
                var cur = Path.Combine(tmp, "App.exe"); var fresh = Path.Combine(tmp, "App-new.exe");
                File.WriteAllText(cur, "ancien"); File.WriteAllText(fresh, "nouveau"); File.WriteAllText(cur + ".old", "reste d'avant");
                Updater.Swap(cur, fresh);
                Is(File.ReadAllText(cur) == "nouveau" && File.ReadAllText(cur + ".old") == "ancien" && !File.Exists(fresh), "échange");
                File.Delete(cur + ".old");
                Throws<FileNotFoundException>(() => Updater.Swap(cur, Path.Combine(tmp, "absent.exe")), "nouveau fichier absent");
                Is(File.ReadAllText(cur) == "nouveau" && !File.Exists(cur + ".old"), "retour arrière après échec");
            });
            T("les données de l'ancien nom (OptiWin) suivent, une seule fois", () =>
            {
                var a = Path.Combine(tmp, "mig", "OptiWin"); var b = Path.Combine(tmp, "mig", "OptiTech");
                Directory.CreateDirectory(a); File.WriteAllText(Path.Combine(a, "state.json"), "{}");
                Is(Paths.MigrateLegacy(a, b) && File.Exists(Path.Combine(b, "state.json")) && !Directory.Exists(a), "déplacement");
                Directory.CreateDirectory(a);
                Is(!Paths.MigrateLegacy(a, b) && Directory.Exists(a), "n'écrase jamais un dossier existant");
                Is(!Paths.MigrateLegacy(Path.Combine(tmp, "mig", "absent"), Path.Combine(tmp, "mig", "x")), "rien à déplacer");
            });

            Line("Téléviseur (sans téléviseur : lecture des réponses d'adb)");
            T("adresses et noms de paquets : rien ne peut se glisser dans une commande", () =>
            {
                foreach (var ok in new[] { "192.168.1.42", "192.168.1.42:5555", "tv-salon.local" }) Is(Adb.IsValidHost(ok), ok);
                foreach (var bad in new[] { "", null, "-s x", "192.168.1.1 & calc", "a;b", "a b", "192.168.1.1:abc", "$(x)", "a|b", "..\\x" }) Is(!Adb.IsValidHost(bad), "accepté : " + bad);
                Is(Adb.WithPort("192.168.1.42") == "192.168.1.42:5555" && Adb.WithPort("h:1234") == "h:1234", "port par défaut");
                Is(Adb.IsValidPackage("com.google.android.tvrecommendations") && Adb.IsValidPackage("tv.samba.ssm"), "paquets");
                foreach (var bad in new[] { "", null, "com", "com.x;reboot", "com.x y", "-f", "com..x", "com.x`id`", "com.x&&ls" }) Is(!Adb.IsValidPackage(bad), "accepté : " + bad);
            });
            T("lecture des réponses du téléviseur", () =>
            {
                var d = Adb.ParseDevices("* daemon started successfully\nList of devices attached\n192.168.1.42:5555\tdevice\nABC123\tunauthorized\n\n");
                Is(d.Count == 2 && d[0].Serial == "192.168.1.42:5555" && d[0].Ready && !d[1].Ready, "appareils");
                var p = TvOptimizer.ParsePackages("package:com.a.b\r\npackage:com.c.d\nWARNING: x\npackage:pas valide\npackage:com.a.b\n");
                Is(p.SequenceEqual(new[] { "com.a.b", "com.c.d" }), string.Join(",", p));
                var g = TvOptimizer.ParseGetprop("[ro.product.brand]: [xiaomi]\r\n[ro.product.model]: [MiTV-AXSO0]\n[ro.build.version.release]: [11]\n[vide]: []\n");
                Is(g["ro.product.brand"] == "xiaomi" && g["ro.product.model"] == "MiTV-AXSO0" && g["vide"] == "", "propriétés");
                long total, free;
                TvOptimizer.ParseDf("Filesystem     1K-blocks    Used Available Use% Mounted on\n/dev/block/dm-0  5935604 2101340   3702260  37% /data\n", out total, out free);
                Is(total == 5935604L * 1024 && free == 3702260L * 1024, "stockage");
                TvOptimizer.ParseDf("df: /data: No such file", out total, out free);
                Is(total == -1 && free == -1, "stockage illisible");
                Is(TvOptimizer.ParseMeminfo("MemTotal:        2012345 kB\nMemAvailable:     512000 kB\n", "MemAvailable") == 512000L * 1024 && TvOptimizer.ParseMeminfo("", "MemTotal") == -1, "mémoire");
                Is(TvOptimizer.ParseHome("priority=0 preferredOrder=0\ncom.google.android.tvlauncher/.MainActivity\n") == "com.google.android.tvlauncher" && TvOptimizer.ParseHome("No activity found") == null, "lanceur");
                Is(new TvInfo { Brand = "xiaomi", Model = "MiTV 4", Serial = "AB:12/34" }.Id == "ab1234" && new TvInfo { Brand = "sony", Model = "X90" }.Id == "sony-x90", "identifiant");
            });
            T("catalogue TV : noms valides, sans doublon, jamais un composant protégé", () =>
            {
                var c = TvOptimizer.Catalog();
                Is(c.Count >= 35 && c.Select(x => x.Package).Distinct().Count() == c.Count, "doublons");
                foreach (var i in c)
                {
                    Is(Adb.IsValidPackage(i.Package.TrimEnd('.')), "nom : " + i.Package);
                    Is(!TvOptimizer.IsProtected(i.Package.TrimEnd('.')) && !TvOptimizer.IsProtected(i.Package + "x"), "protégé au catalogue : " + i.Package);
                    Is(!string.IsNullOrWhiteSpace(i.Label) && !string.IsNullOrWhiteSpace(i.Group), "texte : " + i.Package);
                }
                foreach (var keep in new[] { "com.google.android.gms", "com.android.vending", "com.google.android.apps.mediashell", "com.google.android.tvlauncher", "com.google.android.apps.tv.launcherx",
                    "com.android.tv.settings", "com.android.providers.tv", "com.droidlogic.tv.settings", "com.mediatek.tv.oneworld.tvcenter", "com.xiaomi.mitv.updateservice", "com.android.systemui", "" })
                    Is(TvOptimizer.IsProtected(keep), "non protégé : " + keep);
                Is(c.Where(x => x.Group == TvOptimizer.GVoice).All(x => !x.Recommended), "assistant vocal coché d'office");
            });
            T("plan TV : seulement ce qui est présent, jamais le lanceur en service", () =>
            {
                var installed = new[] { "com.google.android.tvrecommendations", "com.netflix.ninja", "com.google.android.gms", "com.inconnu.app", "com.nielsen.audience", "com.xm.webcontent", "pas valide" };
                var plan = TvOptimizer.BuildPlan(installed, "com.xm.webcontent");
                Is(plan.Select(i => i.Package).OrderBy(x => x).SequenceEqual(new[] { "com.google.android.tvrecommendations", "com.netflix.ninja", "com.nielsen.audience" }), string.Join(",", plan.Select(i => i.Package)));
                Is(plan.First(i => i.Package == "com.netflix.ninja").Selected == false && plan.First(i => i.Package == "com.google.android.tvrecommendations").Selected, "présélection");
                Is(plan[0].Group == TvOptimizer.GAds, "ordre des groupes");
                Is(TvOptimizer.BuildPlan(new string[0], null).Count == 0, "téléviseur vide");
            });
            T("ce qui a été coupé est mémorisé par téléviseur", () =>
            {
                Is(TvOptimizer.DisabledByUs("tv-test").Count == 0, "vide au départ");
                Store.SetSetting("tv.off.tv-test", "com.a.b,com.c.d,pas valide,com.a.b");
                Is(TvOptimizer.DisabledByUs("tv-test").SequenceEqual(new[] { "com.a.b", "com.c.d" }) && TvOptimizer.DisabledByUs("autre").Count == 0, "lecture");
                Store.SetSetting("tv.off.tv-test", null);
                Is(TvOptimizer.LabelOf("com.netflix.ninja") == "Netflix" && TvOptimizer.LabelOf("com.inconnu") == "com.inconnu", "libellés");
            });
            T("recherche sur le réseau : seulement des adresses du réseau local", () =>
            {
                var t = Adb.ScanTargets();
                Is(t.Count <= 254 * 16, "nombre " + t.Count);
                Is(t.All(ip => { var b = ip.GetAddressBytes(); return b.Length == 4 && b[3] != 0 && b[3] != 255; }), "adresses");
            });
        }

        static void Rescue(string tmp)
        {
            Line("Kit de secours");
            var text = RescueKit.ScriptText;
            T("script lisible par cmd : sans accent, fins de ligne CRLF", () =>
            {
                Is(text.All(c => c < 128), "caractère non ASCII");
                Is(!Regex.IsMatch(text, "(?<!\r)\n"), "fin de ligne LF");
            });
            T("toutes les destinations existent", () =>
            {
                var labels = new HashSet<string>(Regex.Matches(text, @"(?m)^:(\w+)").Cast<Match>().Select(m => m.Groups[1].Value), StringComparer.OrdinalIgnoreCase);
                var targets = Regex.Matches(text, @"(?i)\b(?:goto|call)\s+:?(\w+)").Cast<Match>().Select(m => m.Groups[1].Value).Where(x => !x.Equals("eof", StringComparison.OrdinalIgnoreCase)).Distinct();
                foreach (var x in targets) Is(labels.Contains(x), "étiquette absente : " + x);
            });
            T("aucune commande destructrice", () =>
            {
                foreach (var bad in new[] { @"\bformat\b", @"\bdel\b", @"\berase\b", @"\brd\b", @"\brmdir\b", @"\bclean\b", @"/MIR\b", @"/PURGE\b", @"/MOVE\b", @"\breg\s+delete\b" })
                    Is(!Regex.IsMatch(text.Replace("/Cleanup-Image", ""), "(?m)^(?!rem|echo| *echo).*" + bad, RegexOptions.IgnoreCase), bad);
            });
            T("chaque réparation demande confirmation", () =>
            {
                foreach (var cmd in new[] { "chkdsk ", "sfc /scannow", "dism /Image", "bcdboot ", "robocopy " })
                {
                    var i = text.IndexOf(Environment.NewLine + cmd, StringComparison.OrdinalIgnoreCase);
                    Is(i > 0, "commande absente : " + cmd);
                    var before = text.Substring(Math.Max(0, i - 200), Math.Min(200, i));
                    Is(before.Contains("call :confirm"), "pas de confirmation avant " + cmd);
                }
            });
            T("écriture du kit, et détection réelle de Windows sans rien modifier", () =>
            {
                var d = Path.Combine(tmp, @"key\OptiTech\Secours");
                RescueKit.WriteTo(d);
                Is(File.Exists(Path.Combine(d, "secours.cmd")) && File.ReadAllText(Path.Combine(d, "LISEZMOI.txt")).Contains("Maj + F10"), "fichiers");
                var o = new List<string>();
                var code = Proc.Run("cmd.exe", "/c \"\"" + Path.Combine(d, "secours.cmd") + "\" --check\"", l => o.Add(l));
                Is(code == 0, "code " + code);
                var sys = (Environment.GetEnvironmentVariable("SystemDrive") ?? "C:").Substring(0, 1);
                var found = o.FirstOrDefault(x => x.StartsWith("WINDOWS_TROUVES:"));
                Is(found != null && found.Contains(sys), "Windows non détecté : " + string.Join(" | ", o));
                Line("        " + string.Join("  ", o));
            });
        }

        /// <summary>Version 26.11.3 : palette, mode léger, mises à jour winget, gros fichiers, réseau, plantages et optimisations.</summary>
        static void Modern26113(string tmp)
        {
            Line("Version 26.11.3 : fluidité et nouvelles fonctionnalités");
            T("regroupement des écritures state.json (BeginBatch/EndBatch)", () =>
            {
                var path = Path.Combine(Paths.Data, "state.json");
                Store.SetSetting("batch.init", "1");
                var t0 = File.GetLastWriteTimeUtc(path);
                Store.BeginBatch();
                try
                {
                    Store.SetSetting("batch.a", "alpha");
                    Store.SetSetting("batch.b", "beta");
                }
                finally { Store.EndBatch(); }
                Is(Store.Setting("batch.a") == "alpha" && Store.Setting("batch.b") == "beta", "valeurs en mémoire");
                var raw = File.ReadAllText(path, Encoding.UTF8);
                Is(raw.Contains("batch.a") && raw.Contains("batch.b"), "écrites à la fin du lot");
                Is(File.GetLastWriteTimeUtc(path) >= t0, "horodatage");
            });
            T("palette de commandes : recherche multi-mots insensible à la casse", () =>
            {
                var e = new PaletteEntry { Kind = "Confidentialité", Title = "Alléger Microsoft Edge", Sub = "Barre latérale et télémétrie", Keywords = "priv.edge_extras" };
                Is(e.Matches("") && e.Matches("edge") && e.Matches("edge barre") && e.Matches("CONFIDENTIALITÉ edge"), "correspondances");
                Is(e.Matches("priv.edge_extras"), "mots-clés");
                Is(!e.Matches("edge firefox") && !e.Matches("xyz"), "exclusions");
            });
            T("lecture du tableau « winget upgrade » (français et anglais, identifiants filtrés)", () =>
            {
                const string fr =
                    "Nom                           ID                       Version   Disponible Source\r\n" +
                    "----------------------------------------------------------------------------------\r\n" +
                    "7-Zip 24.08                   7zip.7zip                24.08     24.09      winget\r\n" +
                    "Mozilla Firefox               Mozilla.Firefox          132.0     133.0      winget\r\n" +
                    "Mozilla Firefox               Mozilla.Firefox          132.0     133.0      winget\r\n" +
                    "Piège                         bad;id                   1.0       2.0        winget\r\n" +
                    "2 mises à niveau disponibles.\r\n";
                var u = AppsCatalog.ParseWingetUpgrades(fr);
                Is(u.Count == 2, "nombre : " + u.Count);
                Is(u[0].Id == "7zip.7zip" && u[0].Current == "24.08" && u[0].Available == "24.09" && u[0].Selected, "7-Zip");
                Is(u[1].Id == "Mozilla.Firefox" && u[1].VersionSummary.Contains("133.0"), "Firefox");
                Is(AppsCatalog.ParseWingetUpgrades("Aucun package installé n'a de mise à jour.").Count == 0, "vide");
            });
            T("catalogue des logiciels étendu (>= 52) et identifiants valides", () =>
            {
                var s = AppsCatalog.Software();
                Is(s.Count >= 52, "nombre : " + s.Count);
                foreach (var id in new[] { "LocalSend.LocalSend", "LibreWolf.LibreWolf", "dotPDN.PaintDotNet", "BlenderFoundation.Blender", "RustDesk.RustDesk", "WinSCP.WinSCP" })
                    Is(s.Any(x => x.Id == id), "absent : " + id);
            });
            T("nouveaux réglages 26.11.3 présents et bornés", () =>
            {
                foreach (var id in new[] { "perf.throttling", "game.vrr", "priv.edge_extras", "priv.clipboard", "ui.sync_ads", "ui.gallery", "ui.shake", "ui.verbose_boot" })
                    Is(TweakCatalog.ById(id) != null, "absent : " + id);
                Is(TweakCatalog.ById("ui.gallery").MinBuild == 22631 && TweakCatalog.ById("game.vrr").MinBuild == 22621, "bornes de build");
                Is(TweakCatalog.All.Count >= 66, "catalogue : " + TweakCatalog.All.Count);
            });
            T("nouveaux outils et catégorie de nettoyage d'applications présents", () =>
            {
                var tools = Tools.Catalog();
                foreach (var id in new[] { "spooler", "netdiag", "license" }) Is(tools.Any(t => t.Id == id), "outil absent : " + id);
                var cats = Cleaner.BuildCatalog();
                Is(cats.Any(c => c.Id == "apps.cache"), "apps.cache absent");
            });
            T("analyseur d'espace : extraction des plus gros fichiers", () =>
            {
                var root = new DirNode { Name = "C:\\", FullPath = "C:\\", Size = 500L << 20 };
                var sub = new DirNode { Name = "Video", FullPath = "C:\\Video", Size = 400L << 20, Parent = root };
                sub.Kids.Add(new DirNode { Name = "film.mkv", FullPath = "C:\\Video\\film.mkv", IsFile = true, Size = 300L << 20, Parent = sub });
                sub.Kids.Add(new DirNode { Name = "4 petits fichiers", FullPath = "C:\\Video", IsFile = true, IsLooseGroup = true, Size = 100L << 20, Parent = sub });
                root.Kids.Add(sub);
                root.Kids.Add(new DirNode { Name = "iso.iso", FullPath = "C:\\iso.iso", IsFile = true, Size = 100L << 20, Parent = root });
                var top = DiskAnalyzer.TopFiles(root, 10);
                Is(top.Count == 2 && top[0].Name == "film.mkv" && top[0].Share == 100 && top[0].SubPath == "C:\\Video", "ordre et chemin");
                Is(top[1].Name == "iso.iso", "second fichier");
            });
            T("vitesse réseau formatée et lecture des cartes actives", () =>
            {
                Is(NetworkSnapshot.FormatSpeed(1000000000L) == "1 Gbit/s", "1 Gbit/s");
                Is(NetworkSnapshot.FormatSpeed(2500000000L) == "2,5 Gbit/s", "2,5 Gbit/s");
                Is(NetworkSnapshot.FormatSpeed(866000000L) == "866 Mbit/s", "866 Mbit/s");
                Is(NetworkSnapshot.FormatSpeed(0).Contains("inconnue"), "0");
                var nics = NetworkSnapshot.Read();
                Is(nics != null, "liste");
            });
            T("lecture des événements d'arrêts imprévus et écrans bleus", () =>
            {
                var bsod = "<Event xmlns='http://schemas.microsoft.com/win/2004/08/events/event'><System><EventID>1001</EventID><TimeCreated SystemTime='2026-11-20T10:00:00Z'/></System><EventData><Data Name='param1'>0x000000ef (0x1, 0x2)</Data></EventData></Event>";
                var r1 = CrashReader.ParseEventXml(bsod);
                Is(r1 != null && r1.Level == "bad" && r1.Detail.Contains("0x000000ef"), "BSOD 1001");
                var kp = "<Event xmlns='http://schemas.microsoft.com/win/2004/08/events/event'><System><EventID>41</EventID><TimeCreated SystemTime='2026-11-21T10:00:00Z'/></System><EventData><Data Name='BugcheckCode'>0</Data></EventData></Event>";
                var r2 = CrashReader.ParseEventXml(kp);
                Is(r2 != null && r2.Level == "warn" && r2.Detail.Contains("Kernel-Power 41"), "Kernel-Power 41");
                var kpBug = kp.Replace(">0<", ">239<");
                var r3 = CrashReader.ParseEventXml(kpBug);
                Is(r3 != null && r3.Level == "bad" && r3.Detail.Contains("0xEF"), "Kernel-Power avec bugcheck");
                Is(CrashReader.ParseEventXml("<Event xmlns='http://schemas.microsoft.com/win/2004/08/events/event'><System><EventID>99</EventID></System></Event>") == null, "autre événement ignoré");
            });
            T("mémoire système en un seul appel et identifiants DNS distincts", () =>
            {
                int pct; long used, total;
                Is(SysInfo.ReadMemory(out pct, out used, out total) && total > 0 && used > 0 && pct >= 0 && pct <= 100, "ReadMemory");
                var q1 = Dns.BuildQuery("www.microsoft.com");
                var q2 = Dns.BuildQuery("www.microsoft.com");
                Is(q1[0] != q2[0] || q1[1] != q2[1], "ID DNS identiques");
            });
            T("mode léger mémorisé et rétabli", () =>
            {
                Ui.Lightweight = true;
                Is(Ui.Lightweight, "activé");
                Ui.Lightweight = false;
                Is(!Ui.Lightweight, "désactivé");
            });
        }

        /// <summary>Version 26.11.4 : Android TV étendu, smartphone Android, automatisation nettoyage, doublons, alimentation.</summary>
        static void Modern26114(string tmp)
        {
            Line("Version 26.11.4 : TV étendu, téléphone Android, automatisation et outils");
            T("ADB : validation code d'appairage, DNS privé, animations, touches et IP Wi-Fi", () =>
            {
                Is(Adb.IsValidPairCode("123456") && !Adb.IsValidPairCode("12345") && !Adb.IsValidPairCode("12345a"), "code 6 chiffres");
                Is(Adb.IsValidDnsHost("dns.adguard-dns.com") && Adb.IsValidDnsHost("one.one.one.one") && !Adb.IsValidDnsHost("bad;cmd") && !Adb.IsValidDnsHost("localhost"), "DNS privé");
                Is(Adb.IsValidAnimScale("0.5") && Adb.IsValidAnimScale("0.25") && Adb.IsValidAnimScale("0") && !Adb.IsValidAnimScale("99"), "animations");
                Is(Adb.IsValidRemoteKey(3) && Adb.IsValidRemoteKey(24) && !Adb.IsValidRemoteKey(999), "touches");
                Is(Adb.ParseWifiIp("192.168.1.0/24 dev wlan0 proto kernel scope link src 192.168.1.48") == "192.168.1.48", "ip route");
                Is(Adb.ParseWifiIp("inet 10.0.0.22/24 brd 10.0.0.255 scope global wlan0") == "10.0.0.22", "ip addr");
                Is(Adb.ParseWifiIp("inet 127.0.0.1/8 scope host lo") == null, "loopback ignoré");
            });
            T("catalogue TV étendu (>= 60), sans paquet protégé ni doublon", () =>
            {
                var cat = TvOptimizer.Catalog();
                Is(cat.Count >= 60, "nombre : " + cat.Count);
                Is(cat.Select(c => c.Package).Distinct(StringComparer.OrdinalIgnoreCase).Count() == cat.Count, "doublon dans le catalogue TV");
                foreach (var c in cat)
                {
                    var probe = c.Package.EndsWith(".") ? c.Package + "test" : c.Package;
                    Is(Adb.IsValidPackage(probe), "paquet invalide : " + c.Package);
                    Is(!TvOptimizer.IsProtected(probe), "paquet protégé dans le catalogue TV : " + c.Package);
                }
            });
            T("catalogue smartphone Android (>= 80), aucun composant vital proposé", () =>
            {
                var cat = PhoneOptimizer.Catalog();
                Is(cat.Count >= 80, "nombre : " + cat.Count);
                Is(cat.Select(c => c.Package).Distinct(StringComparer.OrdinalIgnoreCase).Count() == cat.Count, "doublon dans le catalogue téléphone");
                foreach (var c in cat)
                {
                    var probe = c.Package.EndsWith(".") ? c.Package + "test" : c.Package;
                    Is(Adb.IsValidPackage(probe), "paquet invalide : " + c.Package);
                    Is(!PhoneOptimizer.IsProtected(probe), "paquet protégé dans le catalogue téléphone : " + c.Package);
                }
                foreach (var vital in new[] { "com.android.phone", "com.android.systemui", "com.android.vending", "com.google.android.gms", "com.android.settings", "com.google.android.dialer" })
                    Is(PhoneOptimizer.IsProtected(vital), "vital non protégé : " + vital);
            });
            T("téléphone : lecture batterie, résolution, plan filtré et mémoire réversible", () =>
            {
                int lvl = 0; double temp = 0; string health = "", st = "";
                PhoneOptimizer.ParseBattery("Current Battery Service state:\n  level: 84\n  temperature: 315\n  health: 2\n  status: 3\n", out lvl, out temp, out health, out st);
                Is(lvl == 84 && Math.Abs(temp - 31.5) < 0.01 && health == "Bonne" && st == "Sur batterie", lvl + " " + temp + " " + health + " " + st);
                Is(PhoneOptimizer.ParseResolution("Physical size: 1080x2400") == "1080x2400", "résolution");

                var installed = new[] { "com.miui.msa.global", "com.facebook.system", "com.facebook.katana", "com.android.vending", "com.custom.launcher", "com.samsung.android.app.spage" };
                var plan = PhoneOptimizer.BuildPlan(installed, "com.samsung.android.app.spage");
                Is(plan.Any(i => i.Package == "com.miui.msa.global" && i.Selected), "MSA recommandé");
                Is(plan.Any(i => i.Package == "com.facebook.katana" && !i.Selected), "Facebook optionnel");
                Is(!plan.Any(i => i.Package == "com.android.vending" || i.Package == "com.samsung.android.app.spage"), "protégé et lanceur exclus");

                Store.SetSetting("phone.off.p-test", "com.miui.msa.global,u:com.facebook.system,invalide");
                var mem = PhoneOptimizer.DisabledByUs("p-test");
                Is(mem.Count == 2 && !mem[0].WasUninstalled && mem[1].WasUninstalled && mem[1].Package == "com.facebook.system", "mémoire u:");
                Store.SetSetting("phone.off.p-test", null);
            });
            T("automatisation du nettoyage : persistance et XML accepté par Windows pour chaque rythme", () =>
            {
                var orig = MaintenanceSchedule.Load();
                try
                {
                    var custom = new MaintenanceSchedule
                    {
                        Frequency = "biweekly",
                        DayOfWeek = 3,
                        Hour = 19,
                        StartWhenAvailable = true,
                        SkipOnBattery = false,
                        Categories = new List<string> { "temp.user", "browsers", "recycle", "winold" }
                    };
                    custom.Save();
                    var back = MaintenanceSchedule.Load();
                    Is(back.Frequency == "biweekly" && back.DayOfWeek == 3 && back.Hour == 19 && !back.SkipOnBattery, "persistance");
                    Is(back.SafeCategories().SequenceEqual(new[] { "temp.user", "browsers" }), "catégories définitives filtrées");

                    dynamic svc = Activator.CreateInstance(Type.GetTypeFromProgID("Schedule.Service"));
                    svc.Connect();
                    foreach (var freq in new[] { "daily", "weekly", "biweekly", "monthly", "logon" })
                    {
                        var sc = new MaintenanceSchedule { Frequency = freq, DayOfWeek = 2, DayOfMonth = 15, Hour = 10 };
                        dynamic def = svc.NewTask(0);
                        def.XmlText = sc.BuildXml(Paths.Exe);
                        Is(sc.SummaryText().Length > 0, "résumé " + freq);
                    }
                }
                finally { orig.Save(); }
            });
            T("détecteur de doublons : repère les vrais doublons sans rien modifier", () =>
            {
                var dir = Path.Combine(tmp, "dups");
                Directory.CreateDirectory(dir);
                var sub = Path.Combine(dir, "sous");
                Directory.CreateDirectory(sub);
                var payload = Encoding.UTF8.GetBytes(new string('A', 4096));
                var other = Encoding.UTF8.GetBytes(new string('B', 4096));
                File.WriteAllBytes(Path.Combine(dir, "a.bin"), payload);
                File.WriteAllBytes(Path.Combine(sub, "a-copie.bin"), payload);
                File.WriteAllBytes(Path.Combine(dir, "different.bin"), other);
                File.WriteAllBytes(Path.Combine(dir, "petit.bin"), new byte[10]);

                var r = DuplicateFinder.Scan(dir, 1024, CancellationToken.None, null);
                Is(r.GroupCount == 1 && r.Rows.Count == 2 && r.WastedBytes == 4096, "résultat : " + r.GroupCount + " / " + r.Rows.Count + " / " + r.WastedBytes);
                Is(File.Exists(Path.Combine(dir, "a.bin")) && File.Exists(Path.Combine(sub, "a-copie.bin")), "lecture seule respectée");
            });
            T("modes d'alimentation Windows : lecture powercfg /list", () =>
            {
                const string sample =
                    "Modes de gestion de l'alimentation existants (* actif)\r\n" +
                    "-----------------------------------\r\n" +
                    "GUID du mode de gestion de l'alimentation : 381b4222-f694-41f0-9685-ff5bb260df2e  (Usage normal) *\r\n" +
                    "GUID du mode de gestion de l'alimentation : 8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c  (Performances élevées)\r\n";
                var list = PowerPlans.ParseList(sample);
                Is(list.Count == 2 && list[0].IsActive && !list[1].IsActive && list[1].Name == "Performances élevées", "parse");
            });
            T("ADB : vérification hôte officiel Google et détection locale dans Paths.Data", () =>
            {
                Is(Adb.IsTrustedGoogleUri(new Uri("https://dl.google.com/android/repository/platform-tools-latest-windows.zip")), "dl.google.com");
                Is(Adb.IsTrustedGoogleUri(new Uri("https://redirector.gvt1.com/edgedl/android/platform-tools.zip")), "gvt1.com");
                Is(!Adb.IsTrustedGoogleUri(new Uri("http://dl.google.com/a.zip")), "http refusé");
                Is(!Adb.IsTrustedGoogleUri(new Uri("https://evil.example.com/dl.google.com/a.zip")), "hôte étranger refusé");
                var ptDir = Path.Combine(Paths.Data, "platform-tools");
                Directory.CreateDirectory(ptDir);
                var fakeAdb = Path.Combine(ptDir, "adb.exe");
                File.WriteAllText(fakeAdb, "");
                try { Is(string.Equals(Adb.Find(), fakeAdb, StringComparison.OrdinalIgnoreCase), "détection locale"); }
                finally { try { File.Delete(fakeAdb); Directory.Delete(ptDir, true); } catch { } }
            });
        }

        /// <summary>Version 26.12.1 : glassmorphisme adaptatif, batteries sans fil, personnalisation, outils GitHub, UAD-NG, Shield TV, Hop.</summary>
        static void Modern26121(string tmp)
        {
            Line("Version 26.12.1");
            T("glassmorphisme adaptatif : extraction de palette 4 quadrants et HSV", () =>
            {
                // Image 4x4 BGRA32 teintée bleu-cyan vif
                var px = new byte[4 * 4 * 4];
                for (int i = 0; i < px.Length; i += 4) { px[i] = 240; px[i + 1] = 175; px[i + 2] = 35; px[i + 3] = 255; }
                var darkPal = WallpaperTheme.ExtractPalette(px, 4, 4, true);
                var lightPal = WallpaperTheme.ExtractPalette(px, 4, 4, false);
                Is(darkPal.Accent.B > darkPal.Accent.R, "accent bleu-cyan sombre");
                Is(lightPal.Accent.B > lightPal.Accent.R, "accent bleu-cyan clair");
                double h, s, v;
                WallpaperTheme.RgbToHsv(darkPal.Accent, out h, out s, out v);
                var back = WallpaperTheme.HsvToRgb(h, s, v);
                Is(Math.Abs(back.R - darkPal.Accent.R) <= 2 && Math.Abs(back.G - darkPal.Accent.G) <= 2 && Math.Abs(back.B - darkPal.Accent.B) <= 2, "HSV aller-retour");
                foreach (var mode in new[] { "nebula", "emerald", "sapphire", "amethyst" })
                    Is(WallpaperTheme.PresetPalette(mode, true).SourceLabel.Length > 0, "préréglage " + mode);
            });
            T("batteries sans fil : détection et classification", () =>
            {
                Is(WirelessBattery.LevelForPercent(90) == "ok" && WirelessBattery.LevelForPercent(22) == "warn" && WirelessBattery.LevelForPercent(10) == "bad", "niveaux");
                Is(WirelessBattery.XInputLevelToPercent(0) == 5 && WirelessBattery.XInputLevelToPercent(3) == 100, "XInput");
                Is(WirelessBattery.GuessKind("MX Master 3S") == "Souris" && WirelessBattery.GuessKind("WH-1000XM5") == "Audio" && WirelessBattery.GuessKind("Xbox Wireless Controller") == "Manette", "catégories");
                Is(WirelessBattery.CleanDeviceName("AirPods Pro Hands-Free AG Audio") == "AirPods Pro", "nettoyage nom");
                var live = WirelessBattery.ReadAll();
                Is(live != null && live.All(d => d.Percent >= 0 && d.Percent <= 100), "lecture native sans erreur");
            });
            T("outils GitHub : parsing JSON et choix d'APK selon ABI", () =>
            {
                const string sample = "{\"tag_name\":\"v2.4.1\",\"assets\":["
                    + "{\"name\":\"app-debug.apk\",\"size\":100,\"browser_download_url\":\"https://github.com/x/y/releases/download/v2.4.1/app-debug.apk\"},"
                    + "{\"name\":\"app-arm64-v8a-fdroid.apk\",\"size\":100,\"browser_download_url\":\"https://github.com/x/y/releases/download/v2.4.1/app-arm64-v8a-fdroid.apk\"},"
                    + "{\"name\":\"app-armeabi-v7a-release.apk\",\"size\":200,\"browser_download_url\":\"https://github.com/x/y/releases/download/v2.4.1/app-armeabi-v7a-release.apk\"},"
                    + "{\"name\":\"app-arm64-v8a-release.apk\",\"size\":300,\"browser_download_url\":\"https://github.com/x/y/releases/download/v2.4.1/app-arm64-v8a-release.apk\"}]}";
                var rel = GitHubTools.ParseReleaseJson(sample);
                Is(rel.Tag == "v2.4.1" && rel.Assets.Count == 4, "parse release");
                var arm64 = GitHubTools.PickApkAsset(rel.Assets, "arm64-v8a", "-release.apk");
                var arm32 = GitHubTools.PickApkAsset(rel.Assets, "armeabi-v7a", "-release.apk");
                Is(arm64 != null && arm64.Name == "app-arm64-v8a-release.apk", "arm64");
                Is(arm32 != null && arm32.Name == "app-armeabi-v7a-release.apk", "arm32");
                Is(GitHubTools.PhoneFossApps().Count >= 5 && GitHubTools.TvFossApps().Count >= 3, "catalogues FOSS");
            });
            T("recherche winget (UniGetUI) et packs rapides", () =>
            {
                const string sample =
                    "Nom                           ID                             Version   Correspondance\r\n" +
                    "-------------------------------------------------------------------------------------\r\n" +
                    "Microsoft PowerToys           Microsoft.PowerToys            0.89.0    Tag: tools\r\n" +
                    "TranslucentTB                 CharlesMilette.TranslucentTB   2026.4\r\n" +
                    "Invalide                      pas;un;id                      1.0\r\n";
                var hits = AppsCatalog.ParseWingetSearch(sample);
                Is(hits.Count == 2 && hits[0].Id == "Microsoft.PowerToys" && hits[1].Id == "CharlesMilette.TranslucentTB", "hits : " + hits.Count);
                Is(AppsCatalog.QuickPackIds("essentials").Length >= 4 && AppsCatalog.QuickPackIds("personalize").Length >= 4, "packs rapides");
            });
            T("nouveaux réglages 26.12.1 (Win11Debloat, WinUtil, Productivité)", () =>
            {
                foreach (var id in new[] { "priv.spotlight", "priv.edge_ai", "ui.searchhide", "ui.start_morepins", "ui.nocombine", "ui.nobadges", "ui.accent_titlebar", "ui.alttab_windows", "ui.clipboard_history", "ui.fast_keyboard", "ui.snap_clean", "ui.fullpath_title", "ui.expand_folder", "ui.hide_home", "net.defer_features" })
                    Is(TweakCatalog.ById(id) != null, "absent : " + id);
                Is(TweakCatalog.All.Count >= 72, "total réglages : " + TweakCatalog.All.Count);
            });
            T("catalogues Android TV (Shield) et Smartphone (UAD-NG) étendus et sûrs", () =>
            {
                var tvCat = TvOptimizer.Catalog();
                Is(tvCat.Count >= 75, "TV : " + tvCat.Count);
                Is(tvCat.GroupBy(i => i.Package, StringComparer.OrdinalIgnoreCase).All(g => g.Count() == 1), "doublon TV");
                Is(tvCat.All(i => !TvOptimizer.IsProtected(i.Package)), "protégé TV");

                var phCat = PhoneOptimizer.Catalog();
                Is(phCat.Count >= 125, "Phone : " + phCat.Count);
                Is(phCat.GroupBy(i => i.Package, StringComparer.OrdinalIgnoreCase).All(g => g.Count() == 1), "doublon Phone");
                Is(phCat.All(i => !PhoneOptimizer.IsProtected(i.Package)), "protégé Phone");
                Is(phCat.All(i => i.Tier == PhoneOptimizer.TierRec || i.Tier == PhoneOptimizer.TierOpt || i.Tier == PhoneOptimizer.TierAdv), "tiers UAD-NG");
            });
        }

    }
}
