// A link in what an agent wrote opens, of every kind, as on the Mac (Prose.swift, where any address is a link the
// system opens): the web, mail, a file on this computer, another app's address, airband's own. Two things Windows
// does that the Mac does not need are held back, since an agent's words can carry what it read on the web: a file
// link opens the file in its own app but never runs a program or script (Windows' file launch refuses those), and
// never reaches across the network; another app's address asks him first, in Windows' own words.
using Microsoft.UI.Xaml.Documents;
using Windows.System;

namespace Airband;

static class OpenLinks
{
    /// A link for `address`, or nothing when it is not an address.
    public static Hyperlink? Make(string? address)
    {
        if (address is null || !Uri.TryCreate(address, UriKind.Absolute, out var uri)) return null;
        var a = new Hyperlink();
        // the web as the system opens it, with the address shown in the link's own tooltip
        if (Web(uri)) a.NavigateUri = uri;
        else a.Click += (_, _) => Open(uri);
        return a;
    }

    static bool Web(Uri uri) => uri.Scheme == Uri.UriSchemeHttps || uri.Scheme == Uri.UriSchemeHttp;

    public static void Open(string address)
    {
        if (Uri.TryCreate(address, UriKind.Absolute, out var uri)) Open(uri);
    }

    public static async void Open(Uri uri)
    {
        try
        {
            if (uri.Scheme == "airband") { Radio.Shared.Open(uri.OriginalString); return; }
            if (uri.IsFile)
            {
                // on this computer only: a path on another reaches out to it, and Windows signs in as him there
                if (uri.IsUnc) return;
                var path = uri.LocalPath;
                if (Directory.Exists(path)) await Launcher.LaunchFolderPathAsync(path);
                else if (File.Exists(path)) await Launcher.LaunchFileAsync(await Windows.Storage.StorageFile.GetFileFromPathAsync(path));
                return;
            }
            var mail = uri.Scheme == Uri.UriSchemeMailto;
            await Launcher.LaunchUriAsync(uri, new LauncherOptions { TreatAsUntrusted = !Web(uri) && !mail });
        }
        catch (Exception e) when (e is System.Runtime.InteropServices.COMException or UnauthorizedAccessException or IOException or ArgumentException)
        {
            // nothing opens it: as on the Mac, the click does nothing
            Log.Line($"link not opened: {e.GetType().Name}");
        }
    }
}
