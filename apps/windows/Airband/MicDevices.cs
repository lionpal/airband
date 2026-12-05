// Which microphone is his, and when the one in use changes, as Voice.swift's route and engine-change handling is on
// the phone. Windows' own list of sound devices (the MMDevice API, which winmm and the AudioGraph both sit on):
//   - pressed with the app in front of him, a Bluetooth headset's call microphone is passed over for another (the
//     computer's own, a USB or wired one) while there is one: it is narrowband, and opening it switches the
//     headset out of its music mode for a second or more, the start of what he says. The core says when
//     (DeskSound.AvoidCallMic); this finds the device.
//   - a microphone plugged in, pulled out or made the default while he talks: Sound reopens the capture on what
//     is now his, within the same turn, so nothing after it is silence.
using System.Runtime.InteropServices;

namespace Airband;

static class MicDevices
{
    /// The microphone he talks into changed: plugged in, pulled out, or another made the default. On a thread of
    /// the system's: whoever listens moves off it at once.
    public static event Action? Moved;

    static IMMDeviceEnumerator? enumerator;
    static Watcher? watcher;

    static IMMDeviceEnumerator? Enumerator()
    {
        if (enumerator != null) return enumerator;
        try
        {
            var type = Type.GetTypeFromCLSID(new Guid("BCDE0395-E52F-467C-8E3D-C4579291692E"));
            enumerator = type == null ? null : (IMMDeviceEnumerator?)Activator.CreateInstance(type);
        }
        catch (COMException e) { Log.Line($"sound: the list of sound devices did not open ({e.HResult:X8})"); }
        return enumerator;
    }

    /// Start being told when the microphones change. Once.
    public static void Watch()
    {
        if (watcher != null || Enumerator() is not { } e) return;
        watcher = new Watcher();
        var hr = e.RegisterEndpointNotificationCallback(watcher);
        if (hr != 0) { Log.Line($"sound: changes to the microphones cannot be followed ({hr:X8})"); watcher = null; }
        if (Environment.GetEnvironmentVariable("AIRBAND_WINDOWS_DEV_MIC_LIST") is { Length: > 0 }) LogAll();
    }

    /// A microphone of the system's: its id (as the MMDevice API names it), its name, the bus Windows found it on
    /// (its enumerator: HDAUDIO, USB, BTHHFENUM…), and whether it is a Bluetooth headset's call microphone.
    public sealed record Mic(string Id, string Name, string Bus, bool CallMic);

    /// Every microphone plugged in and turned on, the default first.
    public static List<Mic> Mics() => Endpoints(EDataFlow.Capture);

