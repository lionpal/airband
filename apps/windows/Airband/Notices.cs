// Windows' own notifications, for what would wake his phone (an agent's question, a request for leave, a report)
// while the window is not in front: which ones, how hard each breaks in, and when each is taken down again is the
// core's to say (`Desk.alerts`), as the tower says it for the phone. Each is grouped under its agent, with the
// agent's badge as its picture, and carries what the phone's notification carries (the core's `toast`): the
// question's answers as buttons, or Allow and Deny, and a box to answer in his own words. What a button or a click
// does is the phone's rule (`notice_response`): an answer is sent at once and he is told only when it did not go; a
// click on the notification opens the app on that message (`open_message`).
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

    /// What the core says to show and to take down since the view last changed (`Desk.alerts`): an agent's
    /// question, a request for leave, a report, as the phone is woken for each; and what stopped being news.
    public static void Tell(DeskAlerts alerts)
    {
        if (alerts.Show.Length + alerts.Withdraw.Length > 0) Log.Line($"notices: {alerts.Show.Length} to show, {alerts.Withdraw.Length} to take down");
        if (!on) return;
        // what stops being news stays where he can find it, as on the phone and the Mac: only he puts a notification
        // away (the call's banners alone come down, Presence.cs)
        foreach (var alert in alerts.Show) Show(alert);
    }

    static void Show(DeskAlert alert)
    {
        var toast = alert.Toast;
        var builder = new AppNotificationBuilder()
            .AddArgument(Carry, toast.Carry)
            .AddText(alert.Title)
            .AddText(alert.Body);
        // the computer it is on, when he has more than one, where Windows names a notification's source
        if (alert.Subtitle.Length > 0) builder.SetAttributionText(alert.Subtitle);
        // the agent's badge where a person's picture goes, as the phone shows it
        if (NoticePictures.Badge(alert.Badge, alert.Colour) is { } picture) builder.SetAppLogoOverride(picture, AppNotificationImageCrop.Circle);
        if (toast.Reply is { } reply)
        {
            builder.AddTextBox(reply.Id, reply.Placeholder, "");
            builder.AddButton(new AppNotificationButton(reply.Button).AddArgument(Carry, toast.Carry).AddArgument(Action, reply.Id).SetInputId(reply.Id));
        }
        foreach (var b in toast.Buttons)
            builder.AddButton(new AppNotificationButton(b.Title).AddArgument(Carry, toast.Carry).AddArgument(Action, b.Id));
        // how hard it breaks in on him, as the core decided: an agent held on his answer comes through Do not
        // disturb's priority, where Windows allows it; newer words for one shown make no sound
        if (alert.Level == NoticeLevel.TimeSensitive && AppNotificationBuilder.IsUrgentScenarioSupported()) builder.SetScenario(AppNotificationScenario.Urgent);
        if (alert.Level == NoticeLevel.Passive) builder.MuteAudio();
        var shown = builder.BuildNotification();
        // one line, one notification, grouped under its agent: told again, it takes the place of the first
        shown.Tag = alert.Tag;
        shown.Group = Group(alert.Thread);
        if (alert.Replacing) Replace(shown);
        else Present(shown);
        Log.Line($"notice: {alert.Level} {toast.Buttons.Length} buttons, reply {toast.Reply is not null}{(alert.Replacing ? ", newer words" : "")}");
    }

    // The banners on a call, as the phone has them on its lock screen (RadioModel+Banners.swift): while he is on
    // a call and the window is not in front, each agent waiting on him has one that stays up, with the way to
    // answer it aloud. Newer words take its place quietly; it comes down when the agent has its answer, the call
    // ends, or he is back at the window.

    const string BannerGroup = "banners";
    /// The banners up, by agent, with what each said.
    static readonly Dictionary<string, DeskBannerNotice> banners = [];
    /// What a banner's button and a click on it open: the core's address for answering that agent.
    const string Address = "address";

    public static void Banners(DeskBanner[] waiting, bool front)
    {
        if (!on) return;
        List<DeskBannerNotice> now = front ? [] : waiting.Select(b => AirbandRadioMethods.BannerNotice(b, (uint)waiting.Length)).ToList();
        foreach (var gone in banners.Keys.Where(a => !now.Any(b => b.Agent == a)).ToList())
        {
            Remove(banners[gone].Tag, BannerGroup);
            banners.Remove(gone);
        }
        foreach (var b in now)
        {
            var had = banners.GetValueOrDefault(b.Agent);
            if (had == b) continue;
            banners[b.Agent] = b;
            var builder = new AppNotificationBuilder()
                .AddArgument(Address, b.Address)
                .AddText(b.Title)
                .AddText(b.Body)
                // stays up until he deals with it, as a banner does
                .SetScenario(AppNotificationScenario.Reminder)
                .AddButton(new AppNotificationButton(b.Answer).AddArgument(Address, b.Address));
            if (NoticePictures.Badge(b.Badge, null, Palette.Ask) is { } picture) builder.SetAppLogoOverride(picture, AppNotificationImageCrop.Circle);
            if (had != null) builder.MuteAudio();
            var shown = builder.BuildNotification();
            shown.Tag = b.Tag;
            shown.Group = BannerGroup;
            // one already up says what is new without breaking in again
            shown.SuppressDisplay = had != null;
            Present(shown);
        }
    }

    static async void Remove(string tag, string group)
    {
        try { await AppNotificationManager.Default.RemoveByTagAndGroupAsync(tag, group); }
        catch (System.Runtime.InteropServices.COMException e) { Log.Line($"notifications: {e.Message}"); }
    }

    /// Newer words in the place of what was shown, without a banner; nothing once he has put that one away.
    static async void Replace(AppNotification shown)
    {
        try
        {
            var up = await AppNotificationManager.Default.GetAllAsync();
            if (!up.Any(n => n.Tag == shown.Tag && n.Group == shown.Group)) return;
        }
        catch (System.Runtime.InteropServices.COMException e) { Log.Line($"notifications: {e.Message}"); return; }
        shown.SuppressDisplay = true;
        Present(shown);
    }

    /// Take down what was shown for a line that is no longer news.
    static async void Withdraw(string tag)
    {
        Log.Line("notice withdrawn");
        try { await AppNotificationManager.Default.RemoveByTagAsync(tag); }
        catch (System.Runtime.InteropServices.COMException e) { Log.Line($"notifications: {e.Message}"); }
    }

    /// The group a notification is kept in: Windows keeps 64 characters of it, as of a tag.
    static string Group(string thread) => AirbandRadioMethods.NoticeTag(thread);

    /// Shown in his notification centre. Development only: a copy being driven while he uses the computer
    /// (AIRBAND_DEV_BEHIND) keeps its demo notifications out of it, where a click on one would open that copy's
    /// chat under the agent testing it; the log says what it would have shown.
    static void Present(AppNotification shown)
    {
        if (Environment.GetEnvironmentVariable("AIRBAND_DEV_BEHIND") is { Length: > 0 }) { Log.Line($"notice not shown (development): {shown.Tag} in {shown.Group}{(shown.SuppressDisplay ? ", quietly" : "")}: {Said(shown.Payload)}"); return; }
        AppNotificationManager.Default.Show(shown);
    }

    /// What a notification says, for the development log: its words, without what it carries.
    static string Said(string payload) => string.Join(" | ", System.Text.RegularExpressions.Regex.Matches(payload, "<text[^>]*>([^<]*)</text>").Select(m => System.Net.WebUtility.HtmlDecode(m.Groups[1].Value)));

    /// The tag a notification is known by, as the core cuts it to what Windows keeps.
    static string Tag(string id) => AirbandRadioMethods.NoticeTag(id);

    /// He acted on one: whether the window is to come forward.
    public static bool Clicked(AppNotificationActivatedEventArgs e)
    {
        var radio = Radio.Shared;
        // a banner: its agent answered aloud, with the window up to see it
        if (e.Arguments.TryGetValue(Address, out var address))
        {
            radio.Open(address);
            return true;
        }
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

    /// He is looking at the app: the call's banners come down, as they do on the phone and the Mac. His other
    /// notifications are his history: the app coming forward never clears them, only he puts them away.
    public static void Clear()
    {
        if (!on) return;
        foreach (var b in banners.Values) Remove(b.Tag, BannerGroup);
        banners.Clear();
    }
}
