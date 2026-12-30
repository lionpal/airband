// What he does with his agents and teams, as RadioModel+Agents.swift on the Mac: start one, rename it, move it,
// pin it, put it away, end it, give it back, take it over, poke the ones that stopped, and let a question go.
// Each is one of the core's calls; what is wrong is said in the core's words.
using uniffi.airband_core;
using uniffi.airband_radio;

namespace Airband;

sealed partial class Radio
{
    /// The words of the screens about his agents, from the core.
    public static readonly DeskAgentWords AgentWording = AirbandRadioMethods.AgentWords();

    /// One of the core's calls that may wait on his computer, off the window's thread, with what it answered
    /// or what went wrong (in the core's words) given back on the window's thread.
    public void Ask<T>(string fallback, Func<T> call, Action<T?, string?> then)
    {
        Task.Run(() =>
        {
            T? got = default;
            string? wrong = null;
            try { got = call(); }
            catch (RadioException e) { wrong = AirbandRadioMethods.ErrorWords(e); }
            catch (uniffi.airband_radio.UniffiException e) { Log.Line($"{fallback} {e.GetType().Name}"); wrong = fallback; }
            // anything else the call throws still ends in words for him, never in a card left waiting
            catch (Exception e) { Log.Line($"{fallback} {e.GetType().Name}: {e.Message}"); wrong = fallback; }
            ui.TryEnqueue(() =>
            {
                then(got, wrong);
                Refresh();
            });
        });
    }

    /// The coding tools he uses, the one he uses most first.
    public CodingTool[] UsedTools => View?.Tools ?? [];
    /// The coding tool he uses, when he uses just one: then it is never asked which.
    public CodingTool? OnlyTool => View?.NewAgent.Tool;
    /// His computer, when he has just one: then it is never asked which.
    public string? OnlyComputer => View?.NewAgent.Computer;

    public void Folders(string computer, string under, Action<DeskFolders?, string?> then) =>
        Ask("Couldn’t read the folders.", () => Desk.Folders(computer, under), then);
    public void RecentFolders(string computer, Action<DeskRecents?, string?> then) =>
        Ask("Couldn’t read the folders.", () => Desk.RecentFolders(computer), then);
    /// Start an agent in a folder on a computer: in the team that works there, or a new one of this name. Its
    /// room on his screen, or what is wrong.
    public void NewTeam(string name, string computer, string folder, bool make, string? tool, Action<string?, string?> then) =>
        Ask("The chat did not start.", () => Desk.NewTeam(computer, name, folder, make, string.IsNullOrEmpty(tool) ? null : tool), then);

    /// Draw a team in another of the team colours (its place in the list): kept by its computer with the team.
    public void RecolourTeam(string room, byte colour) => Tell("Its color did not change.", () => Desk.RecolourTeam(room, colour));

    /// Read a team's org structure, roles, and allowed peer channels.
    public void TeamOrg(string room, Action<DeskTeamOrg?, string?> then) =>
        Ask("Couldn’t read this team’s org.", () => Desk.TeamOrg(room), then);

    /// Save a team's org structure, roles, and allowed peer channels.
    public void SaveTeamOrg(string room, DeskTeamOrg org, Action<string?> then) =>
        Ask<bool>("It was not saved.", () => { Desk.SaveTeamOrg(room, org); return true; }, (_, wrong) => then(wrong));

    /// A team he has just made: the desk already shows it, empty, until its first agent comes.
    public void OpenMade() { Desk.Pick(null); Refresh(); }

    public void SetSetting(string agent, string setting, string value, bool confirmed) =>
        Tell("It was not changed.", () => Desk.SetSetting(agent, setting, value, confirmed));
    public void Pin(string agent, bool pinned)
    {
        if (pinned) Desk.Pin(agent); else Desk.Unpin(agent);
        Refresh();
    }
    public void MovePin(string agent, string to)
    {
        Desk.MovePin(agent, to);
        Refresh();
    }
    public void Archive(string agent, bool archived) =>
        Tell(archived ? "It was not archived." : "It was not brought back.", () => Desk.ArchiveAgent(agent, archived));

    /// Stop following it, without ending it, or follow it again ([`Desk.HideAgent`]).
    public void Hide(string agent, bool hidden) =>
        Tell(hidden ? "It was not hidden." : "It was not shown again.", () => Desk.HideAgent(agent, hidden));

    /// Forget agents he put away or hid, for good: they leave his lists, and one his computer runs is ended.
    /// Looking at one of them, he is taken back to everyone.
    public void Remove(params string[] agents)
    {
        if (View?.Focus.Agent is { } only && agents.Contains(only)) Look();
        Tell("It was not removed.", () => Desk.RemoveAgents(agents));
    }

