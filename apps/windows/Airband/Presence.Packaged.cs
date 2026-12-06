// The app outside its window, for the Store's package: the Talk task in the menu of its taskbar button.
using System.Runtime.InteropServices;
using uniffi.airband_radio;

namespace Airband;

static partial class Presence
{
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
}
