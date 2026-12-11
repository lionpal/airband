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
    public static readonly SettingsWords Said = AirbandRadioMethods.SettingsWords(DeviceKind.Pc);

    /// What Settings and the first run show, as the core last said: nothing while none of them is open.
    public DeskSettings? Settings => View?.Settings;

    /// A screen that chooses things (Settings) opened or closed. While one is open the core says what they show,
    /// asks for a newer catalogue when it is due, and says when anything being fetched has moved on.
    public void SettingsShown(bool open) { Desk.SettingsOpen(open); Refresh(); }

    // Ask<T>, off the window's thread, is Radio+Agents.cs's.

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
            // nothing is played over what he is saying
            if (data != null && Sound.MicBusy)
            {
                Previewing = null;
                Problem?.Invoke(AirbandRadioMethods.CloseMicForSample());
                return;
            }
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
    /// The computers whose accounts are being read now, each with the read under way (a newer one wins).
    readonly Dictionary<string, Guid> accountReads = [];
    public bool AccountsLoading => accountReads.Count > 0;
    /// What went wrong reading or switching each computer's accounts, by computer: said on its own accounts only.
    public Dictionary<string, string> AccountsProblems { get; } = [];
    /// The account being switched to, on its computer, while it is.
    public (string station, string account)? Switching { get; private set; }

    /// Read every computer's accounts, each on its own. `fresh` asks each computer to check the allowances again.
    public void LoadAccounts(bool fresh)
    {
        // development only: pretend accounts (DevSamples.cs)
        if (DevSamples.Accounts() is { } dev) { Accounts = dev; Changed?.Invoke(); return; }
        foreach (var c in View?.Stations ?? []) LoadAccounts(c.Id, fresh);
    }

    /// Read one computer's accounts, as the phone does: their names first, then how much of each is used. A full
    /// read may give the names while the computer is still gathering usage: then its cache is read again after a
    /// few seconds, without asking each provider again. A computer that never answers is said so on its own.
    public void LoadAccounts(string station, bool fresh)
    {
        if (DevSamples.Accounts() is { } dev) { Accounts = dev; Changed?.Invoke(); return; }
        if (View?.Paired != true || accountReads.ContainsKey(station) || Switching?.station == station) return;
        AccountsProblems.Remove(station);
        int[] cacheDelays = [2, 5, 10, 15];
        void Fetch(bool namesOnly, int cacheAttempt)
        {
            var read = Guid.NewGuid();
            accountReads[station] = read;
            Changed?.Invoke();
            bool Mine() => accountReads.TryGetValue(station, out var r) && r == read;
            // a computer on an old tower, or a lost connection, may answer after the screen has given up
            _ = Task.Delay(TimeSpan.FromSeconds(namesOnly ? 12 : 15)).ContinueWith(_ => ui.TryEnqueue(() =>
            {
                if (!Mine()) return;
                AccountsProblems[station] = namesOnly && cacheAttempt == 0 ? "The computer didn’t answer. Check its connection and try again." : "Usage didn’t arrive. Refresh to try again.";
                accountReads.Remove(station);
                Changed?.Invoke();
            }));
            Ask("This computer’s accounts could not be read.", () => Desk.ComputerAccounts(station, namesOnly, fresh && !namesOnly), (got, wrong) =>
            {
                if (!Mine()) return;
                if (got != null)
                {
                    var waitingForUsage = (!namesOnly || cacheAttempt > 0) && got.CheckedAt == 0;
                    if (!waitingForUsage || got.Accounts.Length > 0) Store(got);
                    if (waitingForUsage)
                    {
                        if (cacheAttempt < cacheDelays.Length)
                        {
                            _ = Task.Delay(TimeSpan.FromSeconds(cacheDelays[cacheAttempt])).ContinueWith(_ => ui.TryEnqueue(() => { if (Mine()) Fetch(true, cacheAttempt + 1); }));
                            return;
                        }
                        AccountsProblems[station] = got.Note ?? "Usage didn’t arrive. Refresh to try again.";
                    }
                    else if (namesOnly && cacheAttempt == 0 && (got.CheckedAt == 0 || fresh))
                    {
                        Fetch(false, 0);
                        return;
                    }
                }
                else if (wrong != null) AccountsProblems[station] = wrong;
                accountReads.Remove(station);
                Changed?.Invoke();
            });
        }
        Fetch(true, 0);
    }

    /// One computer's accounts as it said them, in place of what was known of it.
    void Store(StationAccounts got)
    {
        Accounts = Accounts.Any(a => a.Station == got.Station) ? Accounts.Select(a => a.Station == got.Station ? got : a).ToArray() : [.. Accounts, got];
        Changed?.Invoke();
    }

    /// Move one computer's sessions to another of its accounts. How is the computer's business.
    public void UseAccount(string station, AccountEntry a)
    {
        if (Switching != null || a.Live) return;
        accountReads.Remove(station);
        Switching = (station, a.Id);
        AccountsProblems.Remove(station);
        Changed?.Invoke();
        Ask(Said.NotSwitched, () => Desk.UseAccount(station, a.Harness, a.Id), (now, wrong) =>
        {
            Switching = null;
            // said on that computer's accounts only
            if (wrong != null) AccountsProblems[station] = wrong;
            if (now != null) Store(now); else LoadAccounts(station, false);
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
