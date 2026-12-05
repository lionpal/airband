// What the place he types in asks of the core, as RadioModel+Agents.swift and Paste.swift do on the Mac: the
// clipboard, his messages not delivered, who unplaced words are for, taking an agent over, and sending one of his
// messages to someone else. The core decides each; this only passes it on.
using System.Runtime.InteropServices;
using uniffi.airband_core;
using uniffi.airband_radio;
using Windows.ApplicationModel.DataTransfer;

namespace Airband;

sealed partial class Radio
{
    /// The words around the box he types in, from the core.
    public static readonly ComposerWords Composing = AirbandRadioMethods.ComposerWords();

    /// Tell him something, in the window's own way (the problem bar).
    public void Show(string words) => Problem?.Invoke(words);

    /// The core's words for what went wrong in a call, or `fallback`.
    public static string Wrong(Exception e, string fallback) => e is RadioException r ? AirbandRadioMethods.ErrorWords(r) : fallback;

    [DllImport("user32.dll")]
    static extern uint GetClipboardSequenceNumber();

    /// Windows counts each change of the clipboard: the core's change count.
    static long ClipboardChange => GetClipboardSequenceNumber();

    /// Tell the core what the clipboard holds, without reading it: its change count, and whether it holds text or
    /// a link. As the window comes forward and whenever the clipboard changes.
    public void CheckClipboard()
    {
        var text = false;
        try
        {
            var held = Clipboard.GetContent();
            text = held.Contains(StandardDataFormats.Text) || held.Contains(StandardDataFormats.WebLink) || held.Contains(StandardDataFormats.Uri);
        }
        // another program has it open this moment: it is told again when it changes
        catch (COMException) { return; }
        catch (UnauthorizedAccessException) { return; }
        Desk.Clipboard(ClipboardChange, text);
    }

    /// He clicked paste: what the clipboard holds goes with his next message.
    public async void PasteNow()
    {
        var change = ClipboardChange;
        string? text = null;
        try
        {
            var held = Clipboard.GetContent();
            // text, or a link copied on its own (some programs put only the link on the clipboard)
            if (held.Contains(StandardDataFormats.Text)) text = await held.GetTextAsync();
            if (string.IsNullOrEmpty(text) && held.Contains(StandardDataFormats.WebLink)) text = (await held.GetWebLinkAsync()).ToString();
            if (string.IsNullOrEmpty(text) && held.Contains(StandardDataFormats.Uri)) text = (await held.GetUriAsync()).ToString();
        }
        catch (COMException) { }
        catch (UnauthorizedAccessException) { }
        if (!string.IsNullOrEmpty(text)) Desk.Paste(text, change);
        Refresh();
    }

    /// He put what the clipboard holds aside: the paste button goes until it changes.
    public void PutPasteAside() { Desk.PutPasteAside(ClipboardChange); Refresh(); }
    public void Unpaste() { Desk.Unpaste(); Refresh(); }

    /// Put words on the clipboard for him.
    public static void Copy(string text)
    {
        var package = new DataPackage();
        package.SetText(text);
        Clipboard.SetContent(package);
    }

    /// Try again a message that was not sent.
    public void SendAgain(DeskOutgoing o) { Desk.SendAgain(o.Id); Refresh(); }
    /// Ask again who a message that went to no one is for: the "Who is this for?" card comes back for it.
    public void PickFor(DeskOutgoing o) { Desk.PickFor(o.Id); Refresh(); }
    /// Let go of a message that was not sent.
    public void DiscardUnsent(DeskOutgoing o) { Desk.DiscardUnsent(o.Id); Refresh(); }
    /// Take over the agent a message did not reach, then send it there once.
    public void TakeOverAndSend(DeskOutgoing o) => Tell("It was not taken over.", () => Desk.TakeOverAndSend(o.Id));
    /// Have its computer take over an agent he started in a terminal, so his words reach it as his own.
    public void TakeOver(string agent) => Tell("It was not taken over.", () => Desk.TakeOver(agent));
    /// Send the words of one of his messages again, to another agent.
    public void Resend(ChatMessage m, string agent) => Tell("It was not sent.", () => Desk.Resend(m.Id, agent));

    /// His words could not be placed and he has said who they are for, or let them go.
    public void Choose(DeskChoice? choice)
    {
        if (choice != null) Desk.Choose(choice.Id); else Desk.DropAsk();
        Refresh();
    }
}
