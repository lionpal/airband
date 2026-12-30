//! What an agent needs to find a recipient and check a send. Keep the full
//! directory and task records available to the CLI and older clients.
use super::*;
use airband_core::peer::Card;

#[derive(Serialize)]
struct Directory<'a> {
    computers: Vec<Computer<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    send_now_hint: Option<&'a str>,
}

#[derive(Serialize)]
struct Computer<'a> {
    name: &'a str,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    here: bool,
    // Missing means unreachable. Empty means there were no matches.
    #[serde(skip_serializing_if = "Option::is_none")]
    agents: Option<Vec<Recipient<'a>>>,
}

#[derive(Serialize)]
struct Recipient<'a> {
    callsign: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<&'a str>,
    working: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    role: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    group: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    reports_to: Option<&'a str>,
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Search {
    query: String,
    pub(crate) computer: Option<String>,
    team: Option<String>,
    working: Option<bool>,
    pub(crate) details: bool,
    limit: Option<usize>,
    offset: usize,
}

impl Search {
    pub(crate) fn parse(args: Value) -> Result<Self, String> {
        if args.is_null() {
            return Ok(Self::default());
        }
        let mut search: Self = serde_json::from_value(args).map_err(|e| format!("list_agents: {e}"))?;
        if search.limit == Some(0) {
            return Err("limit must be positive".into());
        }
        search.computer = search.computer.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty());
        search.team = search.team.map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty());
        search.query = search.query.trim().to_lowercase();
        Ok(search)
    }

    fn matches(&self, card: &Card) -> bool {
        if self.working.is_some_and(|w| card.working != w)
            || self.team.as_ref().is_some_and(|team| card.team.to_lowercase() != *team) {
            return false;
        }
        if self.query.is_empty() {
            return true;
        }
        let name = card.callsign.to_lowercase();
        let defined = card.family.as_ref().and_then(|f| f.name.as_deref()).unwrap_or_default().to_lowercase();
        let team = card.team.to_lowercase();
        let role = card.role.as_deref().unwrap_or_default().to_lowercase();
        let group = card.group.as_deref().unwrap_or_default().to_lowercase();
        self.query.split_whitespace().all(|part| {
            name.contains(part) || defined.contains(part) || team.contains(part) || role.contains(part) || group.contains(part) || card.agent == part
        })
    }

    pub(crate) fn result(self, mut list: local::Peers) -> Result<Value, String> {
        if list.off {
            return Err(teammates::OFF.into());
        }
        let mut total = 0;
        let end = self.offset.saturating_add(self.limit.unwrap_or(usize::MAX));
        list.computers.retain_mut(|computer| {
            if self.computer.as_ref().is_some_and(|name| !computer.name.eq_ignore_ascii_case(name)) {
                return false;
            }
            if let Some(cards) = &mut computer.agents {
                cards.retain(|card| {
                    if !self.matches(card) { return false }
                    let index = total;
                    total += 1;
                    (self.offset..end).contains(&index)
                });
            }
            true
        });
        let mut answer = if self.details {
            serde_json::to_value(list).map_err(|e| e.to_string())?
        } else {
            let computers = list.computers.iter().map(|c| Computer {
                name: &c.name,
                here: c.here,
                agents: c.agents.as_ref().map(|cards| cards.iter().map(|a| Recipient {
                    callsign: &a.callsign,
                    name: a.family.as_ref().and_then(|f| f.name.as_deref()).filter(|n| !n.is_empty() && !n.eq_ignore_ascii_case(&a.callsign)),
                    working: a.working,
                    role: a.role.as_deref().filter(|s| !s.is_empty()),
                    group: a.group.as_deref().filter(|s| !s.is_empty()),
                    reports_to: a.reports_to.as_deref().filter(|s| !s.is_empty()),
                }).collect()),
            }).collect();
            let directory = Directory { computers, send_now_hint: list.send_now_hint.as_deref() };
            serde_json::to_value(directory).map_err(|e| e.to_string())?
        };
        if self.limit.is_some() || self.offset != 0 {
            answer["total"] = total.into();
            if end < total { answer["next_offset"] = end.into(); }
        }
        Ok(answer)
    }
}

/// The most agents one call sends the same message to.
pub(crate) const TO_MOST: usize = 50;

