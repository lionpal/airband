// Org & comms editor for one team (TeamOrgSheet.swift): top-level leads/specialists with 1-line roles,
// shared role groups with a designated manager for questions/approvals and allowed peer channels, and
// individual agent overrides.
using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using uniffi.airband_radio;

namespace Airband;

static class TeamOrgDialog
{
    sealed class GroupModel
    {
        public string Name = "";
        public string Role = "";
        public string? ReportsTo;
        public List<string> CanTalkTo = [];
        public bool CanPingUser;
    }

    sealed class AgentModel
    {
        public string Name = "";
        public string Role = "";
        public string? Group;
        public string? ReportsTo;
        public List<string> CanTalkTo = [];
        public bool? CanPingUser;
        public bool IsTopLevel => ReportsTo == null && Group == null && CanPingUser != false;
    }

    public static void Open(Radio radio, AgentActions actions, DeskRoom room)
    {
        radio.TeamOrg(room.Id, async (got, wrong) =>
        {
            if (wrong != null || got == null)
            {
                radio.Say(wrong ?? "Couldn’t read this team’s org.");
                return;
            }

            string? defaultGroup = got.DefaultGroup;
            var groups = got.Groups.Select(g => new GroupModel
            {
                Name = g.Name,
                Role = g.Role,
                ReportsTo = g.ReportsTo,
                CanTalkTo = [.. g.CanTalkTo],
                CanPingUser = g.CanPingUser,
            }).ToList();
            var agents = got.Agents.Select(a => new AgentModel
            {
                Name = a.Name,
                Role = a.Role,
                Group = a.Group,
                ReportsTo = a.ReportsTo,
                CanTalkTo = [.. a.CanTalkTo],
                CanPingUser = a.CanPingUser,
            }).ToList();
            var known = got.KnownAgents;

            var body = new StackPanel { Spacing = 16, MinWidth = 440 };
            var scroller = new ScrollViewer { Content = body, MaxHeight = 520 };

            List<string> ManagerChoices()
            {
                var names = new List<string>();
                void Add(string s)
                {
                    var n = s.Trim();
                    if (n.Length > 0 && !names.Any(x => x.Equals(n, StringComparison.OrdinalIgnoreCase))) names.Add(n);
                }
                foreach (var a in agents.Where(x => x.IsTopLevel)) Add(a.Name);
                foreach (var k in known) Add(k.Name);
                return names;
            }

            List<string> ChannelChoices()
            {
                var names = ManagerChoices();
                void Add(string s)
                {
                    var n = s.Trim();
                    if (n.Length > 0 && !names.Any(x => x.Equals(n, StringComparison.OrdinalIgnoreCase))) names.Add(n);
                }
                foreach (var g in groups) Add(g.Name);
                foreach (var a in agents) Add(a.Name);
                return names;
            }

            void Rebuild()
            {
                body.Children.Clear();

                // 1. Top-level leads & specialists
                body.Children.Add(Heading("Leads & specialists", "Direct to you. Can answer worker questions, approve worker tools, and edit this team’s org."));
                foreach (var a in agents.Where(x => x.IsTopLevel).ToList())
                {
                    var card = Card();
                    var top = new Grid();
                    top.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
                    top.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
                    top.Children.Add(new TextBlock { Text = a.Name, FontWeight = FontWeights.SemiBold, VerticalAlignment = VerticalAlignment.Center });
                    var del = SmallButton("Remove", () => { agents.Remove(a); Rebuild(); });
                    Grid.SetColumn(del, 1);
                    top.Children.Add(del);
                    card.Children.Add(top);
                    var role = new TextBox { PlaceholderText = "Role (1 line)", Text = a.Role };
                    role.TextChanged += (_, _) => a.Role = role.Text;
                    card.Children.Add(role);
                    body.Children.Add(card);
                }

                var unpicked = known.Where(k => !agents.Any(a => a.IsTopLevel && a.Name.Equals(k.Name, StringComparison.OrdinalIgnoreCase))).ToList();
                if (unpicked.Count > 0)
                {
                    var chips = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 6 };
                    foreach (var k in unpicked)
                    {
                        var name = k.Name;
                        chips.Children.Add(SmallButton($"+ {name}", () =>
                        {
                            var existing = agents.FirstOrDefault(a => a.Name.Equals(name, StringComparison.OrdinalIgnoreCase));
                            if (existing != null) { existing.ReportsTo = null; existing.Group = null; existing.CanPingUser = true; }
                            else agents.Add(new AgentModel { Name = name, CanPingUser = true });
                            Rebuild();
                        }));
                    }
                    body.Children.Add(new ScrollViewer { Content = chips, HorizontalScrollBarVisibility = ScrollBarVisibility.Auto, VerticalScrollBarVisibility = ScrollBarVisibility.Disabled });
                }

                body.Children.Add(AddRow("Add lead or specialist by name", "Add", typed =>
                {
                    var existing = agents.FirstOrDefault(a => a.Name.Equals(typed, StringComparison.OrdinalIgnoreCase));
                    if (existing != null) { existing.ReportsTo = null; existing.Group = null; existing.CanPingUser = true; }
                    else agents.Add(new AgentModel { Name = typed, CanPingUser = true });
                    Rebuild();
                }));

                // 2. Groups
                body.Children.Add(Heading("Groups", "Workers in a group send reports, questions, and approvals to their manager, and can only message who you allow."));
                var managers = ManagerChoices();
                var channels = ChannelChoices();
                foreach (var g in groups.ToList())
                {
                    var card = Card();
                    var top = new Grid();
                    top.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
                    top.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
                    top.Children.Add(new TextBlock { Text = g.Name, FontWeight = FontWeights.SemiBold, VerticalAlignment = VerticalAlignment.Center });
                    var del = SmallButton("Remove", () =>
                    {
                        if (defaultGroup?.Equals(g.Name, StringComparison.OrdinalIgnoreCase) == true) defaultGroup = null;
                        groups.Remove(g);
                        Rebuild();
                    });
                    Grid.SetColumn(del, 1);
                    top.Children.Add(del);
                    card.Children.Add(top);

                    var role = new TextBox { PlaceholderText = "Role (1 line)", Text = g.Role };
                    role.TextChanged += (_, _) => g.Role = role.Text;
                    card.Children.Add(role);

                    var def = new CheckBox
                    {
                        Content = "Default for unassigned chats",
                        IsChecked = defaultGroup?.Equals(g.Name, StringComparison.OrdinalIgnoreCase) == true,
                    };
                    def.Checked += (_, _) => { defaultGroup = g.Name; Rebuild(); };
                    def.Unchecked += (_, _) => { if (defaultGroup?.Equals(g.Name, StringComparison.OrdinalIgnoreCase) == true) defaultGroup = null; };
                    card.Children.Add(def);

                    var mgrRow = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
                    mgrRow.Children.Add(new TextBlock { Text = "Manager:", VerticalAlignment = VerticalAlignment.Center, Opacity = 0.8 });
                    var mgrBox = new ComboBox { MinWidth = 180 };
                    mgrBox.Items.Add("None (you)");
                    foreach (var m in managers) mgrBox.Items.Add(m);
                    mgrBox.SelectedIndex = g.ReportsTo is { Length: > 0 } lead
                        ? Math.Max(0, managers.FindIndex(m => m.Equals(lead, StringComparison.OrdinalIgnoreCase)) + 1)
                        : 0;
                    mgrBox.SelectionChanged += (_, _) =>
                    {
                        var had = g.ReportsTo != null;
                        g.ReportsTo = mgrBox.SelectedIndex <= 0 ? null : managers[mgrBox.SelectedIndex - 1];
                        if (g.ReportsTo != null && !had) g.CanPingUser = false;
                        Rebuild();
                    };
                    mgrRow.Children.Add(mgrBox);
                    card.Children.Add(mgrRow);

                    var ping = new CheckBox { Content = "Can ping you directly", IsChecked = g.CanPingUser };
                    ping.Checked += (_, _) => g.CanPingUser = true;
                    ping.Unchecked += (_, _) => g.CanPingUser = false;
                    card.Children.Add(ping);

                    card.Children.Add(new TextBlock { Text = "Can message:", FontSize = 12, Opacity = 0.7 });
                    var chanRow = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 6 };
                    if (g.ReportsTo is { Length: > 0 } mgr)
                        chanRow.Children.Add(new ToggleButton { Content = $"{mgr} (manager)", IsChecked = true, IsEnabled = false, Padding = new Thickness(10, 4, 10, 4) });
                    foreach (var ch in channels.Where(c => !c.Equals(g.Name, StringComparison.OrdinalIgnoreCase) && !c.Equals(g.ReportsTo, StringComparison.OrdinalIgnoreCase)))
                    {
                        var target = ch;
                        var tb = new ToggleButton
                        {
                            Content = target,
                            IsChecked = g.CanTalkTo.Any(x => x.Equals(target, StringComparison.OrdinalIgnoreCase)),
                            Padding = new Thickness(10, 4, 10, 4),
                        };
                        tb.Click += (_, _) =>
                        {
                            var idx = g.CanTalkTo.FindIndex(x => x.Equals(target, StringComparison.OrdinalIgnoreCase));
                            if (idx >= 0) g.CanTalkTo.RemoveAt(idx); else g.CanTalkTo.Add(target);
                        };
                        chanRow.Children.Add(tb);
                    }
                    card.Children.Add(new ScrollViewer { Content = chanRow, HorizontalScrollBarVisibility = ScrollBarVisibility.Auto, VerticalScrollBarVisibility = ScrollBarVisibility.Disabled });
                    card.Children.Add(AddRow("Add allowed agent or group", "Add", typed =>
                    {
                        if (!g.CanTalkTo.Any(x => x.Equals(typed, StringComparison.OrdinalIgnoreCase))) g.CanTalkTo.Add(typed);
                        Rebuild();
                    }));

                    body.Children.Add(card);
                }

                body.Children.Add(AddRow("New group name (e.g. worlds)", "Add group", typed =>
                {
                    if (!groups.Any(x => x.Name.Equals(typed, StringComparison.OrdinalIgnoreCase)))
                    {
                        var lead = ManagerChoices().FirstOrDefault();
                        groups.Add(new GroupModel { Name = typed, ReportsTo = lead, CanPingUser = lead == null });
                        Rebuild();
                    }
                }));

                // 3. Individual overrides
                body.Children.Add(Heading("Individual rules", "Place a specific agent into a group or override its manager."));
                foreach (var a in agents.Where(x => !x.IsTopLevel).ToList())
                {
                    var card = Card();
                    var top = new Grid();
                    top.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
                    top.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
                    top.Children.Add(new TextBlock { Text = a.Name, FontWeight = FontWeights.SemiBold, VerticalAlignment = VerticalAlignment.Center });
                    var del = SmallButton("Remove", () => { agents.Remove(a); Rebuild(); });
                    Grid.SetColumn(del, 1);
                    top.Children.Add(del);
                    card.Children.Add(top);

                    var role = new TextBox { PlaceholderText = "Role (1 line)", Text = a.Role };
                    role.TextChanged += (_, _) => a.Role = role.Text;
                    card.Children.Add(role);

                    if (groups.Count > 0)
                    {
                        var gRow = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
                        gRow.Children.Add(new TextBlock { Text = "Group:", VerticalAlignment = VerticalAlignment.Center, Opacity = 0.8 });
                        var gBox = new ComboBox { MinWidth = 160 };
                        gBox.Items.Add("None");
                        foreach (var g in groups) gBox.Items.Add(g.Name);
                        gBox.SelectedIndex = a.Group is { Length: > 0 } gn
                            ? Math.Max(0, groups.FindIndex(x => x.Name.Equals(gn, StringComparison.OrdinalIgnoreCase)) + 1)
                            : 0;
                        gBox.SelectionChanged += (_, _) => a.Group = gBox.SelectedIndex <= 0 ? null : groups[gBox.SelectedIndex - 1].Name;
                        gRow.Children.Add(gBox);
                        card.Children.Add(gRow);
                    }

                    var mRow = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
                    mRow.Children.Add(new TextBlock { Text = "Manager:", VerticalAlignment = VerticalAlignment.Center, Opacity = 0.8 });
                    var mBox = new ComboBox { MinWidth = 160 };
                    mBox.Items.Add("From group / none");
                    foreach (var m in managers) mBox.Items.Add(m);
                    mBox.SelectedIndex = a.ReportsTo is { Length: > 0 } r
                        ? Math.Max(0, managers.FindIndex(x => x.Equals(r, StringComparison.OrdinalIgnoreCase)) + 1)
                        : 0;
                    mBox.SelectionChanged += (_, _) => a.ReportsTo = mBox.SelectedIndex <= 0 ? null : managers[mBox.SelectedIndex - 1];
                    mRow.Children.Add(mBox);
                    card.Children.Add(mRow);

                    var ping = new CheckBox { Content = "Can ping you directly", IsChecked = a.CanPingUser == true };
                    ping.Checked += (_, _) => a.CanPingUser = true;
                    ping.Unchecked += (_, _) => a.CanPingUser = false;
                    card.Children.Add(ping);
                    body.Children.Add(card);
                }

                body.Children.Add(AddRow("Add agent rule by name", "Add", typed =>
                {
                    if (!agents.Any(x => x.Name.Equals(typed, StringComparison.OrdinalIgnoreCase)))
                    {
                        var group = groups.FirstOrDefault()?.Name;
                        agents.Add(new AgentModel { Name = typed, Group = group, ReportsTo = group == null ? ManagerChoices().FirstOrDefault() : null, CanPingUser = false });
                        Rebuild();
                    }
                }));
            }

            Rebuild();

            var dialog = new ContentDialog
            {
                Title = $"Org & comms · {room.Name}",
                Content = scroller,
                PrimaryButtonText = "Save",
                CloseButtonText = "Cancel",
                DefaultButton = ContentDialogButton.Primary,
            };

            if (await actions.Show(dialog) != ContentDialogResult.Primary) return;

            var payload = new DeskTeamOrg(
                Team: room.Name,
                DefaultGroup: defaultGroup,
                Groups: [.. groups.Where(g => g.Name.Trim().Length > 0).Select(g => new DeskOrgGroup(g.Name.Trim(), g.Role.Trim(), g.ReportsTo, [.. g.CanTalkTo], g.CanPingUser))],
                Agents: [.. agents.Where(a => a.Name.Trim().Length > 0).Select(a => new DeskOrgAgent(a.Name.Trim(), a.Role.Trim(), a.Group, a.ReportsTo, [.. a.CanTalkTo], a.CanPingUser))],
                KnownAgents: []
            );
            radio.SaveTeamOrg(room.Id, payload, err => { if (err != null) radio.Say(err); });
        });
    }

    static StackPanel Heading(string title, string sub)
    {
        var panel = new StackPanel { Spacing = 2 };
        panel.Children.Add(new TextBlock { Text = title, FontWeight = FontWeights.SemiBold, FontSize = 15 });
        panel.Children.Add(new TextBlock { Text = sub, FontSize = 12, Opacity = 0.7, TextWrapping = TextWrapping.Wrap });
        return panel;
    }

    static StackPanel Card() => new()
    {
        Spacing = 8,
        Padding = new Thickness(12),
        CornerRadius = new CornerRadius(10),
        Background = Palette.Brush(Palette.Card),
    };

    static Button SmallButton(string label, Action click)
    {
        var b = new Button { Content = label, Padding = new Thickness(10, 4, 10, 4) };
        b.Click += (_, _) => click();
        return b;
    }

    static Grid AddRow(string placeholder, string buttonText, Action<string> add)
    {
        var g = new Grid { ColumnSpacing = 8 };
        g.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        g.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        var box = new TextBox { PlaceholderText = placeholder };
        var btn = new Button { Content = buttonText };
        btn.Click += (_, _) =>
        {
            var typed = box.Text.Trim();
            if (typed.Length == 0) return;
            box.Text = "";
            add(typed);
        };
        g.Children.Add(box);
        Grid.SetColumn(btn, 1);
        g.Children.Add(btn);
        return g;
    }
}
