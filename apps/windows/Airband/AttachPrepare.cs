// What he attached, made ready to send, as AttachPrepare.swift does on the Mac: a photo shrunk by the core, a video
// made smaller with Windows' own transcoder, any other file copied as it is, each to the sizes, quality and names
// the core says (`attach_rules`).
using System.Runtime.InteropServices.WindowsRuntime;
using Windows.Graphics.Imaging;
using Windows.Media.Editing;
using Windows.Media.MediaProperties;
using Windows.Media.Transcoding;
using Windows.Storage;
using Windows.Storage.Streams;
using uniffi.airband_radio;

namespace Airband;

/// What came of making something ready: the file, what to call it, and a picture of it (a file of its own), or
/// why not, in words for him.
sealed record Made(string File, string Name, string? Still, uint Width, uint Height, double? Seconds, string? Why = null)
{
    /// A photo: the photo itself, kept beside it under a name of its own, and its size in pixels. His line and the
    /// viewer show it, as sharp as it was sent; the small picture alone showed it blurred full size.
    public (string Path, uint Width, uint Height)? Whole { get; init; }
    public static Made Not(string why) => new("", "", null, 0, 0, null, why);
    public bool Failed => Why != null;
}

static class Prepare
{
    public static readonly AttachRules Rules = AirbandRadioMethods.AttachRules();

    /// Where the app keeps what it made ready until the core lets go of it: inside its own folder.
    public static string Folder
    {
        get
        {
            var dir = Path.Combine(Radio.Folder, "attaching");
            Directory.CreateDirectory(dir);
            return dir;
        }
    }

    /// What kind of thing a file is, by the type Windows gives it: a photo or a video when the core makes that kind
    /// ready to send itself, else a file to send as it is.
    public static async Task<AttachKind?> Kind(string path)
    {
        string type;
        try { type = (await StorageFile.GetFileFromPathAsync(path)).ContentType; }
        // whatever Windows' media and imaging said went wrong, it could not be made: he is told so, and nothing else stops
        catch (Exception e)
        {
            Log.Line($"kind not read: {e.GetType().Name} {e.HResult:X}");
            return null;
        }
        foreach (var kind in Rules.Kinds)
        {
            if (kind == AttachKind.Photo && type.StartsWith("image/", StringComparison.OrdinalIgnoreCase)) return kind;
            if (kind == AttachKind.Video && type.StartsWith("video/", StringComparison.OrdinalIgnoreCase)) return kind;
        }
        return null;
    }

    /// A photo, shrunk by the core. JPEG and PNG it reads itself; anything else (HEIC, BMP, a picture copied from
    /// another program) is read here and its pixels handed over.
    public static async Task<Made> Photo(byte[] data, int number)
    {
        var shrunk = AirbandRadioMethods.ShrinkPhoto(data);
        if (shrunk == null && await Pixels(data, Rules.PhotoLongSide) is { } pixels)
            shrunk = AirbandRadioMethods.ShrinkPixels(pixels.rgba, pixels.width, pixels.height, null);
        if (shrunk == null) return Made.Not(Radio.Composing.Unread);
        var name = AirbandRadioMethods.AttachName(AttachKind.Photo, (uint)number);
        var file = Path.Combine(Folder, $"{Guid.NewGuid():N}-{name}");
        await File.WriteAllBytesAsync(file, shrunk.Jpeg);
        var (still, width, height) = await Still(file, shrunk.Thumb);
        var whole = file + ".photo.jpg";
        await File.WriteAllBytesAsync(whole, shrunk.Jpeg);
        var (w, h) = await Size(shrunk.Jpeg);
        return new Made(file, name, still, width, height, null) { Whole = w > 0 ? (whole, w, h) : null };
    }

    /// A video made smaller, to the size the core says; `kept` is the part to send, in seconds (nothing sends all
    /// of it). One that cannot be made smaller is not sent: the whole recording never goes in its place.
    public static async Task<Made> Video(string source, int number, (double start, double end)? kept = null)
    {
        var name = AirbandRadioMethods.AttachName(AttachKind.Video, (uint)number);
        try
        {
            var picked = await StorageFile.GetFileFromPathAsync(source);
            var facts = await picked.Properties.GetVideoPropertiesAsync();
            var folder = await StorageFolder.GetFolderFromPathAsync(Folder);
            var made = await folder.CreateFileAsync($"{Guid.NewGuid():N}-{name}");
            // H.264 and AAC at the size the core says, at the rate a phone's would be made at that size
            var profile = MediaEncodingProfile.CreateMp4(VideoEncodingQuality.Vga);
            var (width, height) = Fit(facts.Width, facts.Height, Rules.VideoSize);
            profile.Video.Width = width;
            profile.Video.Height = height;
            profile.Video.Bitrate = Math.Min(facts.Bitrate == 0 ? uint.MaxValue : facts.Bitrate, 2_500_000u);
            var transcoder = new MediaTranscoder();
            if (kept is { } k)
            {
                transcoder.TrimStartTime = TimeSpan.FromSeconds(k.start);
                transcoder.TrimStopTime = facts.Duration - TimeSpan.FromSeconds(k.end);
            }
            var ready = await transcoder.PrepareFileTranscodeAsync(picked, made, profile);
            if (!ready.CanTranscode)
            {
                // a video with no sound: made without any
                profile.Audio = null;
                ready = await transcoder.PrepareFileTranscodeAsync(picked, made, profile);
            }
            if (!ready.CanTranscode)
            {
                Log.Line($"video not made: {ready.FailureReason}");
                await made.DeleteAsync();
                return Made.Not(Radio.Composing.NotSmaller);
            }
            await ready.TranscodeAsync();
            var seconds = (kept is { } part ? part.end - part.start : facts.Duration.TotalSeconds);
            var frame = await Frame(picked, kept?.start ?? 0);
            var (still, w, h) = frame is { } f && AirbandRadioMethods.ThumbPixels(f.rgba, f.width, f.height, null) is { } thumb
                ? await Still(made.Path, thumb)
                : (null, 0u, 0u);
            return new Made(made.Path, name, still, w, h, seconds > 0 ? seconds : null);
        }
        // whatever Windows' media and imaging said went wrong, it could not be made: he is told so, and nothing else stops
        catch (Exception e)
        {
            Log.Line($"video not made: {e.GetType().Name} {e.HResult:X}");
            return Made.Not(Radio.Composing.NotSmaller);
        }
    }

