// The computer's half of the radio: make sound, capture sound, as Voice.swift is on the Mac. Every decision about
// when to do either, which service speaks or listens, and when he has finished talking is in the Rust core; this
// file only carries them out, with Windows' own audio (winmm's waveOut and waveIn, whose mapper turns any rate into
// what the device plays or records).
//
//   Play(rate, pcm, last)   sound the voice he chose made, arriving in parts, played as it arrives; after the line
//                           stutters, a little faster to the end of the clip, its pitch held (TimeStretch.cs)
//   Record…                 the microphone as 16-bit mono PCM at 16 kHz, for what he chose to listen with; hands
//                           free, with echo cancellation and noise suppression where Windows has them (CommsInlet.cs)
//
// Starting and stopping the microphone runs one at a time, under `audio`, in the order it was asked for, as the
// Mac's serial queue does. Two locks are left, each for one thing read across threads: what has been queued to
// play (`playGate`, read by the captions on the window's thread) and what the microphone caught (`recGate`,
// filled by the input's own thread and read by the core's).
//
// Capture starts before the "your turn" tone: the tone sounds once the first sound has been caught, so nothing he
// says from the moment he pressed is lost to the device getting ready.
using System.Runtime.InteropServices;
using Microsoft.Win32;
using uniffi.airband_radio;

namespace Airband;

sealed class Sound
{
    readonly object audio = new();

    // playing what the chosen voice made, as it arrives

    readonly object playGate = new();
    Outlet? voiceOut;
    /// One more each time playing stops: a wait for a clip to end leaves off when what it waited on was stopped.
    int playGen;

    /// How the voice catches up after the line stutters, as the core says.
    static readonly DeskCatchUp catchUp = AirbandRadioMethods.VoiceCatchUp();
    /// When what is queued of this clip will have been heard, by the clock on the wall.
    DateTime queuedUntil;
    /// The clip sped up since the line stuttered, its pitch held: until the clip ends. Nothing at its own pace.
    TimeStretch? stretch;
    /// Each piece of the clip handed to the speaker: where it starts in what the speaker plays and in the clip
    /// (in samples), and the pace it is played at. The clip's own clock is read from these, so words shown with
    /// the voice follow the sound through a stutter or a change of pace.
    readonly List<(long played, long clip, double pace)> pieces = [];
    long playedQueued, clipQueued;

    /// Queue a part of a clip. Returns once it is queued, except on the last part, when it returns as the clip
    /// ends. Called from the core's threads.
    public void Play(uint rate, byte[] pcm, bool last)
    {
        int gen;
        lock (playGate)
        {
            // another rate mid-clip: what is queued is heard first, then the device is opened again at the new one
            if (voiceOut != null && voiceOut.Rate != rate)
            {
                WaitHeard(voiceOut, playGen);
                StopPlaybackLocked();
            }
            if (voiceOut == null)
            {
                voiceOut = Outlet.Open(rate, 1);
                // a rate or a device the system can make nothing of: said, and nothing queued
                if (voiceOut == null) { Log.Line($"sound: a clip at {rate} Hz cannot be played"); return; }
                // a clip starts at its own pace
                queuedUntil = DateTime.UtcNow;
                stretch = null;
                pieces.Clear();
                playedQueued = clipQueued = 0;
            }
            // The line stuttered: what was queued ran out before this part came. Play a little faster, pitch held,
            // until the clip ends, so he is not left further and further behind.
            var now = DateTime.UtcNow;
            if (queuedUntil < now.AddMilliseconds(-catchUp.LateMs))
            {
                if (stretch == null) Log.Line($"sound: the line stuttered {(now - queuedUntil).TotalMilliseconds:F0} ms; catching up at {catchUp.Pace}");
                stretch ??= new TimeStretch(rate, catchUp.Pace);
                queuedUntil = now;
            }
            var pace = stretch == null ? 1 : catchUp.Pace;
            var samples = pcm.Length / 2;
            pieces.Add((playedQueued, clipQueued, pace));
            var sound = stretch?.Push(pcm) ?? pcm;
            if (last && stretch != null) sound = [.. sound, .. stretch.Flush()];
            voiceOut.Write(sound);
            playedQueued += sound.Length / 2;
            clipQueued += samples;
            queuedUntil = queuedUntil.AddSeconds(samples / (double)rate / pace);
            gen = playGen;
        }
        if (!last) return;
        // wait for what is queued to be heard, then give the device back
        Outlet? waiting;
        lock (playGate) waiting = playGen == gen ? voiceOut : null;
        if (waiting != null) WaitHeard(waiting, gen);
        lock (playGate) if (playGen == gen) StopPlaybackLocked();
    }

