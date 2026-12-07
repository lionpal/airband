// A line telling him an agent's turn failed for a reason that is its account's (its usage limit, its sign-in, its
// bill: `ChatMessage.Account`) offers his accounts on the computer it came from, a click away, since switching to
// another account is what fixes it. The words are the core's (`account_fix`). The click opens Settings on
// Accounts, on that computer's own accounts when he has several.
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using uniffi.airband_core;
using uniffi.airband_radio;

namespace Airband;

static class AccountLink
{
    /// The link under the line's words: nothing for a line whose failure is not the account's.
    public static FrameworkElement? Of(Radio radio, ChatMessage m)
    {
        if (m.Account is not { } problem) return null;
        var fix = AirbandRadioMethods.AccountFix(problem);
        var row = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 6 };
        row.Children.Add(new FontIcon { Glyph = "", FontSize = 13 });
        row.Children.Add(new TextBlock { Text = fix.Label, FontSize = 14 });
        var link = new HyperlinkButton { Content = row, Padding = new Thickness(0), HorizontalAlignment = HorizontalAlignment.Left };
        AutomationProperties.SetName(link, fix.Label);
        AutomationProperties.SetHelpText(link, fix.Help);
        ToolTipService.SetToolTip(link, fix.Help);
        var station = m.Station;
        link.Click += (_, _) => radio.OpenAccounts(station);
        return link;
    }
}

sealed partial class Radio
{
    /// He asked for his accounts on one computer (by its id; nothing when he has one): the window opens Settings there.
    public event Action<string?>? AccountsAsked;

    public void OpenAccounts(string? station) => AccountsAsked?.Invoke(station);
}

sealed partial class SettingsPanel
{
    /// Open on Accounts, on that computer's own when he has several and it is known.
    public void OpenAccounts(string? station)
    {
        Go(Page.Accounts);
        if (station != null) accounts?.Show(station);
        Draw();
    }
}

public sealed partial class MainWindow
{
    /// Settings, open on his accounts on that computer.
    void OpenAccounts(string? station)
    {
        if (firstRun.Open) return;
        OpenSettings();
        settings.OpenAccounts(station);
    }
}
