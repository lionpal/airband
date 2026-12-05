// Playing speech faster with its pitch held, as the Mac's AVAudioUnitTimePitch does when the voice catches up after
// the line stutters (Voice.swift). Windows' winmm plays at the rate it is given and nothing else, so the sound is
// stretched here before it is queued: WSOLA, which takes overlapping slices of the speech a little further apart
// than they are played, each placed where it best continues the last so no seam is heard.
namespace Airband;

/// One clip's sound from the point it is sped up, as its parts arrive: `Push` each part and queue what it gives
/// back, then `Flush` at the end of the clip.
sealed class TimeStretch
{
    readonly double pace;
    /// A slice, the step between slices played, and how far either way a slice may move to fit, in samples.
    readonly int frame, hop, tolerance;
    readonly float[] window;
    readonly List<float> input = [];
    /// Where `input[0]` is in all the sound pushed.
    long inputAt;
    long pushed;
    /// The slice played last starts here, in all the sound pushed: the next one continues from it.
    long last = -1;
    int slices;
    /// What the slices so far add up to past what has been given back (the overlap still to be added to).
    readonly float[] pending;
    long given;

    public TimeStretch(uint rate, double pace)
    {
        this.pace = pace;
        // slices of 30 ms, half overlapping, free to move 10 ms: the usual for speech
        frame = Math.Max(16, (int)(rate * 0.030) & ~1);
        hop = frame / 2;
        tolerance = (int)(rate * 0.010);
        // a periodic Hann window: two half-overlapping slices add up to exactly one
        window = new float[frame];
        for (var i = 0; i < frame; i++) window[i] = (float)(0.5 - 0.5 * Math.Cos(2 * Math.PI * i / frame));
        pending = new float[frame];
    }

    /// 16-bit little-endian mono PCM in; what can be played of it so far out, in the same form.
    public byte[] Push(byte[] pcm)
    {
        for (var i = 0; i + 1 < pcm.Length; i += 2) input.Add((short)(pcm[i] | pcm[i + 1] << 8) / 32768f);
        pushed += pcm.Length / 2;
        var made = new List<float>();
        while (Next(made, ending: false)) { }
        return Pcm(made);
    }

    /// The clip has ended: the rest, and no more than its length at this pace.
    public byte[] Flush()
    {
        var made = new List<float>();
        var owed = (long)Math.Round(pushed / pace);
        while (given + made.Count < owed && Next(made, ending: true)) { }
        // what the last slice left to add to is the end of it
        for (var i = 0; i < frame - hop && given + made.Count < owed; i++) made.Add(pending[i]);
        if (given + made.Count > owed) made.RemoveRange((int)(owed - given), made.Count - (int)(owed - given));
        given += made.Count;
        return Pcm(made);
    }

    /// Lay the next slice, when the sound it needs has come (or, ending, with silence past the end): its first
    /// half finishes what is owed and is given back. False when it must wait for more.
    bool Next(List<float> made, bool ending)
    {
        var nominal = (long)Math.Round(slices * hop * pace);
        if (ending && nominal >= pushed) return false;
        long at;
        if (slices == 0) at = 0;
        else
        {
            var natural = last + hop;
            if (!ending && Math.Max(nominal + tolerance, natural) + frame > pushed) return false;
            at = Best(nominal, natural);
        }
        if (!ending && at + frame > pushed) return false;
        for (var i = 0; i < frame; i++)
        {
            // the first slice is not faded in: it starts the sound, it does not overlap one before it
            var w = slices == 0 && i < hop ? 1f : window[i];
            pending[i] += w * Sample(at + i);
        }
        for (var i = 0; i < hop; i++) made.Add(pending[i]);
        Array.Copy(pending, hop, pending, 0, frame - hop);
        Array.Clear(pending, frame - hop, hop);
        last = at;
        slices++;
        // let go of what no later slice can reach
        var keep = Math.Min((long)Math.Round(slices * hop * pace) - tolerance, last + hop) - inputAt;
        if (keep > 0)
        {
            var drop = (int)Math.Min(keep, input.Count);
            input.RemoveRange(0, drop);
            inputAt += drop;
        }
        if (!ending) given += hop;
        return true;
    }

    /// Where near `nominal` a slice best continues the one before, which would have gone on at `natural`: the
    /// most alike over the half they overlap, read every other sample, which is plenty for speech.
    long Best(long nominal, long natural)
    {
        var from = Math.Max(inputAt, nominal - tolerance);
        var to = Math.Min(nominal + tolerance, pushed - frame);
        if (to < from) return Math.Max(inputAt, Math.Min(nominal, pushed - frame));
        long best = from;
        var most = double.NegativeInfinity;
        for (var at = from; at <= to; at++)
        {
            double sum = 0;
            for (var i = 0; i < hop; i += 2) sum += Sample(at + i) * Sample(natural + i);
            if (sum > most) { most = sum; best = at; }
        }
        return best;
    }

    float Sample(long at)
    {
        var i = at - inputAt;
        return i >= 0 && i < input.Count ? input[(int)i] : 0f;
    }

    static byte[] Pcm(List<float> samples)
    {
        var bytes = new byte[samples.Count * 2];
        for (var i = 0; i < samples.Count; i++)
        {
            var s = (short)Math.Clamp(Math.Round(samples[i] * 32768), short.MinValue, short.MaxValue);
            bytes[2 * i] = (byte)s;
            bytes[2 * i + 1] = (byte)(s >> 8);
        }
        return bytes;
    }
}