    /// Until everything queued on `outlet` has been played, or playing is stopped, or a minute has gone.
    void WaitHeard(Outlet outlet, int gen)
    {
        var until = DateTime.UtcNow.AddSeconds(60);
        while (DateTime.UtcNow < until)
        {
            lock (playGate) if (playGen != gen || outlet.Heard) break;
            Thread.Sleep(20);
        }
        // the device's own buffer still sounding the very end
        Thread.Sleep(60);
    }

    void StopPlaybackLocked()
    {
        voiceOut?.Close();
        voiceOut = null;
        playGen++;
    }

    /// Stop whatever the voice is saying.
    public void Hush() { lock (playGate) StopPlaybackLocked(); }

    /// How far into the clip the sound coming out of the speaker is, in milliseconds, by the device's own count of
    /// what it has played. Nothing when no clip is playing.
    public uint? ClipPosition()
    {
        lock (playGate)
        {
            if (voiceOut is not { } o) return null;
            var played = o.Played();
            var i = pieces.FindLastIndex(p => p.played <= played);
            if (i < 0) return 0;
            var (at, clip, pace) = pieces[i];
            // never past what has been queued: if the next piece is late, the clock waits with the sound
            var limit = i + 1 < pieces.Count ? pieces[i + 1].clip : clipQueued;
            var position = Math.Min(clip + (long)((played - at) * pace), limit);
            return (uint)(position * 1000 / o.Rate);
        }
    }

    // a whole clip: a recording of his

    readonly object clipGate = new();
    Outlet? clip;
    Action? clipEnded;
    /// Why a clip did not play.
    public enum ClipRefused { MicOpen, Unreadable }

    /// Play a whole WAV clip. Not while the microphone is open or on its way. `ended` is told, on the thread it
    /// ends on, when the clip is over or stopped. Nothing when it plays.
    public ClipRefused? PlayClip(byte[] wav, Action ended)
    {
        if (MicBusy) return ClipRefused.MicOpen;
        if (Wav.Read(wav) is not { } read) return ClipRefused.Unreadable;
        var outlet = Outlet.Open(read.rate, read.channels);
        if (outlet == null) return ClipRefused.Unreadable;
        StopClip();
        lock (clipGate)
        {
            clip = outlet;
            clipEnded = ended;
        }
        outlet.Write(read.pcm);
        Task.Run(() =>
        {
            while (true)
            {
                lock (clipGate) if (clip != outlet || outlet.Heard) break;
                Thread.Sleep(30);
            }
            ClipOver(outlet);
        });
        return null;
    }

    /// The clip on `outlet` is over: let go of the device and tell. Nothing when another took its place.
    void ClipOver(Outlet outlet)
    {
        Action? told;
        lock (clipGate)
        {
            if (clip != outlet) return;
            clip = null;
            told = clipEnded;
            clipEnded = null;
        }
        outlet.Close();
        told?.Invoke();
    }

    public void StopClip()
    {
        Outlet? playing;
        lock (clipGate) playing = clip;
        if (playing != null) ClipOver(playing);
    }

    // the microphone, as plain audio

    /// The one rate the core listens at, and the only one this records at.
    const uint MicRate = 16000;
    readonly object recGate = new();
    IInlet? inlet;
    /// The microphone is being captured.
    bool recording;
    /// He opened it himself, and the core has not come for the audio yet.
    bool held;
    /// He has just pressed, and the microphone is on its way open.
    bool opening;
    readonly List<byte> captured = [];
    /// Which capture is running: one more each time the microphone starts. Under `audio`.
    int capture;
    /// The capture the core took with RecordStart, so its RecordStop ends that one and never a newer one he
    /// opened since. Under `audio`.
    int? coreHas;

