//! An agent asks for a schedule. It is kept at once, waiting, and a card on his phone (by the one way a request
//! for leave is put to him, `permit`) shows all of it: when, which agent, the gate command whole, and the words.
//! Only his Allow turns it on. One the same agent made under the same name is replaced once he allows the new
//! one, so changing a schedule is asking for it again.
use super::*;
use airband_core::schedule::{Made, MakeSchedule};

/// What an agent is told while schedules are off here.
pub(crate) const OFF: &str = "Schedules are off on this computer. The user turns them on with: airband schedules on";

/// How long a schedule's name may be, and a run's time at most.
const NAME_LONGEST: usize = 60;
const WITHIN_MOST: u32 = 24 * 60;
/// How much of its words the card shows before "more".
const SHOWN: usize = 200;

/// Keep it, waiting on his card, and put the card to him.
pub(in crate::tower) async fn make(app: &Arc<App>, ask: MakeSchedule) -> Made {
    let refused = |why: &str| Made::Refused { why: why.to_string() };
    if !app.cfg().schedules_on {
        return refused(OFF);
    }
    let name = ask.name.trim().to_string();
    if name.is_empty() || name.chars().count() > NAME_LONGEST {
        return refused(&format!("give it a name of 1 to {NAME_LONGEST} characters"));
    }
    if let Err(why) = ask.when.check() {
        return refused(&why);
    }
    if ask.prompt.trim().is_empty() && ask.prompt_file.as_deref().is_none_or(|f| f.trim().is_empty()) {
        return refused("say what the agent is to do each run: prompt, or prompt_file");
    }
    if ask.gate.as_ref().is_some_and(|g| g.command.trim().is_empty()) {
        return refused("a gate needs a command");
    }
    let within = ask.within_minutes.unwrap_or(Schedule::USUAL_WITHIN);
    if within == 0 || within > WITHIN_MOST {
        return refused(&format!("within_minutes is 1 to {WITHIN_MOST}"));
    }
    let asker = {
        let inner = app.read();
        peers::sender(&inner, &ask.from).and_then(|(id, callsign, team)| inner.find(&id).map(|s| (id, callsign, team, s.agent.harness.clone(), s.agent.cwd.clone())))
    };
    let Some((agent, callsign, team, harness, cwd)) = asker else { return refused("airband does not know this session as one of its agents") };
    let Some(cwd) = cwd else { return refused("airband does not know this agent's folder") };
    load(app).await;
    let s = Schedule {
        id: config::random_hex(8),
        name,
        when: ask.when,
        prompt: ask.prompt,
        prompt_file: ask.prompt_file.filter(|f| !f.trim().is_empty()),
        gate: ask.gate,
        agent: (!ask.fresh).then(|| agent.clone()),
        callsign: callsign.clone(),
        harness,
        cwd,
        fresh: ask.fresh,
        within_minutes: within,
        state: ScheduleState::Asking,
        made_by: callsign.clone(),
        asker: Some(agent.clone()),
        made_at: now_secs(),
        allowed_at: None,
        last_run: None,
        last_ended: None,
    };
    save(app, s.clone()).await;
    let permit = card(app, &s, &callsign, team);
    log(format!("schedule {}: asked for by {}, waiting on his card", short_id(&s.id), short_id(&agent)));
    let (app2, s2) = (app.clone(), s.clone());
    app.tasks.now("a schedule waiting on its card", async move { answered(&app2, s2, permit).await });
    Made::Asking { schedule: Box::new(s) }
}

/// The card: all of what it would run, word for word, since it is what will run on his computer.
fn card(app: &Arc<App>, s: &Schedule, callsign: &str, team: TeamId) -> String {
    let whom = if s.fresh { format!("a new agent in {}", s.cwd) } else { callsign.to_string() };
    let what = format!("run \"{}\" {} in {whom}", s.name, s.when.said());
    let mut full = format!("Schedule \"{}\"\nWhen: {}\nAgent: {whom}\nA run may take up to {} minutes.", s.name, s.when.said(), s.within_minutes);
    if let Some(g) = &s.gate {
        full.push_str(&format!("\nFirst it runs this check in {}, and wakes the agent only when it exits 0:\n{}", s.cwd, g.command));
    }
    if let Some(f) = &s.prompt_file {
        full.push_str(&format!("\nIt reads its words from {f} each run."));
    }
    if !s.prompt.trim().is_empty() {
        full.push_str(&format!("\n\nWhat the agent is told each run:\n{}", s.prompt.trim()));
    }
    let request = permit::Request::waiting(&what);
    let (entry, permit_id) = (config::random_hex(8), config::random_hex(8));
    let mut inner = app.change();
    let short = request.line().map(|l| airband_core::prose::clip(&l, SHOWN));
    inner.record(Entry { id: entry.clone(), from: callsign.to_string(), team: Some(team), kind: Some(Kind::NeedsYou), short, more: true, options: vec![permit::ALLOW.into(), permit::DENY.into()], permit: Some(permit_id.clone()), leave: Some(request), aloud: Aloud::Waiting, full, ..Entry::default() });
    inner.permits.insert(permit_id.clone(), Permit { agent_id: String::new(), entry: entry.clone(), decided: None, asked: Instant::now(), polled: Instant::now(), question: false, multiple: false, until: None, asker: Some(callsign.to_string()) });
    push::consider(app, &mut inner, &entry);
    inner.tell();
    permit_id
}

/// His answer to the card: on, replacing one the same agent had under the same name; or refused.
async fn answered(app: &Arc<App>, mut s: Schedule, permit: String) {
    let allowed = loop {
        match permit::state(app, &permit, airband_core::radio::wire::FeedQuery::WAIT_MOST as u64).await.state {
            agent::Leave::Pending => continue,
            agent::Leave::Allow => break true,
            agent::Leave::Deny | agent::Leave::Nobody | agent::Leave::Gone => break false,
        }
    };
    // removed meanwhile: nothing is turned on
    if app.schedules.with(|k| !k.schedules.contains_key(&s.id)) {
        return;
    }
    if !allowed {
        s.state = ScheduleState::Refused;
        log(format!("schedule {}: not allowed", short_id(&s.id)));
        return save(app, s).await;
    }
    let replaced: Vec<String> = app.schedules.with(|k| k.schedules.values().filter(|o| o.id != s.id && o.name == s.name && o.asker == s.asker).map(|o| o.id.clone()).collect());
    for old in replaced {
        drop(act(app, &old, Act::Remove, None).await);
    }
    s.state = ScheduleState::On;
    s.allowed_at = Some(now_secs());
    log(format!("schedule {}: allowed; next {:?}", short_id(&s.id), next_time(&s, false, now_secs())));
    save(app, s).await;
}
