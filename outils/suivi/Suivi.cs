// AERO Suivi : avancement (docs/SUIVI.md) et retours (retours/*.md) dans une seule fenêtre.
// Un exécutable .NET Framework, compilé par le csc.exe fourni avec Windows (build.ps1) : C# 5, aucune dépendance.
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Runtime.Versioning;
using System.Text;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Input;
using System.Windows.Interop;
using System.Windows.Markup;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using System.Windows.Threading;
using Microsoft.Win32;

[assembly: TargetFramework(".NETFramework,Version=v4.8")]
[assembly: AssemblyTitle("AERO Suivi")]
[assembly: AssemblyProduct("AERO Suivi")]
[assembly: AssemblyVersion("1.0.0.0")]

public class Tache { public string Texte { get; set; } public string Etat { get; set; } }

public class Etape
{
    public string Titre { get; set; }
    public List<Tache> Taches { get; set; }
    public bool Ouverte { get; set; }
    public int Fait { get { return Taches.Count(t => t.Etat == "fait"); } }
    public int Pourcent { get { return Taches.Count == 0 ? 0 : Fait * 100 / Taches.Count; } }
    public string Compte { get { return Pourcent == 100 ? "Terminée" : Fait + " sur " + Taches.Count; } }
    public string Resume { get { return Titre + ", " + Compte; } }
}

public class Retour
{
    public string Type { get; set; }
    public string Date { get; set; }
    public string Etat { get; set; }
    public string Version { get; set; }
    public string Capture { get; set; }
    public string Texte { get; set; }
    public string Reponse { get; set; }
    public string Entete { get { return Type + " · " + Date; } }
}

/// Lecture et écriture des fichiers partagés avec l'agent. Aucune interface ici.
public static class Donnees
{
    const string MarqueReponse = "## Réponse";

    public static List<Etape> LireSuivi(string texte, out string intro)
    {
        var etapes = new List<Etape>();
        var debut = new List<string>();
        foreach (var brute in texte.Replace("\r", "").Split('\n'))
        {
            var l = brute.Trim();
            if (l.StartsWith("## ")) etapes.Add(new Etape { Titre = l.Substring(3), Taches = new List<Tache>() });
            else if (etapes.Count == 0)
            {
                if (l != "" && !l.StartsWith("#") && !l.StartsWith("<!--")) debut.Add(l);
            }
            else if (l.StartsWith("- [") && l.Length > 5 && l[4] == ']')
                etapes[etapes.Count - 1].Taches.Add(new Tache {
                    Texte = l.Substring(5).Trim(),
                    Etat = l[3] == 'x' ? "fait" : l[3] == '~' ? "en cours" : "à faire" });
        }
        foreach (var e in etapes) e.Ouverte = e.Fait > 0 && e.Pourcent < 100 || e.Taches.Any(t => t.Etat == "en cours");
        intro = string.Join("\n", debut);
        return etapes;
    }

    public static Retour LireRetour(string texte)
    {
        var r = new Retour { Type = "Retour", Date = "", Etat = "nouveau", Version = "", Capture = "", Texte = "", Reponse = "" };
        var lignes = texte.TrimStart('\uFEFF').Replace("\r", "").Split('\n');
        int i = 0;
        for (; i < lignes.Length && lignes[i].Trim() != ""; i++)
        {
            int p = lignes[i].IndexOf(':');
            if (p < 0) continue;
            var v = lignes[i].Substring(p + 1).Trim();
            switch (lignes[i].Substring(0, p).Trim())
            {
                case "Type": r.Type = v; break;
                case "Date": r.Date = v; break;
                case "État": r.Etat = v.ToLowerInvariant(); break;
                case "Version": r.Version = v; break;
                case "Capture": r.Capture = v; break;
            }
        }
        var reste = lignes.Skip(i).ToList();
        int m = reste.FindLastIndex(l => l.Trim() == MarqueReponse);
        r.Texte = string.Join("\n", m < 0 ? reste : reste.Take(m)).Trim();
        r.Reponse = m < 0 ? "" : string.Join("\n", reste.Skip(m + 1)).Trim();
        return r;
    }

