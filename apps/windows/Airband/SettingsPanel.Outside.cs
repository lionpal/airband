// Settings for the app outside its window (Presence.cs): the keys for Talk heard in every app. Opening at sign-in
// is not the app's: the tower starts at sign-in (`airband start` asks), and he opens the app.
namespace Airband;

sealed partial class SettingsPanel
{
    void Outside()
    {
        var said = Presence.Words;
        body.Children.Add(SettingsKit.Row(said.TalkAnywhere, null, SettingsKit.Switch(said.TalkAnywhere, Presence.TalkAnywhere, on => { Presence.TalkAnywhere = on; Again(); }), ""));
    }

    /// Drawn again as it is now: it is not the core's, so its view does not say it changed.
    void Again()
    {
        shape = "";
        DispatcherQueue.TryEnqueue(Draw);
    }
}
