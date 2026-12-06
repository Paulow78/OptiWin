using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.IO.Compression;
using System.Linq;
using System.Net;
using System.Text;
using System.Web.Script.Serialization;
using System.Threading;

namespace OptiTech
{
    public sealed class GhAsset
    {
        public string Name;
        public string Url;
        public long Size;
    }

    public sealed class GhRelease
    {
        public string Tag = "";
        public List<GhAsset> Assets = new List<GhAsset>();
    }

    public sealed class AndroidRepoApp
    {
        public string Id { get; set; }
        public string Name { get; set; }
        public string Repo { get; set; }
        public string Desc { get; set; }
        public string Hint { get; set; }
        public string PreferredMatch;
    }

    /// <summary>
    /// Téléchargement sécurisé en HTTPS depuis les releases officielles GitHub :
    /// sert à installer en 1 clic les outils portables (scrcpy, BatteryHub, TranslucentTB, Flyoobe, Hop, UniGetUI)
    /// ainsi que les applications libres Android / Android TV (Shizuku, Canta, Obtainium, ReVanced, LocalSend, SmartTube, Jellyfin).
    /// </summary>
    public static class GitHubTools
    {
        public static List<AndroidRepoApp> PhoneFossApps()
        {
            return new List<AndroidRepoApp>
            {
                new AndroidRepoApp { Id = "shizuku", Name = "Shizuku", Repo = "RikkaApps/Shizuku", Desc = "Permet aux apps comme Canta d'utiliser les droits ADB sur le téléphone sans PC ni root.", Hint = "Requis pour Canta", PreferredMatch = "release.apk" },
                new AndroidRepoApp { Id = "canta", Name = "Canta", Repo = "samolego/Canta", Desc = "Débloatez n'importe quelle application directement depuis le téléphone (avec Shizuku).", Hint = "Liste UAD-NG intégrée", PreferredMatch = "release.apk" },
                new AndroidRepoApp { Id = "obtainium", Name = "Obtainium", Repo = "ImranR98/Obtainium", Desc = "Met à jour automatiquement toutes vos applications open-source directement depuis GitHub.", Hint = "Mises à jour directes", PreferredMatch = "-release.apk" },
                new AndroidRepoApp { Id = "revanced", Name = "ReVanced Manager", Repo = "ReVanced/revanced-manager", Desc = "Gestionnaire open-source de correctifs pour personnaliser vos applications Android.", Hint = "Gestionnaire officiel", PreferredMatch = "revanced-manager" },
                new AndroidRepoApp { Id = "localsend", Name = "LocalSend", Repo = "localsend/localsend", Desc = "Partage instantané de fichiers entre ce PC et votre smartphone en Wi-Fi local (façon AirDrop).", Hint = "Sans cloud", PreferredMatch = "android" },
            };
        }

        public static List<AndroidRepoApp> TvFossApps()
        {
            return new List<AndroidRepoApp>
            {
                new AndroidRepoApp { Id = "smarttube", Name = "SmartTube (Stable)", Repo = "yuliskov/SmartTube", Desc = "Lecteur YouTube libre pour Android TV sans publicité, avec SponsorBlock, 4K HDR et réglage de vitesse.", Hint = "Indispensable TV", PreferredMatch = "SmartTube_stable" },
                new AndroidRepoApp { Id = "jellyfin", Name = "Jellyfin pour Android TV", Repo = "jellyfin/jellyfin-androidtv", Desc = "Client officiel libre pour lire votre médiathèque Jellyfin (films, séries, musique) sur grand écran.", Hint = "Médiathèque libre", PreferredMatch = "-release.apk" },
                new AndroidRepoApp { Id = "localsend", Name = "LocalSend", Repo = "localsend/localsend", Desc = "Envoyez des APK, vidéos ou photos depuis le PC vers le téléviseur en Wi-Fi local, sans clé USB.", Hint = "Partage local", PreferredMatch = "android" },
            };
        }

        public static bool IsTrustedUrl(Uri u)
        {
            return Updater.IsTrusted(u);
        }

        public static GhRelease FetchLatestRelease(string ownerRepo, CancellationToken ct)
        {
            ServicePointManager.SecurityProtocol |= (SecurityProtocolType)3072;
            var url = "https://api.github.com/repos/" + ownerRepo + "/releases/latest";
            var u = new Uri(url);
            if (!IsTrustedUrl(u)) throw new InvalidOperationException("Hôte refusé : " + u.Host);
            var req = (HttpWebRequest)WebRequest.Create(u);
            req.Timeout = 15000; req.ReadWriteTimeout = 15000;
            req.UserAgent = "OptiTech";
            req.Accept = "application/vnd.github+json";
            using (ct.Register(() => { try { req.Abort(); } catch { } }))
            using (var r = (HttpWebResponse)req.GetResponse())
            {
                if (!IsTrustedUrl(r.ResponseUri)) throw new InvalidDataException("Redirection inattendue : " + r.ResponseUri.Host);
                using (var sr = new StreamReader(r.GetResponseStream(), Encoding.UTF8))
                    return ParseReleaseJson(sr.ReadToEnd());
            }
        }