    /// Écrit l'image puis le texte : un retour visible est donc toujours complet.
    public static void Enregistrer(string dossier, DateTime quand, Retour r, BitmapSource image)
    {
        Directory.CreateDirectory(dossier);
        var nom = quand.ToString("yyyy-MM-dd-HHmmss", CultureInfo.InvariantCulture);
        if (image != null)
        {
            r.Capture = nom + ".png";
            var png = new PngBitmapEncoder();
            png.Frames.Add(BitmapFrame.Create(image));
            using (var f = new FileStream(Path.Combine(dossier, r.Capture), FileMode.Create)) png.Save(f);
        }
        var s = new StringBuilder();
        s.Append("Type : " + r.Type + "\n");
        s.Append("État : nouveau\n");
        s.Append("Date : " + quand.ToString("dd/MM/yyyy HH:mm", CultureInfo.InvariantCulture) + "\n");
        s.Append("Version : " + r.Version + "\n");
        if (image != null) s.Append("Capture : " + r.Capture + "\n");
        s.Append("\n" + r.Texte.Replace("\r", "").Trim() + "\n");
        using (var f = new FileStream(Path.Combine(dossier, nom + ".md"), FileMode.CreateNew))
        {
            var octets = new UTF8Encoding(false).GetBytes(s.ToString());
            f.Write(octets, 0, octets.Length);
        }
    }

    /// `AERO Suivi.exe --test` : code 0 si ce qui est écrit se relit à l'identique.
    public static bool Verifier()
    {
        string intro;
        var e = LireSuivi("# T\n\nBonjour\n<!-- [x] -->\n## A : b\n- [x] un\n- [~] deux\n- [ ] trois\n## C\n- [x] un\n", out intro);
        if (intro != "Bonjour" || e.Count != 2 || e[0].Compte != "1 sur 3" || !e[0].Ouverte || e[1].Compte != "Terminée" || e[1].Ouverte) return false;
        var d = Path.Combine(Path.GetTempPath(), "aero-suivi-" + Guid.NewGuid().ToString("N"));
        try
        {
            var image = BitmapSource.Create(2, 2, 96, 96, PixelFormats.Bgr32, null, new byte[16], 8);
            Enregistrer(d, new DateTime(2026, 12, 24, 18, 5, 9), new Retour { Type = "Idée", Version = "v", Texte = "Été : ligne 1\r\n\r\nligne 2" }, image);
            var chemin = Path.Combine(d, "2026-12-24-180509.md");
            File.AppendAllText(chemin, "\n## Réponse\nC'est fait.\n");
            var r = LireRetour(File.ReadAllText(chemin));
            return r.Type == "Idée" && r.Etat == "nouveau" && r.Date == "24/12/2026 18:05" && r.Texte == "Été : ligne 1\n\nligne 2"
                && r.Reponse == "C'est fait." && File.Exists(Path.Combine(d, r.Capture));
        }
        finally { if (Directory.Exists(d)) Directory.Delete(d, true); }
    }
}

