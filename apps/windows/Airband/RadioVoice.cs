// Talking, listening and reading aloud, as RadioModel+Host, +Agents and +Takes are on the Mac: the core says when
// the microphone opens and closes, what is read, and what each recording of his can do; this carries it out with
// the computer's own sound (Sound.cs) and keeps what the window draws of it.
using Microsoft.UI.Dispatching;
using uniffi.airband_core;
using uniffi.airband_radio;

namespace Airband;

sealed partial class Radio
{
    /// The speaker and the microphone.
    public Sound Sound { get; } = new();
    /// The folder his recordings are kept in is his alone before the desk opens and writes any there
    /// (TakesFolder.cs). Made as the radio is, before its constructor opens the desk.
    readonly bool takesProtected = TakesFolder.Protect(Path.Combine(Folder, "radio"));
    /// The words of the talking and listening screens, from the core.
    public static readonly DeskVoiceWords VoiceWording = AirbandRadioMethods.VoiceWords();
    /// The words of the sound around the rest of the computer's, from the core.
    public static readonly DeskSoundWords SoundWording = AirbandRadioMethods.DeskSoundWords();

    /// What the radio is doing, as the core last said.
    public RadioStatus VoiceStatus { get; private set; } = new RadioStatus.Idle();
    /// What he has said so far, while he is still speaking.
    public string Heard { get; private set; } = "";
    /// What the voice is saying now, when the voice service says when each word is spoken.
    public Caption? Speaking { get; private set; }
    /// The message being read aloud from its full text, by id.
    public string? Reading { get; private set; }
    /// The recording of something he said that is playing, by its id.
    public string? PlayingTake { get; private set; }
    /// While he talks to a live listening service over a slow line: how many seconds have not reached it yet.
    public uint? Behind { get; private set; }
    /// The system keeps the microphone from the app: said until he goes to Settings or puts it away.
    public string? MicProblem { get; set; }
    /// Something of the above changed: draw it again.
    public event Action? VoiceChanged;

    void Voiced() => VoiceChanged?.Invoke();

    /// After the core was asked what changed (Refresh): how far behind the listening is, which changes without
    /// the view changing.
    void VoiceRefresh()
    {
        // on a call the computer stays awake, as the core says
        StayAwake.Follow(View?.Calling == true);
        var now = Desk.ListeningBehind();
        if (now == Behind) return;
        Behind = now;
        Voiced();
    }

    /// The computer's own leave to use the microphone: none when Windows keeps it from desktop apps, and he is
    /// told how to give it; none when there is no microphone, and he is told that.
    bool MicAllowed()
    {
        if (Sound.MicRefused())
        {
            MicProblem = AirbandRadioMethods.MicRefused("windows");
            Voiced();
            return false;
        }
        if (!Sound.HasMic())
        {
            Problem?.Invoke(VoiceWording.NoMic);
            return false;
        }
        if (MicProblem != null) { MicProblem = null; Voiced(); }
        return true;
    }

    /// The big button: he wants to say something now, or, open, send what he said. It answers the message he
    /// picked, if he picked one; otherwise the tower works out who it is for, among what he is looking at.
    public void Talk(string? re = null)
    {
        if (View is not { } view) return;
        // not while the core says it stays shut: the listening model is getting ready and nothing can hear him
        if (view.Mic == MicState.Shut && !view.MicOpens) return;
        if (view.Mic == MicState.Shut && !MicAllowed()) return;
        Follow(Desk.Talk(re, view.Focus.Room, view.Focus.Agent));
    }

    /// The sound follows what the core said of the microphone.
    void Follow(MicTap tap)
    {
        switch (tap)
        {
            case MicTap.Opened:
                Heard = "";
                // capturing at once, off this thread: the window does not wait for it
                Sound.OpenMic();
                StopReading();
                break;
            case MicTap.Closed:
                Sound.CloseMic();
                break;
        }
        Refresh();
        Voiced();
    }

    /// He took back what he was saying: the microphone closes and nothing is sent. What had been heard, for when
    /// he wants to finish it by hand.
    public string CancelTalk()
    {
        var heard = Heard;
        Desk.CancelTalk();
        Sound.CloseMic();
        Heard = "";
        Refresh();
        Voiced();
        return heard;
    }

    /// The speaker: on, what arrives is read aloud, and on a call the microphone opens for his reply after each.
    /// It needs the microphone: when that is not allowed it stays off.
    public void SetCalling(bool on)
    {
        if (on && !MicAllowed()) { Refresh(); Voiced(); return; }
        // off: the core is told first, so it hands over no more sound, and then what is playing is cut
        Desk.SetCallMode(on);
        if (!on) Sound.OffDuty();
        if (on) VoiceHints.SpeakerUsed();
        Refresh();
        StayAwake.Follow(View?.Calling == true);
        Voiced();
    }

    /// Read one message aloud, as a call reads it: who said it, then its line. Whatever was being read is left off.
    public void ReadAloud(string message)
    {
        StopReading();
        Reading = message;
        Voiced();
        Task.Run(() =>
        {
            string? wrong = null;
            try { Desk.ReadQuestion(message); }
            catch (RadioException e) { wrong = AirbandRadioMethods.ErrorWords(e); }
            catch (uniffi.airband_radio.UniffiException) { wrong = "It was not read."; }
            ui.TryEnqueue(() =>
            {
                if (Reading == message) { Reading = null; Voiced(); }
                if (wrong != null) Problem?.Invoke(wrong);
            });
        });
    }

