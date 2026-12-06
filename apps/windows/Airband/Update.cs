// A copy installed from airband.dev (site\install-client.ps1) has nothing else to update it, as the Store updates its
// own: at start it asks airband.dev which version is current and, when that is newer, says so, with Update. Update runs
// the installer he ran, for this copy's own folder: it closes this copy, puts the new one in its place, and opens it.
// Only such a copy asks: it carries its version (AirbandRelease, which package-windows-client.ps1 stamps); one built in
// development or by the Store has none.
using System.Diagnostics;
using System.Reflection;
using System.Text.Json;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;

namespace Airband;

public sealed partial class MainWindow
{
    const string ClientLatest = "https://airband.dev/releases/client/windows/latest.json";
    const string ClientInstaller = "https://airband.dev/install-client.ps1";

    /// This copy's version, when airband.dev served it.
    static string? Release => typeof(MainWindow).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>()
        .FirstOrDefault(a => a.Key == "AirbandRelease")?.Value;

    async void CheckForUpdate()
    {
        if (Packaged.Is || !Version.TryParse(Release, out var have)) return;
        try
        {
            using var http = new HttpClient { Timeout = TimeSpan.FromSeconds(30) };
            using var said = JsonDocument.Parse(await http.GetStringAsync(ClientLatest));
            var current = said.RootElement.GetProperty("version").GetString();
            Log.Line($"client {have}; airband.dev serves {current}");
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
        update.Click += (_, _) =>
        {
            // the installer in a window of its own, so he sees it work; this copy then quits, so its files are free
            var folder = AppContext.BaseDirectory.TrimEnd('\\').Replace("'", "''");
            var line = $"& ([scriptblock]::Create((irm {ClientInstaller}))) -Version {version} -To '{folder}'";
            Process.Start(new ProcessStartInfo("powershell.exe")
            {
                ArgumentList = { "-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", line },
                UseShellExecute = false,
            });
            Quit();
        };
        Bars.Children.Insert(0, bar);
    }
}
