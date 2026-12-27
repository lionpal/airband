//! Team organization and communication rules (`org/<team-slug>.json` in synced memory).
//!
//! Each team may name its leads, specialists, shared role groups (e.g. "worlds"), a default group for
//! unassigned/new agents in that team, and who each group or agent reports to and may message. The tower
//! enforces these rules across both ordinary sessions and memory-defined agents:
//! - Agents with `can_ping_user == false` (the default whenever `reports_to` is set) stay quiet in the user's
//!   feed and notifications, divert unsolicited reports/blockers/`ask_user` to their lead, and cannot call
//!   `send_to_user` directly.
//! - Agent-to-agent discovery (`list_agents`) and messaging (`send_to_agent`) enforce `can_talk_to` and
//!   annotate visible contacts with their 1-line role.
//! - Any top-level agent (`can_ping_user == true` and `reports_to.is_none()`) may update its team's org via MCP.

use crate::engine::topic_word;
use serde::{Deserialize, Serialize};

/// Folder inside synced memory holding per-team org files: `org/<team-slug>.json`.
pub const ORG_FOLDER: &str = "org";

/// Memory path for a team's org file.
pub fn memory_path(team: &str) -> String {
    format!("{ORG_FOLDER}/{}.json", topic_word(team))
}

/// Org and communication rules for one team.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TeamOrg {
    /// Team name as shown (matched case-insensitively).
    pub team: String,
    /// Optional group name applied automatically to any agent in this team that has no explicit entry in
    /// [`Self::agents`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_group: Option<String>,
    /// Shared role and communication templates inside this team (e.g. "worlds").
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<OrgGroup>,
    /// Explicitly configured agents (leads, specialists, or individually overridden workers).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub agents: Vec<OrgAgent>,
}

/// A shared role and communication template inside a team.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrgGroup {
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub role: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reports_to: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub can_talk_to: Vec<String>,
    #[serde(default)]
    pub can_ping_user: bool,
}

/// One agent's role and communication placement inside a team.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrgAgent {
    /// Agent name (defined name, short callsign without team prefix, full callsign, or session id).
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub role: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reports_to: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub can_talk_to: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub can_ping_user: Option<bool>,
}

/// Identifying names of a session or peer card, used to match against [`TeamOrg`] entries and `can_talk_to`.
#[derive(Debug, Clone, Copy, Default)]
pub struct AgentRef<'a> {
    pub id: &'a str,
    pub defined_as: Option<&'a str>,
    pub callsign: &'a str,
    pub short_name: &'a str,
    pub team: &'a str,
}

/// Resolved org policy for one agent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolved {
    pub role: String,
    pub group: Option<String>,
    pub reports_to: Option<String>,
    pub can_talk_to: Vec<String>,
    pub can_ping_user: bool,
    /// True when this agent is subject to explicit channel restrictions (cannot freely message arbitrary peers).
    pub restricted: bool,
}

impl Default for Resolved {
    fn default() -> Self {
        Self {
            role: String::new(),
            group: None,
            reports_to: None,
            can_talk_to: Vec::new(),
            can_ping_user: true,
            restricted: false,
        }
    }
}

/// Query for `GET /v1/radio/team/org`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TeamOrgQuery {
    pub team: String,
}

/// Request for `POST /v1/agent/org` (MCP `team_org` tool).
/// When `org` is `None`, reads the team's org; when `Some`, replaces it (top-level agents only).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentOrgRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<crate::peer::local::Sender>,
    /// Team name. When omitted, defaults to the asking agent's own team.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub team: Option<String>,
    /// When present, replaces the team's org with this definition.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub org: Option<TeamOrg>,
}

/// Answer to `POST /v1/agent/org`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum AgentOrgAnswer {
    Ok { org: TeamOrg, updated: bool },
    Refused { why: String },
}

/// Request for `POST /v1/agent/decide`: a worker's designated manager (or top-level lead) answers a worker's
/// pending tool question or approval request so it does not stall waiting on the user's phone.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecideRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<crate::peer::local::Sender>,
    pub id: String,
    #[serde(default)]
    pub allow: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub answer: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub picks: Vec<String>,
}

/// Answer to `POST /v1/agent/decide`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum DecideAnswer {
    Done { worker: String, summary: String },
    Refused { why: String },
}

/// Normalize a name for case-insensitive comparison.
fn norm(s: &str) -> String {
    s.trim().to_lowercase()
}