        public static GhRelease ParseReleaseJson(string json)
        {
            var rel = new GhRelease();
            var d = new JavaScriptSerializer { MaxJsonLength = 4 << 20 }.DeserializeObject(json) as Dictionary<string, object>;
            if (d == null) return rel;
            object v;
            if (d.TryGetValue("tag_name", out v) && v is string) rel.Tag = (string)v;
            if (d.TryGetValue("assets", out v) && v is object[])
            {
                foreach (var raw in (object[])v)
                {
                    var a = raw as Dictionary<string, object>;
                    if (a == null) continue;
                    var name = a.ContainsKey("name") ? a["name"] as string : null;
                    var url = a.ContainsKey("browser_download_url") ? a["browser_download_url"] as string : null;
                    long sz = 0;
                    if (a.ContainsKey("size") && a["size"] != null) long.TryParse(a["size"].ToString(), out sz);
                    if (!string.IsNullOrEmpty(name) && !string.IsNullOrEmpty(url))
                        rel.Assets.Add(new GhAsset { Name = name, Url = url, Size = sz });
                }
            }
            return rel;
        }

        /// <summary>Sélectionne l'APK le mieux adapté à l'architecture CPU (ABI) de l'appareil Android connecté.</summary>
        public static GhAsset PickApkAsset(IEnumerable<GhAsset> assets, string abi, string preferredSubstring)
        {
            var apks = (assets ?? new GhAsset[0]).Where(a => a != null && a.Name != null
                && a.Name.EndsWith(".apk", StringComparison.OrdinalIgnoreCase)
                && a.Name.IndexOf("debug", StringComparison.OrdinalIgnoreCase) < 0
                && a.Name.IndexOf("fdroid", StringComparison.OrdinalIgnoreCase) < 0).ToList();
            if (apks.Count == 0) return null;
            if (apks.Count == 1) return apks[0];

            var pool = !string.IsNullOrEmpty(preferredSubstring)
                ? apks.Where(a => a.Name.IndexOf(preferredSubstring, StringComparison.OrdinalIgnoreCase) >= 0).ToList()
                : apks;
            if (pool.Count == 0) pool = apks;
            if (pool.Count == 1) return pool[0];

            var normAbi = (abi ?? "").ToLowerInvariant();
            if (normAbi.Contains("arm64"))
            {
                var hit = pool.FirstOrDefault(a => a.Name.IndexOf("arm64", StringComparison.OrdinalIgnoreCase) >= 0);
                if (hit != null) return hit;
            }
            if (normAbi.Contains("armeabi") || normAbi.Contains("arm32"))
            {
                var hit = pool.FirstOrDefault(a => a.Name.IndexOf("armeabi", StringComparison.OrdinalIgnoreCase) >= 0 || a.Name.IndexOf("arm32", StringComparison.OrdinalIgnoreCase) >= 0);
                if (hit != null) return hit;
            }
            if (normAbi.Contains("x86_64"))
            {
                var hit = pool.FirstOrDefault(a => a.Name.IndexOf("x86_64", StringComparison.OrdinalIgnoreCase) >= 0 || a.Name.IndexOf("x64", StringComparison.OrdinalIgnoreCase) >= 0);
                if (hit != null) return hit;
            }
            var univ = pool.FirstOrDefault(a => a.Name.IndexOf("universal", StringComparison.OrdinalIgnoreCase) >= 0);
            return univ ?? pool[0];
        }