    bool IsRecording { get { lock (recGate) return recording; } }

    /// He has the microphone open, or it is on its way open, or what he said is still waiting to be read.
    public bool MicBusy { get { lock (recGate) return opening || recording || held; } }

    /// The core opened the microphone for him (Desk.Talk said so): start capturing now, off the window's thread.
    /// The core comes for the audio at once; nothing he says meanwhile is lost. When it is capturing already, that
    /// capture is his, and is left as it is.
    public void OpenMic()
    {
        lock (recGate) opening = true;
        Task.Run(() =>
        {
            lock (audio)
            {
                var started = !IsRecording && Start();
                lock (recGate) { held = started; opening = false; }
            }
        });
    }

    /// He pressed again: stop capturing. What was captured stays until the core has read it all.
    public void CloseMic() => Task.Run(() => { lock (audio) Halt(); });

    /// The core wants the microphone at `rate`. If he has already opened it, this is that same capture, from its
    /// beginning. False if the microphone cannot be opened.
    public bool RecordStart(uint rate)
    {
        // the microphone is only ever opened at the one rate the core listens at: another is said, never given wrong
        if (rate != MicRate)
        {
            Log.Line($"sound: the core asked for the microphone at {rate} Hz, and this app records at {MicRate}");
            return false;
        }
        lock (audio)
        {
            bool mine, pressed;
            lock (recGate) { mine = held; pressed = opening && !held; held = false; }
            // opened by his press, and come for before it had started: this starts it, as his, in his hand.
            // Otherwise, not opened by his press: a call listening for his reply, hands free. Not when the system
            // keeps the microphone from the app: a call's reply would be silence
            var ok = mine || (pressed ? Start() : !MicRefused() && Start(handsFree: true));
            coreHas = ok ? capture : null;
            return ok;
        }
    }

    /// Under `audio`. Hands free (a call listening for his reply after reading aloud), with the echo of the
    /// computer's own speaker and the room's noise taken out where Windows can (CommsInlet); else plain.
    bool Start(bool handsFree = false)
    {
        Halt();
        capture++;
        lock (recGate) captured.Clear();
        var first = true;
        var opened = (handsFree || CommsInlet.DevEvery ? CommsInlet.Open(MicRate, Caught) : null) ?? (IInlet?)DevInlet.Open(MicRate, Caught) ?? Inlet.Open(MicRate, Caught);
        void Caught(byte[] bytes)
        {
            if (first)
            {
                first = false;
                // "your turn", once it is really listening; what he said before it is already caught
                Task.Run(() => { if (IsRecording) Tones.Beep(880); });
            }
            lock (recGate)
            {
                // the core reads this as it comes; how long a take may be is the core's to say
                if (recording) { captured.AddRange(bytes); Monitor.PulseAll(recGate); }
            }
        }
        if (opened == null)
        {
            Log.Line("sound: no microphone could be opened");
            return false;
        }
        lock (recGate) recording = true;
        inlet = opened;
        opened.Start();
        return true;
    }

    /// Stop capturing, keeping what was captured for whoever is reading it. Under `audio`.
    void Halt()
    {
        if (inlet is not { } was) return;
        inlet = null;
        // what the device holds of the last moment comes in as it stops, while it still counts as recording
        was.Close();
        lock (recGate) { recording = false; Monitor.PulseAll(recGate); }
        Tones.Beep(660); // "got it"
    }

    /// The next tenth of a second or so of the microphone. Once it has been stopped, what is left of what was
    /// captured, and then nothing: that is how the core knows he has finished.
    public byte[] RecordRead()
    {
        lock (recGate)
        {
            var until = DateTime.UtcNow.AddMilliseconds(500);
            while (recording && captured.Count < 3200)
            {
                var left = until - DateTime.UtcNow;
                if (left <= TimeSpan.Zero || !Monitor.Wait(recGate, left)) break;
            }
            if (captured.Count > 0)
            {
                var out_ = captured.ToArray();
                captured.Clear();
                return out_;
            }
            // never nothing while still recording: that means "stopped" to the core
            return recording ? new byte[320] : [];
        }
    }

