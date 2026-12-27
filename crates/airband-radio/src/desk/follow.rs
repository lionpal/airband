//! Following one computer: its feed, for as long as it is paired.
use super::*;

/// Keeps one computer's part of the chat current. One request is always open with its tower.
/// `station` is the computer's id, and `epoch` the connection `radio` is: when the computer has another, this
/// one stops.
pub(super) fn follow(shared: Arc<Shared>, radio: Arc<Radio>, station: StationId, epoch: u64) {
    let mut first = true;
    // what writes his summaries is being sent on a thread of its own: one at a time
    let reads_busy = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let mut told_taken: Option<airband_core::radio::Taken> = None;
    loop {
        // the tower is told whether the chat is in front of him: only then does having it count as seeing it
        radio.set_away(!shared.host.watching());
        // the first answer must come at once: it is what says the tower is there and who is on it
        let got = radio.followed(if first { 0 } else { 25 });
        first &= got.is_err();
        let Some(round) = take(&shared, &radio, &station, epoch, &got) else { return };
        shared.moved.notify_all();
        if got.is_ok() {
            super::slash::roster_came(&shared);
            super::agent_menu::due(&shared);
            super::defined::avatars_due(&shared);
        }
        // the names he is likely to say, for whatever listens on this device: his agents and their teams
        if got.is_ok() {
            let names: Vec<String> = shared.state.lock().unwrap().computers.iter().flat_map(|s| s.agents.iter().flat_map(|a| [a.callsign.clone(), a.group.clone()])).collect();
            shared.senses.ears.expect(names);
        }
        shared.host.changed();
        // a computer that has not been told where this device can be woken is told as soon as it is reached:
        // after what was said while the app was away is on screen, never before
        if got.is_ok() {
            tell_owed(&shared, &radio, &station, epoch);
        }
        // kept on the phone once the desk's lock is let go: a file written is never waited on under it
        if let Some(name) = round.renamed {
            radio.store.change(|s| s.computer = name);
        }
        if let Some(model) = round.remodelled {
            radio.store.change(|s| s.model = model);
        }
        for lost in [round.colours, round.read].into_iter().flatten().filter_map(|s| s.write(shared.chooser.kind())) {
            shared.host.note(lost, NoteLevel::Error);
        }
        // what he wanted to say to an agent he had taken over goes now, once
        if !round.taken_over.is_empty() {
            let desk = Desk::on(shared.clone());
            round.taken_over.into_iter().for_each(|(agent, then)| desk.then(&agent, Some(then)));
        }
        // said short: it is usually over by itself, and why is in the tower's log and on the Summaries page. News,
        // with no sound: nothing is lost, each message comes as it was written
        if round.reads_trouble.is_some() {
            let name = shared.state.lock().unwrap().computer_name(&station);
            shared.host.note(format!("Summaries on {name} aren\u{2019}t working. Messages come as written."), NoteLevel::Info);
        }
        if !round.seen.is_empty() {
            radio.seen(&round.seen);
        }
        if let Some(id) = round.thread {
            Desk::on(shared.clone()).fetch_thread(id);
        }
        // It refused this phone for good: asking again gets the same no. Nothing more is asked of it on this
        // connection; a new one is made when something changes that can change the answer: he pairs again,
        // asks for it afresh, or brings the app forward. A newer app is a new launch.
        if round.refused {
            let state = shared.state.lock().unwrap();
            drop(shared.state.wait_while(&shared.moved, state, |s| s.live(&station, epoch).is_some()));
            return;
        }
        // What waits to write his summaries goes to it when it is reached, and on each round while it is owed,
        // as push and tools are; when it is reached it is also asked what it can read with. On a thread of its
        // own, because the computer tries a choice with a real call before it answers. Only a computer of his is
        // asked it.
        let owed = got.is_ok() && shared.chooser.reads_intent().is_some_and(|i| i.owed(&station));
        if round.his && (round.reached || owed) && !reads_busy.swap(true, std::sync::atomic::Ordering::SeqCst) {
            let (shared, station, busy, reached) = (shared.clone(), station.clone(), reads_busy.clone(), round.reached);
            thread::spawn(move || {
                crate::choices::tell_reads(&shared, &station, epoch, reached);
                busy.store(false, std::sync::atomic::Ordering::SeqCst);
            });
        }
        match got {
            Ok(_) => tell_taken(&shared, &radio, &station, &mut told_taken),
            // Not reached: asked again at once after one failure, then every few seconds. A timer standing in
            // for a fact: the phone is not told when its network or the computer comes back.
            Err(_) => thread::sleep(if round.fails <= 1 { crate::retry::FOLLOW_FIRST } else { crate::retry::FOLLOW_AGAIN }),
        }
    }
}

