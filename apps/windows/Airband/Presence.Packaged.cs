// The app outside its window, for the Store's package. Opening at sign-in: a package may not write itself into the
// Run key, so it declares a startup task (Package.appxmanifest) that Windows starts it with, and the switch in
// Settings turns that on and off. Windows lists it in its own Settings (Apps, Startup) and Task Manager; turned off
// there, only there can it be turned on again, and the switch shows it off. And the Talk task in the menu of its
// taskbar button.
using System.Runtime.InteropServices;
using Microsoft.Windows.AppLifecycle;
using StartupTask = Windows.ApplicationModel.StartupTask;
using StartupTaskState = Windows.ApplicationModel.StartupTaskState;
using uniffi.airband_radio;

namespace Airband;

static partial class Presence
{
    /// The startup task's TaskId in Package.appxmanifest.
    const string TaskId = "airband";

    /// Windows started the package at sign-in: what `--background` says to a program started from the Run key.
    static bool StartedByTask => Packaged.Is && AppInstance.GetCurrent().GetActivatedEventArgs().Kind == ExtendedActivationKind.StartupTask;

    static bool TaskOn
    {
        get => SignInTask()?.State is StartupTaskState.Enabled or StartupTaskState.EnabledByPolicy;
        set
        {
            if (SignInTask() is not { } task) return;
            try
            {
                if (!value) { task.Disable(); return; }
                // a desktop app's task is turned on without asking him, unless he or a policy turned it off
                var now = task.RequestEnableAsync().AsTask().GetAwaiter().GetResult();
                if (now is not (StartupTaskState.Enabled or StartupTaskState.EnabledByPolicy)) Log.Line($"sign-in: {now}");
            }
            catch (Exception e) when (e is COMException or InvalidOperationException) { Log.Line($"sign-in: {e.Message}"); }
        }
    }

    /// The Talk task for the package: a link to the program's file would start it outside its package, a second
    /// copy on another folder, so the task is Windows' own, which opens the package with the address.
    static async void PackageTalkTask()
    {
        try
        {
            var list = await Windows.UI.StartScreen.JumpList.LoadCurrentAsync();
            list.Items.Clear();
            var talk = Windows.UI.StartScreen.JumpListItem.CreateWithArguments(AirbandRadioMethods.TalkAddress(), Words.TalkTask);
            talk.Description = Words.TalkTaskNote;
            talk.Logo = new Uri("ms-appx:///Assets/Store/Square44x44Logo.png");
            list.Items.Add(talk);
            await list.SaveAsync();
        }
        catch (Exception e) when (e is COMException or InvalidOperationException) { Log.Line($"jump list: {e.Message}"); }
    }

    static StartupTask? SignInTask()
    {
        // a moment's wait on Windows' answer, never on the window's thread's own work
        try { return StartupTask.GetAsync(TaskId).AsTask().GetAwaiter().GetResult(); }
        catch (Exception e) when (e is COMException or ArgumentException) { Log.Line($"sign-in: {e.Message}"); return null; }
    }
}