/// What `send_to_agent` was asked to send: one message, to the agent in `to` and to each in `to_all`, each
/// agent once. A conversation (`thread`) is with one agent, so it goes only with a message to one.
pub(crate) fn messages(from: &local::Sender, args: Value) -> Result<Vec<local::Send>, String> {
    let a: SendArgs = serde_json::from_value(args).map_err(|e| format!("send_to_agent takes to or to_all, and text or files: {e}"))?;
    let mut named: Vec<&str> = Vec::new();
    for name in std::iter::once(a.to.as_str()).chain(a.to_all.iter().map(String::as_str)).map(str::trim).filter(|n| !n.is_empty()) {
        if !named.contains(&name) { named.push(name); }
    }
    if named.is_empty() { return Err("name the agent as <computer>/<agent>".into()) }
    if named.len() > TO_MOST { return Err(format!("at most {TO_MOST} agents in one call")) }
    if named.len() > 1 && a.thread.is_some() { return Err("thread is one agent's conversation: leave it out to send to several".into()) }
    let files: Vec<String> = a.files.iter().filter(|f| !f.trim().is_empty()).cloned().collect();
    if a.text.trim().is_empty() && files.is_empty() {
        return Err("give text, files, or both".into());
    }
    let reason = a.reason.as_ref().map(|r| r.trim().to_string()).filter(|r| !r.is_empty());
    named.into_iter().map(|name| {
        let to = if name.contains('/') { Address::parse(name) } else { Some(Address::anywhere(name)).filter(|t| !t.agent.is_empty()) };
        let to = to.ok_or_else(|| format!("name the agent as <computer>/<agent>: {name}"))?;
        Ok(local::Send { send_now: a.send_now, from: from.clone(), to, text: a.text.clone(), thread: a.thread.clone(), start: false, start_as: None, files: files.clone(), reason: reason.clone(), secret: a.secret })
    }).collect()
}

/// What came of one message sent to several agents, as few words as say it: for each it went to, the task and
/// conversation it is now; for each it did not, why. An error only when it went to none.
pub(crate) fn receipts(came: Vec<(String, Result<Value, String>)>) -> Result<Value, String> {
    let mut answer = SentToSeveral::default();
    for (to, result) in came {
        match result {
            Ok(v) => answer.sent.push(SentTo { to, id: v["id"].clone(), thread: v["thread"].clone() }),
            Err(why) => answer.failed.push(NotSentTo { to, error: airband_core::prose::clip(&why, 160) }),
        }
    }
    let said = serde_json::to_value(&answer).map_err(|e| e.to_string())?;
    if answer.sent.is_empty() { Err(said.to_string()) } else { Ok(said) }
}

/// The answer to one message sent to several agents.
#[derive(Default, serde::Serialize)]
struct SentToSeveral {
    sent: Vec<SentTo>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    failed: Vec<NotSentTo>,
}
#[derive(serde::Serialize)]
struct SentTo {
    to: String,
    id: Value,
    thread: Value,
}
#[derive(serde::Serialize)]
struct NotSentTo {
    to: String,
    error: String,
}

pub(crate) fn receipt(mut sent: local::TaskView) -> Result<Value, String> {
    // A typo used to put every accessible agent in the error. Offer a few
    // relevant names, without ever choosing a recipient on the caller's behalf.
    if let Some(Refused::NoSuchAgent { names }) = &mut sent.note.refused {
        let query = sent.to.agent.to_lowercase();
        let words: Vec<_> = query.split_whitespace().collect();
        names.sort_by_cached_key(|n| {
            let label = n.rsplit('/').next().unwrap_or(n).to_lowercase();
            std::cmp::Reverse((label.contains(&query), words.iter().filter(|w| label.contains(**w)).count()))
        });
        names.truncate(5);
        let mut error = serde_json::to_value(&sent).map_err(|e| e.to_string())?;
        error["hint"] = "No matching recipient. Nothing was sent. Do not retry this address or poll. Use list_agents with query only to verify a different address.".into();
        return Err(error.to_string());
    }
    if sent.note.agent.as_deref() == Some(sent.to.agent.as_str()) {
        sent.note.agent = None;
    }
    match &sent.note.refused {
        Some(Refused::SelfAddress) => Err(format!("Nothing was sent. That address resolves to your own session — you cannot send a message to yourself. Keep the work in this thread or use list_agents to find a different recipient. {}", serde_json::to_string(&sent).map_err(|e| e.to_string())?)),
        Some(Refused::UnknownSender) => Err(format!("Nothing was sent. Your session is not currently checked in with the local airband tower (this is not a team or permission restriction). Retry once after a moment, or check that airband is running here. {}", serde_json::to_string(&sent).map_err(|e| e.to_string())?)),
        Some(Refused::File { why: NotShared::Private, .. }) => Err(format!("Nothing was sent. This file is blocked even with a reason. Do not retry it. Continue independently or send a text-only message if useful. {}", serde_json::to_string(&sent).map_err(|e| e.to_string())?)),
        Some(Refused::NeedsReason) => Err(format!("{SECRET_NEEDS_REASON} {}", serde_json::to_string(&sent).map_err(|e| e.to_string())?)),
        Some(_) => Err(serde_json::to_string(&sent).map_err(|e| e.to_string())?),
        None if sent.state == airband_core::peer::a2a::TaskState::Failed => Err(format!("The task failed. Delivery is uncertain. Do not resend or poll automatically. {}", serde_json::to_string(&sent).map_err(|e| e.to_string())?)),
        None => serde_json::to_value(sent).map_err(|e| e.to_string()),
    }
}

#[cfg(test)]
mod tests;
