//! Asking him for leave on a tool's behalf, and waiting for his answer.
use super::*;

/// Requests for leave a watcher puts to him itself. Each is put by its owner (a session, or the request itself),
/// one at a time for each owner; an owner whose try found nobody there is tried again after a while. Each
/// request answered or left, by its own id, is not put again while its owner still waits.
#[derive(Default)]
pub(crate) struct Asking {
    busy: std::collections::HashSet<String>,
    pub(super) again: std::collections::HashMap<String, std::time::Instant>,
    /// Requests answered or left, each with its owner.
    done: std::collections::HashMap<String, String>,
}

impl Asking {
    /// How long one that found nobody there waits before it is tried again.
    const AGAIN: Duration = Duration::from_secs(20);
    /// Take this owner's requests to put to him now. False while one is being put, or before it is due again.
    pub(crate) fn take(&mut self, owner: &str) -> bool {
        let due = !self.busy.contains(owner) && self.again.get(owner).is_none_or(|at| *at <= std::time::Instant::now());
        if due {
            self.busy.insert(owner.to_string());
        }
        due
    }
    /// Was this request answered or left already?
    pub(crate) fn done(&self, request: &str) -> bool {
        self.done.contains_key(request)
    }
    /// What came of putting the owner's request to him. Nothing is a try that could not be made (the tool could
    /// not be followed, or his answer could not be given to it), and is tried again after a while, as is one
    /// where the tool could no longer be heard.
    pub(crate) fn over(&mut self, owner: &str, request: &str, came: Option<&Answer>) {
        self.busy.remove(owner);
        match came {
            Some(Answer::Nobody | Answer::Lost) | None => {
                // what is past its time is no longer waited out: kept, the set would grow for the tower's life
                let now = std::time::Instant::now();
                self.again.retain(|_, until| *until > now);
                self.again.insert(owner.to_string(), now + Self::AGAIN);
            }
            Some(_) => {
                self.again.remove(owner);
                self.done.insert(request.to_string(), owner.to_string());
            }
        }
    }
    /// Forget the requests of owners that are no longer waiting: one waiting again has a new request.
    pub(crate) fn keep_only(&mut self, waiting: impl Fn(&str) -> bool) {
        self.done.retain(|_, owner| waiting(owner));
    }
}

/// The loop every watcher of a tool's server runs, for as long as the tower runs: a look every couple of
/// seconds while the server is `there`, and every twenty while it is not. `look` is told whether it is the first
/// look that reached the server (what it finds then was said before the tower started) and says whether it
/// reached it. Blocks.
pub(crate) fn watching(there: impl Fn() -> bool, mut look: impl FnMut(bool) -> bool) -> ! {
    /// How often a server that is there is looked at, and one that is not.
    const THERE_EVERY: Duration = Duration::from_secs(2);
    const AWAY_EVERY: Duration = Duration::from_secs(20);
    let mut first = true;
    loop {
        std::thread::sleep(if there() { THERE_EVERY } else { AWAY_EVERY });
        if look(first) {
            first = false;
        }
    }
}

/// Put each of these owners' requests to him on a thread of its own, when it is due (`Asking::take`): `put`
/// puts one and says what came of it to `asking` (`Asking::over`).
pub(crate) fn put_each<T: Send + 'static>(asking: &std::sync::Arc<std::sync::Mutex<Asking>>, owners: impl IntoIterator<Item = (String, T)>, put: fn(T, std::sync::Arc<std::sync::Mutex<Asking>>)) {
    for (owner, what) in owners {
        if !crate::lock::held(asking).take(&owner) {
            continue;
        }
        let asking = asking.clone();
        std::thread::spawn(move || put(what, asking));
    }
}