/// Strip an optional `<computer>/` prefix from an agent reference.
fn strip_computer(s: &str) -> &str {
    s.rsplit_once('/').map_or(s, |(_, agent)| agent).trim()
}

/// Strip a leading `<team> ` prefix from a full callsign when present.
pub fn short_callsign<'a>(callsign: &'a str, team: &str) -> &'a str {
    let c = callsign.trim();
    let t = team.trim();
    if t.is_empty() || c.len() <= t.len() {
        return c;
    }
    let prefix = &c[..t.len()];
    if prefix.eq_ignore_ascii_case(t) {
        let rest = &c[t.len()..];
        if let Some(after) = rest.strip_prefix(" · ").or_else(|| rest.strip_prefix(' ')) {
            let after = after.trim();
            if !after.is_empty() {
                return after;
            }
        }
    }
    c
}

/// Whether `target` (an entry in `OrgAgent.name`, `reports_to`, or `can_talk_to`) names `agent`.
pub fn matches_agent(target: &str, agent: &AgentRef<'_>) -> bool {
    let want = norm(strip_computer(target));
    if want.is_empty() {
        return false;
    }
    if !agent.id.is_empty() && norm(agent.id) == want {
        return true;
    }
    if agent.defined_as.is_some_and(|d| norm(d) == want) {
        return true;
    }
    if !agent.callsign.is_empty() && norm(agent.callsign) == want {
        return true;
    }
    if !agent.short_name.is_empty() && norm(agent.short_name) == want {
        return true;
    }
    let stripped = short_callsign(agent.callsign, agent.team);
    !stripped.is_empty() && norm(stripped) == want
}