    /// The size a video is made: no larger than the core's size on its long and short sides, its own shape kept,
    /// never made larger. Encoders want even sides.
    static (uint, uint) Fit(uint width, uint height, VideoSize size)
    {
        var (longest, shortest) = size switch
        {
            VideoSize.Qhd960x540 => (960.0, 540.0),
            _ => (960.0, 540.0),
        };
        if (width == 0 || height == 0) return ((uint)longest, (uint)shortest);
        var (boxW, boxH) = width >= height ? (longest, shortest) : (shortest, longest);
        var scale = Math.Min(1, Math.Min(boxW / width, boxH / height));
        static uint Even(double v) => Math.Max(2u, (uint)Math.Round(v / 2) * 2);
        return (Even(width * scale), Even(height * scale));
    }

    /// A frame of a video at `seconds`, as the core's pixels, no larger than the rules' frame side.
    static async Task<(byte[] rgba, uint width, uint height)?> Frame(StorageFile video, double seconds)
    {
        try
        {
            var clip = await MediaClip.CreateFromFileAsync(video);
            var composition = new MediaComposition();
            composition.Clips.Add(clip);
            var side = (int)Rules.FrameSide;
            var shot = await composition.GetThumbnailAsync(TimeSpan.FromSeconds(seconds), side, 0, VideoFramePrecision.NearestFrame);
            using var stream = shot;
            var bytes = new byte[stream.Size];
            using (var reader = new DataReader(stream.GetInputStreamAt(0)))
            {
                await reader.LoadAsync((uint)stream.Size);
                reader.ReadBytes(bytes);
            }
            return await Pixels(bytes, Rules.FrameSide);
        }
        // whatever Windows' media and imaging said went wrong, there is no picture of it: nothing else stops
        catch (Exception e)
        {
            Log.Line($"not read: {e.GetType().Name} {e.HResult:X}");
            return null;
        }
    }

    /// A picture the core does not read, read by Windows: turned the way it is to be seen, and no larger on its
    /// long side than `most`, so a large one is never held whole. Four bytes a pixel, alpha multiplied in, sRGB.
    public static async Task<(byte[] rgba, uint width, uint height)?> Pixels(byte[] encoded, uint most)
    {
        try
        {
            using var stream = new InMemoryRandomAccessStream();
            await stream.WriteAsync(encoded.AsBuffer());
            stream.Seek(0);
            var decoder = await BitmapDecoder.CreateAsync(stream);
            var scale = Math.Min(1.0, most / (double)Math.Max(1, Math.Max(decoder.PixelWidth, decoder.PixelHeight)));
            var transform = new BitmapTransform
            {
                ScaledWidth = (uint)Math.Max(1, Math.Round(decoder.PixelWidth * scale)),
                ScaledHeight = (uint)Math.Max(1, Math.Round(decoder.PixelHeight * scale)),
                InterpolationMode = BitmapInterpolationMode.Fant,
            };
            var data = await decoder.GetPixelDataAsync(BitmapPixelFormat.Rgba8, BitmapAlphaMode.Premultiplied, transform, ExifOrientationMode.RespectExifOrientation, ColorManagementMode.ColorManageToSRgb);
            // turned on its side by how it was held: its sides swap
            var turned = decoder.OrientedPixelWidth != decoder.PixelWidth;
            var (w, h) = turned ? (transform.ScaledHeight, transform.ScaledWidth) : (transform.ScaledWidth, transform.ScaledHeight);
            return (data.DetachPixelData(), w, h);
        }
        // whatever Windows' media and imaging said went wrong, there is no picture of it: nothing else stops
        catch (Exception e)
        {
            Log.Line($"not read: {e.GetType().Name} {e.HResult:X}");
            return null;
        }
    }

