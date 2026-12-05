// The computer kept from going to sleep while a call is on, as the phone keeps itself running on a call with its
// screen off (Voice.swift's silent keep-alive): what arrives is read aloud and his reply listened for with nobody
// touching the computer. A power request of Windows' own, with the core's words for why, which Windows lists
// (powercfg /requests) beside the others keeping it awake. The screen may still turn off. When is the core's
// (desk_stays_awake).
using System.Runtime.InteropServices;
using uniffi.airband_radio;

namespace Airband;

static class StayAwake
{
    static IntPtr request;
    static bool held;

    /// Keep the computer awake, or let it sleep again, as the core says for whether the call is on. On the
    /// window's thread.
    public static void Follow(bool calling)
    {
        var wanted = AirbandRadioMethods.DeskStaysAwake(calling);
        if (wanted == held) return;
        if (request == IntPtr.Zero)
        {
            var reason = new REASON_CONTEXT { Version = 0, Flags = POWER_REQUEST_CONTEXT_SIMPLE_STRING, SimpleReasonString = Radio.SoundWording.AwakeReason };
            request = PowerCreateRequest(ref reason);
            if (request == new IntPtr(-1)) { request = IntPtr.Zero; Log.Line($"sound: the computer cannot be kept awake ({Marshal.GetLastPInvokeError()})"); return; }
        }
        var done = wanted ? PowerSetRequest(request, PowerRequestSystemRequired) : PowerClearRequest(request, PowerRequestSystemRequired);
        if (!done) { Log.Line($"sound: keeping the computer awake did not change ({Marshal.GetLastPInvokeError()})"); return; }
        held = wanted;
        Log.Line(wanted ? "sound: the computer stays awake while the call is on" : "sound: the computer may sleep again");
    }

    const uint POWER_REQUEST_CONTEXT_SIMPLE_STRING = 0x1;
    const int PowerRequestSystemRequired = 1;

    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    struct REASON_CONTEXT
    {
        public uint Version;
        public uint Flags;
        [MarshalAs(UnmanagedType.LPWStr)] public string SimpleReasonString;
    }

    [DllImport("kernel32.dll", SetLastError = true)] static extern IntPtr PowerCreateRequest(ref REASON_CONTEXT context);
    [DllImport("kernel32.dll", SetLastError = true)] static extern bool PowerSetRequest(IntPtr request, int type);
    [DllImport("kernel32.dll", SetLastError = true)] static extern bool PowerClearRequest(IntPtr request, int type);
}