    /// The core has finished with the microphone.
    public void RecordStop()
    {
        lock (audio)
        {
            // a turn the core has finished with, after he opened the microphone again: his new capture stays
            var newer = coreHas is { } n && n != capture;
            coreHas = null;
            if (!newer) Forget();
        }
    }

    /// Stop capturing and let go of what was caught. Under `audio`.
    void Forget()
    {
        Halt();
        lock (recGate) { captured.Clear(); held = false; }
    }

    /// The call is over: nothing plays, and the microphone lets go.
    public void OffDuty()
    {
        Hush();
        Task.Run(() => { lock (audio) Forget(); });
    }

    /// Something went wrong and he may not be looking: two short low notes, the second lower.
    public void UhOh() => Task.Run(() => { Tones.Beep(392); Tones.Beep(294); });

    /// Whether Windows keeps the microphone from desktop apps (Settings, Privacy, Microphone): for every app, for
    /// desktop apps, or by the computer's own policy. Recording then gives only silence, so it is said instead.
    public static bool MicRefused()
    {
        const string store = @"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone";
        static bool Denied(RegistryKey root, string path)
        {
            using var key = root.OpenSubKey(path);
            return key?.GetValue("Value") is string v && v.Equals("Deny", StringComparison.OrdinalIgnoreCase);
        }
        try
        {
            return Denied(Registry.LocalMachine, store) || Denied(Registry.CurrentUser, store) || Denied(Registry.CurrentUser, store + @"\NonPackaged");
        }
        catch (Exception e) when (e is System.Security.SecurityException or UnauthorizedAccessException or IOException)
        {
            return false;
        }
    }

    /// Whether the computer has a microphone at all.
    public static bool HasMic() => Environment.GetEnvironmentVariable("AIRBAND_WINDOWS_DEV_MIC") is { Length: > 0 } || Winmm.waveInGetNumDevs() > 0;
}

/// The tones: built in memory, played one after another.
static class Tones
{
    static readonly object gate = new();

    /// On the caller's thread, until it has sounded: never the window's.
    public static void Beep(double frequency)
    {
        var wav = Wav.Tone(frequency, 0.12);
        lock (gate)
        {
            Winmm.PlaySound(wav, IntPtr.Zero, Winmm.SND_MEMORY | Winmm.SND_NODEFAULT);
            Thread.Sleep(60);
        }
    }
}

static class Wav
{
    /// A mono 16-bit WAV of a sine tone, built in memory, its ends faded so it does not click.
    public static byte[] Tone(double frequency, double seconds)
    {
        const int rate = 22050;
        var count = (int)(rate * seconds);
        using var m = new MemoryStream();
        using var w = new BinaryWriter(m);
        w.Write("RIFF"u8); w.Write(36 + count * 2); w.Write("WAVEfmt "u8);
        w.Write(16); w.Write((short)1); w.Write((short)1); w.Write(rate); w.Write(rate * 2); w.Write((short)2); w.Write((short)16);
        w.Write("data"u8); w.Write(count * 2);
        for (var i = 0; i < count; i++)
        {
            var edge = Math.Min(1, Math.Min(i, count - i) / (rate * 0.01));
            // at half the loudness of the voice
            w.Write((short)(Math.Sin(2 * Math.PI * frequency * i / rate) * 0.3 * edge * short.MaxValue));
        }
        w.Flush();
        return m.ToArray();
    }

    /// A WAV's 16-bit PCM, its rate and its channels; nothing when it is not that.
    public static (byte[] pcm, uint rate, ushort channels)? Read(byte[] wav)
    {
        if (wav.Length < 12 || wav[0] != 'R' || wav[1] != 'I' || wav[2] != 'F' || wav[3] != 'F' || wav[8] != 'W' || wav[9] != 'A' || wav[10] != 'V' || wav[11] != 'E') return null;
        uint rate = 0; ushort channels = 0, bits = 0;
        for (var at = 12; at + 8 <= wav.Length;)
        {
            var id = System.Text.Encoding.ASCII.GetString(wav, at, 4);
            var size = (int)BitConverter.ToUInt32(wav, at + 4);
            var body = at + 8;
            if (id == "fmt " && size >= 16 && body + 16 <= wav.Length)
            {
                if (BitConverter.ToUInt16(wav, body) != 1) return null; // PCM only
                channels = BitConverter.ToUInt16(wav, body + 2);
                rate = BitConverter.ToUInt32(wav, body + 4);
                bits = BitConverter.ToUInt16(wav, body + 14);
            }
            else if (id == "data")
            {
                if (rate == 0 || bits != 16 || channels is 0 or > 2) return null;
                var length = Math.Min(size, wav.Length - body);
                return (wav[body..(body + length)], rate, channels);
            }
            at = body + size + (size & 1);
        }
        return null;
    }
}