/// Lancer AERO et photographier sa fenêtre.
public static class Aero
{
    static readonly string Arch = (string)Registry.GetValue(
        @"HKEY_LOCAL_MACHINE\SYSTEM\CurrentControlSet\Control\Session Manager\Environment", "PROCESSOR_ARCHITECTURE", "") == "ARM64" ? "ARM64" : "x64";
    static readonly string Nom = "AERO-Windows-" + Arch;
    static readonly string Installe = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "AERO", Nom);

    static string Paquet(string racine) { return Path.Combine(racine, "dist", "windows-" + Arch.ToLowerInvariant(), Nom); }

    public static string Version(string racine)
    {
        var dll = Path.Combine(Paquet(racine), "AERO.dll");
        if (!File.Exists(dll)) return "";
        return File.GetLastWriteTime(dll).ToString("d MMMM yyyy 'à' HH:mm", CultureInfo.GetCultureInfo("fr-FR")) + ", Windows " + Arch;
    }

    static Process Fenetre()
    {
        return Process.GetProcessesByName("AERO").FirstOrDefault(p => { try { return p.MainWindowHandle != IntPtr.Zero; } catch (InvalidOperationException) { return false; } });
    }

    /// Passe par le lanceur officiel du package : il installe la dernière version puis l'ouvre. Rend un message, ou "".
    public static string Lancer(string racine, string options)
    {
        var exe = Path.Combine(Installe, "AERO.exe");
        if (Process.GetProcessesByName("AERO").Length > 0)
        {
            if (!File.Exists(exe)) return "AERO est déjà ouvert.";
            Process.Start(new ProcessStartInfo(exe, options) { UseShellExecute = false, WorkingDirectory = Installe });
            var neuf = Path.Combine(Paquet(racine), "AERO.dll");
            var vieux = Path.Combine(Installe, "AERO.dll");
            if (File.Exists(neuf) && File.Exists(vieux) && File.GetLastWriteTimeUtc(neuf) > File.GetLastWriteTimeUtc(vieux).AddSeconds(3))
                return "Une version plus récente est prête : ferme AERO, puis rouvre-le d'ici.";
            return options == "" ? "" : "AERO était déjà ouvert : ferme-le d'abord pour voir la démo.";
        }
        var lanceur = Path.Combine(Paquet(racine), "LANCER-AERO.cmd");
        if (!File.Exists(lanceur)) return "Aucune version d'AERO pour Windows " + Arch + " dans le dossier dist.";
        var infos = new ProcessStartInfo("cmd.exe", "/d /c \"\"" + lanceur + "\" " + options + "\"") { UseShellExecute = false, CreateNoWindow = true, RedirectStandardInput = true };
        using (var p = Process.Start(infos))
        {
            p.StandardInput.Close(); // le « pause » du lanceur ne doit pas attendre une touche invisible
            p.WaitForExit();
            return p.ExitCode == 0 ? "" : "AERO n'a pas pu être installé. Vérifie qu'il est bien fermé, puis réessaie.";
        }
    }

    /// Lance le dernier installateur dans un dossier à part, vidé avant chaque essai. Rend un message, ou "".
    public static string Installer(string racine)
    {
        var source = Path.Combine(racine, "dist", "windows-" + Arch.ToLowerInvariant(), "AERO-Setup-" + Arch.ToLowerInvariant() + ".exe");
        if (!File.Exists(source)) return "Aucun installateur pour Windows " + Arch + " dans le dossier dist.";
        var essai = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "AERO-Essai");
        var copie = Path.Combine(essai, "AERO-Setup.exe");
        foreach (var exe in new[] { copie, Path.Combine(essai, "Programs", "AERO", "AERO.exe") })
        {
            if (!File.Exists(exe)) continue;
            // Windows refuse d'écrire dans un programme ouvert : on le sait avant d'effacer quoi que ce soit.
            try { File.Open(exe, FileMode.Open, FileAccess.Write).Close(); }
            catch (Exception e)
            {
                if (e is IOException || e is UnauthorizedAccessException) return "L'essai précédent est encore ouvert : ferme-le, puis réessaie.";
                throw;
            }
        }
        if (Directory.Exists(essai)) Directory.Delete(essai, true);
        Directory.CreateDirectory(essai);
        File.Copy(source, copie);
        var infos = new ProcessStartInfo(copie) { UseShellExecute = false, WorkingDirectory = essai };
        infos.EnvironmentVariables["AERO_TRIAL"] = essai;
        Process.Start(infos).Dispose();
        return "";
    }

    public static BitmapSource Photographier()
    {
        var p = Fenetre();
        if (p == null) throw new InvalidOperationException("AERO n'est pas ouvert.");
        var h = p.MainWindowHandle;
        if (IsIconic(h)) throw new InvalidOperationException("AERO est réduit : affiche sa fenêtre, puis réessaie.");
        Rect r, v;
        GetWindowRect(h, out r);
        if (DwmGetWindowAttribute(h, 9, out v, 16) != 0) v = r; // cadre visible, sans les bords transparents
        IntPtr ecran = GetDC(IntPtr.Zero), dc = CreateCompatibleDC(ecran), image = CreateCompatibleBitmap(ecran, r.D - r.G, r.B - r.H), avant = SelectObject(dc, image);
        try
        {
            if (!PrintWindow(h, dc, 2)) throw new InvalidOperationException("La capture a échoué. Utilise Win+Maj+S, puis Ctrl+V ici.");
            SelectObject(dc, avant);
            var zone = new Int32Rect(Math.Max(0, v.G - r.G), Math.Max(0, v.H - r.H), Math.Min(v.D, r.D) - Math.Max(v.G, r.G), Math.Min(v.B, r.B) - Math.Max(v.H, r.H));
            var s = Imaging.CreateBitmapSourceFromHBitmap(image, IntPtr.Zero, zone, BitmapSizeOptions.FromEmptyOptions());
            var opaque = new FormatConvertedBitmap(s, PixelFormats.Bgr24, null, 0);
            opaque.Freeze();
            return opaque;
        }
        finally { SelectObject(dc, avant); DeleteObject(image); DeleteDC(dc); ReleaseDC(IntPtr.Zero, ecran); }
    }

    [StructLayout(LayoutKind.Sequential)] struct Rect { public int G, H, D, B; }
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out Rect r);
    [DllImport("user32.dll")] static extern bool IsIconic(IntPtr h);
    [DllImport("user32.dll")] static extern bool PrintWindow(IntPtr h, IntPtr dc, uint options);
    [DllImport("user32.dll")] static extern IntPtr GetDC(IntPtr h);
    [DllImport("user32.dll")] static extern int ReleaseDC(IntPtr h, IntPtr dc);
    [DllImport("gdi32.dll")] static extern IntPtr CreateCompatibleDC(IntPtr dc);
    [DllImport("gdi32.dll")] static extern IntPtr CreateCompatibleBitmap(IntPtr dc, int l, int h);
    [DllImport("gdi32.dll")] static extern IntPtr SelectObject(IntPtr dc, IntPtr o);
    [DllImport("gdi32.dll")] static extern bool DeleteObject(IntPtr o);
    [DllImport("gdi32.dll")] static extern bool DeleteDC(IntPtr dc);
    [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr h, int a, out Rect r, int taille);
}

