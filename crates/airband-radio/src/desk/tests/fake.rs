//! A stand-in tower: what the desk does with a computer's typed answers, tested without a computer or a
//! network. Each endpoint is scripted with what the real tower would answer, as core's own types; anything
//! not scripted is a computer that does not answer.
use super::*;
use crate::link::{Asked, LinkError, Transport, Way};
use airband_core::radio::wire::{Endpoint, Refusal, query_of};
use serde_json::Value;

/// What one endpoint is scripted to answer: a status and a body.
type Scripted = (u16, Value);

#[derive(Default)]
pub(crate) struct FakeTower {
    /// What each endpoint answers, by its method and path pattern.
    answers: Mutex<HashMap<(String, &'static str), Scripted>>,
    /// Every request it was asked, in order: method and whole path.
    pub(crate) asked: Mutex<Vec<(String, String)>>,
    /// While set it answers nothing at all, as a computer that is off.
    pub(crate) away: std::sync::atomic::AtomicBool,
    /// Answers given once each, in order, before what `answers` scripts: a tower whose answer changes.
    turns: Mutex<HashMap<(String, &'static str), std::collections::VecDeque<Scripted>>>,
    /// The versions of the radio protocol it reads, when not every one this phone does: any other is refused
    /// as a tower of its version refuses it.
    pub(crate) reads: Mutex<Option<airband_core::schema::Range>>,
    /// The version each request was asked in, in order.
    pub(crate) spoken: Mutex<Vec<u32>>,
    /// What each request it was asked carried, in order: its path and its body.
    pub(crate) bodies: Mutex<Vec<(String, Value)>>,
    /// Endpoints whose answer is made from what was asked, as the real tower makes it.
    made: Mutex<HashMap<(String, &'static str), Arc<Making>>>,
}

/// An answer made from a request's query and body.
type Making = dyn Fn(&Value, &Value) -> Scripted + Send + Sync;

impl FakeTower {
    /// `E` answers `answer`, as the tower does when it has one.
    pub(crate) fn answers<E: Endpoint>(&self, answer: &E::Answer) -> &Self {
        self.script::<E>(200, serde_json::to_value(answer).expect("an answer writes as JSON"))
    }
    /// `E` is refused, with this status and refusal.
    pub(crate) fn refuses<E: Endpoint>(&self, status: u16, refusal: &Refusal) -> &Self {
        self.script::<E>(status, serde_json::to_value(refusal).expect("a refusal writes as JSON"))
    }
    /// `E` answers what `make` makes of each request's body.
    pub(crate) fn makes<E: Endpoint>(&self, make: impl Fn(&E::Body) -> Result<E::Answer, Refusal> + Send + Sync + 'static) -> &Self {
        let making: Arc<Making> = Arc::new(move |_: &Value, body: &Value| match serde_json::from_value::<E::Body>(body.clone()) {
            Ok(body) => match make(&body) {
                Ok(answer) => (200, serde_json::to_value(answer).expect("an answer writes as JSON")),
                Err(no) => (no.status(), serde_json::to_value(no).expect("a refusal writes as JSON")),
            },
            Err(e) => (400, serde_json::to_value(Refusal::BadAsk { reason: e.to_string() }).unwrap()),
        });
        self.made.lock().unwrap().insert((E::METHOD.to_string(), E::PATH), making);
        self
    }
    /// `E` answers what `make` makes of each request's query: a part of a file, from where it is asked from.
    pub(crate) fn makes_by_query<E: Endpoint>(&self, make: impl Fn(&E::Query) -> Result<E::Answer, Refusal> + Send + Sync + 'static) -> &Self {
        let making: Arc<Making> = Arc::new(move |query: &Value, _: &Value| match serde_json::from_value::<E::Query>(query.clone()) {
            Ok(query) => match make(&query) {
                Ok(answer) => (200, serde_json::to_value(answer).expect("an answer writes as JSON")),
                Err(no) => (no.status(), serde_json::to_value(no).expect("a refusal writes as JSON")),
            },
            Err(e) => (400, serde_json::to_value(Refusal::BadAsk { reason: e.to_string() }).unwrap()),
        });
        self.made.lock().unwrap().insert((E::METHOD.to_string(), E::PATH), making);
        self
    }
    /// `E` first answers `first` once, and from then on what it is scripted to.
    pub(crate) fn first<E: Endpoint>(&self, first: &E::Answer) -> &Self {
        self.turns.lock().unwrap().entry((E::METHOD.to_string(), E::PATH)).or_default().push_back((200, serde_json::to_value(first).expect("an answer writes as JSON")));
        self
    }
    fn script<E: Endpoint>(&self, status: u16, body: Value) -> &Self {
        self.answers.lock().unwrap().insert((E::METHOD.to_string(), E::PATH), (status, body));
        self
    }
    /// How many times it was asked anything on this endpoint.
    pub(crate) fn asked_on<E: Endpoint>(&self) -> usize {
        self.asked.lock().unwrap().iter().filter(|(m, p)| *m == E::METHOD.to_string() && fits(E::PATH, p)).count()
    }
}

/// Whether a whole path (with its query) is one of this pattern's: a `{…}` part stands for any one part.
fn fits(pattern: &str, path: &str) -> bool {
    let path = path.split('?').next().unwrap_or_default();
    let (a, b): (Vec<&str>, Vec<&str>) = (pattern.split('/').collect(), path.split('/').collect());
    a.len() == b.len() && a.iter().zip(&b).all(|(p, q)| (p.starts_with('{') && p.ends_with('}')) || p == q)
}

impl Transport for FakeTower {
    fn exchange(&self, asked: Asked) -> Result<(u16, Value), LinkError> {
        let method = asked.method;
        let path = asked.id.map_or_else(|| asked.endpoint.to_string(), |id| asked.endpoint.replace("{id}", &airband_core::encode::address_part(id)));
        let query = query_of(&asked.query);
        let path = &if query.is_empty() { path } else { format!("{path}?{query}") };
        if self.away.load(std::sync::atomic::Ordering::SeqCst) {
            thread::sleep(Duration::from_millis(20));
            return Err(LinkError::Unreachable(Way::Paired));
        }
        self.asked.lock().unwrap().push((method.to_string(), path.to_string()));
        self.spoken.lock().unwrap().push(asked.speaks);
        self.bodies.lock().unwrap().push((path.to_string(), asked.body.clone()));
        if let Some(reads) = *self.reads.lock().unwrap()
            && !reads.reads(asked.speaks) {
                let speaks = airband_core::radio::SPEAKS.at(reads.newest);
                // one older than 9 says only the version it speaks
                let reads = (reads.newest >= 9).then_some(reads);
                return Ok((426, serde_json::to_value(Refusal::OtherVersion { speaks, reads, older: None }).unwrap()));
            }
        let making = self.made.lock().unwrap().iter().find(|((m, p), _)| *m == method.to_string() && fits(p, path)).map(|(_, f)| f.clone());
        if let Some(make) = making {
            return Ok(make(&asked.query, &asked.body));
        }
        if let Some(turn) = self.turns.lock().unwrap().iter_mut().find(|((m, p), _)| *m == method.to_string() && fits(p, path)).and_then(|(_, t)| t.pop_front()) {
            return Ok(turn);
        }
        let answers = self.answers.lock().unwrap();
        let found = answers.iter().find(|((m, p), _)| *m == method.to_string() && fits(p, path)).map(|(_, a)| a.clone());
        // a long wait the stand-in has nothing for: a moment's pause, as the real one holds it open
        if found.is_none() {
            drop(answers);
            thread::sleep(Duration::from_millis(20));
        }
        found.ok_or(LinkError::Unreachable(Way::Paired))
    }
}

impl Desk {
    /// A desk whose computers are reached through the stand-ins `towers` gives for their links.
    pub(crate) fn through(data_dir: &str, host: Arc<dyn DeskHost>, towers: impl Fn(&str) -> Arc<FakeTower> + Send + Sync + 'static) -> Desk {
        let chooser = crate::choices::Chooser::open(data_dir, host.device());
        let dial: Dial = Arc::new(move |link: &str| towers(link) as Arc<dyn Transport>);
        Desk { shared: Arc::new(Shared::new(State::default(), host, chooser, Arc::default(), crate::keys::pretend, Some(dial))), data_dir: data_dir.into() }
    }
}
