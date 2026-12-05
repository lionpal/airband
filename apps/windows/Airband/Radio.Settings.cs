// What he chooses here, as RadioModel+Choices.swift and RadioModel+Computers.swift are on the Mac: each job's
// choices, his coding tools, hearing a voice before choosing it, his computers, their accounts, and the network
// the core waits on. Every rule is the core's; this calls it off the window's thread and says what it answers.
using uniffi.airband_core;
using uniffi.airband_radio;
using Windows.Networking.Connectivity;

namespace Airband;

sealed partial class Radio
{
    /// What Settings, its pages and the first run say, from the core.
    public static readonly SettingsWords Said = AirbandRadioMethods.SettingsWords();

    /// What Settings and the first run show, as the core last said: nothing while none of them is open.
    public DeskSettings? Settings => View?.Settings;

    /// A screen that chooses things (Settings) opened or closed. While one is open the core says what they show,
    /// asks for a newer catalogue when it is due, and says when anything being fetched has moved on.
    public void SettingsShown(bool open) { Desk.SettingsOpen(open); Refresh(); }

    /// One of the core's calls that may wait on a computer or the network, off the window's thread: `done` is
    /// told, on the window's thread, what it gave and what went wrong in the core's words (or `fallback`).
    public void Ask<T>(string fallback, Func<T> call, Action<T?, string?> done)
    {
        Task.Run(() =>
        {
            T? got = default;
            string? wrong = null;
            try { got = call(); }
            catch (RadioException e) { wrong = AirbandRadioMethods.ErrorWords(e); }
            catch (uniffi.airband_radio.UniffiException e) { Log.Line($"{fallback} {e.GetType().Name}"); wrong = fallback; }
            ui.TryEnqueue(() =>
            {
                done(got, wrong);
                Refresh();
            });
        });
    }

    /// The same, for a call that gives nothing back.
    public void Ask(string fallback, Action call, Action<string?> done) => Ask<bool>(fallback, () => { call(); return true; }, (_, wrong) => done(wrong));

    /// Choose something for a job. `key` is a key he has just typed; `later` only notes a model, to be fetched by
    /// FinishChoices. The core tries a service, or fetches a model, before it takes it.
    public void Choose(ChoiceJob job, string id, string? key, Dictionary<string, string> settings, bool later, Action<string?> done) =>
        Ask("It was not changed.", () => Desk.ChooseFor(job, id, key, settings, later), done);

    /// Hear him with this one while the listening model he chose gets ready; nothing stops using a backup.
    public void ChooseBackup(ChoiceJob job, string? id, Action<string?> done) => Ask("It was not changed.", () => Desk.ChooseBackup(job, id), done);

    /// Speak in this one of the chosen voice's voices.
    public void ChooseVoice(string name, Action<string?> done) => Ask("It was not changed.", () => Desk.ChooseVoice(name), done);

    /// The end of the first run: fetch the models he chose that are not here yet.
    public void FinishChoices(Action<string?> done) => Ask("It was not downloaded.", Desk.FinishChoices, done);

    /// The coding tools he uses, by id: the core keeps them, and what can write his summaries follows from them.
    public string[] Tools
    {
        get => Settings?.Tools ?? [];
        set { Desk.SetTools(value); Refresh(); }
    }
    public void SetSummaryTool(string id) { Desk.SetSummaryTool(id); Refresh(); }

    // Hearing a voice before choosing it.

    /// The voice whose clip is playing, by name; or the chosen voice's sentence (`OwnVoice`).
    public string? Previewing { get; private set; }
    public const string OwnVoice = "\u0001own";

    /// Play a short clip of a voice, fetched by the core from where the model is kept, so it plays before the
    /// model is here or any key is given. A second click on the same one stops it.
    public void Preview(VoiceChoice choice)
    {
        if (Previewing == choice.Name) { StopClip(); return; }
        Previewing = choice.Name;
        Changed?.Invoke();
        Ask("The sample could not be fetched.", () => Desk.VoicePreview(choice.Preview), (data, wrong) =>
        {
            if (Previewing != choice.Name) return;
            if (data == null || !ClipPlayer.Play(data, () => Ended(choice.Name)))
            {
                Previewing = null;
                Problem?.Invoke(wrong ?? Said.SampleUnplayable);
            }
        });
    }