/// One stream to the speaker: parts queued as they come, each played in turn.
sealed class Outlet
{
    readonly IntPtr device;
    readonly List<IntPtr> queued = [];
    readonly ushort block;
    public uint Rate { get; }
    bool closed;

    Outlet(IntPtr device, uint rate, ushort channels)
    {
        this.device = device;
        Rate = rate;
        block = (ushort)(2 * channels);
    }

    public static Outlet? Open(uint rate, ushort channels)
    {
        if (rate == 0) return null;
        var format = Winmm.Format(rate, channels);
        return Winmm.waveOutOpen(out var device, Winmm.WAVE_MAPPER, ref format, IntPtr.Zero, IntPtr.Zero, 0) == 0 ? new Outlet(device, rate, channels) : null;
    }

    public void Write(byte[] pcm)
    {
        var length = pcm.Length - pcm.Length % block;
        if (length <= 0 || closed) return;
        Reclaim();
        var header = Winmm.Header(pcm, length);
        if (Winmm.waveOutPrepareHeader(device, header, Winmm.HeaderSize) != 0 || Winmm.waveOutWrite(device, header, Winmm.HeaderSize) != 0)
        {
            Winmm.Free(header);
            return;
        }
        queued.Add(header);
    }

    /// Everything queued has been played.
    public bool Heard
    {
        get
        {
            Reclaim();
            return queued.Count == 0;
        }
    }

    /// Samples played since it was opened.
    public long Played()
    {
        var t = new Winmm.MMTIME { wType = Winmm.TIME_SAMPLES };
        return Winmm.waveOutGetPosition(device, ref t, (uint)Marshal.SizeOf<Winmm.MMTIME>()) == 0 && t.wType == Winmm.TIME_SAMPLES ? t.u : 0;
    }

    /// Let go of the parts played.
    void Reclaim()
    {
        while (queued.Count > 0 && Winmm.Done(queued[0]))
        {
            Winmm.waveOutUnprepareHeader(device, queued[0], Winmm.HeaderSize);
            Winmm.Free(queued[0]);
            queued.RemoveAt(0);
        }
    }

    public void Close()
    {
        if (closed) return;
        closed = true;
        Winmm.waveOutReset(device);
        foreach (var h in queued)
        {
            Winmm.waveOutUnprepareHeader(device, h, Winmm.HeaderSize);
            Winmm.Free(h);
        }
        queued.Clear();
        Winmm.waveOutClose(device);
    }
}

/// A microphone: started, then closed, handing on what it catches as it comes.
interface IInlet
{
    void Start();
    /// Stop: what it holds of the last moment is handed on first.
    void Close();
}

/// Development only: `AIRBAND_WINDOWS_DEV_MIC` names a WAV (16-bit mono, 16 kHz) that stands in for the
/// microphone, heard at the pace it was said and then silence, for a computer with no microphone or a run nobody
/// is there to talk in.
sealed class DevInlet(byte[] pcm, Action<byte[]> caught) : IInlet
{
    volatile bool running;
    Thread? reader;

    public static DevInlet? Open(uint rate, Action<byte[]> caught)
    {
        if (Environment.GetEnvironmentVariable("AIRBAND_WINDOWS_DEV_MIC") is not { Length: > 0 } path) return null;
        try { return Wav.Read(File.ReadAllBytes(path)) is { } w && w.rate == rate && w.channels == 1 ? new DevInlet(w.pcm, caught) : null; }
        catch (IOException) { return null; }
    }

    public void Start()
    {
        running = true;
        reader = new Thread(() =>
        {
            for (var at = 0; running; at += 3200)
            {
                Thread.Sleep(100);
                caught(at < pcm.Length ? pcm[at..Math.Min(pcm.Length, at + 3200)] : new byte[3200]);
            }
        }) { IsBackground = true };
        reader.Start();
    }

