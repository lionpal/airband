// Drag an agent in the list onto another team, or onto one of that team's agents, to move it there, as on the Mac
// (AgentsMenu.swift). Which teams it can go to is the core's (`moveTo`, the same the menu's Move to lists): over one
// of those the team's row is ringed in its colour and the pointer says where it goes; over any other the pointer
// says why not, in the core's words, and nothing is dropped. The move itself is the core's (`moveAgent`), and what
// stopped it is said as any problem is.
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using uniffi.airband_core;
using uniffi.airband_radio;
using Windows.ApplicationModel.DataTransfer;

namespace Airband;

public sealed partial class MainWindow
{
    /// The agent being dragged, by its id: read as it moves over a row, where the dragged data cannot be read yet.
    string? dragging;
    /// The team row ringed as the one it would go to.
    NavigationViewItem? ringed;

    /// An agent's row: picked up and dragged. Called once, as the row is made.
    void Draggable(NavigationViewItem item, string agent)
    {
        item.CanDrag = true;
        item.DragStarting += (_, e) =>
        {
            dragging = agent;
            e.Data.SetText(agent);
            e.Data.RequestedOperation = DataPackageOperation.Move;
            if (radio.Member(agent)?.agent is { } a) e.Data.Properties.Title = a.Callsign;
        };
        item.DropCompleted += (_, _) => { dragging = null; Ring(null, null); };
        DropOn(item, () => radio.Member(agent)?.team.Id);
    }

    /// A team's row, or one of its agents' rows: an agent dropped on it goes to that team.
    void DropOn(NavigationViewItem item, Func<string?> team)
    {
        item.AllowDrop = true;
        item.DragOver += (_, e) =>
        {
            if (dragging is not { } id || radio.Member(id)?.agent is not { } agent || team() is not { } room) return;
            e.Handled = true;
            var to = radio.View?.Rooms.FirstOrDefault(r => r.Id == room);
            if (to != null && agent.MoveTo.Contains(room))
            {
                e.AcceptedOperation = DataPackageOperation.Move;
                e.DragUIOverride.Caption = AirbandRadioMethods.MoveToTeam(to.Name);
                Ring(TeamItem(room), to);
                return;
            }
            // its own team, or one the core says it cannot go to: why, when the core says
            e.AcceptedOperation = DataPackageOperation.None;
            e.DragUIOverride.Caption = radio.Member(id)?.team.Id == room ? "" : agent.CannotMove;
            Ring(null, null);
        };
        item.DragLeave += (_, _) => Ring(null, null);
        item.Drop += (_, e) =>
        {
            Ring(null, null);
            if (dragging is not { } id || radio.Member(id)?.agent is not { } agent || team() is not { } room || !agent.MoveTo.Contains(room)) return;
            e.Handled = true;
            dragging = null;
            radio.MoveAgent(id, new DeskTeamPick.Room(room));
        };
    }

    NavigationViewItem? TeamItem(string room) =>
        Nav.MenuItems.OfType<NavigationViewItem>().FirstOrDefault(i => (string)i.Tag == "room:" + room);

    /// Ring the team it would go to in the team's colour; let go of the ring on any other.
    void Ring(NavigationViewItem? item, DeskRoom? room)
    {
        if (ReferenceEquals(item, ringed)) return;
        if (ringed != null) { ringed.BorderThickness = new Thickness(0); ringed.BorderBrush = null; }
        ringed = item;
        if (item == null || room == null) return;
        item.BorderBrush = Palette.Brush(Palette.Team(room.Colour));
        item.BorderThickness = new Thickness(2);
    }
}
