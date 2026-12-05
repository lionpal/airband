// Listening on the computer itself, as the Mac's NeuralEngineListening is on the Mac: the host's own engine for a
// listening model, asked by the core through DeskHost.RunModel with a recording (16-bit mono PCM at 16 kHz) and
// answering with the words. Windows' own is the speech recogniser that is part of Windows (SAPI's desktop
// dictation, through System.Speech): nothing is fetched and nothing leaves the computer. The catalogue's row for
// it (catalog/models/windows-speech-en.json) names this engine, and is offered only where Windows is.
//
// The core decides everything else, as for any model: when he has finished, reading the recording again while he
// talks to show his words, and what is done with them. This only turns a recording into words.
using System.Globalization;
using System.Speech.AudioFormat;
using System.Speech.Recognition;

namespace Airband;

static class WindowsSpeech
{
    /// The engine's name, as the catalogue's row gives it.
    public const string Engine = "windows-speech";

    static readonly object gate = new();
    static SpeechRecognitionEngine? engine;
    static RecognizerInfo? chosen;
    static bool looked;

    /// The recogniser this computer has for English: the one for his own language when that is English, else any
    /// English one. Nothing when Windows has none (it is an optional part of some editions and languages).
    static RecognizerInfo? Recognizer()
    {
        lock (gate)
        {
            if (looked) return chosen;
            looked = true;
            try
            {
                var english = SpeechRecognitionEngine.InstalledRecognizers().Where(r => r.Culture.TwoLetterISOLanguageName == "en").ToList();
                chosen = english.FirstOrDefault(r => r.Culture.Name == CultureInfo.CurrentUICulture.Name) ?? english.FirstOrDefault(r => r.Culture.Name == "en-US") ?? english.FirstOrDefault();
            }
            catch (Exception e) when (e is InvalidOperationException or PlatformNotSupportedException or System.Runtime.InteropServices.COMException)
            {
                Log.Line($"windows speech: {e.GetType().Name}");
            }
            return chosen;
        }
    }

    /// Windows can listen here: the core offers the row only then.
    public static bool Here => Recognizer() != null;

    /// The words in a recording: 16-bit little-endian mono PCM at 16 kHz, as UTF-8. Nothing when it could not
    /// listen; empty when it heard no words. One recording at a time: the core reads again while he talks, and a
    /// reading still under way is let finish.
    public static byte[]? Hear(byte[] pcm)
    {
        if (Recognizer() is not { } info) return null;
        lock (gate)
        {
            try
            {
                engine ??= Made(info);
                var words = new List<string>();
                using var done = new ManualResetEventSlim();
                void Recognized(object? _, SpeechRecognizedEventArgs e) => words.Add(e.Result.Text);
                void Completed(object? _, RecognizeCompletedEventArgs e) => done.Set();
                engine.SpeechRecognized += Recognized;
                engine.RecognizeCompleted += Completed;
                try
                {
                    using var stream = new MemoryStream(pcm, writable: false);
                    engine.SetInputToAudioStream(stream, new SpeechAudioFormatInfo(16000, AudioBitsPerSample.Sixteen, AudioChannel.Mono));
                    // every phrase to the end of the recording, a pause between them or not: it ends when the
                    // recording does
                    engine.RecognizeAsync(RecognizeMode.Multiple);
                    // it works faster than the recording was said; a minute is far past any reading of a turn
                    if (!done.Wait(TimeSpan.FromSeconds(60)))
                    {
                        engine.RecognizeAsyncCancel();
                        done.Wait(TimeSpan.FromSeconds(5));
                        Log.Line("windows speech: a reading did not end");
                        return null;
                    }
                }
                finally
                {
                    engine.SpeechRecognized -= Recognized;
                    engine.RecognizeCompleted -= Completed;
                    engine.SetInputToNull();
                }
                return System.Text.Encoding.UTF8.GetBytes(string.Join(" ", words));
            }
            catch (Exception e) when (e is InvalidOperationException or ArgumentException or System.Runtime.InteropServices.COMException or UnauthorizedAccessException)
            {
                // it may work next time: made afresh then
                Log.Line($"windows speech: {e.GetType().Name} {e.Message}");
                engine?.Dispose();
                engine = null;
                return null;
            }
        }
    }

    /// Dictation in that language, with no time limits of its own: what he said ends where the core says.
    static SpeechRecognitionEngine Made(RecognizerInfo info)
    {
        var e = new SpeechRecognitionEngine(info);
        e.LoadGrammar(new DictationGrammar());
        e.InitialSilenceTimeout = TimeSpan.Zero;
        e.BabbleTimeout = TimeSpan.Zero;
        return e;
    }
}
