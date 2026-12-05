// Whether this copy runs as the Store's package (scripts\store-windows.ps1) or as a program from its folder
// (scripts\install-windows.ps1, a copy run in development). A package has Windows keep for it what the program
// keeps by hand: the package declares airband:// links and opening at sign-in (Package.appxmanifest), so the
// registry is left alone, and its files go in the folder Windows gives the package, which goes with it when it is
// uninstalled.
using System.Runtime.InteropServices;

namespace Airband;

static class Packaged
{
    /// It runs as a package: Windows gave the process a package's identity.
    public static bool Is { get; } = HasIdentity();

    /// The package's family name, as Windows names it in its privacy settings; nothing when not a package.
    public static string? FamilyName => Is ? Windows.ApplicationModel.Package.Current.Id.FamilyName : null;

    /// The package's own folder (…\Packages\<family>\LocalState). Not %LOCALAPPDATA%\dev.airband.windows: there
    /// Windows would write the package's new files apart and its changes to files already there in place, so a
    /// package beside a copy installed by install-windows.ps1 would half-share that copy's pairings.
    public static string Folder => Windows.Storage.ApplicationData.Current.LocalFolder.Path;

    static bool HasIdentity()
    {
        uint length = 0;
        // asked for its name with no room for it, a package says how long it is; anything else says it has none
        return GetCurrentPackageFullName(ref length, null) != NoPackage;
    }

    const int NoPackage = 15700; // APPMODEL_ERROR_NO_PACKAGE

    [DllImport("kernel32.dll", CharSet = CharSet.Unicode)]
    static extern int GetCurrentPackageFullName(ref uint length, char[]? name);
}