    public void StopReading()
    {
        if (Reading == null) return;
        Reading = null;
        Desk.StopReading();
        Sound.Hush();
        Voiced();
    }

    /// Answer an agent waiting on him, aloud: its question is read again with the answers it offers, and then the
    /// microphone opens. What he says is the answer to that question.
    public void AnswerAloud(string agent)
    {
        if (!MicAllowed()) return;
        StopReading();
        var question = Member(agent)?.agent.QuestionId;
        Reading = string.IsNullOrEmpty(question) ? null : question;
        Voiced();
        Task.Run(() =>
        {
            var tap = Desk.AnswerAloud(agent);
            ui.TryEnqueue(() =>
            {
                if (Reading == question) Reading = null;
                Follow(tap);
            });
        });
    }

    // what he said that did not go

    /// Play a recording; asked again, stop it. Never while the microphone is open.
    public void PlayTake(string id)
    {
        if (PlayingTake == id) { Sound.StopClip(); return; }
        Sound.StopClip();
        PlayingTake = id;
        Voiced();
        Task.Run(() =>
        {
            // read a few seconds at a time as it plays, never whole: nothing when it is longer than a take can be
            var take = Desk.TakeClip(id);
            // the speaker is set up here, off the window's thread
            var refused = take == null ? Sound.ClipRefused.Unreadable : Sound.PlayClip(take, (from, length) => Desk.TakeClipPart(id, from, length), () => ui.TryEnqueue(() =>
            {
                if (PlayingTake == id) { PlayingTake = null; Voiced(); }
            }));
            ui.TryEnqueue(() =>
            {
                // stopped while it was being fetched (another one asked for plays in its place by itself)
                if (PlayingTake != id) { if (refused == null && PlayingTake == null) Sound.StopClip(); return; }
                if (refused is { } why)
                {
                    PlayingTake = null;
                    Problem?.Invoke(why == Sound.ClipRefused.MicOpen ? VoiceWording.CloseMicToPlay : VoiceWording.RecordingUnplayable);
                }
                Voiced();
            });
        });
    }

    public void TakeAgain(string id) { Desk.TakeAgain(id); Refresh(); }

    public void DiscardTake(string id)
    {
        if (PlayingTake == id) Sound.StopClip();
        Desk.DiscardTake(id);
        Refresh();
    }

    /// How far the voice has got in what it is saying, by the clock of the sound itself.
    public DeskCaption? CaptionNow()
    {
        if (Speaking is not { } c) return null;
        var at = Sound.ClipPosition() ?? 0;
        return AirbandRadioMethods.CaptionShown(c.Text, [.. c.Starts], [.. c.AtMs], at);
    }

    // DeskHost's sound and words, on the window's thread

    void StatusNow(RadioStatus status)
    {
        VoiceStatus = status;
        if (status is not RadioStatus.Speaking) Speaking = null;
        // his words stay up while they are being sent, and go when the microphone has closed and they have gone
        if (status is not (RadioStatus.Listening or RadioStatus.Sending)) Heard = "";
        Voiced();
    }

    void HearingNow(string text)
    {
        Heard = text;
        Voiced();
    }

    void WordsNow(string text, uint[] starts, uint[] atMs)
    {
        if (text.Length == 0 && Speaking is { } c) { c.Starts.AddRange(starts); c.AtMs.AddRange(atMs); }
        else Speaking = new Caption(text, [.. starts], [.. atMs]);
        Voiced();
    }
}

/// Words being spoken: the text, where each word starts in it (in characters), and when each is said (in
/// milliseconds into the clip).
sealed record Caption(string Text, List<uint> Starts, List<uint> AtMs);

/// When the hints were last shown and what they are about last used, kept in the app's folder: the core says
/// from these whether each is due.
static class VoiceHints
{
    sealed class Kept
    {
        public uint MicTurns { get; set; }
        public ulong SpeakerUsed { get; set; }
        public ulong SpeakerHinted { get; set; }
    }

    static readonly string file = Path.Combine(Radio.Folder, "voice-hints.json");
    static Kept? kept;
    /// When this run of the app began, in milliseconds since 1970, as messages are timed.
    public static readonly ulong Since = (ulong)DateTimeOffset.UtcNow.ToUnixTimeMilliseconds();
    static ulong Now => (ulong)DateTimeOffset.UtcNow.ToUnixTimeSeconds();

    static Kept Read()
    {
        if (kept != null) return kept;
        try { kept = System.Text.Json.JsonSerializer.Deserialize<Kept>(File.ReadAllText(file)); }
        catch (Exception e) when (e is IOException or System.Text.Json.JsonException or UnauthorizedAccessException) { }
        return kept ??= new Kept();
    }

    static void Write(Action<Kept> change)
    {
        var k = Read();
        change(k);
        try { File.WriteAllText(file, System.Text.Json.JsonSerializer.Serialize(k)); }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { Log.Line($"hints: {e.Message}"); }
    }

    public static bool MicHintDue => AirbandRadioMethods.MicHintDue(Read().MicTurns);
    public static void SpokeWithMicHint() => Write(k => k.MicTurns++);
    public static bool SpeakerHintDue => AirbandRadioMethods.SpeakerHintDue(Read().SpeakerUsed, Read().SpeakerHinted, Now);
    public static void SpeakerHinted() => Write(k => k.SpeakerHinted = Now);
    public static void SpeakerUsed() => Write(k => k.SpeakerUsed = Now);
}
