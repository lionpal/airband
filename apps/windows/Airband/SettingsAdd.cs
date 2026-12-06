// Settings' two pages for adding, as the Mac's Settings.swift has them, never both kinds on one page. Add a computer:
// one `airband pair` was run on, from the link it printed (a PC has no camera to scan its code with). Add a device:
// another of his airband apps: an invitation for a new one, or as the new one, a code for his phone to scan or an
// invitation pasted here.
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using uniffi.airband_core;
using uniffi.airband_radio;
using Windows.ApplicationModel.DataTransfer;

namespace Airband;

sealed partial class SettingsPanel
{
    void AddComputer(DeskView view)
    {
        body.Children.Add(SettingsKit.Headline(Radio.Joining.AddComputer));
        var how = new TextBlock { TextWrapping = TextWrapping.Wrap, FontSize = 12, Foreground = SettingsKit.Quiet };
        how.Inlines.Add(new Microsoft.UI.Xaml.Documents.Run { Text = Radio.Wording.HowToPairBefore });
        how.Inlines.Add(new Microsoft.UI.Xaml.Documents.Run { Text = Radio.Wording.PairCommand, FontFamily = new Microsoft.UI.Xaml.Media.FontFamily("Cascadia Mono, Consolas") });
        how.Inlines.Add(new Microsoft.UI.Xaml.Documents.Run { Text = Radio.Wording.HowToPairAfter + " " + Radio.Said.KeepLinkPrivate });
        var pairRow = SettingsKit.Row(Radio.Joining.Paste, null, PasteButton(Radio.Joining.Paste, accent: true), "");
        ((Grid)pairRow.Child).Children.OfType<StackPanel>().First().Children.Add(how);
        body.Children.Add(pairRow);
        Told();
    }

    void AddDevice(DeskView view)
    {
        body.Children.Add(SettingsKit.Headline(Radio.Joining.Add));
        // a new phone or computer is invited from here, to every computer this PC is paired with
        if (!view.Demo && view.Stations.Length > 0)
        {
            var invite = new Button { Content = Radio.Joining.PairNewButton, Style = (Style)Application.Current.Resources["AccentButtonStyle"] };
            AutomationProperties.SetName(invite, Radio.Joining.PairNew);
            invite.Click += (_, _) => radio.JoinShow(Role.Inviter);
            body.Children.Add(SettingsKit.Row(Radio.Joining.PairNew, Radio.Joining.PairNewNote, invite, ""));
        }
        // as the new one: his phone adds this PC to every computer it is paired with, from a code shown here, or
        // an invitation another of his apps made is pasted here
        var showCode = new Button { Content = Radio.Joining.ShowCodeButton };
        AutomationProperties.SetName(showCode, Radio.Joining.ShowCode);
        showCode.Click += (_, _) => radio.JoinShow(Role.Joiner);
        body.Children.Add(SettingsKit.Row(Radio.Joining.ShowCode, Radio.Joining.ShowCodeNote, showCode, ""));
        body.Children.Add(SettingsKit.Row(Radio.Joining.PasteInvite, null, PasteButton(Radio.Joining.PasteInvite, accent: false), ""));
        Told();
    }

    /// What went wrong with what he pasted, under the ways in.
    void Told()
    {
        pairWrong.HorizontalAlignment = HorizontalAlignment.Left;
        pairWrong.Margin = new Thickness(14, 0, 14, 4);
        body.Children.Add(pairWrong);
    }

    /// Pair from what is copied: a pairing link, or an invitation (the core tells them apart). Paired, Settings
    /// closes onto the chat, as on the Mac; an invitation opens the adding; anything else says why under it.
    Button PasteButton(string name, bool accent)
    {
        var paste = new Button { Content = name };
        if (accent) paste.Style = (Style)Application.Current.Resources["AccentButtonStyle"];
        AutomationProperties.SetName(paste, name);
        paste.Click += async (_, _) =>
        {
            string text;
            try
            {
                var content = Clipboard.GetContent();
                text = content.Contains(StandardDataFormats.Text) ? await content.GetTextAsync() : "";
            }
            catch (System.Runtime.InteropServices.COMException) { text = ""; }
            var wrong = radio.Pair(text);
            if (wrong != null) PairingPanel.Show(pairWrong, wrong);
            else if (radio.Join == null) Closing?.Invoke();
        };
        return paste;
    }
}