/// What came of putting a request to him.
pub(crate) enum Answer {
    /// He answered: yes or no, and with a no the reason he gave, if any.
    Said(bool, String),
    /// He allowed it from now on, as its tool offered ([`PermissionAsk::always`]): the adapter answers with its
    /// tool's own answer for that.
    Always,
    /// He picked these of the answers a question that takes several offered ([`airband_core::agent::Asked::multiple`]),
    /// in the order it offered them.
    Picked(Vec<String>),
    /// Nobody was there to ask (no tower, or no radio), so nothing was put in front of anyone.
    Nobody,
    /// It was put to him and he did not answer in the time the tower allows, or it was answered elsewhere.
    Unanswered,
    /// It was put to him and the tool could no longer be heard meanwhile: whether it still waits is not known,
    /// so the question was taken back and is put to him again once the tool can be heard.
    Lost,
}

/// Whether the tool is still waiting on a request, as it says itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Still {
    /// It still waits for an answer.
    Waiting,
    /// It says the request is settled: answered at its keyboard, or ended by the tool itself.
    Settled,
    /// It could no longer be heard (its connection ended): nothing is known about the request.
    Lost,
}

/// Why a question is taken back from him, from what the tool said last and whether its time ran out. Only a
/// tool that said so has settled it: one that could no longer be heard is said to be that, and is asked again.
fn withdrawn_for(heard: Still, ran_out: bool) -> airband_core::agent::LeaveWithdrawn {
    match heard {
        Still::Settled => airband_core::agent::LeaveWithdrawn::SettledThere,
        Still::Waiting | Still::Lost if ran_out => airband_core::agent::LeaveWithdrawn::RanOut,
        Still::Waiting => airband_core::agent::LeaveWithdrawn::Unanswered,
        Still::Lost => airband_core::agent::LeaveWithdrawn::ToolLost,
    }
}

/// Put a permission request to him through the tower, and wait for his answer. Nothing when there is none to be
/// had: no tower, no radio there to ask, or he did not answer in the time the tower allows. Then the harness
/// asks at the keyboard as it always has. Waiting never turns into a yes.
pub(crate) fn ask_him(request: &PermissionAsk) -> Option<(bool, String)> {
    answered(ask_him_while(request, None))
}

/// The same, waiting no later than `by`: for a hook its tool ends at a time of its own. Past `by` the question
/// is taken back as asked at the keyboard, while the hook can still say so.
pub(crate) fn ask_him_by(request: &PermissionAsk, by: std::time::Instant) -> Option<(bool, String, bool)> {
    match ask_him_until(request, None, Some(by)) {
        Answer::Always => Some((true, String::new(), true)),
        came => answered(came).map(|(allow, reason)| (allow, reason, false)),
    }
}

/// His answer to one request, as yes or no and his words: nothing when there was none. From now on is a yes here.
fn answered(came: Answer) -> Option<(bool, String)> {
    match came {
        Answer::Said(allow, reason) => Some((allow, reason)),
        Answer::Always => Some((true, String::new())),
        // a tool that takes words takes several picked as one line of them
        Answer::Picked(picked) => Some((false, Answered::Picked(picked).said())),
        Answer::Nobody | Answer::Unanswered | Answer::Lost => None,
    }
}

/// Several questions an agent asks him in one prompt, put to him one at a time, each as a question of its own
/// with the answers it offered (one card with all of them could offer none to tap). His answers, one for each
/// question in its order, for the adapter to give back in the shape its tool takes: one reply for a tool that takes
/// one (`one_reply`), or each answer on its own for one that takes them so. Nothing when any of them goes
/// unanswered, and then the tool asks all of them at its keyboard as it always has. For any tool whose adapter
/// gives its questions.
pub(crate) fn ask_form_fields(request: &PermissionAsk, questions: &[airband_core::agent::Asked]) -> Option<Vec<Answered>> {
    // An unanswered ACP form receives a cancel response. There is no keyboard fallback.
    ask_each_with(request, questions, |one| wait_for_answer(one, None, None, true)).ok()
}

/// The same, for questions that can also be answered somewhere else meanwhile (at the tool's own screen), as
/// `ask_him_while`: `still` is asked whether the tool still waits. Why it stopped when it did not get all his
/// answers (never `Answer::Said`): nobody there, unanswered or settled elsewhere, or the tool no longer heard.
pub(crate) fn ask_each_while(request: &PermissionAsk, questions: &[airband_core::agent::Asked], still: Option<&dyn Fn() -> Still>) -> Result<Vec<Answered>, Answer> {
    ask_each_by(request, questions, still, None)
}

