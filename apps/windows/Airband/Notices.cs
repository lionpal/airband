// Windows' own notifications, for an agent that starts waiting on him while the window is not in front: which ones
// is the core's to say (`Desk.notices`), as on the Mac. A click opens that agent's chat.
using Microsoft.Windows.AppNotifications;
using Microsoft.Windows.AppNotifications.Builder;
using uniffi.airband_core;
using uniffi.airband_radio;

namespace Airband;

static class Notices
{
    static bool on;

    public static void Start()
    {
        try
        {
            AppNotificationManager.Default.NotificationInvoked += (_, e) => Radio.Shared.Ui.TryEnqueue(() => Clicked(e));
            AppNotificationManager.Default.Register();
            on = true;
        }
        catch (Exception e) when (e is System.Runtime.InteropServices.COMException or InvalidOperationException)
        {
            // notifications cannot be shown from here (a policy, an old system): the chat still says who waits
            Log.Line($"notifications: {e.Message}");
        }
    }

    public static void Show(DeskNotice notice)
    {
        if (!on) return;
        var shown = new AppNotificationBuilder()
            .AddArgument("agent", notice.Agent)
            .AddArgument("room", notice.Room)
            .AddText(notice.Title)
            .AddText(notice.Body)
            .BuildNotification();
        // one question, one notification: told again it takes the place of the first
        shown.Tag = Tag(notice.Question);
        AppNotificationManager.Default.Show(shown);
    }

    /// The tag a notification is known by: Windows keeps it to 64 characters.
    static string Tag(string question) => question.Length <= 64 ? question : question[^64..];

    public static void Clicked(AppNotificationActivatedEventArgs e)
    {
        if (e.Arguments.TryGetValue("agent", out var agent))
        {
            e.Arguments.TryGetValue("room", out var room);
            Radio.Shared.Look(string.IsNullOrEmpty(room) ? null : room, agent);
            GridShown.On = false;
        }
    }
}
