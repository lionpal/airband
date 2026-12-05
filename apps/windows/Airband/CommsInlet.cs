// The microphone hands free, with echo cancellation and noise suppression, as the Mac turns on its input's voice
// processing when it listens for his reply after reading aloud (Voice.swift): without it the computer's own
// speaker, and the room, get into what is heard. Windows gives that to capture in its communications category
// (the "communications" signal processing mode: the sound device's own echo cancellation and noise suppression,
// or Windows' own where it has it), which winmm cannot ask for. So this captures through an AudioGraph whose
// input is the microphone in that category, and hands on 16-bit mono PCM at the asked rate, as the plain
// microphone (Inlet) does. Where it cannot be opened, the plain one is used.
using System.Runtime.InteropServices;
using Windows.Media;
using Windows.Media.Audio;
using Windows.Media.Capture;
using Windows.Media.MediaProperties;
using Windows.Media.Render;

namespace Airband;

sealed class CommsInlet : IInlet
{
    readonly AudioGraph graph;
    readonly AudioFrameOutputNode output;
    readonly Action<byte[]> caught;
    readonly object gate = new();
    bool closed;

    CommsInlet(AudioGraph graph, AudioFrameOutputNode output, Action<byte[]> caught)
    {
        this.graph = graph;
        this.output = output;
        this.caught = caught;
    }

    /// Development only: with `AIRBAND_WINDOWS_DEV_MIC_COMMS` set, the WAV `AIRBAND_WINDOWS_DEV_MIC` names is the
    /// input of the same graph in place of a microphone, so everything but the device itself can be run on a
    /// computer with none; and every capture goes through it, his presses too, as only a paired computer's call
    /// listens for his reply and the demo has none.
    public static bool DevEvery => DevFile != null;
    static string? DevFile =>
        Environment.GetEnvironmentVariable("AIRBAND_WINDOWS_DEV_MIC_COMMS") is { Length: > 0 } && Environment.GetEnvironmentVariable("AIRBAND_WINDOWS_DEV_MIC") is { Length: > 0 } path ? path : null;

    /// The microphone in the communications category, at `rate`; nothing when there is none or Windows would not
    /// open it so. Blocks while it is set up: never on the window's thread.
    public static CommsInlet? Open(uint rate, Action<byte[]> caught)
    {
        var dev = DevFile;
        // a dev stand-in without this asked for is the plain one's (DevInlet)
        if (dev == null && (Environment.GetEnvironmentVariable("AIRBAND_WINDOWS_DEV_MIC") is { Length: > 0 } || Winmm.waveInGetNumDevs() == 0)) return null;
        AudioGraph? graph = null;
        try
        {
            var format = AudioEncodingProperties.CreatePcm(rate, 1, 32);
            format.Subtype = "Float";
            var settings = new AudioGraphSettings(AudioRenderCategory.Communications) { EncodingProperties = format, QuantumSizeSelectionMode = QuantumSizeSelectionMode.SystemDefault };
            var made = AudioGraph.CreateAsync(settings).AsTask().GetAwaiter().GetResult();
            if (made.Status != AudioGraphCreationStatus.Success) { Log.Line($"sound: no communications graph ({made.Status})"); return null; }
            graph = made.Graph;
            IAudioInputNode input;
            if (dev != null)
            {
                var file = Windows.Storage.StorageFile.GetFileFromPathAsync(dev).AsTask().GetAwaiter().GetResult();
                var node = graph.CreateFileInputNodeAsync(file).AsTask().GetAwaiter().GetResult();
                if (node.Status != AudioFileNodeCreationStatus.Success) { Log.Line($"sound: the stand-in did not open ({node.Status})"); graph.Dispose(); return null; }
                input = node.FileInputNode;
            }
            else
            {
                var node = graph.CreateDeviceInputNodeAsync(MediaCategory.Communications).AsTask().GetAwaiter().GetResult();
                if (node.Status != AudioDeviceNodeCreationStatus.Success) { Log.Line($"sound: no communications microphone ({node.Status})"); graph.Dispose(); return null; }
                input = node.DeviceInputNode;
            }
            var output = graph.CreateFrameOutputNode(format);
            input.AddOutgoingConnection(output);
            // A graph with no speaker in it runs its quanta as fast as it can, not at the pace sound is said (seen:
            // twelve minutes of a recording in three seconds). The speaker, with nothing connected to it, keeps
            // the graph to its clock and plays nothing.
            var clock = graph.CreateDeviceOutputNodeAsync().AsTask().GetAwaiter().GetResult();
            if (clock.Status != AudioDeviceNodeCreationStatus.Success) { Log.Line($"sound: no speaker to keep the graph's time ({clock.Status})"); graph.Dispose(); return null; }
            var inlet = new CommsInlet(graph, output, caught);
            graph.QuantumStarted += (_, _) => inlet.Take();
            Log.Line(dev != null ? "sound: hands free through the communications graph, from the stand-in" : "sound: hands free, with the communications category's echo cancellation and noise suppression");
            return inlet;
        }
        catch (Exception e) when (e is COMException or UnauthorizedAccessException or InvalidOperationException or FileNotFoundException or ArgumentException)
        {
            Log.Line($"sound: the communications microphone did not open: {e.GetType().Name}");
            graph?.Dispose();
            return null;
        }
    }

    public void Start() => graph.Start();

    /// What the graph caught since the last time, handed on as 16-bit little-endian PCM.
    void Take()
    {
        lock (gate)
        {
            if (closed) return;
            using var frame = output.GetFrame();
            var pcm = Pcm(frame);
            if (pcm.Length > 0) caught(pcm);
        }
    }

    public void Close()
    {
        graph.Stop();
        // what it holds of the last moment is handed on first
        Take();
        lock (gate) closed = true;
        graph.Dispose();
    }

    static readonly Guid ByteAccess = new("5b0d3235-4dba-4d44-865e-8f1d0e4fd04d");

    /// A frame's float samples as 16-bit PCM. The samples are read where the frame keeps them, through the
    /// buffer's byte access (IMemoryBufferByteAccess), which WinRT gives to native code only.
    static unsafe byte[] Pcm(AudioFrame frame)
    {
        using var buffer = frame.LockBuffer(AudioBufferAccessMode.Read);
        using var reference = buffer.CreateReference();
        var length = (int)buffer.Length;
        if (length < 4) return [];
        var unknown = ((WinRT.IWinRTObject)reference).NativeObject.ThisPtr;
        var iid = ByteAccess;
        if (Marshal.QueryInterface(unknown, in iid, out var access) != 0) return [];
        try
        {
            byte* data;
            uint capacity;
            var getBuffer = (delegate* unmanaged[Stdcall]<IntPtr, byte**, uint*, int>)(*(IntPtr**)access)[3];
            if (getBuffer(access, &data, &capacity) != 0 || data == null) return [];
            var samples = Math.Min(length, (int)capacity) / 4;
            var floats = (float*)data;
            var pcm = new byte[samples * 2];
            for (var i = 0; i < samples; i++)
            {
                var s = (short)Math.Clamp(Math.Round(floats[i] * 32767), short.MinValue, short.MaxValue);
                pcm[2 * i] = (byte)s;
                pcm[2 * i + 1] = (byte)(s >> 8);
            }
            return pcm;
        }
        finally { Marshal.Release(access); }
    }
}
