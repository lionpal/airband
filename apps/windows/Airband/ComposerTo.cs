// Who his typed words go to, and what he said on its way to the box, as the Mac's FeedView+Bar.swift has them: the
// bubble just over the box ("to [badge] name", from the core's composer), a click on which lets go of a line he
// picked; the send button named for whom it sends to; and while he talks, the keyboard button that closes the
// microphone and puts what he said in the box to carry on by hand, in the speaker's place.
using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using uniffi.airband_core;
using uniffi.airband_radio;

namespace Airband;

sealed partial class FeedPanel
{
    /// Over the box: whom what he types goes to. Empty when that is nobody in particular.
    readonly ContentControl sendTo = new() { HorizontalAlignment = HorizontalAlignment.Left, Visibility = Visibility.Collapsed, IsTabStop = false };
    string sendToShape = "";
    /// While he talks, beside the microphone: what he said goes into the box instead.
    readonly Button keyboardButton = new() { Width = 40, Height = 40, Padding = new Thickness(0), CornerRadius = new CornerRadius(20), VerticalAlignment = VerticalAlignment.Bottom, Visibility = Visibility.Collapsed, Content = new FontIcon { Glyph = "", FontSize = 16 } };
    /// The turn whose words were last put in the box: each is taken once.
    ulong? tookTurn;

    /// Into the composer: the bubble in the line over the box, and the keyboard beside the microphone.
    void HookSendTo()
    {
        lineRow.Children.Insert(0, sendTo);
        AutomationProperties.SetAutomationId(sendTo, "send-to");
        AutomationProperties.SetAutomationId(send, "Send");
        var typing = AirbandRadioMethods.KeyboardLabel();
        AutomationProperties.SetName(keyboardButton, typing);
        AutomationProperties.SetAutomationId(keyboardButton, "type");
        ToolTipService.SetToolTip(keyboardButton, typing);
        keyboardButton.Click += (_, _) => ToKeyboard();
        talkSlot.Children.Add(keyboardButton);
        // Ctrl+T puts him in the box from anywhere in the chat, as Chat > Type (Command-T) on the Mac
        var type = new Microsoft.UI.Xaml.Input.KeyboardAccelerator { Key = Windows.System.VirtualKey.T, Modifiers = Windows.System.VirtualKeyModifiers.Control };
        type.Invoked += (_, e) => { box.Focus(FocusState.Keyboard); e.Handled = true; };
        KeyboardAccelerators.Add(type);
        // a picture from the chat, drawn on or as it is, goes in the tray for his next message (Ink.cs, Viewer)
        InkScreen.ToTray = (read, re) => tray.Picture(read, re);
    }

    /// The bubble shows: someone is settled, and the microphone is shut.
    static bool SendToShown(DeskView view) => view.Composer.SendTo != null && view.Mic == MicState.Shut;

    /// The keyboard, while he talks: the microphone closes, and once his words are made out they come to the box.
    void ToKeyboard()
    {
        radio.RecordToKeyboard();
        box.Focus(FocusState.Programmatic);
    }

    /// Development only: AIRBAND_DEV_PICK picks the newest line of the agent called that, once, as the Mac's
    /// `-airband.devPick`, for a picture of the bubble (a line is picked with a click, which the tools cannot give).
    static string? devPick = Environment.GetEnvironmentVariable("AIRBAND_DEV_PICK");

    void DrawSendTo(DeskView view)
    {
        if (devPick != null && XamlRoot != null && view.Feed.LastOrDefault(m => m.From == devPick && !m.His) is { } dev)
        {
            devPick = null;
            DispatcherQueue.TryEnqueue(() => radio.Pick(dev.Id));
        }
        var shown = SendToShown(view);
        var to = view.Composer.SendTo;
        sendTo.Visibility = shown ? Visibility.Visible : Visibility.Collapsed;
        // the bubble says what the line under the box said of a picked line: one of them
        if (shown)
        {
            line.Visibility = Visibility.Collapsed;
            letGo.Visibility = Visibility.Collapsed;
        }
        var words = to is { } t ? AirbandRadioMethods.SendToWords(t) : null;
        var shape = to is null ? "" : $"{to.Badge}|{to.Colour}|{to.Name}|{to.Undo}";
        if (shape == sendToShape) return;
        sendToShape = shape;
        if (to is null || words is null) { sendTo.Content = null; return; }

        var row = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 5 };
        TextBlock Quiet(string text) => new() { Text = text, FontSize = 13, FontWeight = FontWeights.Medium, Foreground = Palette.Brush(Palette.Soft), VerticalAlignment = VerticalAlignment.Center, TextTrimming = TextTrimming.CharacterEllipsis };
        row.Children.Add(Quiet(words.Lead));
        // an agent by its badge; a team by a square of its colour
        row.Children.Add(to.Badge is { } badge ? Marks.Badge(badge, to.Colour, 16) : new Border { Width = 10, Height = 10, CornerRadius = new CornerRadius(3), Background = Palette.Brush(Palette.Team(to.Colour)), VerticalAlignment = VerticalAlignment.Center });
        var name = Quiet(to.Name);
        name.MaxWidth = 260;
        row.Children.Add(name);
        if (to.Undo is { } undo) row.Children.Add(Quiet($"· {undo}"));
        FrameworkElement bubble;
        if (to.Undo != null)
        {
            var b = new Button { Content = row, Padding = new Thickness(12, 4, 12, 4), CornerRadius = new CornerRadius(14), Background = Frost.Brush(0.8), BorderThickness = new Thickness(0), MinHeight = 26 };
            b.Click += (_, _) => radio.Pick(null);
            ToolTipService.SetToolTip(b, $"{to.Undo} (Esc)");
            bubble = b;
        }
        else bubble = new Border { Child = row, Padding = new Thickness(12, 4, 12, 4), CornerRadius = new CornerRadius(14), Background = Frost.Brush(0.8), MinHeight = 26 };
        AutomationProperties.SetName(bubble, words.Spoken);
        sendTo.Content = bubble;
    }

    /// While he talks: the keyboard in the speaker's place. What he said, once made out, is added to the box after
    /// anything typed meanwhile, and the core lets go of its recording.
    void DrawKeyboard(DeskView view)
    {
        var listening = view.Mic is MicState.Open or MicState.Reply;
        keyboardButton.Visibility = listening ? Visibility.Visible : Visibility.Collapsed;
        speakerButton.Visibility = listening ? Visibility.Collapsed : Visibility.Visible;
        keyboardButton.Background = Frost.Brush(0.6);
        // what he said so far, as the box waits for the words made out
        box.PlaceholderText = view.Composer.IntoBoxWaiting && radio.Heard.Length > 0 ? radio.Heard : view.Composer.Placeholder;
        if (view.Composer.IntoBox is not { } words || words.Turn == tookTurn)
        {
            // nothing was made out of what he said: what he typed goes alone
            if (sendBoth && !view.Composer.IntoBoxWaiting && !listening) { sendBoth = false; SendClicked(); }
            return;
        }
        tookTurn = words.Turn;
        var gap = box.Text.Length == 0 || char.IsWhiteSpace(box.Text[^1]) ? "" : " ";
        box.Text += gap + words.Text;
        box.SelectionStart = box.Text.Length;
        box.Focus(FocusState.Programmatic);
        radio.Desk.InBox(words.Turn);
        // he pressed send while talking: the two go together, now
        if (sendBoth) { sendBoth = false; SendClicked(); }
    }

    /// Send was pressed while he talked with words typed: what he said is sent with them once it is in the box.
    bool sendBoth;
}
