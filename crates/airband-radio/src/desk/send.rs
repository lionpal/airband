//! His words on their way out: which computer they go to, and everything a host can do with a message of his.
use super::*;

#[uniffi::export]
impl Desk {
    /// He said who his unplaced words are for: they go to that agent, on whichever computer has it.
    pub fn choose(&self, agent: String) {
        let asking = {
            let mut state = self.shared.state.lock().unwrap();
            if state.with_agent(&agent).is_some() { state.asking.take() } else { None }
        };
        if let Some(asking) = asking {
            place(&self.shared, &asking.at, asking.message, agent);
        }
        self.shared.host.changed();
    }
    /// He said his unplaced words go to every agent his computer read them as for ([`DeskAsk::all`]): they go
    /// to all of those it still has, together. Nothing goes when it offered no such choice.
    pub fn choose_all(&self) {
        let asking = {
            let mut state = self.shared.state.lock().unwrap();
            if state.asking.as_ref().is_some_and(|a| a.all) { state.asking.take() } else { None }
        };
        if let Some(asking) = asking {
            place_all(&self.shared, &asking.at, asking.message, asking.guesses);
        }
        self.shared.host.changed();
    }
    /// He tapped "Pick agent" on words that did not go because nobody could tell who they were for, or the
    /// agent they were for is gone ([`DeskOutgoing::pick`]): he is asked who, as when they first did not go, and
    /// [`Desk::choose`] sends them there.
    pub fn pick_for(&self, id: String) {
        {
            let mut state = self.shared.state.lock().unwrap();
            let found = state.computers.iter().find_map(|s| {
                let o = s.radio.unsent().into_iter().find(|o| o.id == id)?;
                let (guesses, all) = match &o.undelivered {
                    Some(crate::NotDelivered::WhoFor { guesses, all, .. }) => (guesses.clone(), *all),
                    Some(crate::NotDelivered::Elsewhere { .. }) => (Vec::new(), false),
                    _ => return None,
                };
                Some(Asking { message: o, guesses, all, at: s.id() })
            });
            if found.is_some() {
                state.asking = found;
            }
        }
        self.shared.host.changed();
    }
    /// He put off saying who his unplaced words are for: the question goes, and the words stay in the chat as
    /// not delivered, to try again, copy or delete.
    pub fn drop_ask(&self) {
        self.shared.state.lock().unwrap().asking = None;
        self.shared.host.changed();
    }
    /// He tapped a button under a question: the answer goes as what the button stood for, never as words to
    /// be read. Nothing is sent for an option the message does not have, or when this question was already
    /// answered here. Err when no computer has the message now.
    pub fn tap(&self, message_id: String, tapped: Tapped) -> Result<(), RadioError> {
        let radio = self.owner(&message_id)?;
        let text = {
            let mut state = self.shared.state.lock().unwrap();
            if state.answered.contains(&message_id) {
                state.answered_picked(&message_id);
                return Ok(());
            }
            let text = match &tapped {
                Tapped::Option { index } => state.message(&message_id).and_then(|(_, m)| m.options.get(*index as usize).cloned()),
                // Always allow goes only on a request that offers it
                Tapped::AlwaysAllow => state.message(&message_id).filter(|(_, m)| m.always.is_some()).map(|_| tapped.words()),
                Tapped::Allow | Tapped::Deny | Tapped::YourCall => Some(tapped.words()),
            };
            if text.is_some() {
                state.answered_picked(&message_id);
                state.answered.insert(message_id.clone());
            }
            text
        };
        if let Some(text) = text {
            // on its way first: from then on the question shows as answered, with his answer under it, in one
            // change of the screen ([`Desk::view`])
            radio.queue_as(Outgoing { re: Some(message_id), ..Outgoing::of(text) }.with_act(Some(&tapped.act())), Carry::Nothing);
        }
        self.shared.host.changed();
        Ok(())
    }
    /// He marked several of the answers a question that takes several offered ([`ChatMessage::multiple`]) and
    /// sent them: they go together, by their places, with their words as what the chat shows. Nothing is sent
    /// when none is marked, one is not an answer the message offered, or this question was already answered
    /// here. Err when no computer has the message now.
    pub fn pick_several(&self, message_id: String, picks: Vec<u32>) -> Result<(), RadioError> {
        let radio = self.owner(&message_id)?;
        let text = {
            let mut state = self.shared.state.lock().unwrap();
            if state.answered.contains(&message_id) {
                state.answered_picked(&message_id);
                return Ok(());
            }
            let text = state.message(&message_id).and_then(|(_, m)| several_words(&m.options, &picks));
            if text.is_some() {
                state.answered_picked(&message_id);
                state.answered.insert(message_id.clone());
            }
            text
        };
        if let Some((text, picks)) = text {
            radio.queue_as(Outgoing { re: Some(message_id), picks, ..Outgoing::of(text) }, Carry::Nothing);
        }
        self.shared.host.changed();
        Ok(())
    }
    /// Words of his own sent as the answer to that message. Err when no computer has the message now.
    pub fn answer(&self, message_id: String, text: String) -> Result<(), RadioError> {
        let radio = self.owner(&message_id)?;
        {
            let mut state = self.shared.state.lock().unwrap();
            state.answered.insert(message_id.clone());
            state.answered_picked(&message_id);
            // the files that have arrived on that computer leave with his answer: they leave the tray too
            if let Some(there) = state.owner(&message_id).map(|s| s.id()) {
                state.files_went(&there, &[]);
            }
        }
        radio.queue(text, Some(message_id), None, None);
        self.shared.host.changed();
        Ok(())
    }
    /// An answer given from a notification: send it now, as the answer to that message, and wait until the
    /// computer has it. `tapped` is the button, when it was one: `text` is then the button's words for an
    /// option, and is not used for Allow and Deny. `station` is the computer the notification came from
    /// ([`OpenedNotice::station`]): the answer goes there and nowhere else.
    /// Blocks for some seconds at most. What became of it says whether it went, is kept to go later, will never
    /// go, or had no computer to go to, with the words he is told.
    pub fn answer_now(&self, station: String, message_id: String, text: String, tapped: Option<Tapped>) -> AnswerOutcome {
        let radio = self.shared.state.lock().unwrap().computer(&StationId::new(station.as_str())).map(|s| s.radio.clone());
        let Some(radio) = radio else { return AnswerOutcome::NotPaired { why: UNPAIRED.into() } };
        let words = match &tapped { Some(t @ (Tapped::Allow | Tapped::Deny | Tapped::YourCall)) => t.words(), _ => text };
        let outcome = radio.answer_now(words, message_id.clone(), tapped.map(|t| t.act()));
        // the question stops waiting on him only when his answer is given, now or later, or it had ended
        if outcome.settled() {
            self.shared.state.lock().unwrap().answered.insert(message_id);
        }
        self.shared.host.changed();
        outcome
    }
    /// His pick, from the notification that asked, of the agent his held words are for (`held`, as
    /// [`NoticeWhoFor::held`]): sent now to the computer the notification came from, and nowhere else. Blocks for
    /// some seconds at most. What became of it, with the words he is told.
    pub fn answer_who_for_now(&self, station: String, held: String, agent: String) -> AnswerOutcome {
        let radio = self.shared.state.lock().unwrap().computer(&StationId::new(station.as_str())).map(|s| s.radio.clone());
        let Some(radio) = radio else { return AnswerOutcome::NotPaired { why: UNPAIRED.into() } };
        let outcome = radio.answer_who_for_now(held, agent);
        self.shared.host.changed();
        outcome
    }
    /// Send what he typed. Who it is for, in this order: tags at its start (`@shop2`, `@shop`, `@all`); the
    /// message `re` if he picked one; the `agent` he is looking at; otherwise the tower works it out from his
    /// words, among the agents of the `room` he is in or among all of them. It goes to the computer that has
    /// whoever that is. Returns his words when nothing could take them yet (he has several computers and has
    /// not chosen the main one, or none is paired), to put back where he types: nothing he typed is let go.
    ///
    /// A message that names a command of the agent's that runs only at its computer is not sent: there it would
    /// be read as words. It is put back, and the list above the box says why and offers to take the agent over.
    pub fn send(&self, text: String, re: Option<String>, room: Option<String>, agent: Option<String>) -> Option<String> {
        // where the card above the box says, when the app names nobody (he went back to everyone's)
        let agent = agent.or_else(|| self.shared.state.lock().unwrap().named_agent());
        let to = {
            let state = self.shared.state.lock().unwrap();
            match &re {
                Some(m) => state.message(m).and_then(|(_, m)| state.picked_target(m)).or(agent.clone()),
                None => state.picked_agent().or(agent.clone()),
            }
        };
        if super::slash::held_back(&self.shared, &text, to.as_deref()) {
            return Some(text);
        }
        // the message he picked stays picked: these words answer it, or go to its agent when it is answered
        let (re, agent, used, began) = {
            let mut state = self.shared.state.lock().unwrap();
            let used = state.pick_used;
            let (re, agent) = match re {
                Some(re) => (Some(re), agent),
                None => {
                    let aim = state.aim_picked();
                    (aim.re, aim.agent.or(agent))
                }
            };
            let began = state.take_began();
            state.let_go_of_named();
            (re, agent, used, began)
        };
        let back = deliver_his(&self.shared, text, re, room, agent, None, began.as_ref().and_then(|b| b.last_to_him.clone()));
        // put back in the box: still begun when it was, and the message he picked still to be answered
        if back.is_some() {
            let mut state = self.shared.state.lock().unwrap();
            state.began = state.began.take().or(began);
            state.pick_used = used;
        }
        back
    }
    /// Send the words of one of his messages again, to another agent: the whole of them, fetched from the
    /// computer that has the message if the chat holds only their opening. Nothing goes when the whole of them
    /// cannot be fetched: an opening is never sent as the whole. Blocks while it fetches: call it off the main
    /// thread.
    pub fn resend(&self, message_id: String, agent_id: String) -> Result<(), RadioError> {
        let (found, radio) = {
            let state = self.shared.state.lock().unwrap();
            (state.message(&message_id).map(|(_, m)| (m.text.clone(), m.long)), state.radio_with_agent(&agent_id))
        };
        let (text, long) = found.ok_or_else(|| RadioError::gone("message"))?;
        let radio = radio.ok_or_else(|| RadioError::gone("agent"))?;
        let text = if long { self.full(message_id)? } else { text };
        // to the agent he picked, whatever tags the words start with: he chose who, so nothing in them is read
        radio.queue_as(Outgoing { to: vec![agent_id], ..Outgoing::of(text) }, Carry::Nothing);
        self.shared.host.changed();
        Ok(())
    }
    /// Send a quick message: the feed shows `label`, the agent gets `text`. Who it is for is worked out as for
    /// anything he types.
    pub fn quick(&self, label: String, text: String, re: Option<String>, room: Option<String>, agent: Option<String>) {
        let (re, agent) = match re {
            Some(re) => (Some(re), agent),
            None => {
                let aim = self.shared.state.lock().unwrap().aim_picked();
                (aim.re, aim.agent.or(agent))
            }
        };
        // a button he can tap again: nothing of his to put back
        let _back = self.deliver(text, Some(label), re, room, agent);
    }
    /// Set going again the agent he is looking at, or every agent that has stopped without finishing in one team
    /// or everywhere. The poke goes at once, and the view says how it goes ([`DeskView::poking`]): on its way,
    /// then done when each computer has it, or why for the computers that did not get it. A second tap while one
    /// is on its way does nothing.
    pub fn poke(&self, room: Option<String>) {
        enum SendPoke {
            One { radio: Arc<Radio>, agent: String, id: String, label: String },
            Many(Vec<(Arc<Radio>, Option<String>, String, String)>),
        }
        // In one agent's chat, poke that agent directly; otherwise poke every stopped top-level agent in the room
        // or everywhere.
        let plan = {
            let mut state = self.shared.state.lock().unwrap();
            if state.poke.as_ref().is_some_and(|p| super::poke::going(&state, p)) {
                return;
            }
            if let Some(agent_id) = state.focus.agent.clone() {
                let Some((radio, callsign)) = state.computers.iter().find_map(|s| {
                    s.agents
                        .iter()
                        .find(|a| a.id == agent_id && !a.archived && a.reaches && a.state != AgentState::Working)
                        .map(|a| (s.radio.clone(), a.callsign.clone()))
                }) else {
                    return;
                };
                let id = random_hex(12);
                let label = super::poke::line(&[callsign]);
                state.poke = Some(super::poke::Poke { ids: vec![id.clone()] });
                SendPoke::One { radio, agent: agent_id, id, label }
            } else {
                let pokable = |a: &ChatAgent| !a.archived && !a.hidden && a.reports_to.is_none() && a.state == AgentState::Stalled && room.as_ref().is_none_or(|r| a.room == *r);
                let stalled: Vec<&ChatAgent> = state.everyone().into_iter().filter(|a| pokable(a)).collect();
                if stalled.is_empty() {
                    return;
                }
                let label = super::poke::line(&stalled.iter().map(|a| a.callsign.clone()).collect::<Vec<_>>());
                let radios: Vec<(Arc<Radio>, Option<String>)> = state.computers.iter().filter_map(|s| s.agents.iter().find(|a| pokable(a)).map(|a| (s.radio.clone(), room.as_ref().map(|_| a.team.clone())))).collect();
                // one id on every computer, as words sent to several are: one line in his chat, not one per computer
                let id = random_hex(12);
                let ids: Vec<String> = radios.iter().map(|_| id.clone()).collect();
                state.poke = Some(super::poke::Poke { ids: ids.clone() });
                SendPoke::Many(radios.into_iter().zip(ids).map(|((r, team), id)| (r, team, id, label.clone())).collect())
            }
        };
        match plan {
            SendPoke::One { radio, agent, id, label } => {
                radio.queue_as(Outgoing { id, to: vec![agent], label: Some(label), ..Outgoing::of(airband_core::routing::KEEP_GOING.into()) }, Carry::Nothing);
            }
            SendPoke::Many(radios) => {
                for (radio, team, id, label) in radios {
                    // the agents are told to keep going; the chat shows whom he poked
                    radio.queue_as(Outgoing { id, scope: team, label: Some(label), ..Outgoing::of(airband_core::routing::KEEP_GOING.into()) }.with_act(Some(&Act::Control { control: airband_core::routing::Control::Poke })), Carry::Nothing);
                }
            }
        }
        self.shared.host.changed();
    }
    /// Try again a message that was not delivered ([`Outgoing::undelivered`]). It goes after anything else still
    /// waiting, to the agents it did not reach. Words sent to several computers at once are one line: each copy
    /// not delivered is tried again, under one id.
    ///
    /// Words still on the phone because a file they went with did not get there: that file is sent again, and
    /// the words go once it has.
    pub fn send_again(&self, id: String) {
        if self.files_again(&id) {
            return;
        }
        let fresh = random_hex(12);
        for radio in self.senders_of(&id) {
            radio.send_again(&id, &fresh, None);
        }
        self.shared.host.changed();
    }
    /// Let go of a message that was not delivered (every copy not delivered, for words sent to several
    /// computers), or one stuck on its way: one whose tries have gone on a while ([`DeskOutgoing::trying`] is
    /// set), so a host can offer Delete beside how the tries go. Returns its words, for putting back where he
    /// types.
    ///
    /// Words still on the phone waiting for their files go with those files.
    pub fn discard_unsent(&self, id: String) -> Option<String> {
        if let Some(words) = self.files_discarded(&id) {
            self.shared.senses.takes.discard(&id);
            return Some(words.label.unwrap_or(words.text));
        }
        let gone = self.senders_of(&id).into_iter().filter_map(|radio| radio.discard(&id)).last().map(|o| o.label.unwrap_or(o.text));
        // what he said aloud goes with its recording
        if gone.is_some() {
            self.shared.senses.takes.discard(&id);
        }
        gone
    }