    /// The small picture kept beside a file made ready (his line shows it from the moment he sends it), and its
    /// size in pixels.
    static async Task<(string?, uint, uint)> Still(string file, byte[] jpeg)
    {
        var still = file + ".still.jpg";
        await File.WriteAllBytesAsync(still, jpeg);
        var (width, height) = await Size(jpeg);
        return (still, width, height);
    }

    /// A picture's size in pixels, upright: nothing when it cannot be read.
    static async Task<(uint, uint)> Size(byte[] jpeg)
    {
        try
        {
            using var stream = new InMemoryRandomAccessStream();
            await stream.WriteAsync(jpeg.AsBuffer());
            stream.Seek(0);
            var decoder = await BitmapDecoder.CreateAsync(stream);
            return (decoder.OrientedPixelWidth, decoder.OrientedPixelHeight);
        }
        catch (Exception e) when (e is System.Runtime.InteropServices.COMException or ArgumentException)
        {
            return (0, 0);
        }
    }

    /// A file he picked, copied into a folder of the app's own so it can be read until it is sent, whatever he
    /// does with his own meanwhile. One only a cloud drive holds (OneDrive's "online only") is downloaded by the
    /// reading, which Windows starts at once; that is waited for as long as the core says, for a large one on a poor
    /// connection, then given up so he can try again (AttachPrepare.swift). Its path, or why not in words for him.
    public static async Task<(string? copy, string? why)> Copy(string picked)
    {
        var cloud = Cloud(picked);
        var folder = Path.Combine(Folder, "picked-" + Guid.NewGuid().ToString("N"));
        void Drop() { try { Directory.Delete(folder, true); } catch (IOException) { } catch (UnauthorizedAccessException) { } }
        async Task<string> Why() => cloud ? AirbandRadioMethods.NotDownloaded(await CloudName(picked)) : Radio.Composing.NotOpened;
        try
        {
            Directory.CreateDirectory(folder);
            var copy = Path.Combine(folder, Path.GetFileName(picked));
            var copying = Task.Run(() => File.Copy(picked, copy));
            if (await Task.WhenAny(copying, Task.Delay(TimeSpan.FromSeconds(AirbandRadioMethods.CloudPatienceSeconds()))) != copying)
            {
                // given up: the download may still end, and what it copied then goes
                _ = copying.ContinueWith(_ => Drop(), TaskScheduler.Default);
                return (null, await Why());
            }
            await copying;
            return (copy, null);
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or ArgumentException or NotSupportedException)
        {
            Drop();
            return (null, await Why());
        }
    }

    /// Whether only a cloud drive holds this file, and reading it downloads it first: a placeholder (Windows' cloud
    /// files, as OneDrive's "online only" are), not on this computer yet.
    static bool Cloud(string path)
    {
        const System.IO.FileAttributes RecallOnOpen = (System.IO.FileAttributes)0x40000, RecallOnDataAccess = (System.IO.FileAttributes)0x400000;
        try { return (File.GetAttributes(path) & (RecallOnOpen | RecallOnDataAccess | System.IO.FileAttributes.Offline)) != 0; }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or ArgumentException or NotSupportedException) { return false; }
    }

    /// The name of the cloud drive whose folder holds a file, as Windows shows it ("OneDrive"), when it says.
    static async Task<string?> CloudName(string path)
    {
        try
        {
            var folder = await StorageFolder.GetFolderFromPathAsync(Path.GetDirectoryName(path));
            var name = Windows.Storage.Provider.StorageProviderSyncRootManager.GetSyncRootInformationForFolder(folder).DisplayNameResource;
            // a name to be looked up elsewhere ("@shell32.dll,-1") is no name to show
            return string.IsNullOrWhiteSpace(name) || name.StartsWith('@') ? null : name.Split(" - ")[0];
        }
        catch (Exception e)
        {
            Log.Line($"cloud not named: {e.GetType().Name} {e.HResult:X}");
            return null;
        }
    }

    /// How large a file is, or nothing when it cannot be read.
    public static ulong? Bytes(string path)
    {
        try { return (ulong)new FileInfo(path).Length; }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or ArgumentException or NotSupportedException) { return null; }
    }

    [System.Runtime.InteropServices.DllImport("shlwapi.dll", CharSet = System.Runtime.InteropServices.CharSet.Unicode)]
    static extern int StrFormatByteSizeEx(ulong size, int flags, System.Text.StringBuilder buffer, uint length);

    /// A file's size as Windows says one: "2.4 MB".
    public static string Size(ulong bytes)
    {
        var said = new System.Text.StringBuilder(32);
        return StrFormatByteSizeEx(bytes, 1, said, 32) == 0 ? said.ToString() : $"{bytes} bytes";
    }

    /// Let go of a file the app made, and the picture beside it.
    public static void Remove(string? path)
    {
        if (string.IsNullOrEmpty(path)) return;
        try
        {
            if (Directory.Exists(path)) Directory.Delete(path, true);
            else
            {
                File.Delete(path);
                File.Delete(path + ".still.jpg");
                File.Delete(path + ".photo.jpg");
            }
        }
        catch (IOException) { }
        catch (UnauthorizedAccessException) { }
    }
}