public class Fenetre
{
    class Etat { public string Signature, Version, Intro, Erreur; public List<Etape> Etapes; public List<Retour> Retours; }

    // Couleurs de src/ui/theme.rs : clair, sombre.
    static readonly string[,] Couleurs = {
        { "Contenu", "#FFFFFF", "#0C0E12" }, { "Sidebar", "#ECEAE4", "#12151A" }, { "Carte", "#FFFFFF", "#1C212A" }, { "Piste", "#DDD9D0", "#232934" },
        { "Texte", "#1A1E24", "#ECEEF3" }, { "Second", "#4B535F", "#A7AEBB" }, { "Tiers", "#5B6370", "#929BAA" }, { "Choisi", "#FFFFFF", "#333C4C" },
        { "Accent", "#2E63E7", "#3566DA" }, { "AccentTexte", "#2454C4", "#8FB4FF" }, { "AccentDoux", "#E3EBFC", "#1B2A4A" }, { "Indicateur", "#2E63E7", "#8FB4FF" },
        { "Bord", "#DDD9D0", "#232934" }, { "BordFort", "#C6C1B6", "#333C4C" }, { "Succes", "#0F7046", "#4CC38A" }, { "Survol", "#141A1E24", "#1CFFFFFF" } };

    readonly Window w;
    readonly string racine;
    string signature = "";
    bool lecture;
    BitmapSource image;

    T N<T>(string nom) where T : class { return (T)w.FindName(nom); }