    /// Take back something he said that is still waiting its turn. Blocks: call it off the main thread.
    /// Words sent to several computers at once are taken back from each. Any attachments that went with it are
    /// restored to the tray as ready on their computer, so he can resend without uploading them again.
    pub fn unsend(&self, message_id: String) -> Result<(), RadioError> {
        let radios: Vec<Arc<Radio>> = self.shared.state.lock().unwrap().computers.iter().filter(|s| s.messages.iter().any(|m| m.id == message_id)).map(|s| s.radio.clone()).collect();
        if radios.is_empty() {
            return Err(RadioError::gone("message"));
        }
        // each is asked, whatever the others answer
        let answers: Vec<Result<(), RadioError>> = radios.iter().map(|radio| radio.unsend(message_id.clone())).collect();
        let outcome: Result<(), RadioError> = answers.into_iter().collect();
        if outcome.is_ok() {
            {
                let mut state = self.shared.state.lock().unwrap();
                restore_from_unsend(&mut state, &message_id);
            }
            self.shared.host.changed();
        }
        outcome
    }
}

impl Desk {
    pub(super) fn deliver(&self, text: String, label: Option<String>, re: Option<String>, room: Option<String>, agent: Option<String>) -> Option<String> {
        deliver(&self.shared, text, label, re, room, agent, None, None, None)
    }
}