/// What one round of following came to, for what is done outside the lock.
struct Round {
    /// On screen in front of him now: the tower is told, and decides what that does ([`Radio::seen`]).
    seen: Vec<ChatMessage>,
    /// This computer has just been reached, or says it now reads with something else.
    reached: bool,
    /// What reads there has just stopped working, in words for him.
    reads_trouble: Option<String>,
    /// The team colours changed: their save, to write once the lock is let go.
    colours: Option<crate::kept::Save>,
    /// Where he read up to let go of agents no computer has: its save, to write once the lock is let go.
    read: Option<crate::kept::Save>,
    /// It answered that it will never talk to this phone as things are.
    refused: bool,
    /// It is a computer of his ([`Origin::his`]).
    his: bool,
    /// How many times in a row it has not answered.
    fails: u32,
    /// What it now says it is called, and its model, to be kept with its chat once the lock is let go.
    renamed: Option<String>,
    /// Agents its roster now says were taken over, with what was to go to each once they were.
    taken_over: Vec<(String, Vec<super::takeover::Then>)>,
    remodelled: Option<String>,
    /// The conversation between agents open on his screen, when this round brought a message of it: asked
    /// for again.
    thread: Option<String>,
}

/// What came back is taken into the computer, under the lock. Nothing when `epoch` is no longer its
/// connection.
fn take(shared: &Shared, radio: &Radio, station: &StationId, epoch: u64, got: &Result<crate::radio::Followed, crate::link::LinkError>) -> Option<Round> {
    // asked of the host and store before the state lock is taken, avoiding nested locks during feed loads
    let watching = shared.host.watching();
    let history = got.is_ok().then(|| radio.history());
    let mut state = shared.state.lock().unwrap();
    let open: HashSet<String> = state.computers.iter().flat_map(|s| s.open.iter().cloned()).collect();
    let computer = state.live(station, epoch)?;
    let mut round = Round { seen: Vec::new(), reached: false, reads_trouble: None, colours: None, read: None, refused: false, his: computer.his(), fails: 0, renamed: None, remodelled: None, taken_over: Vec::new(), thread: None };
    match got {
        Ok(followed) => {
            let feed = &followed.chat;
            computer.tried = true;
            computer.fails = 0;
            computer.failing_since = None;
            computer.answered_at = Some(std::time::Instant::now());
            computer.answered_wall = Some(std::time::SystemTime::now());
            computer.refused = None;
            // by the ids of what reads and the kind of trouble it had, as that computer says them: never its words
            round.reached = !computer.online || computer.reading != followed.reading || computer.reads_failed != followed.reads_failed;
            computer.online = true;
            if !feed.station.is_empty() && computer.name != feed.station {
                computer.name = feed.station.clone();
                round.renamed = Some(feed.station.clone());
            }
            if !feed.model.is_empty() && computer.model != feed.model {
                computer.model = feed.model.clone();
                round.remodelled = Some(feed.model.clone());
            }
            computer.reading = followed.reading.clone();
            // what reads there has stopped working: he is told once, when it stops, and each message comes as
            // it was written until it works again
            if followed.reads_failed.is_some() && computer.reads_failed != followed.reads_failed {
                round.reads_trouble = Some(feed.reads_failed.clone());
            }
            computer.reads_failed = followed.reads_failed;
            computer.peer_links = followed.peer_links.clone();
            computer.agents = feed.agents.clone();
            let taken_over = state.take_overs.roster(&feed.agents);
            round.taken_over = taken_over;
            let Some(computer) = state.live(station, epoch) else { return Some(round) };
            computer.open = feed.open.iter().cloned().collect();
            computer.quick = feed.quick.clone();
            // the radio keeps the chat itself, each line in its current form
            if let Some(messages) = history {
                computer.messages = messages;
            }
            computer.landing.retain(|(o, at)| at.elapsed() < super::LANDING && !computer.messages.iter().any(|m| m.id == o.id));
            computer.settle_rooms();
            // a team or agent he was looking at that has gone is let go
            state.keep_focus();
            if watching {
                round.seen = feed.messages.clone();
            }
            round.thread = state.thread.as_ref().map(|t| t.id.clone()).filter(|id| feed.messages.iter().any(|m| m.peer.as_ref().is_some_and(|p| p.thread == *id)));
            state.name_everyone();
            // what came in, for the activity history
            state.live_take();
            round.colours = colour_teams(&mut state, station);
            round.read = read_agents(&mut state);
        }
        // it answered, and will never talk to this phone as things are: he is told what to do, at once
        Err(e) if e.retry() == Retry::Never => {
            computer.tried = true;
            computer.online = false;
            computer.refused = Some(e.clone());
            round.refused = true;
        }
        // one request lost is not a computer out of reach: it is asked again at once, and only a second failure
        // says so
        Err(_) => {
            computer.fails += 1;
            round.fails = computer.fails;
            // A computer being restarted is back in a few seconds: it is only said to be out of reach when it
            // has been for a while (or has never once answered). A timer standing in for a fact: a computer
            // going away does not say whether it is coming back.
            let long = computer.failing_since.get_or_insert_with(std::time::Instant::now).elapsed() > Duration::from_secs(10);
            if computer.fails >= 2 && (long || computer.answered_at.is_none()) {
                computer.tried = true;
                computer.online = false;
            }
        }
    }
    // once the tower agrees a message is answered, stop tracking it here
    let now_open: HashSet<String> = state.computers.iter().flat_map(|s| s.open.iter().cloned()).collect();
    if now_open != open {
        state.answered.retain(|id| now_open.contains(id));
    }
    Some(round)
}

