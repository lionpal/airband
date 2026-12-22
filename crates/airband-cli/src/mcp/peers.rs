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
    working: bool,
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
        let team = card.team.to_lowercase();
        self.query.split_whitespace().all(|part| name.contains(part) || team.contains(part) || card.agent == part)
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
                    working: a.working,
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

pub(crate) fn message(from: &local::Sender, args: Value) -> Result<local::Send, String> {
    let a: SendArgs = serde_json::from_value(args).map_err(|e| format!("send_to_agent takes to, and text or files: {e}"))?;
    let to = if a.to.contains('/') { Address::parse(&a.to) } else { Some(Address::anywhere(&a.to)).filter(|t| !t.agent.is_empty()) };
    let to = to.ok_or("name the agent as <computer>/<agent>")?;
    let files: Vec<String> = a.files.into_iter().filter(|f| !f.trim().is_empty()).collect();
    if a.text.trim().is_empty() && files.is_empty() {
        return Err("give text, files, or both".into());
    }
    Ok(local::Send { send_now: a.send_now, from: from.clone(), to, text: a.text, thread: a.thread, start: false, start_as: None, files, reason: a.reason.map(|r| r.trim().to_string()).filter(|r| !r.is_empty()), secret: a.secret })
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
        Some(Refused::File { why: NotShared::Private, .. }) => Err(format!("Nothing was sent. This file is blocked even with a reason. Do not retry it. Continue independently or send a text-only message if useful. {}", serde_json::to_string(&sent).map_err(|e| e.to_string())?)),
        Some(Refused::NeedsReason) => Err(format!("{SECRET_NEEDS_REASON} {}", serde_json::to_string(&sent).map_err(|e| e.to_string())?)),
        Some(_) => Err(serde_json::to_string(&sent).map_err(|e| e.to_string())?),
        None if sent.state == airband_core::peer::a2a::TaskState::Failed => Err(format!("The task failed. Delivery is uncertain. Do not resend or poll automatically. {}", serde_json::to_string(&sent).map_err(|e| e.to_string())?)),
        None => serde_json::to_value(sent).map_err(|e| e.to_string()),
    }
}

#[cfg(test)]
mod tests;
