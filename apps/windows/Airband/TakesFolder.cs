// What he said aloud that did not go is kept by the core as recordings of his voice, in a folder of the app's
// ([takes_folder]). The phone gives that folder the strongest protection that still lets one be written with the
// phone locked, and leaves it out of backups (RadioModel+Takes.swift). Here, before the core writes anything there,
// the folder is made his alone: its permissions name only him, inherited by every recording in it, so another
// account on the computer, and a backup or indexing service running as the system, cannot read it; and Windows
// Search leaves it out of its index. (The app's folder is under AppData\Local, which neither OneDrive nor File
// History copies.) Windows' file encryption (EFS) is not used: Windows Home has none, and elsewhere its first use
// asks him to back up a key.
using System.Security.AccessControl;
using System.Security.Principal;
using uniffi.airband_radio;

namespace Airband;

static class TakesFolder
{
    /// Make the recordings' folder, in the core's folder `radio`, and protect it. True when it is protected.
    public static bool Protect(string radio)
    {
        var folder = new DirectoryInfo(AirbandRadioMethods.TakesFolder(radio));
        try
        {
            folder.Create();
            if (WindowsIdentity.GetCurrent().User is not { } him) return false;
            var only = new DirectorySecurity();
            // nothing inherited from the folders around it: only what is said here
            only.SetAccessRuleProtection(isProtected: true, preserveInheritance: false);
            only.SetOwner(him);
            only.AddAccessRule(new FileSystemAccessRule(him, FileSystemRights.FullControl, InheritanceFlags.ContainerInherit | InheritanceFlags.ObjectInherit, PropagationFlags.None, AccessControlType.Allow));
            folder.SetAccessControl(only);
            folder.Attributes |= FileAttributes.NotContentIndexed;
            return true;
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or PrivilegeNotHeldException or InvalidOperationException or PlatformNotSupportedException)
        {
            Log.Line($"takes: the recordings folder could not be protected: {e.GetType().Name}");
            return false;
        }
    }
}