    public void Close()
    {
        running = false;
        reader?.Join();
    }
}

/// The microphone: buffers of a tenth of a second each, handed back full and queued again, on a thread of its own.
sealed class Inlet : IInlet
{
    const int Buffers = 8;
    readonly IntPtr device;
    readonly AutoResetEvent filled;
    readonly Action<byte[]> caught;
    readonly Queue<IntPtr> queued = new();
    readonly int size;
    Thread? reader;
    volatile bool running;

    Inlet(IntPtr device, AutoResetEvent filled, uint rate, Action<byte[]> caught)
    {
        this.device = device;
        this.filled = filled;
        this.caught = caught;
        size = (int)(rate / 10 * 2);
    }

    public static Inlet? Open(uint rate, Action<byte[]> caught)
    {
        if (!Sound.HasMic()) return null;
        var format = Winmm.Format(rate, 1);
        var filled = new AutoResetEvent(false);
        if (Winmm.waveInOpen(out var device, Winmm.WAVE_MAPPER, ref format, filled.SafeWaitHandle.DangerousGetHandle(), IntPtr.Zero, Winmm.CALLBACK_EVENT) != 0)
        {
            filled.Dispose();
            return null;
        }
        var inlet = new Inlet(device, filled, rate, caught);
        for (var i = 0; i < Buffers; i++)
        {
            var h = Winmm.Header(new byte[inlet.size], inlet.size);
            Winmm.waveInPrepareHeader(device, h, Winmm.HeaderSize);
            Winmm.waveInAddBuffer(device, h, Winmm.HeaderSize);
            inlet.queued.Enqueue(h);
        }
        return inlet;
    }

    public void Start()
    {
        running = true;
        reader = new Thread(() =>
        {
            while (running)
            {
                filled.WaitOne(200);
                Harvest(again: true);
            }
        }) { IsBackground = true, Name = "airband microphone" };
        reader.Start();
        Winmm.waveInStart(device);
    }

    /// Hand on each buffer filled, in order; queued again while it records.
    void Harvest(bool again)
    {
        lock (queued)
        {
            while (queued.Count > 0 && Winmm.Done(queued.Peek()))
            {
                var h = queued.Dequeue();
                var got = Winmm.Recorded(h);
                if (got.Length > 0) caught(got);
                if (!again) continue;
                Winmm.ClearDone(h);
                if (Winmm.waveInAddBuffer(device, h, Winmm.HeaderSize) == 0) queued.Enqueue(h);
            }
        }
    }

    /// Stop recording: what the device holds of the last moment is handed on first.
    public void Close()
    {
        running = false;
        filled.Set();
        reader?.Join();
        Winmm.waveInStop(device);
        // every buffer comes back, the one being filled with what it has
        Winmm.waveInReset(device);
        Harvest(again: false);
        lock (queued)
        {
            foreach (var h in queued)
            {
                Winmm.waveInUnprepareHeader(device, h, Winmm.HeaderSize);
                Winmm.Free(h);
            }
            queued.Clear();
        }
        Winmm.waveInClose(device);
        filled.Dispose();
    }
}

/// Windows' own audio, as winmm gives it.
static class Winmm
{
    public const uint WAVE_MAPPER = 0xFFFFFFFF;
    public const uint CALLBACK_EVENT = 0x00050000;
    public const uint TIME_SAMPLES = 0x0002;
    public const uint SND_MEMORY = 0x0004;
    public const uint SND_NODEFAULT = 0x0002;
    const uint WHDR_DONE = 0x00000001;

    [StructLayout(LayoutKind.Sequential)]
    public struct WAVEFORMATEX { public ushort wFormatTag, nChannels; public uint nSamplesPerSec, nAvgBytesPerSec; public ushort nBlockAlign, wBitsPerSample, cbSize; }

    [StructLayout(LayoutKind.Sequential)]
    public struct WAVEHDR { public IntPtr lpData; public uint dwBufferLength, dwBytesRecorded; public IntPtr dwUser; public uint dwFlags, dwLoops; public IntPtr lpNext, reserved; }

