// Settings, "New agents": what a new agent airband starts is set to, tool by tool, the same on all his computers.
// Which tools, which settings and which values are the core's (`DeskNewAgents`, from each tool's row, as an
// agent's own settings menu has them); each setting is a ComboBox whose first item is the tool's own default.
// A default that lets new agents do everything is asked about first: the core holds the question, and this page
// only shows it.
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using uniffi.airband_radio;

namespace Airband;

sealed class NewAgentsPage : StackPanel
{
    readonly Radio radio;
    string shape = "";
    bool loading = true;
    /// The question the core asked that is up now: never shown twice.
    string? asked;

    public NewAgentsPage(Radio radio)
    {
        this.radio = radio;
        Spacing = 6;
    }

    /// Ask his computers what they start and what each holds, then draw.
    public void Load()
    {
        loading = true;
        radio.Ask("Couldn’t reach your computers.", () => { radio.Desk.LoadNewAgents(); return true; }, (_, _) => { loading = false; Draw(); });
    }

    public void Draw()
    {
        var page = radio.Desk.NewAgents();
        var now = string.Join("|", page.Tools.SelectMany(t => t.Settings.Select(s => t.Harness + s.Id + s.Value + s.Choices.Length)), page.Note, loading);
        if (now != shape)
        {
            shape = now;
            Children.Clear();
            Children.Add(SettingsKit.Headline(page.Title));
            Children.Add(SettingsKit.Note(page.About, 15));
            if (loading && page.Tools.Length == 0) Children.Add(new ProgressRing { IsActive = true, Width = 24, Height = 24, Margin = new Thickness(0, 14, 0, 14), HorizontalAlignment = HorizontalAlignment.Left });
            else if (page.Note is { } note) Children.Add(SettingsKit.Note(note));
            foreach (var tool in page.Tools)
            {
                Children.Add(SettingsKit.Heading(tool.Name));
                foreach (var s in tool.Settings) Children.Add(SettingsKit.Row(s.Name, null, Picker(tool, s)));
            }
        }
        if (page.Asking is { } q && asked != q.Harness + q.Setting + q.Value) _ = Confirm(q);
    }

    /// A setting's values, the tool's own first.
    ComboBox Picker(DeskToolDefaults tool, DeskDefaultSetting s)
    {
        var box = new ComboBox { MinWidth = 200 };
        AutomationProperties.SetName(box, $"{tool.Name} {s.Name}");
        box.Items.Add(new ComboBoxItem { Content = s.Unset, Tag = "" });
        foreach (var c in s.Choices) box.Items.Add(new ComboBoxItem { Content = c.Name, Tag = c.Id });
        box.SelectedItem = box.Items.OfType<ComboBoxItem>().FirstOrDefault(i => (string)i.Tag == (s.Value ?? ""));
        box.SelectionChanged += (_, _) =>
        {
            if (box.SelectedItem is not ComboBoxItem { Tag: string id } || id == (s.Value ?? "")) return;
            radio.Tell("It wasn’t changed.", () => radio.Desk.SetNewAgentDefault(tool.Harness, s.Id, id.Length == 0 ? null : id));
        };
        return box;
    }

    /// The core's question before a default that lets new agents do everything.
    async Task Confirm(DeskDefaultQuestion q)
    {
        asked = q.Harness + q.Setting + q.Value;
        var dialog = new ContentDialog { XamlRoot = XamlRoot, Title = q.Question.Title, PrimaryButtonText = q.Question.Yes, CloseButtonText = Radio.Said.Cancel, DefaultButton = ContentDialogButton.Close };
        if (await SettingsKit.Ask(dialog) == ContentDialogResult.Primary) radio.Desk.ConfirmNewAgentDefault();
        else radio.Desk.CancelNewAgentDefault();
        asked = null;
        // the box shows the value as it now is, not the one he backed away from
        shape = "";
        radio.Refresh();
    }
}
