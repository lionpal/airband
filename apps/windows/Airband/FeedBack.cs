// Back to everyone's chat from a team's or an agent's, the ways a Windows user goes back: the mouse's back button,
// and Alt+Left, as the phone's swipe from the left edge and the Mac's back arrow do (FeedView.swift). The arrow at
// the top (FeedTop.cs) and Ctrl+0 (MainWindow) are the others.
using Microsoft.UI.Xaml.Input;
using Windows.System;

namespace Airband;

sealed partial class FeedPanel
{
    /// Called once, at the end of the constructor.
    void HookBack()
    {
        // the back button on the side of the mouse, wherever on the chat the pointer is, even over a line or a
        // button that takes clicks of its own
        AddHandler(PointerPressedEvent, new PointerEventHandler((_, e) =>
        {
            if (!e.GetCurrentPoint(this).Properties.IsXButton1Pressed) return;
            e.Handled = GoBack();
        }), true);
        var alt = new KeyboardAccelerator { Key = VirtualKey.Left, Modifiers = VirtualKeyModifiers.Menu };
        alt.Invoked += (_, e) => e.Handled = GoBack();
        KeyboardAccelerators.Add(alt);
    }

    /// Back to everyone's chat, when he is in a team's or an agent's: whether there was somewhere to go back to.
    bool GoBack()
    {
        if (radio.View is not { } view || !Inside(view) || Visibility != Microsoft.UI.Xaml.Visibility.Visible) return false;
        radio.Look();
        GridShown.On = false;
        return true;
    }
}