    [StructLayout(LayoutKind.Sequential)]
    public struct MMTIME { public uint wType; public uint u; public uint pad; }

    public static readonly uint HeaderSize = (uint)Marshal.SizeOf<WAVEHDR>();
    static readonly int FlagsAt = (int)Marshal.OffsetOf<WAVEHDR>(nameof(WAVEHDR.dwFlags));
    static readonly int RecordedAt = (int)Marshal.OffsetOf<WAVEHDR>(nameof(WAVEHDR.dwBytesRecorded));

    public static WAVEFORMATEX Format(uint rate, ushort channels) => new()
    {
        wFormatTag = 1,
        nChannels = channels,
        nSamplesPerSec = rate,
        nAvgBytesPerSec = rate * 2u * channels,
        nBlockAlign = (ushort)(2 * channels),
        wBitsPerSample = 16,
    };

    /// A header and its data, out of the collector's reach while the device has them.
    public static IntPtr Header(byte[] data, int length)
    {
        var bytes = Marshal.AllocHGlobal(length);
        Marshal.Copy(data, 0, bytes, length);
        var header = Marshal.AllocHGlobal((int)HeaderSize);
        Marshal.StructureToPtr(new WAVEHDR { lpData = bytes, dwBufferLength = (uint)length }, header, false);
        return header;
    }

    public static void Free(IntPtr header)
    {
        Marshal.FreeHGlobal(Marshal.PtrToStructure<WAVEHDR>(header).lpData);
        Marshal.FreeHGlobal(header);
    }

    public static bool Done(IntPtr header) => ((uint)Marshal.ReadInt32(header, FlagsAt) & WHDR_DONE) != 0;
    public static void ClearDone(IntPtr header) => Marshal.WriteInt32(header, FlagsAt, (int)((uint)Marshal.ReadInt32(header, FlagsAt) & ~WHDR_DONE));

    public static byte[] Recorded(IntPtr header)
    {
        var got = Marshal.ReadInt32(header, RecordedAt);
        var data = new byte[got];
        if (got > 0) Marshal.Copy(Marshal.PtrToStructure<WAVEHDR>(header).lpData, data, 0, got);
        return data;
    }

    [DllImport("winmm.dll")] public static extern int waveOutOpen(out IntPtr device, uint id, ref WAVEFORMATEX format, IntPtr callback, IntPtr instance, uint flags);
    [DllImport("winmm.dll")] public static extern int waveOutPrepareHeader(IntPtr device, IntPtr header, uint size);
    [DllImport("winmm.dll")] public static extern int waveOutUnprepareHeader(IntPtr device, IntPtr header, uint size);
    [DllImport("winmm.dll")] public static extern int waveOutWrite(IntPtr device, IntPtr header, uint size);
    [DllImport("winmm.dll")] public static extern int waveOutReset(IntPtr device);
    [DllImport("winmm.dll")] public static extern int waveOutClose(IntPtr device);
    [DllImport("winmm.dll")] public static extern int waveOutGetPosition(IntPtr device, ref MMTIME time, uint size);
    [DllImport("winmm.dll")] public static extern int waveInOpen(out IntPtr device, uint id, ref WAVEFORMATEX format, IntPtr callback, IntPtr instance, uint flags);
    [DllImport("winmm.dll")] public static extern int waveInPrepareHeader(IntPtr device, IntPtr header, uint size);
    [DllImport("winmm.dll")] public static extern int waveInUnprepareHeader(IntPtr device, IntPtr header, uint size);
    [DllImport("winmm.dll")] public static extern int waveInAddBuffer(IntPtr device, IntPtr header, uint size);
    [DllImport("winmm.dll")] public static extern int waveInStart(IntPtr device);
    [DllImport("winmm.dll")] public static extern int waveInStop(IntPtr device);
    [DllImport("winmm.dll")] public static extern int waveInReset(IntPtr device);
    [DllImport("winmm.dll")] public static extern int waveInClose(IntPtr device);
    [DllImport("winmm.dll")] public static extern uint waveInGetNumDevs();
    [DllImport("winmm.dll", EntryPoint = "PlaySoundW")] public static extern bool PlaySound(byte[] sound, IntPtr module, uint flags);
}