    /// Say a sentence in the voice he chose, so he hears what he picked.
    public void SampleVoice(Action<string?> done)
    {
        StopClip();
        Previewing = OwnVoice;
        Ask("The voice did not speak.", Desk.OwnVoiceSample, (sample, wrong) =>
        {
            if (Previewing != OwnVoice) return;
            if (sample == null || !ClipPlayer.PlayPcm(sample.Rate, sample.Pcm, () => Ended(OwnVoice)))
            {
                Previewing = null;
                done(wrong ?? Said.SampleUnplayable);
                return;
            }
            done(null);
        });
    }

    public void StopClip()
    {
        ClipPlayer.Stop();
        Previewing = null;
        Changed?.Invoke();
    }

    void Ended(string name) => ui.TryEnqueue(() =>
    {
        if (Previewing != name) return;
        Previewing = null;
        Changed?.Invoke();
    });

    // His computers.

    /// Each of his computers, in the order they were paired.
    public DeskComputer[] Computers => View?.Stations ?? [];
    public ComputerPicture PictureOf(string computer) => Computers.FirstOrDefault(c => c.Id == computer)?.Picture ?? ComputerPicture.Plain;
    public void SetMainComputer(string computer)
    {
        if (computer.Length == 0) return;
        Desk.SetMainComputer(computer);
        Refresh();
    }
    public void SetPicture(string computer, ComputerPicture picture) { Desk.SetComputerPicture(computer, picture); Refresh(); }
    public void ForgetAll() => Links(Desk.ForgetAll());
    public void SetPeers(bool on) { Desk.SetPeers(on); Refresh(); }
    public void SetPeersStart(bool on) { Desk.SetPeersStart(on); Refresh(); }

    /// The record of failed requests, for him to copy. Made here and sent nowhere.
    public string Diagnostics() => Desk.Diagnostics(null);

    // The accounts his agents run under, on each computer.

    public StationAccounts[] Accounts { get; private set; } = [];
    public bool AccountsLoading { get; private set; }
    public string? AccountsProblem { get; private set; }
    /// The account being switched to, on its computer, while it is.
    public (string station, string account)? Switching { get; private set; }

    /// Read every computer's accounts. `fresh` asks each computer to check the allowances again now.
    public void LoadAccounts(bool fresh)
    {
        if (View?.Paired != true || AccountsLoading) return;
        AccountsLoading = true;
        Changed?.Invoke();
        Task.Run(() =>
        {
            var got = Desk.Accounts(fresh);
            ui.TryEnqueue(() =>
            {
                Accounts = got;
                AccountsLoading = false;
                Changed?.Invoke();
            });
        });
    }

    /// Move one computer's sessions to another of its accounts. How is the computer's business.
    public void UseAccount(string station, AccountEntry a)
    {
        if (Switching != null || a.Live) return;
        Switching = (station, a.Id);
        AccountsProblem = null;
        Changed?.Invoke();
        Ask(Said.NotSwitched, () => Desk.UseAccount(station, a.Harness, a.Id), (now, wrong) =>
        {
            Switching = null;
            AccountsProblem = wrong;
            if (now != null) Accounts = Accounts.Select(s => s.Station == station ? now : s).ToArray();
            Changed?.Invoke();
        });
    }

    // The network, and the models chosen for this computer.

    bool watchingNetwork;

    /// Tell the core whether this computer has a network it can use, now and each time Windows says it changed:
    /// the one fact a download waits on. (A model chosen here is got ready by the core when it is used, as on the
    /// Mac: `prepare_models` is the phone's, for the background time its system gives it.)
    public void WatchNetwork()
    {
        if (watchingNetwork) return;
        watchingNetwork = true;
        void Tell()
        {
            var level = NetworkInformation.GetInternetConnectionProfile()?.GetNetworkConnectivityLevel();
            Desk.NetworkUsable(level == NetworkConnectivityLevel.InternetAccess);
        }
        NetworkInformation.NetworkStatusChanged += _ => Task.Run(Tell);
        Task.Run(Tell);
    }
}