    static List<Mic> Endpoints(EDataFlow flow)
    {
        var found = new List<Mic>();
        if (Enumerator() is not { } e) return found;
        try
        {
            string? first = null;
            if (e.GetDefaultAudioEndpoint(flow, ERole.Console, out var d) == 0 && d != null) { d.GetId(out first); Marshal.ReleaseComObject(d); }
            if (e.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE, out var all) != 0 || all == null) return found;
            all.GetCount(out var count);
            for (uint i = 0; i < count; i++)
            {
                if (all.Item(i, out var device) != 0 || device == null) continue;
                if (Read(device) is { } mic) found.Add(mic);
                Marshal.ReleaseComObject(device);
            }
            Marshal.ReleaseComObject(all);
            found.Sort((a, b) => (b.Id == first).CompareTo(a.Id == first));
        }
        catch (COMException ex) { Log.Line($"sound: the sound devices could not be listed ({ex.HResult:X8})"); }
        return found;
    }

    static Mic? Read(IMMDevice device)
    {
        if (device.GetId(out var id) != 0 || id == null) return null;
        string name = "", enumerator = "";
        if (device.OpenPropertyStore(STGM_READ, out var store) == 0 && store != null)
        {
            name = Text(store, FriendlyName) ?? "";
            enumerator = Text(store, EnumeratorName) ?? "";
            Marshal.ReleaseComObject(store);
        }
        // Bluetooth's hands-free profile is its call microphone; a headset's other profiles have none
        var callMic = enumerator.Equals("BTHHFENUM", StringComparison.OrdinalIgnoreCase)
            || enumerator.Equals("BTHENUM", StringComparison.OrdinalIgnoreCase)
            || name.Contains("Hands-Free", StringComparison.OrdinalIgnoreCase);
        return new Mic(id, name, enumerator, callMic);
    }

    /// The microphone to open for a turn, by its winmm number; nothing for Windows' default (WAVE_MAPPER).
    /// Passing over a call microphone only changes anything when it is the default and another is there.
    public static uint? WaveIn(bool avoidCallMic)
    {
        if (!avoidCallMic) return null;
        var mics = Mics();
        if (mics.FirstOrDefault() is not { CallMic: true } call) return null;
        if (mics.FirstOrDefault(m => !m.CallMic) is not { } other)
        {
            Log.Line("sound: the only microphone is a headset's call microphone");
            return null;
        }
        var count = Winmm.waveInGetNumDevs();
        for (uint i = 0; i < count; i++)
        {
            if (WaveInEndpoint(i) == other.Id)
            {
                Log.Line($"sound: {other.Name}, not the headset's call microphone {call.Name}");
                return i;
            }
        }
        return null;
    }

    /// The MMDevice id of winmm's microphone number `index`.
    static string? WaveInEndpoint(uint index)
    {
        const uint DRV_QUERYFUNCTIONINSTANCEIDSIZE = 0x0811, DRV_QUERYFUNCTIONINSTANCEID = 0x0812;
        uint size = 0;
        if (waveInMessage((IntPtr)index, DRV_QUERYFUNCTIONINSTANCEIDSIZE, ref size, IntPtr.Zero) != 0 || size == 0) return null;
        var buffer = Marshal.AllocHGlobal((int)size);
        try
        {
            if (waveInMessage((IntPtr)index, DRV_QUERYFUNCTIONINSTANCEID, buffer, (IntPtr)size) != 0) return null;
            return Marshal.PtrToStringUni(buffer);
        }
        finally { Marshal.FreeHGlobal(buffer); }
    }

    /// Development only, with `AIRBAND_WINDOWS_DEV_MIC_LIST` set: what the list says of every device, to see on a
    /// computer the reading of each.
    static void LogAll()
    {
        foreach (var m in Endpoints(EDataFlow.Capture)) Log.Line($"sound: microphone {m.Name} on {m.Bus}{(m.CallMic ? ", a call microphone" : "")}");
        foreach (var m in Endpoints(EDataFlow.Render)) Log.Line($"sound: speaker {m.Name} on {m.Bus}");
    }

    static string? Text(IPropertyStore store, PropertyKey key)
    {
        if (store.GetValue(ref key, out var value) != 0) return null;
        try { return value.vt == VT_LPWSTR ? Marshal.PtrToStringUni(value.pointer) : null; }
        finally { PropVariantClear(ref value); }
    }

    /// Told by Windows of every change to its sound devices; only the microphones' are passed on.
    [ComVisible(true)]
    sealed class Watcher : IMMNotificationClient
    {
        public int OnDeviceStateChanged(string id, uint state) { if (IsCapture(id)) Moved?.Invoke(); return 0; }
        public int OnDeviceAdded(string id) => 0;
        public int OnDeviceRemoved(string id) { if (IsCapture(id)) Moved?.Invoke(); return 0; }
        public int OnDefaultDeviceChanged(EDataFlow flow, ERole role, string? id)
        {
            // one change comes once for each role; the console's is the one winmm's default follows, and the
            // communications' the hands-free one's
            if (flow == EDataFlow.Capture && role is ERole.Console or ERole.Communications) Moved?.Invoke();
            return 0;
        }
        public int OnPropertyValueChanged(string id, PropertyKey key) => 0;

        // a capture endpoint's id begins {0.0.1.
        static bool IsCapture(string? id) => id?.StartsWith("{0.0.1.", StringComparison.Ordinal) == true;
    }

    const uint DEVICE_STATE_ACTIVE = 1;
    const uint STGM_READ = 0;
    const ushort VT_LPWSTR = 31;
    static readonly PropertyKey FriendlyName = new(new Guid("a45c254e-df1c-4efd-8020-67d146a850e0"), 14);
    static readonly PropertyKey EnumeratorName = new(new Guid("a45c254e-df1c-4efd-8020-67d146a850e0"), 24);

    [DllImport("winmm.dll")] static extern int waveInMessage(IntPtr device, uint message, ref uint size, IntPtr unused);
    [DllImport("winmm.dll")] static extern int waveInMessage(IntPtr device, uint message, IntPtr buffer, IntPtr size);
    [DllImport("ole32.dll")] static extern int PropVariantClear(ref PropVariant value);
}

