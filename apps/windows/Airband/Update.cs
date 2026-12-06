// A copy installed from airband.dev (site\install-client.ps1) has nothing else to update it, as the Store updates its
// own: at start it asks airband.dev which version is current and, when that is newer, says so, with Update. Only such a
// copy asks: it carries its version (AirbandRelease, which package-windows-client.ps1 stamps); one built in development
// or by the Store has none.
//
// Update takes nothing from airband.dev on trust. It downloads the version's signed list of files (release.json and its
// signature), which the core checks against the release key built into it, then the zip that list names for this
// computer, which the core checks against the list. Only then is the zip unpacked and installed, by the installer
// that came with this copy (install-client.ps1 in its own folder, checked when this copy was): it closes this copy,
// puts the new one in its place, and opens it. A script airband.dev serves is never run, so whoever took the server
// could not run one here. A copy built before there was a release key cannot check, and runs the installer airband.dev
// serves, as the copies before it did.
using System.Diagnostics;
using System.IO.Compression;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Security.Cryptography;
using System.Text.Json;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using uniffi.airband_radio;

namespace Airband;

public sealed partial class MainWindow
{
    const string ClientReleases = "https://airband.dev/releases/client/windows";
    const string ClientLatest = ClientReleases + "/latest.json";
    const string ClientInstaller = "https://airband.dev/install-client.ps1";

    /// Where an update is downloaded and unpacked: emptied before each, and at each start.
    static string UpdateFolder => Path.Combine(Path.GetTempPath(), "airband-client-update");

    /// This copy's version, when airband.dev served it.
    static string? Release => typeof(MainWindow).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>()
        .FirstOrDefault(a => a.Key == "AirbandRelease")?.Value;

    async void CheckForUpdate()
    {
        if (Packaged.Is || !Version.TryParse(Release, out var have)) return;
        // what the last update left: it was installed, or refused
        try { if (Directory.Exists(UpdateFolder)) Directory.Delete(UpdateFolder, true); } catch (Exception e) { Log.Line($"update folder: {e.Message}"); }
        try
        {
            using var http = new HttpClient { Timeout = TimeSpan.FromSeconds(30) };
            using var said = JsonDocument.Parse(await http.GetStringAsync(ClientLatest));
            var current = said.RootElement.GetProperty("version").GetString();
            Log.Line($"client {have}; airband.dev serves {current}");
            // never older than this copy: latest.json is not signed, and an old version's signed list is still signed
            if (Version.TryParse(current, out var latest) && latest > have) OfferUpdate(current!);
        }
        // offline, or airband.dev unreachable: nothing to say, and it asks again next time
        catch (Exception e) { Log.Line($"update check: {e.Message}"); }
    }

    void OfferUpdate(string version)
    {
        var update = new Button { Content = "Update" };
        AutomationProperties.SetName(update, "Update");
        var bar = new InfoBar
        {
            Title = $"airband client {version} is ready",
            Message = "Update closes this window and opens the new version.",
            Severity = InfoBarSeverity.Informational,
            IsOpen = true,
            IsClosable = true,
            ActionButton = update,
        };
        update.Click += async (_, _) =>
        {
            var folder = AppContext.BaseDirectory.TrimEnd('\\');
            if (!AirbandRadioMethods.ClientReleaseKeyHeld())
            {
                // a build from before there was a release key: the installer airband.dev serves, which checks the
                // signature itself once it holds the key
                var line = $"& ([scriptblock]::Create((irm {ClientInstaller}))) -Version {version} -To '{folder.Replace("'", "''")}'";
                Process.Start(new ProcessStartInfo("powershell.exe")
                {
                    ArgumentList = { "-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", line },
                    UseShellExecute = false,
                });
                Quit();
                return;
            }
            update.IsEnabled = false;
            bar.Message = "Downloading and checking it…";
            try
            {
                var installer = await DownloadChecked(version);
                // the installer in a window of its own, so he sees it work; this copy then quits, so its files are free
                Process.Start(new ProcessStartInfo("powershell.exe")
                {
                    ArgumentList = { "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", installer, "-From", Path.Combine(UpdateFolder, "client"), "-Version", version, "-To", folder },
                    UseShellExecute = false,
                });
                Quit();
            }
            catch (Exception e)
            {
                Log.Line($"update to {version}: {e.Message}");
                bar.Severity = InfoBarSeverity.Error;
                bar.Message = e.Message;
                update.IsEnabled = true;
            }
        };
        Bars.Children.Insert(0, bar);
    }

    /// Download `version`, check it against its signed list, and unpack it in the update folder: the path of the
    /// installer to run, a copy of this copy's own. Throws with the core's words for why it was not taken.
    static async Task<string> DownloadChecked(string version)
    {
        if (Directory.Exists(UpdateFolder)) Directory.Delete(UpdateFolder, true);
        Directory.CreateDirectory(UpdateFolder);
        var at = $"{ClientReleases}/{version}";
        using var http = new HttpClient { Timeout = TimeSpan.FromMinutes(15) };
        var list = await http.GetByteArrayAsync($"{at}/release.json");
        var signature = await http.GetStringAsync($"{at}/release.json.sig");
        var release = AirbandRadioMethods.ClientRelease(list, signature, version, RuntimeInformation.OSArchitecture == Architecture.Arm64);
        if (release.Refused != "") throw new InvalidOperationException(release.Refused);

        var zip = Path.Combine(UpdateFolder, release.File);
        await using (var to = File.Create(zip))
        await using (var from = await http.GetStreamAsync($"{at}/{release.File}"))
            await from.CopyToAsync(to);
        string sum;
        await using (var read = File.OpenRead(zip))
            sum = Convert.ToHexString(await SHA256.HashDataAsync(read)).ToLowerInvariant();
        var refused = AirbandRadioMethods.ClientDownloadRefused(list, signature, version, release.File, sum);
        if (refused != "") throw new InvalidOperationException(refused);

        ZipFile.ExtractToDirectory(zip, Path.Combine(UpdateFolder, "client"));
        // this copy's own installer, copied out first: the one in this folder goes when the folder is replaced
        var own = Path.Combine(AppContext.BaseDirectory, "install-client.ps1");
        if (!File.Exists(own)) throw new InvalidOperationException("This copy has no installer beside it, so nothing was installed. Install it again: irm https://airband.dev/install-client.ps1 | iex");
        var installer = Path.Combine(UpdateFolder, "install-client.ps1");
        File.Copy(own, installer);
        return installer;
    }
}
