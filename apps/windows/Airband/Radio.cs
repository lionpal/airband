// Glue between the Rust core and the window, as RadioModel.swift is on the Mac. The core's desk holds every paired
// computer as one and decides everything about the chat: what is waiting, what is done, where a message goes. This
// holds what the window draws from (the desk's view), answers the core's host calls (it calls them on its own
// threads), and keeps nothing of its own but whether the window is in front of him.
using Microsoft.UI.Dispatching;
using uniffi.airband_core;
using uniffi.airband_radio;

namespace Airband;

sealed partial class Radio : DeskHost
{
    static Radio? shared;
    /// Opened once, on the window's thread, before the window.
    public static Radio Shared => shared ??= new Radio();

    /// The app's own folder: %LOCALAPPDATA%\dev.airband.windows. The core keeps the chat and what he chose in
    /// `radio` there; the sealed keys and links are in `vault`. The Store's package keeps its own (Packaged.cs).
    public static string Folder { get; } = Environment.GetEnvironmentVariable("AIRBAND_WINDOWS_DIR") is { Length: > 0 } dev
        // development only: a copy built elsewhere runs on a folder of its own, beside the one he uses
        ? dev
        : Packaged.Is ? Packaged.Folder
        : Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "dev.airband.windows");

    public Desk Desk { get; }
    /// What the window shows, as the desk last gave it. Nothing until the first refresh.
    public DeskView? View { get; private set; }
    /// The view changed: draw it again.
    public event Action? Changed;
    /// Something he must be told.
    public event Action<string>? Problem;

    /// The colours and words every desktop app draws with, from the core.
    public static readonly DeskColours Colours = AirbandRadioMethods.Colours();
    public static readonly DeskWords Wording = AirbandRadioMethods.DeskWords();

    readonly DispatcherQueue ui;
    /// The window's thread, for what arrives on another.
    public DispatcherQueue Ui => ui;
    readonly DpapiVault vault;
    /// Whether the window is in front of him, readable from the core's threads.
    volatile bool front = true;

    Radio()
    {
        ui = DispatcherQueue.GetForCurrentThread();
        Directory.CreateDirectory(Folder);
        var dir = Path.Combine(Folder, "radio");
        Directory.CreateDirectory(dir);
        vault = new DpapiVault(Path.Combine(Folder, "vault"));
        // the newest catalogue of services and models this computer has kept, before anything is listed from it
        AirbandRadioMethods.LoadCatalog(dir);
        Desk = Desk.Open(dir, this);
        // the list of his agents is always beside the chat on a desktop: the core keeps its order while it is open
        Desk.ShowAgents(true);
        Links(Desk.LinksRead(Kept(AirbandRadioMethods.PairingLinks(vault))));
    }

    static KeptLinks Kept(LinksFound found) => found switch
    {
        LinksFound.Found f => new KeptLinks.Found(f.Links),
        LinksFound.Nothing => new KeptLinks.Nothing(),
        _ => new KeptLinks.Unread(),
    };

    /// Do what the core said after a change to the pairings: keep the links it gives, and tell him what it says.
    /// What he was told, or nothing.
    string? Links(LinksNow now)
    {
        var wrong = now.Told;
        if (now.Keep is { } keep && !AirbandRadioMethods.KeepPairingLinks(vault, keep)) wrong = now.NotKept;
        if (wrong != null) Problem?.Invoke(wrong);
        Refresh();
        return wrong;
    }

    /// The link `airband pair` prints, pasted. What was wrong, in words for him, or nothing when it was taken.
    public string? Pair(string link) => Links(Desk.Pair(link.Trim()));
    public void Forget(string computer) => Links(Desk.Forget(computer));
    public void TryDemo() { Desk.OpenDemo(); Refresh(); }
    public void LeaveDemo() { Desk.LeaveDemo(); Refresh(); }

    /// Ask the desk what changed and draw it, on the window's thread.
    public void Refresh()
    {
        // what the screen shows is in front of him: read, before it is drawn
        Desk.Shown();
        // the core says whether anything on the screens changed: only then is anything drawn again
        var change = Desk.Update();
        VoiceRefresh();
        JoinRefresh();
        if (change.View is not { } now) return;
        View = now;
        Changed?.Invoke();
        // nothing wakes a desktop app: it tells him itself what would have woken his phone
        Notices.Tell(Desk.Alerts(now.Rooms));
    }

    /// The window came forward or went behind another.
    public void SetFront(bool on)
    {
        if (front == on) return;
        front = on;
        if (!on) return;
        CheckClipboard();
        // he is looking at the app: the call's banners come down; his notifications stay as his history
        Notices.Clear();
        Refresh();
        Task.Run(Desk.Wake);
    }

    public void Look(string? room = null, string? agent = null) { Desk.Look(room, agent); Refresh(); }
    public void Pick(string? message) { Desk.Pick(message); Refresh(); }

    /// Send what he typed: to the message he picked if he picked one, else to whoever the desk works out from his
    /// words and where he is looking. Handed to the core off the window's thread, one send after another in the
    /// order he sent them; `back` is given his words again, on the window's thread, when nothing could take them.
    public void Send(string text, Action<string?> back)
    {
        var focus = View?.Focus;
        var (room, agent) = (focus?.Room, focus?.Agent);
        lock (sendsLock)
        {
            sends = sends.ContinueWith(_ =>
            {
                string? words;
                try { words = Desk.Send(text, null, room, agent); }
                catch (Exception e) { Log.Line($"send: {e.GetType().Name}"); words = text; }
                ui.TryEnqueue(() => { Refresh(); back(words); });
            }, TaskScheduler.Default);
        }
    }
    /// The sends handed to the core, one after another.
    Task sends = Task.CompletedTask;
    readonly object sendsLock = new();

    public void Tap(ChatMessage m, Tapped tapped) => Tell("It was not sent.", () => Desk.Tap(m.Id, tapped));
    public void PickSeveral(ChatMessage m, uint[] picks) => Tell("It was not sent.", () => Desk.PickSeveral(m.Id, picks));
    public void OpenWhole(ChatMessage m) { Desk.OpenWhole(m.Id); Refresh(); }
    public void Reconnect() => Task.Run(Desk.Reconnect);

    /// One of the core's calls that may wait on his computer: off the window's thread, and what went wrong told
    /// in the core's words.
    public void Tell(string fallback, Action call)
    {
        Task.Run(() =>
        {
            string? wrong = null;
            try { call(); }
            catch (RadioException e) { wrong = AirbandRadioMethods.ErrorWords(e); }
            catch (uniffi.airband_radio.UniffiException e) { Log.Line($"{fallback} {e.GetType().Name}"); wrong = fallback; }
            ui.TryEnqueue(() =>
            {
                if (wrong != null) Problem?.Invoke(wrong);
                Refresh();
            });
        });
    }

    /// A picture of a message's, fetched into a file: its path, or nothing when it could not be.
    public Task<string?> Picture(string message, string picture) => Task.Run(() =>
    {
        try { return Desk.Picture(message, picture); }
        catch (uniffi.airband_radio.UniffiException) { return null; }
    });

    /// Every agent on the radio, with its team, by id.
    public (DeskMember agent, DeskRoom team)? Member(string id)
    {
        foreach (var room in View?.Rooms ?? [])
            foreach (var m in room.Members)
                if (m.Id == id) return (m, room);
        return null;
    }

    // DeskHost: called by the core, on its own threads

    public Vault Vault() => vault;

    public HostDevice Device()
    {
        var v = Environment.OSVersion.Version;
        // Windows 11 still says 10: its builds from 22000 on are 11
        var major = (uint)(v.Major == 10 && v.Build >= 22000 ? 11 : v.Major);
        // no engine of its own: the listening model runs in the core (its phonon-onnx engine)
        return new HostDevice(Engines: [], Os: "windows", OsVersion: major, OsBuild: v.Build.ToString(), TeamColours: (byte)Colours.Teams.Length, Arch: "", Kind: DeviceKind.Pc);
    }

    void DeskHost.Changed() => ui.TryEnqueue(Refresh);
    public void Status(RadioStatus status) => ui.TryEnqueue(() => StatusNow(status));
    public void Note(string text, NoteLevel level)
    {
        // he may not be looking at the screen: what went wrong, or wants him, is heard as well as shown
        if (level is NoteLevel.Error or NoteLevel.Warning) Sound.UhOh();
        ui.TryEnqueue(() => Problem?.Invoke(text));
    }
    /// Tell him something, on the window's thread.
    public void Say(string text) => ui.TryEnqueue(() => Problem?.Invoke(text));
    public void Hearing(string text) => ui.TryEnqueue(() => HearingNow(text));
    public void Words(string text, uint[] starts, uint[] atMs) => ui.TryEnqueue(() => WordsNow(text, starts, atMs));
    public bool Watching() => front;

    // Sound: the computer's own speaker and microphone (Sound.cs, RadioVoice.cs)
    public string? Play(uint rate, byte[] pcm, bool last) { Sound.Play(rate, pcm, last); return null; }
    public bool RecordStart(uint rate) => Sound.RecordStart(rate);
    public byte[] RecordRead() => Sound.RecordRead();
    public void RecordStop() => Sound.RecordStop();
    public byte[]? RunModel(string engine, string folder, ChoiceJob job, byte[] input) => null;
}