    /// Forget every agent in the archived list, or the hidden one.
    public void RemoveAll(bool hidden)
    {
        if (View?.Focus.Agent is { } only && (hidden ? View.Hidden.Select(a => a.Id) : View.Archived.Select(a => a.Id)).Contains(only)) Look();
        Tell("They were not removed.", () => Desk.RemoveAllPutAway(hidden));
    }

    /// Stop what an agent is doing, at once: one click, never asked first.
    public void Stop(string agent) => Tell("It did not stop.", () => Desk.StopAgent(agent));

    public void Restart(string id) => Tell("The chat did not restart.", () => Desk.RestartAgent(id));

    public void End(string id) => Ask<bool>("It did not end.", () => { Desk.EndAgent(id); return true; }, (done, wrong) =>
    {
        if (wrong != null) Problem?.Invoke(wrong);
        // its chat is gone with it: back to its team
        else if (View?.Focus.Agent == id) Look(View.Focus.Room);
    });

    /// Start Agent Builder from this agent's chat, and open it.
    public void CreateAgentFrom(string agent) => Ask("Agent Builder did not start.", () => Desk.CreateAgentFrom(agent), (chat, wrong) =>
    {
        if (wrong != null) Problem?.Invoke(wrong);
        else Look(agent: chat);
    });

    public void GiveBack(string agent, Action<DeskGivenBack> then) => Ask("It was not given back.", () => Desk.GiveBack(agent), (given, wrong) =>
    {
        if (wrong != null) Problem?.Invoke(wrong);
        else if (given != null) then(given);
    });

    /// Rename a team. What the computer will call it is the core's rule: nothing typed, or the name it has,
    /// changes nothing.
    public void RenameTeam(DeskRoom room, string typed)
    {
        var name = AirbandRadioMethods.TeamName(typed);
        if (name.Length == 0 || name == room.Name) return;
        Ask("It was not renamed.", () => Desk.RenameTeam(room.Id, name), (_, wrong) => { if (wrong != null) Problem?.Invoke(wrong); });
    }

    /// Give an agent a name of its own; what its computer says against the name he is told.
    public void RenameAgent(string agent, string typed, string was)
    {
        var name = typed.Trim();
        if (name.Length == 0 || name == was) return;
        Ask("It was not renamed.", () => Desk.RenameAgent(agent, name), (_, wrong) => { if (wrong != null) Problem?.Invoke(wrong); });
    }

    /// Put an agent in another team: a room on screen, or a new team of the name he typed.
    public void MoveAgent(string agent, DeskTeamPick to)
    {
        if (to is DeskTeamPick.New n && AirbandRadioMethods.TeamName(n.Name).Length == 0) return;
        Ask<bool>("It did not move.", () => { Desk.MoveAgent(agent, to); return true; }, (_, wrong) => { if (wrong != null) Problem?.Invoke(wrong); });
    }

    /// Move an agent to another of his computers, its whole session and its work too when `workspace`. That
    /// computer answers once it has asked; "Moved here from …", or why it stayed, then comes in the agent's chat.
    public void MoveToComputer(string agent, string computer, bool workspace) =>
        Tell("It did not move.", () => Desk.MoveToComputer(agent, computer, workspace));

    /// Let his computers take sessions from each other (Settings, under Experimental, while they may talk).
    public void SetPeersMove(bool on) { Desk.SetPeersMove(on); Refresh(); }
    public void SetApproveAll(bool on) { Desk.SetApproveAll(on); Refresh(); }
    public void SetYourCallAll(bool on) { Desk.SetYourCallAll(on); Refresh(); }
    public void SetAutoSwitchAccounts(bool on) { Desk.SetAutoSwitchAccounts(on); Refresh(); }

    /// Have its computer take over an agent he started in a terminal, so his words reach it as his own.
    public void TakeOver(string agent) => Tell("It was not taken over.", () => Desk.TakeOver(agent));
    /// Take over the agent that asked, then give it the answer he clicked.
    public void TakeOverAndAnswer(ChatMessage m, Tapped tapped) => Tell("It was not taken over.", () => Desk.TakeOverAndAnswer(m.Id, tapped));
    /// Take over the agent a message did not reach, then send it there once.
    public void TakeOverAndSend(DeskOutgoing o) => Tell("It was not taken over.", () => Desk.TakeOverAndSend(o.Id));

    /// Let a question go without answering it.
    public void Dismiss(ChatMessage m) => Tell("It was not let go.", () => Desk.Dismiss(m.Id));

    /// Set going again everyone who has stopped without finishing: in the team he is looking at, or everywhere.
    public void Poke()
    {
        Desk.Poke(View?.Focus.Room);
        Refresh();
    }
}
