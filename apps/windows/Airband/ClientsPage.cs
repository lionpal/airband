// Settings → Clients (docs/pairing-from-phone.md): every phone and app paired with his computers, one row each, this
// PC first, as the core lists them (`Desk.clients`), with Disconnect on every other. Disconnect asks first in the
// core's words, then Windows Hello, then unpairs it from every computer this PC reaches.
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using uniffi.airband_radio;

namespace Airband;

sealed partial class ClientsPage : StackPanel
{
    readonly Radio radio;
    ClientsView? list;
    bool loading;
    /// What came of the last Disconnect, in the core's words.
    string? said;

    public ClientsPage(Radio radio)
    {
        this.radio = radio;
        Spacing = 6;
    }

    /// Ask every computer again.
    public async void Load()
    {
        if (loading) return;
        loading = true;
        Draw();
        list = await radio.Clients();
        loading = false;
        Draw();
    }

    public void Draw()
    {
        Children.Clear();
        Children.Add(SettingsKit.Headline(Radio.Joining.Clients));
        Children.Add(SettingsKit.Note(Radio.Joining.ClientsNote, 15));
        var top = new Grid { Margin = new Thickness(0, 8, 0, 4) };
        if (loading) top.Children.Add(new ProgressRing { IsActive = true, Width = 20, Height = 20, HorizontalAlignment = HorizontalAlignment.Right });
        else
        {
            var again = new Button { Content = new FontIcon { Glyph = "", FontSize = 14 }, HorizontalAlignment = HorizontalAlignment.Right };
            AutomationProperties.SetName(again, Radio.Said.CheckAgain);
            ToolTipService.SetToolTip(again, Radio.Said.CheckAgain);
            again.Click += (_, _) => Load();
            top.Children.Add(again);
        }
        Children.Add(top);
        if (said is { } words) Children.Add(SettingsKit.Note(words, 14));
        if (list is not { } view) return;
        if (view.Rows.Length == 0) Children.Add(SettingsKit.Note(view.Empty, 14));
        foreach (var row in view.Rows) Children.Add(Row(row));
        if (view.Note is { } note) Children.Add(SettingsKit.Note(note, 13));
    }

    FrameworkElement Row(ClientRow row)
    {
        var lines = string.Join(" · ", new[] { row.Kind, row.Computers, row.Seen }.Where(s => !string.IsNullOrEmpty(s)));
        Button? disconnect = null;
        if (row.Disconnect is { } ask)
        {
            disconnect = new Button { Content = ask.Button };
            AutomationProperties.SetName(disconnect, $"{ask.Button} {row.Name}");
            disconnect.Click += async (_, _) => await Disconnect(row, ask);
        }
        var card = SettingsKit.Row(row.Name, lines, disconnect, Glyph(row.Icon));
        AutomationProperties.SetName(card, $"{row.Name}, {lines}");
        return card;
    }

    async Task Disconnect(ClientRow row, Disconnect ask)
    {
        var dialog = new ContentDialog { XamlRoot = XamlRoot, Title = ask.Title, Content = new TextBlock { Text = ask.Message, TextWrapping = TextWrapping.Wrap }, PrimaryButtonText = ask.Confirm, CloseButtonText = Radio.Said.Cancel, DefaultButton = ContentDialogButton.Close };
        if (await SettingsKit.Ask(dialog) != ContentDialogResult.Primary) return;
        loading = true;
        Draw();
        said = await radio.Disconnect(row);
        loading = false;
        // what is left, asked again
        Load();
    }

    static string Glyph(string icon) => icon switch
    {
        "phone" => "",
        "mac" => "",
        "pc" => "",
        _ => "",
    };
}