/// The same, all of them waited on no later than `by`, when its tool gives the asking that long: the time left
/// for the questions after the first is what the ones before left, not a wait of its own each.
pub(crate) fn ask_each_by(request: &PermissionAsk, questions: &[airband_core::agent::Asked], still: Option<&dyn Fn() -> Still>, by: Option<std::time::Instant>) -> Result<Vec<Answered>, Answer> {
    ask_each_with(request, questions, |one| ask_him_until(one, still, by))
}

/// The same, with the way one question is put to him given: the tower, or a stand-in in a test.
fn ask_each_with(request: &PermissionAsk, questions: &[airband_core::agent::Asked], mut ask: impl FnMut(&PermissionAsk) -> Answer) -> Result<Vec<Answered>, Answer> {
    (0..questions.len())
        .map(|at| match ask(&one_of(request, questions, at)) {
            // a question's answer comes back as his words, whichever way he gave them, or as the several he picked
            Answer::Said(_, said) => Ok(Answered::Words(said.trim().to_string())),
            Answer::Picked(picked) => Ok(Answered::Picked(picked)),
            not => Err(not),
        })
        .collect()
}

/// His answer to one question an agent asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Answered {
    /// His own words, or the one answer he tapped.
    Words(String),
    /// The answers he picked of a question that takes several, in the order it offered them.
    Picked(Vec<String>),
}

/// Words he gave, in a test.
#[cfg(test)]
impl From<&str> for Answered {
    fn from(words: &str) -> Self {
        Answered::Words(words.into())
    }
}

impl Answered {
    /// As words, for a tool that takes words: several picked are one line, comma-separated, as Claude Code's own
    /// screen gives a multiSelect answer.
    pub(crate) fn said(&self) -> String {
        match self {
            Answered::Words(words) => words.clone(),
            Answered::Picked(picked) => picked.join(", "),
        }
    }
    /// The answers it holds one by one: the several he picked, or his words as the one.
    pub(crate) fn each(&self) -> Vec<String> {
        match self {
            Answered::Words(words) => vec![words.clone()],
            Answered::Picked(picked) => picked.clone(),
        }
    }
}

/// The request as it is put to him for one of the questions: that question alone, with its own answers, and,
/// when there are several, where it stands among them.
fn one_of(request: &PermissionAsk, questions: &[airband_core::agent::Asked], at: usize) -> PermissionAsk {
    let q = &questions[at];
    let text = if questions.len() > 1 { format!("{} of {}: {}", at + 1, questions.len(), q.text.trim()) } else { q.text.trim().to_string() };
    PermissionAsk { question: Some(airband_core::agent::Asked { text, choices: q.choices.clone(), multiple: q.multiple }), ..request.clone() }
}

/// His answers to several questions as one reply, for a tool that takes one: each question, then what he said to it.
pub(crate) fn one_reply(questions: &[airband_core::agent::Asked], answers: &[Answered]) -> String {
    questions.iter().zip(answers).map(|(q, a)| format!("\"{}\": {}", q.text.trim(), a.said().trim())).collect::<Vec<_>>().join("\n")
}

/// The same, for a request that can also be answered somewhere else meanwhile (at the tool's own screen):
/// `still` is asked every few seconds whether the tool is still waiting, and when it is not the question is
/// taken back. When the tool could no longer be heard the answer is [`Answer::Lost`], never a settled request.
pub(crate) fn ask_him_while(request: &PermissionAsk, still: Option<&dyn Fn() -> Still>) -> Answer {
    ask_him_until(request, still, None)
}

/// The same, waiting no later than `by` when given: then he did not answer in time, and it is asked at the
/// keyboard.
fn ask_him_until(request: &PermissionAsk, still: Option<&dyn Fn() -> Still>, by: Option<std::time::Instant>) -> Answer {
    wait_for_answer(request, still, by, false)
}

