// The core's calls the chat makes beyond sending: opening what a line holds (all of a long reply, a video, a file,
// a conversation between agents, what was behind a question, the live panel), answering and letting go, and what
// becomes of his own lines. As RadioModel+Agents.swift has them on the Mac.
using uniffi.airband_core;
using uniffi.airband_radio;

namespace Airband;

sealed partial class Radio
{
    /// What the chat's own buttons and lines say, from the core.
    public static readonly FeedWords Feed = AirbandRadioMethods.FeedWords();

    /// All of what a line wrote when it has been fetched; its short form until then.
    public string Whole(ChatMessage m) => View is { } view ? Whole(m, view) : m.Text;
    public static string Whole(ChatMessage m, DeskView view) => view.Whole.TryGetValue(m.Id, out var w) && w is DeskWhole.Here here ? here.Text : m.Text;
    /// Fetch all of a long line: the view has it, or how fetching it stands.
    public void LoadFull(ChatMessage m)
    {
        if (!m.Long) return;
        Desk.OpenWhole(m.Id);
        Refresh();
    }

    public void OpenVideo(ChatMessage m, ChatVideo video) { Desk.OpenVideo(m.Id, video); Refresh(); }
    public void OpenFile(ChatMessage m, ChatFile file) { Desk.OpenFile(m.Id, file); Refresh(); }
    public void OpenThread(string thread) { Desk.OpenThread(thread); Refresh(); }
    public void CloseThread() { Desk.CloseThread(); Refresh(); }
    public void ContextOpen(string? message) { Desk.ContextOpen(message); Refresh(); }
    public void ShowLive(bool open) { Desk.ShowLive(open); Refresh(); }
    public void CloseOpening() { Desk.CloseOpening(); Refresh(); }
    public void OpenMessage(string station, string message, ulong rev, string room, string agent, string from, string words)
    {
        Desk.OpenMessage(station, message, rev, room, agent, from, words);
        Refresh();
    }

    /// Let a question go unanswered.
    public void Dismiss(ChatMessage m) => Tell("It was not let go.", () => Desk.Dismiss(m.Id));
    /// Take over the agent that asked, then give it this answer.
    public void TakeOverAndAnswer(ChatMessage m, Tapped tapped) => Tell("It was not taken over.", () => Desk.TakeOverAndAnswer(m.Id, tapped));
    public void TakeOverAndSend(DeskOutgoing o) => Tell("It was not taken over.", () => Desk.TakeOverAndSend(o.Id));
    /// The same words again, to another agent: fetched whole first when the chat holds only their opening.
    public void Resend(ChatMessage m, DeskMember agent) => Tell("It was not sent.", () => Desk.Resend(m.Id, agent.Id));
    public void Unsend(ChatMessage m) => Tell("It was not taken back.", () => Desk.Unsend(m.Id));
    public void SendAgain(DeskOutgoing o) { Desk.SendAgain(o.Id); Refresh(); }
    public void PickFor(DeskOutgoing o) { Desk.PickFor(o.Id); Refresh(); }
    public void DiscardUnsent(DeskOutgoing o) { Desk.DiscardUnsent(o.Id); Refresh(); }

    /// Every agent he can send to, in the list's order.
    public IEnumerable<DeskMember> Agents => (View?.Listed ?? []).SelectMany(r => r.Members);

    /// Who said a line, with its computer when he has several.
    public static string FromAndComputer(ChatMessage m) => string.Join(" · ", new[] { m.From, m.ComputerName ?? "" }.Where(s => s.Length > 0));
}