/// Send something of his: typed, tapped or said. Who it is for, and so which computer it goes to, is worked out
/// from what he can see; the tower it goes to is told about the agents the other computers have, so it can say
/// the words are for one of those.
///
/// `said`: words he said aloud, by the take they were heard from. They go under its id, and the take is told
/// whether they went into an outbox, or could not go anywhere and wait for him in the chat.
///
/// Returns typed words that could go nowhere yet, to be put back where he typed them: words he said wait in
/// the chat with their recording instead, and anything that went is kept by an outbox until it is delivered.
#[must_use]
/// `id`: the id it goes under, when it was given one already (words that waited for his files).
///
/// `began`: the agent's message to him that was the newest when he began these words. It goes with them only when
/// his computer works out who they are for: nothing tagged, no message he answers, no agent he is looking at.
#[allow(clippy::too_many_arguments)]
pub(super) fn deliver(shared: &Arc<Shared>, text: String, label: Option<String>, re: Option<String>, room: Option<String>, agent: Option<String>, said: Option<String>, id: Option<String>, began: Option<crate::LastToHim>) -> Option<String> {
    route(shared, text, None, label, re, room, agent, said, id, began, &std::cell::Cell::new(true))
}
/// His own next words, typed or just said: [`deliver`], with what he pasted after them ([`paste::joined`]). What
/// he pasted is let go once they went; when they could go nowhere yet it stays by the box. Words tried again
/// later, a quick message, and words that waited for his files go as they are.
#[must_use]
pub(super) fn deliver_his(shared: &Arc<Shared>, text: String, re: Option<String>, room: Option<String>, agent: Option<String>, said: Option<String>, began: Option<crate::LastToHim>) -> Option<String> {
    let pasted = shared.state.lock().unwrap().paste.text().map(str::to_string);
    let went = std::cell::Cell::new(true);
    let back = route(shared, text, pasted.as_deref(), None, re, room, agent, said, None, began, &went);
    if pasted.is_some() && went.get() {
        let save = shared.state.lock().unwrap().paste.clear();
        if let Some(lost) = save.and_then(|s| s.write(shared.chooser.kind())) {
            shared.host.note(lost, NoteLevel::Error);
        }
        shared.host.changed();
    }
    back
}
/// [`deliver`], with what he pasted: `went` is cleared when nothing went.
#[allow(clippy::too_many_arguments)]
fn route(shared: &Arc<Shared>, text: String, pasted: Option<&str>, label: Option<String>, re: Option<String>, room: Option<String>, agent: Option<String>, said: Option<String>, id: Option<String>, began: Option<crate::LastToHim>, went: &std::cell::Cell<bool>) -> Option<String> {
    let takes = &shared.senses.takes;
    let typed = text.clone();
    let unsent = || {
        went.set(false);
        match &said {
            Some(take) => {
                takes.unsent(take);
                shared.host.changed();
                None
            }
            None => Some(typed.clone()).filter(|t| !t.trim().is_empty()),
        }
    };
    // where he was looking: where it is shown until it is delivered
    let sent_from = crate::SentFrom { room: room.clone(), agent: agent.clone() };
    // one id from now on: the line he sees is the line his computer's chat will have
    let id = said.clone().or(id).unwrap_or_else(|| random_hex(12));
    let line = |text: String| Outgoing { id: id.clone(), sent_from: sent_from.clone(), spoken: said.is_some(), ..Outgoing::of(text) };
    // who it is for is read from his words alone; what goes is his words with what he pasted
    let text = text.trim().to_string();
    let body = paste::joined(&text, pasted);
    let leaving = {
        let mut state = shared.state.lock().unwrap();
        // An attachment can leave the tray before it reaches the computer. It belongs
        // to this message from now on, and settled() waits for it before transmission.
        if state.computers.is_empty() || (body.is_empty() && !state.uploads.iter().any(|u| u.message.is_none() && u.shown.state != UploadState::Failed)) {
            drop(state);
            return unsent();
        }
        // something new said: the question of who the last words were for is put off. Those words stay in the
        // chat as not delivered (their outbox keeps them)
        state.asking = None;
        // tags are the one thing he types that addresses: `@shop2`, `@all`, read as the tower reads them; words
        // that only start with an @ ("@home is broken") address nobody
        let tagging = tagged_on(&state, &text);
        let tagged = !tagging.is_empty();
        // the room as it is now: words said in it before its team was keyed (a take, a notification) name it
        // as it was then
        let room = room.map(|r| state.room_now(&r).unwrap_or(r));
        let re = re.filter(|_| !tagged);
        // A message he picked (including a peer message or a managed worker's message): resolve the recipient with
        // `picked_target` so it matches the composer pill. Keep `re` when the target lives on the same computer as
        // the picked message so the tower can attach that message as context; drop `re` when crossing computers.
        let picked_msg = re.as_ref().and_then(|id| state.merged().iter().find(|m| m.id == *id).cloned());
        let picked = picked_msg.as_ref().and_then(|m| state.picked_target(m)).filter(|a| !a.is_empty() && state.with_agent(a).is_some());
        let (re, agent) = match (&picked_msg, &picked) {
            (Some(m), Some(target)) if m.peer.is_some() || m.agent.as_deref() != Some(target.as_str()) => {
                // Keep `re` when addressing someone other than the message's writer on the same computer so the
                // tower attaches the peer/worker line as context; the writer itself needs no re-quote.
                let writer = m.peer.as_ref().and_then(|p| p.writer.as_deref().or(m.writer.agent.as_deref())).or(m.agent.as_deref());
                let keep_re = writer != Some(target.as_str())
                    && state.with_agent(target).is_some_and(|c| c.messages.iter().any(|x| x.id == m.id));
                (keep_re.then(|| m.id.clone()), Some(target.clone()))
            }
            _ => (re, agent),
        };
        // a tag that names agents on several computers (`@all`, a team on two of them) goes to each of them
        if tagging.len() > 1 {
            drop(state);
            if let Some(take) = &said {
                takes.sent(take);
            }
            to_each(shared, &tagging, line(body), label);
            return None;
        }
        // looking at one agent, with nobody tagged and no message picked: it is for that agent
        let aimed = matches!((&agent, tagged, &re), (Some(_), false, None));
        // with several computers and no main one chosen the app asks him first, and nothing is sent until then
        let wanted = match &picked {
            Some(a) => state.with_agent(a).map(Computer::id),
            None => pick_station(&state, &text, re.as_deref(), room.as_deref(), agent.as_deref()),
        };
        let Some(wanted) = wanted else {
            drop(state);
            return unsent();
        };
        // Files he attached are already on one computer. Words with no address go there with them. Words he
        // addressed (a tag, a message he picked, the agent he is looking at) go where they are addressed, and
        // if that is another computer the files are sent there first: the words wait for them.
        // Words said in a room are for its agents: they go to a computer that has some, and when the files are
        // on one that has none, the files are sent there first, as for words addressed.
        let in_room = |at: &StationId| room.as_ref().is_none_or(|r| state.computer(at).is_some_and(|c| c.agents.iter().any(|a| a.room == *r)));
        let pick = match files_at(&state) {
            Some(at) if at != wanted && (tagged || aimed || re.is_some() || !in_room(&at)) => wanted,
            Some(at) => at,
            None => wanted,
        };
        let Some(computer) = state.computer(&pick) else {
            drop(state);
            return unsent();
        };
        // the agent he is looking at, by id: the tower reads nothing to find who it is for
        // It goes to him even when this computer's list does not have him as it goes (it is still being had again
        // after the app was away): who it is for is where he was when he said it, and his computer says if that
        // agent cannot have it, never guesses another.
        let to: Vec<String> = match (&picked, &agent, aimed) {
            (Some(id), _, _) | (None, Some(id), true) => vec![id.clone()],
            _ => Vec::new(),
        };
        // the room's team on that computer, by its id: its tower then chooses only among that team's agents (and
        // a message he answers, when its agent has gone, is read against them too). A tag leaves the room.
        let scope = room.as_ref().filter(|_| !aimed && !tagged).and_then(|r| computer.agents.iter().find(|a| a.room == *r)).map(|a| a.team.clone());
        // when the tower has to work out who it is for, it is told who else is on his screen
        let others = if tagged || aimed || re.is_some() || state.computers.len() < 2 { Vec::new() } else { others(&state, &pick, room.as_deref()) };
        // and whose message to him was the newest when he began: nothing when it is addressed already, or when that
        // agent is not in the room he said them in
        let began_after = began.filter(|_| !tagged && re.is_none() && agent.is_none()).filter(|b| room.as_ref().is_none_or(|r| state.everyone().iter().any(|a| a.id == b.agent && a.room == *r)));
        // and the last lines in front of him, with who said each, on every computer: on the same terms
        let recent = if tagged || re.is_some() || agent.is_some() { Vec::new() } else { state.recent(room.as_deref()) };
        // Everything in the tray is this message's from now on, and the tray is empty: what is still being made
        // ready or on its way goes on for this message alone, and the words wait for it. They go once each of
        // their files has got there, and after any words he sent before them to the same computer.
        bind(shared, &mut state, &id, &pick);
        let going = looks(&state, state.uploads.iter().filter(|u| u.with(&id)));
        keep_looks(&mut state, &id, going);
        state.finalizing.retain(|f| f.take != id);
        state.after_files.push(AfterFiles { id: id.clone(), station: pick, out: Outgoing { re, scope, label, others, to, began_after, recent, ..line(body) }, said: said.clone() });
        settled(&mut state)
    };
    go(shared, leaving);
    shared.host.changed();
    None
}
/// Words of his that reached the computer `from` and no agent, now for `agent`: they go to the computer that
/// has it, addressed to it. The files they took go too when that is the computer they are on; otherwise they
/// stay there, for the next thing he sends to it, and he is told. The words wait as not delivered in the
/// outbox of `from` until then: they leave it once they are on their way to the agent, and stay when no
/// computer has it now.
pub(super) fn place(shared: &Arc<Shared>, from: &StationId, message: Outgoing, agent: String) {
    let found = {
        let state = shared.state.lock().unwrap();
        let from = state.computer(from);
        state.with_agent(&agent).map(|to| (to.radio.clone(), from.map(|f| (f.id() == to.id(), f.radio.clone(), state.computer_name(&f.id())))))
    };
    let Some((radio, origin)) = found else { return };
    let kept = origin.as_ref().map(|(_, r, _)| r.clone());
    let (kept_id, sent_from) = (message.id.clone(), message.sent_from.clone());
    let answered_question = match &message.undelivered {
        Some(crate::NotDelivered::WhoFor { question: Some(q), .. }) => Some(q.clone()),
        _ => None,
    };
    // the files go with the words when they are on that computer; the words still answer what they answered
    let mut attachments = Vec::new();
    if !message.attachments.is_empty() {
        match origin {
            Some((true, _, _)) => attachments = message.attachments,
            Some((false, origin, origin_name)) => {
                message.attachments.into_iter().for_each(|f| origin.arm(f));
                shared.host.note(format!("The files you attached are on {origin_name}. They go with the next thing you send there."), NoteLevel::Info);
            }
            None => shared.host.note("Your words went without the files: their computer is no longer paired.".into(), NoteLevel::Warning),
        }
    }
    radio.queue_as(Outgoing { label: message.label, to: vec![agent], answers: message.answers, attachments, sent_from, ..Outgoing::of(message.text) }, Carry::Nothing);
    // on its way now under an id of its own: the copy kept as not delivered has done its job
    if let Some(kept) = kept {
        if let Some(q) = &answered_question {
            kept.session.clear_question_if(q);
        }
        let _words = kept.discard(&kept_id);
    }
}
/// Words of his that reached the computer `from` and no agent, now for every one of `agents` that computer has:
/// they go there together, addressed to them, with their files. The copy kept as not delivered is let go once
/// they are on their way; when that computer has none of them now, it stays.
fn place_all(shared: &Arc<Shared>, from: &StationId, message: Outgoing, agents: Vec<String>) {
    let found = {
        let state = shared.state.lock().unwrap();
        state.computer(from).map(|c| (c.radio.clone(), agents.into_iter().filter(|a| c.agents.iter().any(|have| have.id == *a)).collect::<Vec<String>>()))
    };
    let Some((radio, to)) = found.filter(|(_, to)| !to.is_empty()) else { return };
    let (kept_id, sent_from) = (message.id.clone(), message.sent_from.clone());
    if let Some(crate::NotDelivered::WhoFor { question: Some(q), .. }) = &message.undelivered {
        radio.session.clear_question_if(q);
    }
    radio.queue_as(Outgoing { label: message.label, to, answers: message.answers, attachments: message.attachments, sent_from, ..Outgoing::of(message.text) }, Carry::Nothing);
    let _words = radio.discard(&kept_id);
}
/// How much of each other agent's last message the tower is given, in characters, to tell who his words are for.
const OTHER_SAID_MOST: usize = 240;

