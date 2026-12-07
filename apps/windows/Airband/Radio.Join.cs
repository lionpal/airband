// The host's side of adding a device and of his list of clients (docs/pairing-from-phone.md): the core decides and
// words everything; here the new pairings are kept where the links are kept, and his yes to adding or disconnecting
// a device is checked with Windows Hello first, where the view asks for it and Windows has it set up.
using Windows.Security.Credentials.UI;
using uniffi.airband_core;
using uniffi.airband_radio;

namespace Airband;

sealed partial class Radio
{
    /// The words around adding a device and his clients, from the core.
    public static readonly JoinWords Joining = AirbandRadioMethods.JoinWords(DeviceKind.Pc);

    /// The device being added, as the core last said; nothing when none is.
    public JoinView? Join { get; private set; }
    /// The window that asks for Windows Hello: its handle, set by the window once it is up.
    public static IntPtr Window { get; set; }

    /// The adding changed, or ended: draw it again.
    public event Action? JoinChanged;

    /// Read the adding again: called with every refresh. New pairings that came are kept at once.
    void JoinRefresh()
    {
        var had = Join != null;
        Join = Desk.JoinView();
        if (Join is { Keep: true })
        {
            // kept, the next refresh draws what came of it
            Links(Desk.JoinKeep());
            return;
        }
        if (had || Join != null) JoinChanged?.Invoke();
    }

    /// Show a code: for his phone to scan (this PC is the new device), or an invitation for a new device. An
    /// invitation he left to send its link, still waiting for the new device, is shown again as it is; one that ran
    /// out, or one in the way of this PC's own code, gives way to a new code (Joining.swift).
    public void JoinShow(Role role)
    {
        JoinLeft = false;
        if (Join is { Waits: true } waiting && !(waiting.Stage == JoinStage.Failed || role == Role.Joiner))
        {
            JoinChanged?.Invoke();
            return;
        }
        Desk.JoinShow(role);
        Refresh();
    }

    /// He left an invitation's dialog while it waited for the new device: it goes on, out of his way, until the
    /// device comes (then the adding is shown over whatever he is doing), he opens it again, or it runs out.
    public bool JoinLeft { get; set; }

    /// He said yes. Where the view asks for the owner's check, Windows Hello first; with none set up on this PC,
    /// his yes alone.
    public async Task JoinYes(JoinView v)
    {
        if (v.Owner && !await Owner(Joining.OwnerAdd)) return;
        Desk.JoinYes();
        Refresh();
    }

    public void JoinCancel()
    {
        Desk.JoinCancel();
        Refresh();
    }

    /// Every client paired with his computers, asked of each. Off the window's thread.
    public Task<ClientsView> Clients() => Task.Run(() => Desk.Clients());

    /// Disconnect a client from every computer this one reaches, after Windows Hello. What came of it.
    public async Task<string?> Disconnect(ClientRow row)
    {
        if (row.Disconnect is { Owner: true } && !await Owner(Joining.OwnerDisconnect)) return null;
        return await Task.Run(() => Desk.DisconnectClient(row.Id));
    }

    /// Windows Hello, asked for this: whether he passed. Where Windows has none set up (no PIN, face or finger),
    /// the dialog he just answered is the check.
    static async Task<bool> Owner(string why)
    {
        try
        {
            if (await UserConsentVerifier.CheckAvailabilityAsync() != UserConsentVerifierAvailability.Available) return true;
            var said = Window != IntPtr.Zero
                ? await UserConsentVerifierInterop.RequestVerificationForWindowAsync(Window, why)
                : await UserConsentVerifier.RequestVerificationAsync(why);
            return said == UserConsentVerificationResult.Verified;
        }
        catch (Exception e) when (e is System.Runtime.InteropServices.COMException or InvalidOperationException or UnauthorizedAccessException)
        {
            // Windows could not ask: nothing is added on a check that did not happen
            Log.Line($"Windows Hello could not be asked: {e.GetType().Name}");
            return false;
        }
    }
}