impl TeamOrg {
    /// Clean whitespace, drop empty entries, and deduplicate lists while preserving order.
    pub fn normalized(mut self) -> Self {
        self.team = self.team.trim().to_string();
        self.default_group = self.default_group.map(|g| g.trim().to_string()).filter(|g| !g.is_empty());
        let dedup = |items: Vec<String>| -> Vec<String> {
            let mut out: Vec<String> = Vec::new();
            for item in items.into_iter().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
                if !out.iter().any(|have| have.eq_ignore_ascii_case(&item)) {
                    out.push(item);
                }
            }
            out
        };
        let mut groups: Vec<OrgGroup> = Vec::new();
        for mut g in self.groups {
            g.name = g.name.trim().to_string();
            if g.name.is_empty() || groups.iter().any(|have| have.name.eq_ignore_ascii_case(&g.name)) {
                continue;
            }
            g.role = g.role.trim().to_string();
            g.reports_to = g.reports_to.map(|r| r.trim().to_string()).filter(|r| !r.is_empty());
            g.can_talk_to = dedup(g.can_talk_to);
            groups.push(g);
        }
        self.groups = groups;
        let mut agents: Vec<OrgAgent> = Vec::new();
        for mut a in self.agents {
            a.name = a.name.trim().to_string();
            if a.name.is_empty() || agents.iter().any(|have| have.name.eq_ignore_ascii_case(&a.name)) {
                continue;
            }
            a.role = a.role.trim().to_string();
            a.group = a.group.map(|g| g.trim().to_string()).filter(|g| !g.is_empty());
            a.reports_to = a.reports_to.map(|r| r.trim().to_string()).filter(|r| !r.is_empty());
            a.can_talk_to = dedup(a.can_talk_to);
            agents.push(a);
        }
        self.agents = agents;
        self
    }

    /// Validate that the org definition is well-formed (team non-empty, references valid).
    pub fn validate(&self) -> Result<(), String> {
        if self.team.trim().is_empty() {
            return Err("team name cannot be empty".into());
        }
        if let Some(def) = self.default_group.as_deref().map(str::trim).filter(|s| !s.is_empty())
            && !self.groups.iter().any(|g| g.name.eq_ignore_ascii_case(def))
        {
            return Err(format!("default_group \"{def}\" is not in groups"));
        }
        for a in &self.agents {
            if let Some(g) = a.group.as_deref().map(str::trim).filter(|s| !s.is_empty())
                && !self.groups.iter().any(|have| have.name.eq_ignore_ascii_case(g))
            {
                return Err(format!("agent \"{}\" references unknown group \"{g}\"", a.name));
            }
        }
        Ok(())
    }

    /// True when the org has no groups, no agents, and no default group.
    pub fn is_empty(&self) -> bool {
        self.default_group.is_none() && self.groups.is_empty() && self.agents.is_empty()
    }

    /// Find a group by name (case-insensitive).
    pub fn group(&self, name: &str) -> Option<&OrgGroup> {
        self.groups.iter().find(|g| g.name.eq_ignore_ascii_case(name.trim()))
    }

    /// Resolve the effective org policy for `agent` (assumed to belong to `self.team`).
    pub fn resolve(&self, agent: &AgentRef<'_>) -> Resolved {
        let entry = self.agents.iter().find(|a| matches_agent(&a.name, agent));
        let group_name = entry
            .and_then(|a| a.group.as_deref())
            .or_else(|| entry.is_none().then_some(self.default_group.as_deref()).flatten());
        let group = group_name.and_then(|name| self.group(name));

        let reports_to = entry
            .and_then(|a| a.reports_to.clone())
            .or_else(|| group.and_then(|g| g.reports_to.clone()))
            // Never report to oneself (e.g. if a lead's name wasn't listed in `agents` yet).
            .filter(|lead| !matches_agent(lead, agent));

        let mut can_talk_to: Vec<String> = Vec::new();
        let mut push = |target: &str| {
            let t = target.trim();
            if !t.is_empty() && !can_talk_to.iter().any(|have| have.eq_ignore_ascii_case(t)) {
                can_talk_to.push(t.to_string());
            }
        };
        if let Some(lead) = &reports_to {
            push(lead);
        }
        if let Some(g) = group {
            for t in &g.can_talk_to {
                push(t);
            }
        }
        if let Some(a) = entry {
            for t in &a.can_talk_to {
                push(t);
            }
        }

        let can_ping_user = match (entry.and_then(|a| a.can_ping_user), group) {
            (Some(v), _) => v,
            (None, Some(g)) => g.can_ping_user,
            (None, None) => reports_to.is_none(),
        };

        let role = entry
            .map(|a| a.role.as_str())
            .filter(|r| !r.trim().is_empty())
            .or_else(|| group.map(|g| g.role.as_str()).filter(|r| !r.trim().is_empty()))
            .unwrap_or("")
            .trim()
            .to_string();

        let restricted = !can_ping_user || reports_to.is_some() || !can_talk_to.is_empty();

        Resolved {
            role,
            group: group.map(|g| g.name.clone()),
            reports_to,
            can_talk_to,
            can_ping_user,
            restricted,
        }
    }

    /// Whether `from` (resolved as `from_res`) is allowed to message `to` (resolved as `to_res`, with
    /// optional `to_group` when `to` is in this team).
    ///
    /// Rules:
    /// - Unrestricted agents may talk to any other unrestricted agent.
    /// - A restricted agent may talk to:
    ///   1. Its `reports_to` lead,
    ///   2. Anyone matching an entry in its `can_talk_to` (by agent name/id/callsign OR by `to`'s group name),
    ///   3. Any direct report (`to` reports to `from`).
    /// - An unrestricted agent may talk to a restricted agent when:
    ///   1. `from` is `to`'s `reports_to` lead, OR
    ///   2. `from` is listed in `to`'s `can_talk_to` (symmetric channel so specialists like `quality`
    ///      can initiate messages to `workers` as well as reply), OR
    ///   3. `from` belongs to a group listed in `to`'s `can_talk_to`.
    pub fn may_message(
        from: &AgentRef<'_>,
        from_res: &Resolved,
        to: &AgentRef<'_>,
        to_res: &Resolved,
    ) -> bool {
        let matches_list = |list: &[String], target: &AgentRef<'_>, target_res: &Resolved| {
            list.iter().any(|entry| {
                matches_agent(entry, target)
                    || target_res.group.as_deref().is_some_and(|g| g.eq_ignore_ascii_case(entry.trim()))
            })
        };
        let from_is_to_lead = to_res.reports_to.as_deref().is_some_and(|lead| matches_agent(lead, from));
        let to_is_from_lead = from_res.reports_to.as_deref().is_some_and(|lead| matches_agent(lead, to));
        if from_is_to_lead || to_is_from_lead {
            return true;
        }
        if !from_res.restricted && !to_res.restricted {
            return true;
        }
        if from_res.restricted && !to_res.restricted {
            return matches_list(&from_res.can_talk_to, to, to_res);
        }
        if !from_res.restricted && to_res.restricted {
            return matches_list(&to_res.can_talk_to, from, from_res);
        }
        // Both restricted: allowed when either explicitly lists the other (or the other's group).
        matches_list(&from_res.can_talk_to, to, to_res) && matches_list(&to_res.can_talk_to, from, from_res)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_org() -> TeamOrg {
        TeamOrg {
            team: "shop".into(),
            default_group: Some("builders".into()),
            groups: vec![OrgGroup {
                name: "builders".into(),
                role: "Builds individual modules".into(),
                reports_to: Some("lead".into()),
                can_talk_to: vec!["lead".into(), "quality".into(), "devices".into()],
                can_ping_user: false,
            }],
            agents: vec![
                OrgAgent { name: "lead".into(), role: "Coordinates builders".into(), can_ping_user: Some(true), ..Default::default() },
                OrgAgent { name: "quality".into(), role: "Reviews quality".into(), can_ping_user: Some(true), ..Default::default() },
                OrgAgent { name: "devices".into(), role: "Manages test hardware".into(), can_ping_user: Some(true), ..Default::default() },
            ],
        }
    }

    fn agent<'a>(id: &'a str, callsign: &'a str, short: &'a str, team: &'a str) -> AgentRef<'a> {
        AgentRef { id, defined_as: None, callsign, short_name: short, team }
    }

    #[test]
    fn default_group_applies_to_unlisted_agents_and_enforces_channels() {
        let org = sample_org();
        let lead = agent("a1", "shop lead", "lead", "shop");
        let quality = agent("a2", "shop quality", "quality", "shop");
        let devices = agent("a3", "shop devices", "devices", "shop");
        let w1 = agent("w1", "shop alpha", "alpha", "shop");
        let w2 = agent("w2", "shop beta", "beta", "shop");
        let outsider = agent("o1", "other ops", "ops", "other");

        let r_lead = org.resolve(&lead);
        let r_quality = org.resolve(&quality);
        let r_devices = org.resolve(&devices);
        let r_w1 = org.resolve(&w1);
        let r_w2 = org.resolve(&w2);
        let r_out = Resolved::default();

        assert!(r_lead.can_ping_user && !r_lead.restricted && r_lead.reports_to.is_none());
        assert!(!r_w1.can_ping_user && r_w1.restricted);
        assert_eq!(r_w1.reports_to.as_deref(), Some("lead"));
        assert_eq!(r_w1.group.as_deref(), Some("builders"));
        assert_eq!(r_w1.role, "Builds individual modules");

        // Worker can talk to lead, quality, and devices (both ways)
        assert!(TeamOrg::may_message(&w1, &r_w1, &lead, &r_lead));
        assert!(TeamOrg::may_message(&lead, &r_lead, &w1, &r_w1));
        assert!(TeamOrg::may_message(&w1, &r_w1, &quality, &r_quality));
        assert!(TeamOrg::may_message(&quality, &r_quality, &w1, &r_w1));
        assert!(TeamOrg::may_message(&w1, &r_w1, &devices, &r_devices));
        assert!(TeamOrg::may_message(&devices, &r_devices, &w1, &r_w1));

        // Worker cannot talk to sibling worker or outsider in another team
        assert!(!TeamOrg::may_message(&w1, &r_w1, &w2, &r_w2));
        assert!(!TeamOrg::may_message(&w1, &r_w1, &outsider, &r_out));
        assert!(!TeamOrg::may_message(&outsider, &r_out, &w1, &r_w1));

        // Top-level agents can still talk to other top-level agents freely
        assert!(TeamOrg::may_message(&lead, &r_lead, &outsider, &r_out));
    }

    #[test]
    fn validation_catches_unknown_groups_and_normalization_cleans_duplicates() {
        let bad = TeamOrg { team: "shop".into(), default_group: Some("missing".into()), ..Default::default() };
        assert!(bad.validate().is_err());

        let messy = TeamOrg {
            team: " shop ".into(),
            default_group: Some(" builders ".into()),
            groups: vec![OrgGroup {
                name: " builders ".into(),
                role: " builds ".into(),
                reports_to: Some(" lead ".into()),
                can_talk_to: vec!["lead".into(), "Lead".into(), " ".into(), "quality".into()],
                can_ping_user: false,
            }],
            agents: vec![],
        }
        .normalized();
        assert!(messy.validate().is_ok());
        assert_eq!(messy.team, "shop");
        assert_eq!(messy.groups[0].can_talk_to, ["lead", "quality"]);
    }

    #[test]
    fn short_callsign_strips_team_prefix_case_insensitively() {
        assert_eq!(short_callsign("shop devices", "shop"), "devices");
        assert_eq!(short_callsign("Shop · Devices", "shop"), "Devices");
        assert_eq!(short_callsign("devices", "shop"), "devices");
    }
}
