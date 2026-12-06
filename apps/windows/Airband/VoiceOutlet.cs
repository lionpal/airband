// A voice played as a communication, so Windows turns his other sound down under it, as the phone's voice-prompt
// session ducks his music while an agent speaks (Voice.swift). winmm cannot say what a stream is for; an AudioGraph
// in the communications category can, and Windows lowers other apps' sound while one plays (by as much as he set
// in Sound settings, Communications: by 80% unless he changed it). When it is played so is the core's
// (DeskSound.LowerOthers); where a graph cannot be made the plain speaker (Outlet) plays it.
using System.Runtime.InteropServices;
using Windows.Media;
using Windows.Media.Audio;
using Windows.Media.MediaProperties;
using Windows.Media.Render;

namespace Airband;

/// One stream to the speaker: parts queued as they come, each played in turn.
interface IOutlet
{
    uint Rate { get; }
    void Write(byte[] pcm);
    /// Everything queued has been played.
    bool Heard { get; }
    /// Samples played since it was opened, of one channel.
    long Played();
    void Close();
}

sealed class VoiceOutlet : IOutlet
{
    readonly AudioGraph graph;
    readonly AudioFrameInputNode input;
    readonly ushort channels;
    /// Samples of one channel handed to the graph.
    long written;
    bool closed;
    public uint Rate { get; }

    VoiceOutlet(AudioGraph graph, AudioFrameInputNode input, uint rate, ushort channels)
    {
        this.graph = graph;
        this.input = input;
        Rate = rate;
        this.channels = channels;
    }

    /// A graph to the speaker at `rate`, playing as a communication; nothing when Windows would not make one.
    /// Blocks while it is set up: never on the window's thread.
    public static VoiceOutlet? Open(uint rate, ushort channels)
    {
        if (rate == 0 || channels is 0 or > 2) return null;
        AudioGraph? graph = null;
        try
        {
            var format = AudioEncodingProperties.CreatePcm(rate, channels, 32);
            format.Subtype = "Float";
            // development only: played as media, which lowers nothing (OtherSound.Dry)
            var category = OtherSound.Dry ? AudioRenderCategory.Media : AudioRenderCategory.Communications;
            var made = AudioGraph.CreateAsync(new AudioGraphSettings(category) { EncodingProperties = format }).AsTask().GetAwaiter().GetResult();
            if (made.Status != AudioGraphCreationStatus.Success) { Log.Line($"sound: no graph to speak through ({made.Status})"); return null; }
            graph = made.Graph;
            var speaker = graph.CreateDeviceOutputNodeAsync().AsTask().GetAwaiter().GetResult();
            if (speaker.Status != AudioDeviceNodeCreationStatus.Success) { Log.Line($"sound: no speaker for the graph ({speaker.Status})"); graph.Dispose(); return null; }
            var input = graph.CreateFrameInputNode(format);
            input.AddOutgoingConnection(speaker.DeviceOutputNode);
            graph.Start();
            if (OtherSound.Dry) Log.Line("sound: would lower other sound while the voice speaks");
            return new VoiceOutlet(graph, input, rate, channels);
        }
        catch (Exception e) when (e is COMException or UnauthorizedAccessException or InvalidOperationException or ArgumentException)
        {
            Log.Line($"sound: the voice could not be played as a communication: {e.GetType().Name}");
            graph?.Dispose();
            return null;
        }
    }

    public void Write(byte[] pcm)
    {
        var samples = pcm.Length / 2 / channels * channels;
        if (samples == 0 || closed) return;
        var frame = new AudioFrame((uint)(samples * 4));
        using (var buffer = frame.LockBuffer(AudioBufferAccessMode.Write))
        using (var reference = buffer.CreateReference())
        {
            FrameBytes.Write(reference, Sound.Muted ? new byte[samples * 2] : pcm, samples);
        }
        input.AddFrame(frame);
        written += samples / channels;
    }

    public bool Heard => closed || input.QueuedSampleCount == 0;

    public long Played() => written - (long)input.QueuedSampleCount / channels;

    public void Close()
    {
        if (closed) return;
        closed = true;
        graph.Stop();
        graph.Dispose();
    }
}

/// An AudioFrame's samples where the frame keeps them, through the buffer's byte access (IMemoryBufferByteAccess),
/// which WinRT gives to native code only.
static unsafe class FrameBytes
{
    static readonly Guid ByteAccess = new("5b0d3235-4dba-4d44-865e-8f1d0e4fd04d");

    /// `run` with the buffer's bytes and their length; nothing when they cannot be reached.
    static bool With(Windows.Foundation.IMemoryBufferReference reference, Func<IntPtr, int, bool> run)
    {
        var unknown = ((WinRT.IWinRTObject)reference).NativeObject.ThisPtr;
        var iid = ByteAccess;
        if (Marshal.QueryInterface(unknown, in iid, out var access) != 0) return false;
        try
        {
            byte* data;
            uint capacity;
            var getBuffer = (delegate* unmanaged[Stdcall]<IntPtr, byte**, uint*, int>)(*(IntPtr**)access)[3];
            if (getBuffer(access, &data, &capacity) != 0 || data == null) return false;
            return run((IntPtr)data, (int)Math.Min(capacity, reference.Capacity));
        }
        finally { Marshal.Release(access); }
    }

    /// The float samples of a frame read for capture, as 16-bit little-endian PCM.
    public static byte[] Pcm(Windows.Foundation.IMemoryBufferReference reference, int length)
    {
        byte[] pcm = [];
        With(reference, (at, capacity) =>
        {
            var samples = Math.Min(length, capacity) / 4;
            var floats = (float*)at;
            pcm = new byte[samples * 2];
            for (var i = 0; i < samples; i++)
            {
                var s = (short)Math.Clamp(Math.Round(floats[i] * 32767), short.MinValue, short.MaxValue);
                pcm[2 * i] = (byte)s;
                pcm[2 * i + 1] = (byte)(s >> 8);
            }
            return true;
        });
        return pcm;
    }

    /// 16-bit little-endian PCM into a frame made for playing, as floats.
    public static void Write(Windows.Foundation.IMemoryBufferReference reference, byte[] pcm, int samples) =>
        With(reference, (at, capacity) =>
        {
            var floats = (float*)at;
            var n = Math.Min(samples, capacity / 4);
            for (var i = 0; i < n; i++) floats[i] = (short)(pcm[2 * i] | pcm[2 * i + 1] << 8) / 32768f;
            return true;
        });
}
