// Settings for the app outside its window (Presence.cs): opening at sign-in, on unless he turns it off, so his
// agents reach him with the window closed; and the keys for Talk heard in every app.
namespace Airband;

sealed partial class SettingsPanel
{
    void Outside()
    {
        var said = Presence.Words;
        body.Children.Add(SettingsKit.Row(said.AtSignIn, said.AtSignInNote, SettingsKit.Switch(said.AtSignIn, Presence.AtSignIn, on => { Presence.AtSignIn = on; Again(); }), ""));
        body.Children.Add(SettingsKit.Row(said.TalkAnywhere, null, SettingsKit.Switch(said.TalkAnywhere, Presence.TalkAnywhere, on => { Presence.TalkAnywhere = on; Again(); }), ""));
    }

    /// Drawn again as it is now: neither is the core's, so its view does not say they changed.
    void Again()
    {
        shape = "";
        DispatcherQueue.TryEnqueue(Draw);
    }
}