/// The agents on his screen that computers other than `pick` have, each with the last thing it said: for the
/// tower his words are going to. In one room, only that room's.
fn others(state: &State, pick: &StationId, room: Option<&str>) -> Vec<airband_core::radio::Other> {
    let now = now_ms();
    let mut seen = HashSet::new();
    state.computer(pick).iter().flat_map(|s| s.agents.iter()).for_each(|a| {
        seen.insert(a.id.clone());
    });
    state
        .computers
        .iter()
        .filter(|s| s.id() != *pick)
        .flat_map(|s| s.agents.iter().map(move |a| (s, a)))
        // never one put away, hidden, or working for another agent: his words do not reach those by a guess
        .filter(|(_, a)| room.is_none_or(|r| a.room == r) && !a.archived && !a.hidden && a.reports_to.is_none() && seen.insert(a.id.clone()))
        .map(|(s, a)| {
            let last = s.messages.iter().rev().find(|m| m.agent.as_deref() == Some(a.id.as_str()) && !m.fyi);
            airband_core::radio::Other { id: a.id.as_str().into(), callsign: a.callsign.clone(), badge: a.badge.clone(), group: a.group.clone(), team: airband_core::ids::TeamId::new(a.team.clone()), said: last.map(|m| m.text.chars().take(OTHER_SAID_MOST).collect()).unwrap_or_default(), ago: last.map(|m| now.saturating_sub(m.at) / 1000).unwrap_or(0) }
        })
        .collect()
}
/// Every computer that has someone his words tag, read the way the tower reads tags, in his list's order.
/// Nothing when they tag nobody.
fn tagged_on(state: &State, text: &str) -> Vec<StationId> {
    state.computers.iter().filter(|s| {
        let live: Vec<Callsign> = s.agents.iter().map(|a| a.parts()).collect();
        !parse_utterance(text, &live).to.is_empty()
    }).map(Computer::id).collect()
}
/// Words whose tags name agents on each of these computers: each of them is sent them, and its tower reads
/// the tags for its own agents. Files he attached go with the copy to the computer they are on; when that is
/// none of these, they stay there for the next thing he sends to it, and he is told.
fn to_each(shared: &Arc<Shared>, computers: &[StationId], line: Outgoing, label: Option<String>) {
    let (radios, stranded) = {
        let mut state = shared.state.lock().unwrap();
        let files = files_at(&state);
        if let Some(at) = files.as_ref().filter(|at| computers.contains(at)) {
            state.files_went(&at.clone(), &[]);
        }
        let stranded = files.filter(|at| !computers.contains(at)).map(|at| state.computer_name(&at));
        let radios: Vec<Arc<Radio>> = computers.iter().filter_map(|id| state.computer(id).map(|s| s.radio.clone())).collect();
        (radios, stranded)
    };
    // One line of his, under one id, sent to each: the chat shows it once whichever computers have it. Each
    // copy takes its own: the files that reached that computer, the question it last asked him back.
    let line = Outgoing { label, ..line };
    for radio in radios {
        radio.queue_as(line.clone(), Carry::Answer);
    }
    if let Some(name) = stranded {
        shared.host.note(format!("The files you attached are on {name}. They go with the next thing you send there."), NoteLevel::Info);
    }
    shared.host.changed();
}
/// Which computer a message of his goes to, by its id.
pub(super) fn pick_station(state: &State, text: &str, re: Option<&str>, room: Option<&str>, agent: Option<&str>) -> Option<StationId> {
    // the computer that has the message he is answering
    if let Some(s) = re.and_then(|id| state.owner(id)) {
        return Some(s.id());
    }
    // the computer that has whoever he tagged, read the way the tower will, when that is one computer. Tags
    // on several are sent to each (`to_each`): none of them is picked here
    match tagged_on(state, text).as_slice() {
        [] => {}
        [only] => return Some(only.clone()),
        _ => return None,
    }
    if let Some(s) = agent.and_then(|id| state.with_agent(id)) {
        return Some(s.id());
    }
    // spoken leading address ("to interactive quick start guide...") across every paired computer: when it
    // uniquely matches an active agent on one computer, send straight there without bouncing through another
    let spoken_computers: Vec<StationId> = state
        .computers
        .iter()
        .filter(|s| {
            let live: Vec<Callsign> = s.agents.iter().filter(|a| !a.archived && !a.hidden && a.reports_to.is_none()).map(|a| a.parts()).collect();
            airband_core::routing::spoken_address(text, &live).is_some_and(|m| m.to.len() == 1)
        })
        .map(Computer::id)
        .collect();
    if let [only] = spoken_computers.as_slice() {
        return Some(only.clone());
    }
    // the room he is looking at: a computer that has agents in it, for its tower to choose among them. With the
    // room on several, his main computer when it is one of them, else the first of them in his list; with none
    // chosen he is asked first, as below
    if let Some(r) = room {
        let with: Vec<StationId> = state.computers.iter().filter(|s| s.agents.iter().any(|a| a.room == r)).map(Computer::id).collect();
        match with.as_slice() {
            [] => {}
            [only] => return Some(only.clone()),
            several => {
                let main = state.main()?.id();
                return Some(if several.contains(&main) { main } else { several[0].clone() });
            }
        }
    }
    // Nothing says: his main computer, which works out who it is for and passes it on. With several computers
    // and none chosen there is no answer, and he is asked to choose (`DeskView::choose_main`).
    state.main().map(Computer::id)
}

impl Desk {
    /// The radio of the computer that has a message. Err when none has it now: the one way a message no
    /// computer has is told, for everything he does to one.
    pub(super) fn owner(&self, message_id: &str) -> Result<Arc<Radio>, RadioError> {
        self.radio_of(message_id).ok_or_else(|| RadioError::gone("message"))
    }
}

/// The answers he marked of those a question offered, as they go: their words together, comma-separated, in the
/// order it offered them, and their places in that order, each once. Nothing when none is marked or one is not
/// an answer it offered.
pub(crate) fn several_words(offered: &[String], picks: &[u32]) -> Option<(String, Vec<u32>)> {
    let mut places = picks.to_vec();
    places.sort_unstable();
    places.dedup();
    let words: Vec<&str> = places.iter().map(|&at| offered.get(at as usize).map(String::as_str)).collect::<Option<_>>()?;
    (!words.is_empty()).then(|| (words.join(", "), places))
}