        public static void DownloadAsset(string url, string destPath, long maxBytes, Job job)
        {
            ServicePointManager.SecurityProtocol |= (SecurityProtocolType)3072;
            var u = new Uri(url);
            if (!IsTrustedUrl(u)) throw new InvalidOperationException("Hôte de téléchargement refusé : " + u.Host);
            var req = (HttpWebRequest)WebRequest.Create(u);
            req.Timeout = 20000; req.ReadWriteTimeout = 30000;
            req.UserAgent = "OptiTech";
            using (job.Token.Register(() => { try { req.Abort(); } catch { } }))
            using (var resp = (HttpWebResponse)req.GetResponse())
            {
                if (!IsTrustedUrl(resp.ResponseUri)) throw new InvalidDataException("Redirection inattendue : " + resp.ResponseUri.Host);
                var total = resp.ContentLength;
                long got = 0;
                Directory.CreateDirectory(Path.GetDirectoryName(destPath));
                using (var src = resp.GetResponseStream())
                using (var dst = File.Create(destPath))
                {
                    var buf = new byte[1 << 16];
                    int n;
                    while ((n = src.Read(buf, 0, buf.Length)) > 0)
                    {
                        job.Token.ThrowIfCancellationRequested();
                        dst.Write(buf, 0, n);
                        got += n;
                        if (got > maxBytes) throw new InvalidDataException("Fichier trop volumineux.");
                        if (total > 0) job.Progress(Math.Min(90.0, 90.0 * got / total));
                    }
                }
                job.Log("Téléchargé : " + Path.GetFileName(destPath) + " (" + Fmt.Size(got) + ").");
            }
        }

        /// <summary>Télécharge la dernière release APK officielle sur GitHub et l'installe en 1 clic sur l'appareil Android.</summary>
        public static string InstallAndroidFromGitHub(string adb, string serial, AndroidRepoApp app, string abi, Job job)
        {
            job.Status("Recherche de la dernière version de " + app.Name + " sur GitHub");
            var rel = FetchLatestRelease(app.Repo, job.Token);
            var asset = PickApkAsset(rel.Assets, abi, app.PreferredMatch);
            if (asset == null) throw new InvalidOperationException("Aucun fichier .apk trouvé dans la dernière release de " + app.Repo + ".");
            var tmpApk = Path.Combine(Path.GetTempPath(), "optitech-" + app.Id + "-" + Guid.NewGuid().ToString("N") + ".apk");
            try
            {
                job.Status("Téléchargement de " + asset.Name + " (" + rel.Tag + ")");
                DownloadAsset(asset.Url, tmpApk, 200L << 20, job);
                Adb.InstallApk(adb, serial, tmpApk, job);
                job.Progress(100);
                return rel.Tag;
            }
            finally { try { if (File.Exists(tmpApk)) File.Delete(tmpApk); } catch { } }
        }

        /// <summary>Trouve ou télécharge scrcpy officiel (Genymobile/scrcpy) dans %LOCALAPPDATA%\OptiTech\tools\scrcpy.</summary>
        public static string EnsureScrcpy(Job job)
        {
            return EnsurePortableZip("Genymobile/scrcpy", "scrcpy", "scrcpy.exe",
                Environment.Is64BitOperatingSystem ? "win64" : "win32", job);
        }

        /// <summary>Lance scrcpy pour afficher et contrôler l'écran du smartphone ou du téléviseur depuis le PC.</summary>
        public static void LaunchScrcpy(string scrcpyExe, string serial, bool turnScreenOff, string windowTitle)
        {
            var args = "-s " + serial + (turnScreenOff ? " --turn-screen-off --stay-awake" : "")
                + " --window-title \"" + (windowTitle ?? "OptiTech — Écran Android").Replace("\"", "") + "\"";
            Process.Start(new ProcessStartInfo(scrcpyExe, args)
            {
                UseShellExecute = false,
                WorkingDirectory = Path.GetDirectoryName(scrcpyExe)
            });
        }

        static bool IsPrimaryExe(string path)
        {
            var n = Path.GetFileName(path).ToLowerInvariant();
            if (!n.EndsWith(".exe")) return false;
            return !n.Contains("unins") && !n.Contains("crash") && !n.Contains("updater") && !n.Contains("elevate") && !n.Contains("createdump");
        }

        static string PickExeInDir(string dir, string preferredExe)
        {
            if (!Directory.Exists(dir)) return null;
            if (!string.IsNullOrEmpty(preferredExe))
            {
                var exact = Path.Combine(dir, preferredExe);
                if (File.Exists(exact)) return exact;
                var sub = Directory.GetFiles(dir, preferredExe, SearchOption.AllDirectories).FirstOrDefault();
                if (sub != null) return sub;
            }
            var all = Directory.GetFiles(dir, "*.exe", SearchOption.AllDirectories).Where(IsPrimaryExe)
                .OrderBy(p => p.Length).ToList();
            return all.FirstOrDefault();
        }

        public static string FindPortableTool(string folderName, string exeName)
        {
            try { return PickExeInDir(Path.Combine(Paths.Data, "tools", folderName), exeName); }
            catch { return null; }
        }

        static bool AssetMatches(string name, string filterSpec)
        {
            if (string.IsNullOrEmpty(filterSpec)) return true;
            foreach (var tok in filterSpec.Split(new[] { ';' }, StringSplitOptions.RemoveEmptyEntries))
            {
                var t = tok.Trim();
                if (t.StartsWith("!"))
                {
                    if (name.IndexOf(t.Substring(1), StringComparison.OrdinalIgnoreCase) >= 0) return false;
                }
                else if (name.IndexOf(t, StringComparison.OrdinalIgnoreCase) < 0) return false;
            }
            return true;
        }