    public Fenetre(string racine)
    {
        this.racine = racine;
        using (var s = Assembly.GetExecutingAssembly().GetManifestResourceStream("Suivi.xaml")) w = (Window)XamlReader.Load(s);
        Theme();
        w.SourceInitialized += delegate { BarreDeTitre(); };
        SystemEvents.UserPreferenceChanged += delegate { w.Dispatcher.BeginInvoke(new Action(delegate { Theme(); BarreDeTitre(); })); };

        var saisie = N<TextBox>("Saisie");
        saisie.TextChanged += delegate { N<TextBlock>("Invite").Visibility = saisie.Text == "" ? Visibility.Visible : Visibility.Hidden; Boutons(); };
        N<Button>("Envoyer").Click += delegate { Envoyer(); };
        N<Button>("Retirer").Click += delegate { Joindre(null); };
        N<Button>("Capturer").Click += async delegate
        {
            try { Joindre(await Task.Run((Func<BitmapSource>)Aero.Photographier)); }
            catch (Exception e) { Dire(e.Message); }
        };
        N<Button>("Ouvrir").Click += delegate { Lancer(""); };
        N<Button>("Demo").Click += delegate { Lancer("--demo"); };
        N<Button>("Installer").Click += delegate { Installer(); };
        N<ItemsControl>("Retours").AddHandler(ButtonBase.ClickEvent, new RoutedEventHandler((o, e) =>
        {
            var nom = Path.GetFileName((e.OriginalSource as FrameworkElement).Tag as string ?? "");
            var chemin = Path.Combine(racine, "retours", nom);
            // Le nom vient d'un fichier texte : n'ouvrir qu'une image de ce dossier.
            if (nom.EndsWith(".png", StringComparison.OrdinalIgnoreCase) && File.Exists(chemin)) Process.Start(chemin);
            else Dire("Cette capture n'existe plus.");
        }));
        w.PreviewKeyDown += (o, e) =>
        {
            if (Keyboard.Modifiers != ModifierKeys.Control) return;
            if (e.Key == Key.Enter) { Envoyer(); e.Handled = true; }
            else if (e.Key == Key.V && Clipboard.ContainsImage())
            {
                var i = Clipboard.GetImage();
                if (i != null) Joindre(new FormatConvertedBitmap(i, PixelFormats.Bgr24, null, 0));
                e.Handled = true;
            }
        };
        w.Closing += (o, e) =>
        {
            if (saisie.Text.Trim() != "" && MessageBox.Show(w, "Ton retour n'est pas encore envoyé. Fermer quand même ?", "AERO Suivi", MessageBoxButton.YesNo, MessageBoxImage.Question) != MessageBoxResult.Yes) e.Cancel = true;
        };
        // Les fichiers sont sur le partage du Mac, où Windows n'annonce pas les changements : relecture toutes les 3 s.
        var minuteur = new DispatcherTimer { Interval = TimeSpan.FromSeconds(3) };
        minuteur.Tick += delegate { Actualiser(); };
        minuteur.Start();
        Boutons();
        // Pas avant : sans boucle de messages, la suite de la lecture reviendrait sur un autre fil.
        w.Loaded += delegate { Actualiser(); saisie.Focus(); };
    }

    public Window Vue { get { return w; } }

    void Dire(string m) { N<TextBlock>("Message").Text = m; }
    void Boutons() { N<Button>("Envoyer").IsEnabled = N<TextBox>("Saisie").Text.Trim() != ""; }

    void Joindre(BitmapSource i)
    {
        image = i;
        N<Image>("Apercu").Source = i;
        N<DockPanel>("Joint").Visibility = i == null ? Visibility.Collapsed : Visibility.Visible;
        Dire("");
    }

    void Envoyer()
    {
        var saisie = N<TextBox>("Saisie");
        if (saisie.Text.Trim() == "") return;
        var type = (string)N<UniformGrid>("Types").Children.OfType<RadioButton>().First(b => b.IsChecked == true).Content;
        try
        {
            Donnees.Enregistrer(Path.Combine(racine, "retours"), DateTime.Now, new Retour { Type = type, Version = Aero.Version(racine), Texte = saisie.Text }, image);
        }
        catch (Exception e) { Dire("Retour non enregistré : " + e.Message); return; }
        saisie.Clear();
        Joindre(null);
        Dire("Retour enregistré. Il sera lu à la prochaine session de travail.");
        Actualiser();
        saisie.Focus();
    }

    async void Lancer(string options)
    {
        Button a = N<Button>("Ouvrir"), b = N<Button>("Demo");
        a.IsEnabled = b.IsEnabled = false;
        a.Content = "Ouverture…";
        try { Dire(await Task.Run(() => Aero.Lancer(racine, options))); }
        catch (Exception e) { Dire("AERO ne s'ouvre pas : " + e.Message); }
        a.Content = "Ouvrir AERO";
        a.IsEnabled = b.IsEnabled = true;
    }

    async void Installer()
    {
        var b = N<Button>("Installer");
        b.IsEnabled = false;
        b.Content = "Préparation…";
        try { Dire(await Task.Run(() => Aero.Installer(racine))); }
        catch (Exception e) { Dire("L'installateur ne s'ouvre pas : " + e.Message); }
        b.Content = "Tester l'installateur";
        b.IsEnabled = true;
    }

