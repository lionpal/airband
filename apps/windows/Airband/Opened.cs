// airband:// addresses, as the Mac has them (MacApp.swift's onOpenURL, RadioModel.swift's open): a pairing link
// opened from a browser or a mail pairs, airband://talk opens the microphone, and airband://answer?agent=… answers
// that agent aloud. What an address asks for is the core's to say (`openedWith`). Installed as a program (not the
// Store's package), Windows learns the scheme from the registry, for him alone: each launch points it at the copy
// running, so it follows whichever copy last ran.
using Microsoft.Win32;
using Microsoft.Windows.AppLifecycle;
using uniffi.airband_core;
using uniffi.airband_radio;

namespace Airband;

static class Scheme
{
    const string Key = @"Software\Classes\airband";

    /// Tell Windows that airband:// opens this copy, unless it already does. A pairing link is a secret: nothing
    /// here logs one.
    public static void Register()
    {
        // the Store's package declares the scheme itself (Package.appxmanifest), and Windows hands it the address
        if (Packaged.Is) return;
        if (Environment.ProcessPath is not { } exe) return;
        var command = $"\"{exe}\" \"%1\"";
        try
        {
            using (var open = Registry.CurrentUser.OpenSubKey(Key + @"\shell\open\command"))
                if (open?.GetValue(null) as string == command) return;
            using var root = Registry.CurrentUser.CreateSubKey(Key);
            root.SetValue(null, "URL:airband");
            root.SetValue("URL Protocol", "");
            using (var icon = root.CreateSubKey("DefaultIcon")) icon.SetValue(null, $"\"{exe}\",0");
            using var shell = root.CreateSubKey(@"shell\open\command");
            shell.SetValue(null, command);
        }
        // a locked-down computer may not let it: the links then open nothing, as before, and the app runs on
        catch (Exception e) when (e is UnauthorizedAccessException or System.Security.SecurityException or IOException)
        {
            Log.Line($"airband:// not registered: {e.GetType().Name}");
        }
    }

    /// The airband address the app was opened with, if it was: from Windows' protocol activation, or the command
    /// line the registry's command gives it. `first`: what this copy itself was started with, not what a second
    /// copy handed over.
    public static string? Address(AppActivationArguments e, bool first)
    {
        if (e.Kind == ExtendedActivationKind.Protocol && e.Data is Windows.ApplicationModel.Activation.IProtocolActivatedEventArgs p)
            return p.Uri.OriginalString;
        if (e.Kind != ExtendedActivationKind.Launch) return null;
        var line = e.Data is Windows.ApplicationModel.Activation.ILaunchActivatedEventArgs l ? l.Arguments : null;
        // this copy's own arguments, when Windows gives none
        if (string.IsNullOrEmpty(line) && first) line = string.Join(" ", Environment.GetCommandLineArgs().Skip(1));
        if (string.IsNullOrEmpty(line)) return null;
        var at = line.IndexOf("airband:", StringComparison.OrdinalIgnoreCase);
        if (at < 0) return null;
        // an address has no spaces or quotes in it: it ends at the first
        var end = line.IndexOfAny([' ', '"', '\t'], at);
        return end < 0 ? line[at..] : line[at..end];
    }
}

sealed partial class Radio
{
    /// An address the app was opened with: a pairing link, or one that asks to talk or to answer an agent.
    public void Open(string address)
    {
        switch (AirbandRadioMethods.OpenedWith(address))
        {
            case OpenedWith.Talk:
                Pick(null);
                OpenMic();
                break;
            case OpenedWith.Answer { Agent: { } agent }:
                AnswerAloud(agent);
                break;
            case OpenedWith.Answer:
                OpenMic();
                break;
            default:
                // what is wrong with it is told in the core's words, where he is
                Pair(address);
                break;
        }
    }

    /// Open the microphone for him to talk, unless it is open already.
    void OpenMic()
    {
        if (View?.Mic == MicState.Shut) Talk();
    }
}
