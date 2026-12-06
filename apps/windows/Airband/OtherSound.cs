// The rest of the computer's sound while he talks, as the phone's audio session does it (Voice.swift): his music
// paused when he opens the microphone, and played again when he is done; only what this paused, never what he
// paused himself. Windows' own media controls (the system's list of what is playing, as its volume flyout shows
// it) pause and play each app that takes part. When it happens is the core's (desk_sound); whether it happens at
// all is his setting, "Pause music while you talk", on unless he turned it off.
//
// Development only: with `AIRBAND_WINDOWS_DEV_SOUND_DRY` set, nothing is paused, played again or lowered; what
// would have been is written to the log. A copy being tested never touches the sound of whoever is at the computer.
using Windows.Media.Control;

namespace Airband;

static class OtherSound
{
    public static readonly bool Dry = Environment.GetEnvironmentVariable("AIRBAND_WINDOWS_DEV_SOUND_DRY") is { Length: > 0 };

    // his setting, kept in the app's folder as he left it: a file there means he turned it off

    static readonly string offFile = Path.Combine(Radio.Folder, "pause-music-off");
    static bool pauses = !File.Exists(offFile);

    public static bool PausesMusic
    {
        get => pauses;
        set
        {
            if (pauses == value) return;
            pauses = value;
            try
            {
                if (pauses) File.Delete(offFile); else File.WriteAllText(offFile, "");
            }
            catch (IOException) { }
            catch (UnauthorizedAccessException) { }
        }
    }

    // pausing and playing again

    static readonly object gate = new();
    /// The apps this paused, by the id Windows knows each by: only these are played again.
    static readonly HashSet<string> paused = [];
    /// One more each time something is paused: playing again, a moment later, leaves off if it was paused since.
    static int turn;

    /// Pause whatever is playing. Off the caller's thread: the microphone does not wait for it.
    public static void Pause()
    {
        int now;
        lock (gate) now = ++turn;
        Task.Run(async () =>
        {
            try
            {
                foreach (var session in (await GlobalSystemMediaTransportControlsSessionManager.RequestAsync()).GetSessions())
                {
                    var info = session.GetPlaybackInfo();
                    if (info.PlaybackStatus != GlobalSystemMediaTransportControlsSessionPlaybackStatus.Playing || !info.Controls.IsPauseEnabled) continue;
                    var app = session.SourceAppUserModelId;
                    if (Dry) { Log.Line($"sound: would pause {app}"); continue; }
                    if (await session.TryPauseAsync())
                    {
                        lock (gate) paused.Add(app);
                        Log.Line($"sound: paused {app} while he talks");
                    }
                }
            }
            catch (Exception e) when (e is System.Runtime.InteropServices.COMException or UnauthorizedAccessException or InvalidOperationException)
            {
                Log.Line($"sound: his music could not be paused: {e.GetType().Name}");
            }
        });
    }

    /// He is done: once the closing tone has sounded, what this paused plays again, unless `again` says the
    /// microphone has opened again meanwhile.
    public static void PlayAgain(Func<bool> again)
    {
        int was;
        lock (gate)
        {
            if (paused.Count == 0 && !Dry) return;
            was = turn;
        }
        Task.Run(async () =>
        {
            await Task.Delay(300);
            string[] apps;
            lock (gate)
            {
                if (turn != was || again()) return;
                apps = [.. paused];
                paused.Clear();
            }
            if (Dry) { Log.Line("sound: would play again what was paused"); return; }
            try
            {
                foreach (var session in (await GlobalSystemMediaTransportControlsSessionManager.RequestAsync()).GetSessions())
                {
                    if (!apps.Contains(session.SourceAppUserModelId)) continue;
                    // he started or stopped it himself meanwhile: left as he has it
                    if (session.GetPlaybackInfo().PlaybackStatus != GlobalSystemMediaTransportControlsSessionPlaybackStatus.Paused) continue;
                    await session.TryPlayAsync();
                    Log.Line($"sound: {session.SourceAppUserModelId} plays again");
                }
            }
            catch (Exception e) when (e is System.Runtime.InteropServices.COMException or UnauthorizedAccessException or InvalidOperationException)
            {
                Log.Line($"sound: his music could not be played again: {e.GetType().Name}");
            }
        });
    }
}
