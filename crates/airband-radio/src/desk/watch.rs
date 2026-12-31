//! Compact Apple Watch snapshot, smart wrist truncation, Double Tap safety classification, and direct
//! watch actions (single-agent poke, text/quick-chip reply, and Walkie-Talkie PCM transcription) without
//! disturbing what chat the user is looking at on the phone.
use super::*;
use serde::{Deserialize, Serialize};

/// Schema version of [`WatchSnapshot`] sent between the iPhone companion bridge and the watchOS app.
const WATCH_SCHEMA: u32 = 1;
/// Maximum cards included in one Watch snapshot (open asks first, then stalled agents, then latest updates).
const MAX_CARDS: usize = 12;
/// Maximum live agents listed on the Watch for Walkie-Talkie and per-agent Poke/Stop.
const MAX_AGENTS: usize = 24;
/// Character budget for a permission card's above-the-fold wrist preview.
const PERMISSION_LIMIT: usize = 110;
/// Character budget for a question card's above-the-fold wrist preview.
const QUESTION_LIMIT: usize = 145;
/// Character budget for an update or stalled card's above-the-fold wrist preview.
const UPDATE_LIMIT: usize = 140;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum WatchCardKind {
    Permission,
    Question,
    Stalled,
    Update,
}

/// Primary action bound to watchOS Double Tap (`.handGestureShortcut(.primaryAction)`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum WatchDoubleTap {
    /// Approve this permission once (never Always Allow).
    Allow,
    /// Risky or wide-access permission: require an explicit screen tap instead of instant Double Tap.
    Confirm,
    /// Select the recommended option by index.
    Option { index: u32 },
    /// Leave the decision to the agent ("Your call").
    YourCall,
    /// Open Walkie-Talkie / reply addressed directly to this card's agent or question.
    Reply,
    /// Poke this stalled agent to keep going.
    Poke,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct WatchCard {
    pub id: String,
    pub agent_id: String,
    pub callsign: String,
    pub badge: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colour: Option<u8>,
    pub kind: WatchCardKind,
    /// Layer 1: concise above-the-fold summary (action-first for permissions, question-first for questions,
    /// sentence-clipped for updates — never broken mid-word or mid-bullet).
    pub preview: String,
    /// Layer 2: full cleaned short summary for Digital Crown scrolling and Read Aloud.
    pub full_short: String,
    /// True when `preview` omitted part of `full_short`.
    pub truncated: bool,
    /// Layer 3: true when the tower holds a longer detailed message (`long == true`) to open on iPhone via Handoff.
    pub has_more_on_phone: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recommended: Option<u32>,
    #[serde(default)]
    pub multiple: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub always_label: Option<String>,
    pub double_tap: WatchDoubleTap,
    pub at: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct WatchWhoGuess {
    pub id: String,
    pub callsign: String,
    pub badge: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colour: Option<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct WatchWhoFor {
    pub text: String,
    pub all: bool,
    pub guesses: Vec<WatchWhoGuess>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct WatchAgent {
    pub id: String,
    pub callsign: String,
    pub badge: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colour: Option<u8>,
    pub state: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doing: Option<String>,
    pub subagents: u32,
    pub reaches: bool,
    pub can_stop: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct WatchSnapshot {
    pub v: u32,
    pub online: bool,
    pub paired: bool,
    pub calling: bool,
    pub poking: String,
    pub stalled_count: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asking: Option<WatchWhoFor>,
    pub cards: Vec<WatchCard>,
    pub agents: Vec<WatchAgent>,
    pub updated_at: u64,
}

#[uniffi::export]
impl Desk {
    /// Compact JSON snapshot for the Apple Watch companion app (`WatchSnapshot` v1).
    pub fn watch_snapshot_json(&self) -> String {
        let snap = {
            let state = self.shared.state.lock().unwrap();
            build_snapshot(&state)
        };
        serde_json::to_string(&snap).unwrap_or_else(|_| "{}".into())
    }

    /// Poke a single agent directly from the Watch without altering what chat the phone is looking at.
    pub fn watch_poke_agent(&self, agent_id: String) {
        let target = {
            let mut state = self.shared.state.lock().unwrap();
            let found = state.computers.iter().find_map(|s| {
                s.agents
                    .iter()
                    .find(|a| a.id == agent_id && !a.archived && a.reaches)
                    .map(|a| (s.radio.clone(), a.callsign.clone()))
            });
            let Some((radio, callsign)) = found else { return };
            let id = random_hex(12);
            let label = super::poke::line(&[callsign]);
            state.poke = Some(super::poke::Poke { ids: vec![id.clone()] });
            (radio, id, label)
        };
        let (radio, id, label) = target;
        radio.queue_as(
            Outgoing { id, to: vec![agent_id], label: Some(label), ..Outgoing::of(airband_core::routing::KEEP_GOING.into()) },
            Carry::Nothing,
        );
        self.shared.host.changed();
    }

    /// Send text or a quick-reply chip from the Watch directly to a question (`re`), an agent (`agent`), or
    /// through the normal router when neither is set, without disturbing the phone's current focus.
    pub fn watch_send_text(&self, text: String, re: Option<String>, agent: Option<String>) -> bool {
        let trimmed = text.trim().to_string();
        if trimmed.is_empty() {
            return false;
        }
        if let Some(message_id) = re
            && self.answer(message_id, trimmed.clone()).is_ok()
        {
            return true;
        }
        let kept = super::deliver(&self.shared, trimmed, None, None, None, agent, None, None, None);
        self.shared.host.changed();
        kept.is_none()
    }

    /// Accept a 16 kHz mono 16-bit PCM recording from the Apple Watch Walkie-Talkie, save it as a take, and
    /// transcribe + deliver it via Airband's configured speech engine (with automatic offline retry).
    pub fn watch_send_audio(&self, pcm16: Vec<u8>, re: Option<String>, agent: Option<String>) -> bool {
        let aim = crate::takes::Aim { re, room: None, agent, began: None };
        let Some(id) = self.shared.senses.takes.keep_pcm(&pcm16, aim.clone()) else {
            return false;
        };
        if let crate::takes::Again::Hear { aim } = self.shared.senses.takes.again(&id, false) {
            let shared = self.shared.clone();
            thread::spawn(move || super::takes::hear_and_send(&shared, &id, aim));
        }
        self.shared.host.changed();
        true
    }
}

fn build_snapshot(state: &State) -> WatchSnapshot {
    let all = state.merged();
    let everyone = state.everyone();
    let top_agents: Vec<&ChatAgent> = everyone
        .iter()
        .copied()
        .filter(|a| !a.archived && !a.hidden && a.reports_to.is_none())
        .collect();

    let colour_of = |agent_id: Option<&str>, fallback_room: &str| -> Option<u8> {
        let room = agent_id
            .and_then(|id| everyone.iter().find(|a| a.id == id))
            .map(|a| a.room.as_str())
            .unwrap_or(fallback_room);
        state.colour(room)
    };

    let mut cards: Vec<WatchCard> = Vec::new();
    let mut covered_agents: HashSet<String> = HashSet::new();

    // 1. Open permissions and questions waiting on the user, newest first.
    for m in all.iter().rev() {
        if cards.len() >= MAX_CARDS {
            break;
        }
        if !m.needs_you || !state.is_open(&m.id) || state.answered.contains(&m.id) {
            continue;
        }
        let agent_id = m.agent.clone().unwrap_or_default();
        if !agent_id.is_empty() && everyone.iter().any(|a| a.id == agent_id && (a.archived || a.hidden)) {
            continue;
        }
        let kind = if m.permission { WatchCardKind::Permission } else { WatchCardKind::Question };
        let call_summary = m.call.as_ref().and_then(|c| c.sentence.as_deref()).filter(|s| !s.is_empty());
        let (preview, full_short, truncated) = wrist_preview(kind, &m.text, call_summary);
        let double_tap = classify_double_tap(kind, m, &preview, &full_short);
        if !agent_id.is_empty() {
            covered_agents.insert(agent_id.clone());
        }
        cards.push(WatchCard {
            id: m.id.clone(),
            agent_id: agent_id.clone(),
            callsign: m.from.clone(),
            badge: m.badge.clone(),
            colour: colour_of((!agent_id.is_empty()).then_some(agent_id.as_str()), &m.room),
            kind,
            preview,
            full_short,
            truncated,
            has_more_on_phone: m.long,
            options: m.options.clone(),
            recommended: m.recommended,
            multiple: m.multiple,
            always_label: m.always.clone(),
            double_tap,
            at: m.at,
        });
    }

    // 2. Stalled top-level agents that don't already have an open permission/question card.
    let stalled_agents: Vec<&ChatAgent> = top_agents
        .iter()
        .copied()
        .filter(|a| a.state == AgentState::Stalled && a.reaches)
        .collect();
    let stalled_count = stalled_agents.len() as u32;
    for a in &stalled_agents {
        if cards.len() >= MAX_CARDS {
            break;
        }
        if !covered_agents.insert(a.id.clone()) {
            continue;
        }
        let latest = all.iter().rev().find(|m| !m.his && m.agent.as_deref() == Some(a.id.as_str()));
        let raw = latest.map(|m| m.text.as_str()).unwrap_or("Stopped without finishing.");
        let (preview, full_short, truncated) = wrist_preview(WatchCardKind::Stalled, raw, None);
        cards.push(WatchCard {
            id: latest.map(|m| m.id.clone()).unwrap_or_else(|| format!("stalled:{}", a.id)),
            agent_id: a.id.clone(),
            callsign: a.callsign.clone(),
            badge: a.badge.clone(),
            colour: state.colour(&a.room),
            kind: WatchCardKind::Stalled,
            preview,
            full_short,
            truncated,
            has_more_on_phone: latest.is_some_and(|m| m.long),
            options: Vec::new(),
            recommended: None,
            multiple: false,
            always_label: None,
            double_tap: WatchDoubleTap::Poke,
            at: latest.map(|m| m.at).unwrap_or(0),
        });
    }

    // 3. Recent non-waiting agent updates (at most one newest card per agent) so the wrist still shows
    // fresh context and allows 1-tap reply / read aloud when nothing is actively waiting.
    for m in all.iter().rev() {
        if cards.len() >= MAX_CARDS {
            break;
        }
        if m.his || m.fyi || m.needs_you || m.text.trim().is_empty() {
            continue;
        }
        let Some(agent_id) = m.agent.as_ref() else { continue };
        let Some(a) = top_agents.iter().find(|x| x.id == *agent_id) else { continue };
        if !covered_agents.insert(agent_id.clone()) {
            continue;
        }
        let (preview, full_short, truncated) = wrist_preview(WatchCardKind::Update, &m.text, None);
        cards.push(WatchCard {
            id: m.id.clone(),
            agent_id: a.id.clone(),
            callsign: a.callsign.clone(),
            badge: a.badge.clone(),
            colour: state.colour(&a.room),
            kind: WatchCardKind::Update,
            preview,
            full_short,
            truncated,
            has_more_on_phone: m.long,
            options: Vec::new(),
            recommended: None,
            multiple: false,
            always_label: None,
            double_tap: WatchDoubleTap::Reply,
            at: m.at,
        });
    }

    let asking = state.asking.as_ref().map(|ask| {
        let guesses = if ask.guesses.is_empty() {
            top_agents
                .iter()
                .take(6)
                .map(|a| WatchWhoGuess { id: a.id.clone(), callsign: a.callsign.clone(), badge: a.badge.clone(), colour: state.colour(&a.room) })
                .collect()
        } else {
            ask.guesses
                .iter()
                .filter_map(|id| everyone.iter().find(|a| a.id == *id))
                .map(|a| WatchWhoGuess { id: a.id.clone(), callsign: a.callsign.clone(), badge: a.badge.clone(), colour: state.colour(&a.room) })
                .collect()
        };
        let (snippet, _, _) = wrist_preview(WatchCardKind::Update, &ask.message.text, None);
        WatchWhoFor { text: snippet, all: ask.all, guesses }
    });

    let mut sorted_agents = top_agents;
    sorted_agents.sort_by_key(|a| match a.state {
        AgentState::Asking => 0u8,
        AgentState::Stalled => 1,
        AgentState::Working => 2,
        AgentState::Idle => 3,
    });
    let agents: Vec<WatchAgent> = sorted_agents
        .into_iter()
        .take(MAX_AGENTS)
        .map(|a| WatchAgent {
            id: a.id.clone(),
            callsign: a.callsign.clone(),
            badge: a.badge.clone(),
            colour: state.colour(&a.room),
            state: match a.state {
                AgentState::Asking => "asking",
                AgentState::Stalled => "stalled",
                AgentState::Working => "working",
                AgentState::Idle => "idle",
            }
            .into(),
            doing: a.doing.as_deref().map(|d| clip_clean(d, 64).0),
            subagents: a.subagents,
            reaches: a.reaches,
            can_stop: a.stops == Some(true) && a.state == AgentState::Working,
        })
        .collect();

    let poking = match super::poke::poking(state) {
        Some(DeskPoking::Sending) => "sending",
        Some(DeskPoking::Done) => "done",
        Some(DeskPoking::Failed { .. }) => "failed",
        None => "idle",
    }
    .into();

    WatchSnapshot {
        v: WATCH_SCHEMA,
        online: state.computers.iter().any(|s| s.online),
        paired: !state.computers.is_empty(),
        calling: state.calling,
        poking,
        stalled_count,
        asking,
        cards,
        agents,
        updated_at: now_ms(),
    }
}

/// Build `(preview, full_short, truncated)` tailored for a watch screen so long agent replies never break
/// mid-word or hide the actual question/command beneath paragraphs of reasoning.
pub(crate) fn wrist_preview(kind: WatchCardKind, raw: &str, call_summary: Option<&str>) -> (String, String, bool) {
    let full = clean_wrist_text(raw);
    match kind {
        WatchCardKind::Permission => {
            let source = call_summary.map(clean_wrist_text).filter(|s| !s.is_empty()).unwrap_or_else(|| full.clone());
            let (preview, clipped) = clip_clean(&source, PERMISSION_LIMIT);
            let truncated = clipped || preview != full;
            (preview, if full.is_empty() { source } else { full }, truncated)
        }
        WatchCardKind::Question => {
            if full.chars().count() <= QUESTION_LIMIT {
                return (full.clone(), full, false);
            }
            let sentences = split_sentences(&full);
            if let Some(q_idx) = sentences.iter().rposition(|s| s.ends_with('?')) {
                let question = &sentences[q_idx];
                // If there is a concise lead-in right before the question and both fit together, show both.
                if q_idx > 0 {
                    let lead = &sentences[0];
                    let combined = format!("{lead} {question}");
                    if combined.chars().count() <= QUESTION_LIMIT {
                        let truncated = combined != full;
                        return (combined, full, truncated);
                    }
                }
                let (q_preview, _) = clip_clean(question, QUESTION_LIMIT);
                return (q_preview, full, true);
            }
            let (preview, clipped) = clip_sentences(&full, QUESTION_LIMIT);
            (preview, full, clipped)
        }
        WatchCardKind::Stalled | WatchCardKind::Update => {
            let (preview, clipped) = clip_sentences(&full, UPDATE_LIMIT);
            (preview, full, clipped)
        }
    }
}

/// Strip raw markdown symbols and bullet prefixes into clean, compact plain text for a watch display.
fn clean_wrist_text(raw: &str) -> String {
    let mut lines: Vec<String> = Vec::new();
    for line in raw.lines() {
        let mut s = line.trim();
        if s.is_empty() {
            continue;
        }
        // Strip markdown headings (#, ##, ###)
        while let Some(rest) = s.strip_prefix('#') {
            s = rest.trim_start();
        }
        // Strip list bullet prefixes (-, *, •, numbered "1. ")
        if let Some(rest) = s.strip_prefix("- ").or_else(|| s.strip_prefix("* ")).or_else(|| s.strip_prefix("• ")) {
            s = rest.trim_start();
        } else {
            let digits = s.bytes().take_while(|b| b.is_ascii_digit()).count();
            if digits > 0
                && digits <= 3
                && let Some(rest) = s[digits..].strip_prefix(". ").or_else(|| s[digits..].strip_prefix(") "))
            {
                s = rest.trim_start();
            }
        }
        let cleaned = strip_inline_markdown(s);
        let collapsed: String = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
        if !collapsed.is_empty() {
            lines.push(collapsed);
        }
    }
    let mut out = String::new();
    for (i, line) in lines.iter().enumerate() {
        if i > 0 {
            if out.ends_with(['.', '!', '?', ':', ';']) {
                out.push(' ');
            } else {
                out.push_str(" · ");
            }
        }
        out.push_str(line);
    }
    out
}

fn strip_inline_markdown(s: &str) -> String {
    // Strip markdown links `[label](url)` -> `label`, plus bold/code markers `**`, `__`, `` ` ``.
    let mut out = String::with_capacity(s.len());
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '['
            && let Some(close_b) = chars[i + 1..].iter().position(|&c| c == ']').map(|p| i + 1 + p)
            && close_b + 1 < chars.len()
            && chars[close_b + 1] == '('
            && let Some(close_p) = chars[close_b + 2..].iter().position(|&c| c == ')').map(|p| close_b + 2 + p)
        {
            for &c in &chars[i + 1..close_b] {
                out.push(c);
            }
            i = close_p + 1;
            continue;
        }
        if i + 1 < chars.len() && ((chars[i] == '*' && chars[i + 1] == '*') || (chars[i] == '_' && chars[i + 1] == '_')) {
            i += 2;
            continue;
        }
        if chars[i] == '`' {
            i += 1;
            continue;
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

fn split_sentences(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let chars: Vec<char> = text.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        cur.push(c);
        let next_is_break = chars.get(i + 1).is_none_or(|n| n.is_whitespace());
        if matches!(c, '.' | '!' | '?') && next_is_break {
            let trimmed = cur.trim();
            if !trimmed.is_empty() {
                out.push(trimmed.to_string());
            }
            cur.clear();
        }
    }
    let tail = cur.trim();
    if !tail.is_empty() {
        out.push(tail.to_string());
    }
    out
}

/// Take whole sentences up to `limit` chars; if even the first sentence exceeds `limit`, clip cleanly at a
/// clause or word boundary with `…`.
fn clip_sentences(text: &str, limit: usize) -> (String, bool) {
    if text.chars().count() <= limit {
        return (text.to_string(), false);
    }
    let sentences = split_sentences(text);
    let mut acc = String::new();
    for s in &sentences {
        let candidate = if acc.is_empty() { s.clone() } else { format!("{acc} {s}") };
        if candidate.chars().count() <= limit {
            acc = candidate;
        } else {
            break;
        }
    }
    if !acc.is_empty() {
        return (acc, true);
    }
    clip_clean(text, limit)
}

/// Clip at a clean clause or word boundary (never mid-word) and append `…`.
fn clip_clean(text: &str, limit: usize) -> (String, bool) {
    if text.chars().count() <= limit {
        return (text.to_string(), false);
    }
    let target = limit.saturating_sub(1);
    let prefix: String = text.chars().take(target).collect();
    let cut = prefix
        .rfind(|c: char| c.is_whitespace())
        .filter(|&idx| idx >= prefix.len() / 2)
        .unwrap_or(prefix.len());
    let head = prefix[..cut].trim_end_matches(|c: char| c.is_whitespace() || matches!(c, ',' | ';' | ':' | '-' | '·'));
    (format!("{head}\u{2026}"), true)
}

fn classify_double_tap(kind: WatchCardKind, m: &ChatMessage, preview: &str, full_short: &str) -> WatchDoubleTap {
    match kind {
        WatchCardKind::Permission => {
            if is_risky_permission(preview) || is_risky_permission(full_short) {
                WatchDoubleTap::Confirm
            } else {
                WatchDoubleTap::Allow
            }
        }
        WatchCardKind::Question => {
            if let Some(rec) = m.recommended
                && (rec as usize) < m.options.len()
            {
                return WatchDoubleTap::Option { index: rec };
            }
            if !m.options.is_empty() && !m.multiple {
                WatchDoubleTap::YourCall
            } else {
                WatchDoubleTap::Reply
            }
        }
        WatchCardKind::Stalled => WatchDoubleTap::Poke,
        WatchCardKind::Update => WatchDoubleTap::Reply,
    }
}

/// Guard watchOS Double Tap against accidental wrist-flick approval of destructive or sensitive actions.
pub(crate) fn is_risky_permission(text: &str) -> bool {
    let low = text.to_ascii_lowercase();
    const RISKY: &[&str] = &[
        "rm -rf",
        "rm -fr",
        "reset --hard",
        "push --force",
        "push -f ",
        "force-push",
        "force push",
        "drop table",
        "drop database",
        "truncate table",
        "mkfs",
        "dd if=",
        "sudo ",
        "chmod 777",
        "full access",
        "bypass",
        "delete all",
        "destroy",
        "send secret",
        "secret file",
    ];
    RISKY.iter().any(|p| low.contains(p))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_question_leads_with_actual_question_sentence_instead_of_preamble() {
        let long = "I inspected all six migration files, reconciled the schema versions across staging and production, and verified that the legacy table has zero foreign keys pointing to it anymore. The rollback script also runs cleanly in a temporary database. Should I drop the old table now or keep it for one more release?";
        let (preview, full, truncated) = wrist_preview(WatchCardKind::Question, long, None);
        assert!(truncated);
        assert!(preview.contains("Should I drop the old table now or keep it for one more release?"), "preview was: {preview}");
        assert!(preview.chars().count() <= QUESTION_LIMIT);
        assert_eq!(full, long);
    }

    #[test]
    fn long_bulleted_update_strips_markdown_and_never_breaks_mid_word() {
        let raw = "## Summary\n- **Fixed** the `codex-acp` config option caching so `Plan` and `Speed` persist across restarts.\n- Verified `airband hold --menu` returns `Persistent` effort and `Ultrafast` speed.\n- All 2,192 workspace tests passed with zero failures.";
        let (preview, full, truncated) = wrist_preview(WatchCardKind::Update, raw, None);
        assert!(truncated);
        assert!(!preview.contains("**") && !preview.contains('`') && !preview.contains("##"));
        assert!(preview.chars().count() <= UPDATE_LIMIT);
        assert!(preview.ends_with('.') || preview.ends_with('\u{2026}'));
        assert!(full.contains("All 2,192 workspace tests passed"));
    }

    #[test]
    fn permission_double_tap_allows_safe_actions_and_requires_confirm_for_destructive_ones() {
        let mut safe = ChatMessage {
            id: "p1".into(),
            at: 1,
            his: false,
            from: "shop one".into(),
            badge: "S1".into(),
            to_agents: Vec::new(),
            group: "shop".into(),
            team: "shop".into(),
            room: "r1".into(),
            to: Vec::new(),
            needs_you: true,
            fyi: false,
            stalled: false,
            marks: Vec::new(),
            long: false,
            text: "run `cargo test -p airband-radio`".into(),
            queued: false,
            held_there: false,
            seen: None,
            options: Vec::new(),
            recommended: None,
            multiple: false,
            permission: true,
            always: Some("cargo test".into()),
            pictures: Vec::new(),
            files: Vec::new(),
            links: Vec::new(),
            agent: Some("a1".into()),
            station: None,
            computer_name: None,
            open: true,
            colour: None,
            read: None,
            own_session: false,
            answer_apart: false,
            news: false,
            sending: false,
            peer: None,
            writer: ChatWho::default(),
            reader: None,
            call: None,
            account: None,
            starts: Fold::Open,
            seq: 1,
        };
        assert_eq!(classify_double_tap(WatchCardKind::Permission, &safe, &safe.text, &safe.text), WatchDoubleTap::Allow);
        safe.text = "run `git push --force origin main`".into();
        assert_eq!(classify_double_tap(WatchCardKind::Permission, &safe, &safe.text, &safe.text), WatchDoubleTap::Confirm);
        safe.text = "run `rm -rf build/`".into();
        assert_eq!(classify_double_tap(WatchCardKind::Permission, &safe, &safe.text, &safe.text), WatchDoubleTap::Confirm);
    }

    #[test]
    fn snapshot_orders_open_asks_then_stalled_then_updates_and_poking_keeps_phone_focus() {
        let desk = Desk::through("", Arc::new(super::super::tests::Watching(std::sync::atomic::AtomicBool::new(true))), |_| Arc::default());
        let mut comp = super::super::tests::station("studio", 1, &[("shop 1", "shop"), ("shop 2", "shop"), ("back 1", "back")], Vec::new());
        comp.online = true;
        comp.agents[0].state = AgentState::Asking;
        comp.agents[1].state = AgentState::Stalled;
        comp.agents[2].state = AgentState::Idle;
        let q = ChatMessage {
            id: "q1".into(),
            at: 20,
            his: false,
            from: "shop 1".into(),
            badge: "S1".into(),
            to_agents: Vec::new(),
            group: "shop".into(),
            team: "shop".into(),
            room: String::new(),
            to: Vec::new(),
            needs_you: true,
            fyi: false,
            stalled: false,
            marks: Vec::new(),
            long: true,
            text: "Reviewed all options. Which build should go to TestFlight?".into(),
            queued: false,
            held_there: false,
            seen: None,
            options: vec!["iOS and Mac".into(), "iOS only".into()],
            recommended: Some(0),
            multiple: false,
            permission: false,
            always: None,
            pictures: Vec::new(),
            files: Vec::new(),
            links: Vec::new(),
            agent: Some("shop 1".into()),
            station: None,
            computer_name: None,
            open: true,
            colour: None,
            read: None,
            own_session: false,
            answer_apart: false,
            news: false,
            sending: false,
            peer: None,
            writer: ChatWho::default(),
            reader: None,
            call: None,
            account: None,
            starts: Fold::Open,
            seq: 2,
        };
        let u = ChatMessage { id: "u1".into(), at: 10, from: "back 1".into(), badge: "B1".into(), agent: Some("back 1".into()), needs_you: false, open: false, long: false, options: Vec::new(), recommended: None, text: "Finished the nightly sweep.".into(), ..q.clone() };
        comp.messages = vec![u, q];
        comp.open.insert("q1".into());
        let radio = comp.radio.clone();
        desk.shared.state.lock().unwrap().computers.push(comp);

        let snap: WatchSnapshot = serde_json::from_str(&desk.watch_snapshot_json()).unwrap();
        assert_eq!(snap.v, 1);
        assert_eq!(snap.stalled_count, 1);
        assert_eq!(snap.cards.len(), 3);
        assert_eq!((snap.cards[0].kind, &snap.cards[0].id), (WatchCardKind::Question, &"q1".to_string()));
        assert_eq!(snap.cards[0].double_tap, WatchDoubleTap::Option { index: 0 });
        assert!(snap.cards[0].has_more_on_phone);
        assert_eq!((snap.cards[1].kind, &snap.cards[1].agent_id), (WatchCardKind::Stalled, &"shop 2".to_string()));
        assert_eq!(snap.cards[1].double_tap, WatchDoubleTap::Poke);
        assert_eq!((snap.cards[2].kind, &snap.cards[2].agent_id), (WatchCardKind::Update, &"back 1".to_string()));

        // Watch poking shop 2 does not disturb the phone's focus (still looking at back 1).
        desk.look(None, Some("back 1".into()));
        desk.watch_poke_agent("shop 2".into());
        assert_eq!(desk.view().focus.agent.as_deref(), Some("back 1"));
        let sent = radio.unsent();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].to, ["shop 2"]);
        assert_eq!(sent[0].label.as_deref(), Some("Poked shop 2"));
    }
}
