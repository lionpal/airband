// Windows' own notifications, for an agent that starts waiting on him while the window is not in front: which ones
// is the core's to say (`Desk.notices`), as on the Mac. Each carries what the phone's notification carries (the
// core's `toast`): the question's answers as buttons, or Allow and Deny, and a box to answer in his own words. What a
// button or a click does is the phone's rule (`notice_response`): an answer is sent at once and he is told only
// when it did not go; a click on the notification opens the app on that message (`open_message`).
using Microsoft.UI.Dispatching;
using Microsoft.Windows.AppNotifications;
using Microsoft.Windows.AppNotifications.Builder;
using uniffi.airband_core;
using uniffi.airband_radio;

namespace Airband;

static class Notices
{
    static bool on;
    /// The name the carry goes under among a notification's arguments, and the button's id.
    static readonly string Carry = AirbandRadioMethods.NoticeCarryKey();
    const string Action = "action";
    /// Brings the window forward (App sets it): a click opens the app; an answer from a button does not.
    public static System.Action? Forward;

    public static void Start()
    {
        try
        {
            AppNotificationManager.Default.NotificationInvoked += (_, e) => Radio.Shared.Ui.TryEnqueue(() => { if (Clicked(e)) Forward?.Invoke(); });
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
        var toast = Radio.Shared.Desk.Toast(notice);
        var builder = new AppNotificationBuilder()
            .AddArgument(Carry, toast.Carry)
            .AddText(notice.Title)
            .AddText(notice.Body);
        if (toast.Reply is { } reply)
        {
            builder.AddTextBox(reply.Id, reply.Placeholder, "");
            builder.AddButton(new AppNotificationButton(reply.Button).AddArgument(Carry, toast.Carry).AddArgument(Action, reply.Id).SetInputId(reply.Id));
        }
        foreach (var b in toast.Buttons)
            builder.AddButton(new AppNotificationButton(b.Title).AddArgument(Carry, toast.Carry).AddArgument(Action, b.Id));
        var shown = builder.BuildNotification();
        // one question, one notification: told again it takes the place of the first
        shown.Tag = Tag(notice.Question);
        Present(shown);
        Log.Line($"notice: {toast.Buttons.Length} buttons, reply {toast.Reply is not null}");
    }

    /// Shown in his notification centre. Development only: a copy being driven while he uses the computer
    /// (AIRBAND_DEV_BEHIND) keeps its demo notifications out of it, where a click on one would open that copy's
    /// chat under the agent testing it; the log says what it would have shown.
    static void Present(AppNotification shown)
    {
        if (Environment.GetEnvironmentVariable("AIRBAND_DEV_BEHIND") is { Length: > 0 }) { Log.Line($"notice not shown (development): {shown.Tag}"); return; }
        AppNotificationManager.Default.Show(shown);
    }

    /// The tag a notification is known by: Windows keeps it to 64 characters.
    static string Tag(string question) => question.Length <= 64 ? question : question[^64..];

    /// He acted on one: whether the window is to come forward.
    public static bool Clicked(AppNotificationActivatedEventArgs e)
    {
        var radio = Radio.Shared;
        e.Arguments.TryGetValue(Carry, out var carry);
        e.Arguments.TryGetValue(Action, out var action);
        string? typed = null;
        if (action != null && e.UserInput.TryGetValue(action, out var words)) typed = words;
        switch (AirbandRadioMethods.NoticeResponse(carry, action, typed))
        {
            case NoticeResponse.Open open:
                // open on that message, once the chat has caught up to it, in the notification's words until then
                radio.OpenMessage(open.Station, open.Message, open.Rev, open.Room, open.Agent, open.From, open.Words);
                GridShown.On = false;
                return true;
            case NoticeResponse.Look look:
                radio.Look(string.IsNullOrEmpty(look.Room) ? null : look.Room, look.Agent);
                GridShown.On = false;
                return true;
            case NoticeResponse.Answer answer:
                Send(answer.Room, answer.Agent, answer.Text, answer.Notice, () => radio.Desk.AnswerNow(answer.Station, answer.Message, answer.Text, answer.Tapped));
                return false;
            case NoticeResponse.WhoFor who:
                Send(radio.Member(who.Agent)?.team.Id ?? "", who.Agent, "", who.Notice, () => radio.Desk.AnswerWhoForNow(who.Station, who.Held, who.Agent));
                return false;
            default:
                // nothing to do: a click with nothing typed in the box, or a notification from before this build
                return action is null;
        }
    }

    /// Send an answer given on a notification, off the window's thread, and tell him only if it did not go: what
    /// became of it, in the core's words, under `notice`, so what is said later takes the place of what was said.
    static void Send(string room, string agent, string text, string notice, Func<AnswerOutcome> send)
    {
        // what the agent is called now: the notification carries only its id
        var called = Radio.Shared.Member(agent)?.agent.Callsign;
        Task.Run(() =>
        {
            AnswerOutcome outcome;
            try { outcome = send(); }
            catch (uniffi.airband_radio.UniffiException ex) { Log.Line($"answer from a notification: {ex.GetType().Name}"); return; }
            var told = AirbandRadioMethods.AnswerNotice(outcome, called, text);
            Radio.Shared.Ui.TryEnqueue(() =>
            {
                if (told is null) return;
                var shown = new AppNotificationBuilder()
                    .AddArgument(Carry, AirbandRadioMethods.NoticeCarry(new NoticeCarry.Told(room, agent)))
                    .AddText(told.Title)
                    .AddText(told.Body)
                    .BuildNotification();
                shown.Tag = Tag(notice);
                Present(shown);
            });
        });
    }

    /// He is looking at the app: what the notifications said is in front of him.
    public static async void Clear()
    {
        if (!on) return;
        try { await AppNotificationManager.Default.RemoveAllAsync(); }
        catch (System.Runtime.InteropServices.COMException e) { Log.Line($"notifications: {e.Message}"); }
    }
}