/// The teams this computer has are given their colours, beside every other computer's. Once every paired
/// computer has answered, a colour kept for a team none of them has is let go. Their save, when they changed.
fn colour_teams(state: &mut State, station: &StationId) -> Option<crate::kept::Save> {
    state.changed();
    let computer = state.computer(station)?;
    let rooms: Vec<String> = computer.agents.iter().map(|a| a.room.clone()).chain(computer.messages.iter().map(|m| m.room.clone())).collect();
    // a project's room keeps the colour its team had on this computer before teams were keyed, and that id keeps
    // the room's colour, for a notification that names it
    let was = |c: &Computer| c.agents.iter().filter(|a| a.team_key.is_some()).map(|a| (a.room.clone(), c.own_room(&a.team))).collect::<Vec<_>>();
    let aliases = was(computer);
    let kept = state.colours.alias(&aliases);
    let lost = state.colours.see(rooms).or(kept);
    let lost = chosen_colours(state).or(lost);
    if !state.computers.iter().all(|c| c.answered_at.is_some()) {
        return lost;
    }
    let all: std::collections::BTreeSet<String> = state.computers.iter().flat_map(|c| c.agents.iter().map(|a| a.room.clone()).chain(c.messages.iter().map(|m| m.room.clone())).chain(was(c).into_iter().map(|(_, own)| own))).filter(|r| !r.is_empty()).collect();
    // the later save holds both changes
    state.colours.keep_only(&all).or(lost)
}