fn wait_for_answer(request: &PermissionAsk, still: Option<&dyn Fn() -> Still>, by: Option<std::time::Instant>, cancels_on_timeout: bool) -> Answer {
    if by.is_some_and(|by| std::time::Instant::now() >= by) {
        return Answer::Unanswered;
    }
    let Ok(Some(reach)) = config::reach() else { return Answer::Nobody };
    /// How long the tower has to answer one call: longer than any one wait asked of it here.
    const TOWER_WITHIN: Duration = Duration::from_secs(40);
    /// The longest one wait asked of the tower; while the tool can also be asked whether it still waits, the
    /// longest before it is asked again.
    const WAIT_MOST: u64 = 20;
    const STILL_ASKED_EVERY: u64 = 3;
    let here = TowerHere::reached(&reach, TOWER_WITHIN);
    let Ok(Said::Took(asked)) = here.call::<at::Permission>(None, &Nothing {}, Some(request)) else { return Answer::Nobody };
    if asked.state != airband_core::agent::Leave::Pending {
        return Answer::Nobody;
    }
    // the tower's wait already ends no later than the tool's own time for it
    let until = std::time::Instant::now() + Duration::from_secs(asked.wait_seconds.max(1));
    // and never past the time its hook is given
    let until = by.map_or(until, |by| until.min(by));
    let mut heard = Still::Waiting;
    while std::time::Instant::now() < until {
        if let Some(still) = still {
            heard = still();
            if heard != Still::Waiting {
                break;
            }
        }
        let left = until.saturating_duration_since(std::time::Instant::now()).as_secs().clamp(1, if still.is_some() { STILL_ASKED_EVERY } else { WAIT_MOST });
        // the tower went away mid-wait: stop waiting and let the harness ask
        let Ok(Said::Took(now)) = here.call::<at::PermissionAnswer>(Some(&asked.id), &WaitQuery { wait: left }, None) else { return Answer::Unanswered };
        use airband_core::agent::Leave;
        match now.state {
            // from now on, only when its tool offered that
            Leave::Allow if now.always && request.always.is_some() => return Answer::Always,
            Leave::Allow => return Answer::Said(true, String::new()),
            // several he picked of a question that takes several: the typed list, not the words that say them
            Leave::Deny if !now.picked.is_empty() => return Answer::Picked(now.picked),
            Leave::Deny => return Answer::Said(false, now.message),
            Leave::Pending => {}
            Leave::Nobody | Leave::Gone => return Answer::Unanswered,
        }
    }
    // he did not answer, it was settled at the tool, or the tool could no longer be heard: take the question back
    // at once, saying which, so the feed does not offer an answer that no longer does anything
    if let Some(still) = still
        && heard == Still::Waiting
    {
        heard = still();
    }
    let ran_out = cancels_on_timeout || request.until.is_some_and(|t| airband_core::clock::now_secs() >= t);
    here.call::<at::PermissionWithdraw>(Some(&asked.id), &airband_core::agent::WithdrawQuery { why: withdrawn_for(heard, ran_out) }, None).ok();
    if heard == Still::Lost { Answer::Lost } else { Answer::Unanswered }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tool_that_could_no_longer_be_heard_is_asked_again_and_not_called_settled() {
        assert_eq!(withdrawn_for(Still::Lost, false), airband_core::agent::LeaveWithdrawn::ToolLost);
        assert_eq!(withdrawn_for(Still::Lost, true), airband_core::agent::LeaveWithdrawn::RanOut);
        assert_eq!(withdrawn_for(Still::Settled, false), airband_core::agent::LeaveWithdrawn::SettledThere);
        assert_eq!(withdrawn_for(Still::Waiting, false), airband_core::agent::LeaveWithdrawn::Unanswered);
        let mut asking = Asking::default();
        assert!(asking.take("thread"));
        asking.over("thread", "call_1", Some(&Answer::Lost));
        assert!(!asking.done("call_1"), "put to him again");
        assert!(asking.again.contains_key("thread"));
    }

    fn several() -> (PermissionAsk, Vec<airband_core::agent::Asked>) {
        let asked = |text: &str, choices: &[&str]| airband_core::agent::Asked { text: text.into(), choices: choices.iter().map(|c| c.to_string()).collect(), multiple: false };
        let questions = vec![asked("Which disk?", &["The NAS", "The internal disk"]), asked("How often?", &["Daily", "Weekly"])];
        let request = PermissionAsk { always: None, question_behavior: None, schema: airband_core::schema::Schema::newest(), agent: crate::adapters::agent_with("a1", "test"), what: "ask you something".into(), detail: String::new(), question: Some(asked("Which disk?\n\nHow often?", &[])), until: None, settled_in: None, call: None };
        (request, questions)
    }

    #[test]
    fn several_questions_are_put_one_at_a_time_with_their_own_answers_and_go_back_together() {
        let (request, questions) = several();
        let mut put = Vec::new();
        let replies = ["The NAS", "said out loud: every Sunday"];
        let reply = ask_each_with(&request, &questions, |one| {
            // the rest of the request is as the tool gave it
            assert_eq!((one.agent.id.as_str(), one.what.as_str()), ("a1", "ask you something"));
            put.push(one.question.clone().unwrap());
            Answer::Said(false, replies[put.len() - 1].to_string())
        });
        // each on its own card, saying where it stands, with the answers it offered to tap
        assert_eq!(put.iter().map(|q| (q.text.as_str(), q.choices.len())).collect::<Vec<_>>(), [("1 of 2: Which disk?", 2), ("2 of 2: How often?", 2)]);
        // an answer for each, in order; and as one reply, for a tool that takes one, each with its question
        let Ok(answers) = reply else { panic!("not every question was answered") };
        assert_eq!(answers, [Answered::Words("The NAS".into()), Answered::Words("said out loud: every Sunday".into())]);
        assert_eq!(one_reply(&questions, &answers), "\"Which disk?\": The NAS\n\"How often?\": said out loud: every Sunday");
    }

    #[test]
    fn a_question_that_takes_several_is_put_as_one_and_comes_back_as_all_he_picked() {
        let (request, mut questions) = several();
        questions[1].multiple = true;
        let mut put = Vec::new();
        let reply = ask_each_with(&request, &questions, |one| {
            put.push(one.question.clone().unwrap());
            if put.len() == 1 { Answer::Said(false, "The NAS".into()) } else { Answer::Picked(vec!["Daily".into(), "Weekly".into()]) }
        });
        // the card says it takes several
        assert_eq!(put.iter().map(|q| q.multiple).collect::<Vec<_>>(), [false, true]);
        let Ok(answers) = reply else { panic!("not every question was answered") };
        assert_eq!(answers[1], Answered::Picked(vec!["Daily".into(), "Weekly".into()]));
        assert_eq!(answers[1].each(), ["Daily", "Weekly"]);
        // a tool that takes words gets them comma-separated, as Claude Code's own screen gives a multiSelect answer
        assert_eq!(one_reply(&questions, &answers), "\"Which disk?\": The NAS\n\"How often?\": Daily, Weekly");
    }

    #[test]
    fn past_the_time_its_tool_gives_the_hook_nothing_more_is_put_to_him_and_the_rest_is_asked_at_the_keyboard() {
        let (request, questions) = several();
        // the hook's time is up before a question is put: none is, and the tool asks all of them itself
        let gone = std::time::Instant::now().checked_sub(Duration::from_secs(1)).unwrap();
        assert!(matches!(ask_him_until(&request, None, Some(gone)), Answer::Unanswered));
        assert!(matches!(ask_each_by(&request, &questions, None, Some(gone)), Err(Answer::Unanswered)));
    }

    #[test]
    fn a_question_left_unanswered_leaves_all_of_them_to_the_keyboard() {
        let (request, questions) = several();
        let mut asked = 0;
        let reply = ask_each_with(&request, &questions, |_| {
            asked += 1;
            if asked == 1 { Answer::Said(false, "The NAS".to_string()) } else { Answer::Unanswered }
        });
        assert!(matches!(reply, Err(Answer::Unanswered)));
        assert_eq!(asked, 2, "nothing is asked after the one that went unanswered");
    }
}
