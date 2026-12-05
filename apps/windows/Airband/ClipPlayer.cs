// A short clip played once: a voice's sample before he chooses it, or a sentence in the voice he chose. Windows'
// own media player, apart from the speaker the chat reads aloud with, so hearing a sample never waits on it.
using Windows.Media.Core;
using Windows.Media.Playback;
using Windows.Storage.Streams;

namespace Airband;

static class ClipPlayer
{
    static MediaPlayer? player;

    /// A clip as it was published (WAV, MP3, Ogg or FLAC). False when it could not be started.
    public static bool Play(byte[] clip, Action ended) => Start(clip, Kind(clip), ended);

    /// 16-bit little-endian mono PCM at `rate` samples a second, as the core makes speech.
    public static bool PlayPcm(uint rate, byte[] pcm, Action ended) => Start(Wave(rate, pcm), "audio/wav", ended);

    public static void Stop()
    {
        player?.Dispose();
        player = null;
    }

    static bool Start(byte[] clip, string kind, Action ended)
    {
        Stop();
        if (clip.Length == 0) return false;
        try
        {
            var stream = new InMemoryRandomAccessStream();
            using (var writer = new DataWriter(stream.GetOutputStreamAt(0)))
            {
                writer.WriteBytes(clip);
                writer.StoreAsync().AsTask().Wait();
                writer.FlushAsync().AsTask().Wait();
                writer.DetachStream();
            }
            stream.Seek(0);
            var now = new MediaPlayer { Source = MediaSource.CreateFromStream(stream, kind) };
            now.MediaEnded += (_, _) => ended();
            now.MediaFailed += (_, e) => { Log.Line($"clip: {e.Error} {e.ErrorMessage}"); ended(); };
            player = now;
            now.Play();
            return true;
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or System.Runtime.InteropServices.COMException or AggregateException)
        {
            Log.Line($"clip: {e.GetType().Name}");
            return false;
        }
    }

    /// What kind of sound the clip is, by how it starts: a sample's address says nothing reliable of it.
    static string Kind(byte[] b) =>
        b.Length < 4 ? "audio/mpeg"
        : b[0] == 'R' && b[1] == 'I' && b[2] == 'F' && b[3] == 'F' ? "audio/wav"
        : b[0] == 'O' && b[1] == 'g' && b[2] == 'g' && b[3] == 'S' ? "audio/ogg"
        : b[0] == 'f' && b[1] == 'L' && b[2] == 'a' && b[3] == 'C' ? "audio/flac"
        : "audio/mpeg";

    /// PCM in a WAV file's wrapping, which the media player reads.
    static byte[] Wave(uint rate, byte[] pcm)
    {
        using var file = new MemoryStream(44 + pcm.Length);
        using var w = new BinaryWriter(file);
        w.Write("RIFF"u8);
        w.Write(36 + pcm.Length);
        w.Write("WAVEfmt "u8);
        w.Write(16);
        w.Write((short)1);
        w.Write((short)1);
        w.Write((int)rate);
        w.Write((int)rate * 2);
        w.Write((short)2);
        w.Write((short)16);
        w.Write("data"u8);
        w.Write(pcm.Length);
        w.Write(pcm);
        w.Flush();
        return file.ToArray();
    }
}