    async void Actualiser()
    {
        if (lecture) return;
        lecture = true;
        try
        {
            var e = await Task.Run(() => Charger(racine, signature));
            if (e == null) return;
            signature = e.Signature;
            N<TextBlock>("Version").Text = e.Version == "" ? "Aucune version d'AERO à ouvrir pour l'instant" : "Dernière version : " + e.Version;
            N<TextBlock>("Intro").Text = e.Erreur ?? e.Intro;
            N<ItemsControl>("Segments").ItemsSource = e.Etapes;
            N<ItemsControl>("Etapes").ItemsSource = e.Etapes;
            N<ItemsControl>("Retours").ItemsSource = e.Retours;
            N<TextBlock>("TitreRetours").Text = e.Retours.Count == 0 ? "Aucun retour envoyé" : "Retours envoyés (" + e.Retours.Count + ")";
        }
        finally { lecture = false; }
    }

    /// Hors du fil de l'interface. Rend null si rien n'a changé depuis `avant`.
    static Etat Charger(string racine, string avant)
    {
        var e = new Etat { Etapes = new List<Etape>(), Retours = new List<Retour>(), Intro = "", Version = "" };
        try
        {
            var suivi = new FileInfo(Path.Combine(racine, "docs", "SUIVI.md"));
            var dossier = new DirectoryInfo(Path.Combine(racine, "retours"));
            var fichiers = dossier.Exists ? dossier.GetFiles("*.md").OrderByDescending(f => f.Name).ToArray() : new FileInfo[0];
            e.Version = Aero.Version(racine);
            e.Signature = e.Version + suivi.LastWriteTimeUtc.Ticks + string.Concat(fichiers.Select(f => "|" + f.Name + f.LastWriteTimeUtc.Ticks));
            if (e.Signature == avant) return null;
            e.Etapes = Donnees.LireSuivi(File.ReadAllText(suivi.FullName), out e.Intro);
            foreach (var f in fichiers) e.Retours.Add(Donnees.LireRetour(File.ReadAllText(f.FullName)));
        }
        catch (Exception x)
        {
            e.Signature = "erreur " + x.Message;
            if (e.Signature == avant) return null;
            e.Erreur = "Le suivi ne se lit pas. Vérifie que le dossier Aero est bien à côté de cette application, dans Documents.\n" + x.Message;
        }
        return e;
    }

    static bool Sombre()
    {
        var v = Registry.GetValue(@"HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize", "AppsUseLightTheme", 1);
        return v is int && (int)v == 0;
    }

    void Theme()
    {
        int c = Sombre() ? 2 : 1;
        for (int i = 0; i < Couleurs.GetLength(0); i++)
        {
            var b = new SolidColorBrush((Color)ColorConverter.ConvertFromString(Couleurs[i, c]));
            b.Freeze();
            w.Resources[Couleurs[i, 0]] = b;
        }
    }

    void BarreDeTitre()
    {
        var h = new WindowInteropHelper(w).Handle;
        if (h == IntPtr.Zero) return;
        int sombre = Sombre() ? 1 : 0, fond = Sombre() ? 0x120E0C : 0xFFFFFF; // COLORREF de « Contenu »
        DwmSetWindowAttribute(h, 20, ref sombre, 4);
        DwmSetWindowAttribute(h, 35, ref fond, 4);
    }

    [DllImport("dwmapi.dll")] static extern int DwmSetWindowAttribute(IntPtr h, int a, ref int v, int taille);
}

public static class Programme
{
    [STAThread]
    public static int Main(string[] args)
    {
        if (args.Contains("--test")) return Donnees.Verifier() ? 0 : 1;
        var ici = Path.GetDirectoryName(Assembly.GetExecutingAssembly().Location);
        var racines = new[] { ici, Environment.GetFolderPath(Environment.SpecialFolder.MyDocuments) }.Select(d => Path.Combine(d, "Aero")).ToArray();
        var app = new Application();
        app.DispatcherUnhandledException += (o, e) => { MessageBox.Show(e.Exception.Message, "AERO Suivi"); e.Handled = true; };
        app.Run(new Fenetre(racines.FirstOrDefault(Directory.Exists) ?? racines[0]).Vue);
        return 0;
    }
}