/// The colour he chose for a team, as his computers keep it with the team, is drawn over the one this device
/// gave it: the first computer that says one, for a room on several. A team none says one for keeps this
/// device's. Its save, when any changed.
fn chosen_colours(state: &mut State) -> Option<crate::kept::Save> {
    let count = state.colours.count();
    if count == 0 {
        return None;
    }
    let mut chosen: Vec<(String, u8)> = Vec::new();
    for (room, colour) in state.computers.iter().flat_map(|c| c.agents.iter()).filter_map(|a| Some((a.room.clone(), a.team_colour?))) {
        if !room.is_empty() && !chosen.iter().any(|(r, _)| *r == room) {
            chosen.push((room, colour % count));
        }
    }
    let mut save = None;
    for (room, colour) in chosen {
        let was = state.was(&room);
        save = state.colours.choose(&room, &was, colour).or(save);
    }
    save
}

/// Once every paired computer has answered, where he read up to is let go for each agent none of them has, on
/// its roster or in its chat. Its save, when it changed.
pub(super) fn read_agents(state: &mut State) -> Option<crate::kept::Save> {
    if !state.computers.iter().all(|c| c.answered_at.is_some()) {
        return None;
    }
    let agents: HashSet<String> = state.computers.iter().flat_map(|c| c.agents.iter().map(|a| a.id.clone()).chain(c.messages.iter().filter_map(|m| m.agent.clone()))).collect();
    state.read.keep_only(&agents)
}

/// Two computers number their agents without knowing of each other. Each is told the names the others use,
/// whenever those change, and keeps off them when it gives a number: the names on the computers before it in his
/// list, with their teams and which project each is (a team of the same project as one of its own is the same
/// team, and may have the same name); the names on the computers after it; and when each numbered agent there
/// was given its number, so that of two given the same one before either knew, the one that had it first keeps
/// it ([`airband_core::radio::Taken`]). An agent he put away is left out: its number is free for a new one.
/// `told` is what it was told last.
fn tell_taken(shared: &Shared, radio: &Radio, station: &StationId, told: &mut Option<airband_core::radio::Taken>) {
    let taken = {
        let state = shared.state.lock().unwrap();
        let mut taken = airband_core::radio::Taken::default();
        let (before, after): (Vec<&Computer>, Vec<&Computer>) = {
            let at = state.computers.iter().position(|s| s.id() == *station).unwrap_or(state.computers.len());
            (state.computers[..at].iter().collect(), state.computers.iter().skip(at + 1).collect())
        };
        let kept = |a: &&ChatAgent| !(a.archived && a.parts().numbered());
        before.iter().flat_map(|s| s.agents.iter().filter(kept).map(|a| a.parts())).for_each(|c| if !taken.callsigns.contains(&c) { taken.callsigns.push(c) });
        before.iter().flat_map(|s| s.agents.iter().filter(kept)).filter_map(|a| Some(airband_core::radio::KeyedTeam { name: a.group.clone(), key: a.team_key.clone()? })).for_each(|t| if !taken.teams.contains(&t) { taken.teams.push(t) });
        after.iter().flat_map(|s| s.agents.iter().filter(kept).map(|a| a.parts())).for_each(|c| if !taken.later.contains(&c) { taken.later.push(c) });
        taken.since = before.iter().chain(after.iter()).flat_map(|s| s.agents.iter().filter(kept)).filter(|a| a.parts().numbered()).filter_map(|a| Some(airband_core::radio::NumberedSince { callsign: a.parts(), agent: a.id.as_str().into(), at: a.numbered_at? })).collect();
        taken
    };
    if told.as_ref() != Some(&taken) && radio.taken(&taken) {
        *told = Some(taken);
    }
}