        /// <summary>Télécharge et extrait un outil portable Windows (.zip) depuis GitHub Releases.</summary>
        public static string EnsurePortableZip(string ownerRepo, string folderName, string exeName, string assetFilter, Job job)
        {
            var existing = FindPortableTool(folderName, exeName);
            if (existing != null) return existing;
            job.Status("Recherche de la dernière version de " + folderName + " sur GitHub");
            var rel = FetchLatestRelease(ownerRepo, job.Token);
            var asset = rel.Assets.FirstOrDefault(a => a.Name.EndsWith(".zip", StringComparison.OrdinalIgnoreCase) && AssetMatches(a.Name, assetFilter))
                ?? rel.Assets.FirstOrDefault(a => a.Name.EndsWith(".zip", StringComparison.OrdinalIgnoreCase) && a.Name.IndexOf("arm64", StringComparison.OrdinalIgnoreCase) < 0);
            if (asset == null) throw new InvalidOperationException("Archive portable introuvable sur " + ownerRepo + ".");

            var toolsRoot = Path.Combine(Paths.Data, "tools");
            var targetDir = Path.Combine(toolsRoot, folderName);
            var tmpDir = Path.Combine(toolsRoot, folderName + "-tmp-" + Guid.NewGuid().ToString("N"));
            var zipPath = Path.Combine(Path.GetTempPath(), "optitech-" + folderName + "-" + Guid.NewGuid().ToString("N") + ".zip");
            Directory.CreateDirectory(toolsRoot);
            try
            {
                job.Status("Téléchargement de " + asset.Name + " (" + rel.Tag + ")");
                DownloadAsset(asset.Url, zipPath, 250L << 20, job);
                job.Status("Extraction de " + folderName);
                job.Progress(94);
                ZipFile.ExtractToDirectory(zipPath, tmpDir);
                var hit = PickExeInDir(tmpDir, exeName);
                if (hit == null) throw new InvalidDataException("Aucun exécutable trouvé dans l'archive " + asset.Name + ".");
                var srcDir = Path.GetDirectoryName(hit);
                if (Directory.Exists(targetDir)) Directory.Delete(targetDir, true);
                Directory.Move(srcDir, targetDir);
                var finalExe = Path.Combine(targetDir, Path.GetFileName(hit));
                Store.AddHistory("tool:" + folderName, "Outil portable : " + folderName, "Installé (" + rel.Tag + ")");
                job.Progress(100);
                return finalExe;
            }
            finally
            {
                try { if (File.Exists(zipPath)) File.Delete(zipPath); } catch { }
                try { if (Directory.Exists(tmpDir)) Directory.Delete(tmpDir, true); } catch { }
            }
        }

        /// <summary>Télécharge un exécutable portable autonome (.exe) depuis GitHub Releases (ex. Hop, Windhawk setup, ExplorerPatcher setup).</summary>
        public static string EnsurePortableExe(string ownerRepo, string folderName, string exeFileName, string assetFilter, Job job)
        {
            var existing = FindPortableTool(folderName, exeFileName);
            if (existing != null) return existing;
            job.Status("Recherche de la dernière version de " + folderName + " sur GitHub");
            var rel = FetchLatestRelease(ownerRepo, job.Token);
            var asset = rel.Assets.FirstOrDefault(a => a.Name.EndsWith(".exe", StringComparison.OrdinalIgnoreCase)
                && AssetMatches(a.Name, assetFilter)
                && a.Name.IndexOf("arm64", StringComparison.OrdinalIgnoreCase) < 0)
                ?? rel.Assets.FirstOrDefault(a => a.Name.EndsWith(".exe", StringComparison.OrdinalIgnoreCase) && a.Name.IndexOf("arm64", StringComparison.OrdinalIgnoreCase) < 0);
            if (asset == null) throw new InvalidOperationException("Exécutable introuvable sur " + ownerRepo + ".");

            var targetDir = Path.Combine(Paths.Data, "tools", folderName);
            Directory.CreateDirectory(targetDir);
            var dest = Path.Combine(targetDir, exeFileName);
            job.Status("Téléchargement de " + asset.Name + " (" + rel.Tag + ")");
            DownloadAsset(asset.Url, dest, 200L << 20, job);
            Store.AddHistory("tool:" + folderName, "Outil : " + folderName, "Téléchargé (" + rel.Tag + ")");
            job.Progress(100);
            return dest;
        }
    }
}