enum EDataFlow { Render, Capture, All }
enum ERole { Console, Multimedia, Communications }

[StructLayout(LayoutKind.Sequential)]
struct PropertyKey(Guid fmtid, uint pid)
{
    public Guid fmtid = fmtid;
    public uint pid = pid;
}

[StructLayout(LayoutKind.Explicit, Size = 24)]
struct PropVariant
{
    [FieldOffset(0)] public ushort vt;
    [FieldOffset(8)] public IntPtr pointer;
}

[ComImport, Guid("A95664D2-9614-4F35-A746-DE8DB63617E6"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IMMDeviceEnumerator
{
    [PreserveSig] int EnumAudioEndpoints(EDataFlow flow, uint stateMask, out IMMDeviceCollection devices);
    [PreserveSig] int GetDefaultAudioEndpoint(EDataFlow flow, ERole role, out IMMDevice device);
    [PreserveSig] int GetDevice([MarshalAs(UnmanagedType.LPWStr)] string id, out IMMDevice device);
    [PreserveSig] int RegisterEndpointNotificationCallback(IMMNotificationClient client);
    [PreserveSig] int UnregisterEndpointNotificationCallback(IMMNotificationClient client);
}

[ComImport, Guid("0BD7A1BE-7A1A-44DB-8397-CC5392387B5E"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IMMDeviceCollection
{
    [PreserveSig] int GetCount(out uint count);
    [PreserveSig] int Item(uint index, out IMMDevice device);
}

[ComImport, Guid("D666063F-1587-4E43-81F1-B948E807363F"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IMMDevice
{
    [PreserveSig] int Activate(ref Guid iid, uint context, IntPtr parameters, [MarshalAs(UnmanagedType.IUnknown)] out object made);
    [PreserveSig] int OpenPropertyStore(uint access, out IPropertyStore store);
    [PreserveSig] int GetId([MarshalAs(UnmanagedType.LPWStr)] out string id);
    [PreserveSig] int GetState(out uint state);
}

[ComImport, Guid("886d8eeb-8cf2-4446-8d02-cdba1dbdcf99"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IPropertyStore
{
    [PreserveSig] int GetCount(out uint count);
    [PreserveSig] int GetAt(uint index, out PropertyKey key);
    [PreserveSig] int GetValue(ref PropertyKey key, out PropVariant value);
}

[ComImport, Guid("7991EEC9-7E89-4D85-8390-6C703CEC60C0"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IMMNotificationClient
{
    [PreserveSig] int OnDeviceStateChanged([MarshalAs(UnmanagedType.LPWStr)] string id, uint state);
    [PreserveSig] int OnDeviceAdded([MarshalAs(UnmanagedType.LPWStr)] string id);
    [PreserveSig] int OnDeviceRemoved([MarshalAs(UnmanagedType.LPWStr)] string id);
    [PreserveSig] int OnDefaultDeviceChanged(EDataFlow flow, ERole role, [MarshalAs(UnmanagedType.LPWStr)] string? id);
    [PreserveSig] int OnPropertyValueChanged([MarshalAs(UnmanagedType.LPWStr)] string id, PropertyKey key);
}
