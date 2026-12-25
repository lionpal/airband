//! His other computers: his phone introducing this one to another (a radio route), and agents here asking agents
//! there (agent routes, opened by the tower's own token). Neither is a route a peer key opens.
use super::*;
use airband_core::peer::Change;

/// The phone introduces this computer to another of his, or ends that. The pair's secret is kept as every secret
/// is, and never logged: the log names the pair by what both computers call it.
pub(super) async fn peer_change(State(app): State<Arc<App>>, Sent(change): Sent<at::Peer>) -> Answer<at::Peer> {
    match change {
        Change::Switch { on } => {
            app.settings.change(|cfg| cfg.peers_on = on).map_err(no)?;
            log(format!("messages between his computers turned {} from his phone", if on { "on" } else { "off" }));
        }
        // a radio from before agents always started agents: its switch is taken, and changes nothing
        Change::Starts { .. } => log("a radio sent the old switch for agents starting agents, which is always on now"),
        // a radio from before agent teams were always on: on turns on what it always did, messages between his
        // computers; off changes nothing (each agent is paused on its own, or all from the Agents page)
        Change::Engine { on } => {
            if on && !app.cfg().peers_on {
                app.settings.change(|cfg| cfg.peers_on = true).map_err(no)?;
                log("messages between his computers turned on, by an older phone's switch for agent teams");
            } else {
                log(format!("an older phone sent its switch for agent teams ({}), which are always on now", if on { "on" } else { "off" }));
            }
        }
        Change::Moves { on } => {
            app.settings.change(|cfg| cfg.peers_move = on).map_err(no)?;
            log(format!("giving sessions to his other computers turned {} from his phone", if on { "on" } else { "off" }));
        }
        Change::Approves { on } => {
            app.settings.change(|cfg| cfg.approve_all = on).map_err(no)?;
            log(format!("allowing every request for leave by itself turned {} from his phone", if on { "on" } else { "off" }));
            // what already waits is allowed now
            if on {
                let mut inner = app.change();
                if inner.allow_waiting() > 0 {
                    inner.tell();
                }
            }
        }
        Change::YourCalls { on } => {
            app.settings.change(|cfg| cfg.your_call_all = on).map_err(no)?;
            log(format!("leaving every question to the agent that asked it turned {} from his phone", if on { "on" } else { "off" }));
            // what already waits is answered now
            if on {
                crate::tower::route::your_calls(&app).await;
            }
        }
        // off, as it is until he turns it on: not introduced to anything
        Change::Introduce(_) if !app.cfg().peers_on => return Err(No(Shut::PeersOff.refusal())),
        Change::Introduce(intro) => {
            let pair = airband_core::peer::pair_of(&intro.secret).ok_or_else(|| bad("a pair's secret is 64 hex characters"))?;
            let name = intro.name.trim().to_string();
            if name.is_empty() {
                return Err(bad("the other computer has no name"));
            }
            let peer = config::Peer { name, side: intro.side, secret: intro.secret.into(), relay: intro.relay };
            app.settings
                .change(|cfg| {
                    // one pair with each other computer: introduced again, it has a new secret
                    cfg.peers.retain(|p| p.pair() != pair && !p.name.eq_ignore_ascii_case(&peer.name));
                    cfg.peers.push(peer);
                })
                .map_err(no)?;
            log(format!("introduced to another computer ({})", super::super::peers::tag(&pair)));
        }
        Change::Stop { pair } => {
            app.settings.change(|cfg| cfg.peers.retain(|p| p.pair() != pair)).map_err(no)?;
            log(format!("no longer linked to another computer ({})", super::super::peers::tag(&pair)));
        }
    }
    done()
}

/// An agent here sends a message to an agent on another of his computers: answered at once with its task.
pub(super) async fn agent_send(State(app): State<Arc<App>>, Sent(ask): Sent<agent::at::Send>) -> Answer<agent::at::Send> {
    // words, files or both: a message with files needs no words
    if ask.text.trim().is_empty() && ask.files.is_empty() {
        return Err(bad("there is nothing to send"));
    }
    Ok(Json(super::super::peers::send(&app, ask).await))
}

/// An agent here sends him files ([`crate::tower::sent`]).
pub(super) async fn agent_share(State(app): State<Arc<App>>, Sent(ask): Sent<agent::at::Share>) -> Answer<agent::at::Share> {
    if ask.files.is_empty() {
        return Err(bad("name at least one file to send"));
    }
    Ok(Json(super::super::sent::share(&app, ask).await))
}

/// Files to go back with the answer an agent here is writing to another agent's task
/// ([`crate::tower::peers::files`]).
pub(super) async fn agent_answer_files(State(app): State<Arc<App>>, Sent(ask): Sent<agent::at::AnswerFiles>) -> Answer<agent::at::AnswerFiles> {
    if ask.files.is_empty() {
        return Err(bad("name at least one file to send"));
    }
    Ok(Json(super::super::peers::files::answer_files(&app, ask).await))
}

/// The same sender resolution as peer delivery, without performing a send or reading any peer cards.
pub(super) async fn agent_caller(State(app): State<Arc<App>>, Sent(caller): Sent<agent::at::Caller>) -> Answer<agent::at::Caller> {
    Ok(Json(super::super::peers::sender(&app.read(), &caller).is_some()))
}

/// Whether the session asking is one the tower runs itself, or one an agent defined in memory runs in.
pub(super) async fn agent_managed(State(app): State<Arc<App>>, Sent(caller): Sent<agent::at::Managed>) -> Answer<agent::at::Managed> {
    let inner = app.read();
    let managed = super::super::peers::sender(&inner, &caller).is_some_and(|(id, ..)| {
        inner.defined_as.contains_key(id.as_str()) || inner.find(&id).is_some_and(|s| s.agent.deliver == Some(airband_core::agent::Deliver::Held))
    });
    Ok(Json(managed))
}

/// This computer and his other computers, and their agents.
pub(super) async fn agent_peers(State(app): State<Arc<App>>) -> Answer<agent::at::Peers> {
    Ok(Json(super::super::peers::list(&app, None).await))
}

/// The same, as the agent that asks sees them: not itself among this computer's agents.
pub(super) async fn agent_agents(State(app): State<Arc<App>>, Sent(asking): Sent<agent::at::Agents>) -> Answer<agent::at::Agents> {
    Ok(Json(super::super::peers::list(&app, Some(&asking)).await))
}

/// Bring a session here from another of his computers: answered once it runs here, or with why not.
pub(super) async fn agent_move(State(app): State<Arc<App>>, Sent(ask): Sent<agent::at::Move>) -> Answer<agent::at::Move> {
    Ok(Json(super::super::peers::moving::bring(&app, ask).await))
}

/// A task an agent here asked for, held open until it changes.
pub(super) async fn agent_task(State(app): State<Arc<App>>, Path(id): Path<String>, Ask(q): Ask<agent::at::Task>) -> Answer<agent::at::Task> {
    super::super::peers::view(&app, &id, q.wait).await.map(Json).ok_or(No(Refusal::Gone))
}

/// Cancel a task an agent here asked for.
pub(super) async fn agent_cancel(State(app): State<Arc<App>>, Path(id): Path<String>) -> Answer<agent::at::Cancel> {
    super::super::peers::cancel(&app, &id).await.map(Json).ok_or(No(Refusal::Gone))
}

/// An agent here manages another agent (stop, end, archive, hide, remove, rename, restart).
pub(super) async fn agent_manage(State(app): State<Arc<App>>, Sent(ask): Sent<agent::at::Manage>) -> Answer<agent::at::Manage> {
    Ok(Json(super::super::peers::manage(&app, ask).await))
}

/// MCP `tools/list` served by the running tower so long-lived sessions pick up new tools after updates.
pub(super) async fn agent_mcp_tools(State(app): State<Arc<App>>, Sent(caller): Sent<agent::at::McpTools>) -> Answer<agent::at::McpTools> {
    let (managed, can_interrupt) = {
        let inner = app.read();
        let session = super::super::peers::sender(&inner, &caller).and_then(|(id, ..)| inner.find(&id));
        let managed = caller.held.is_some() || session.is_some_and(|s| {
            inner.defined_as.contains_key(s.agent.id.as_str()) || s.agent.deliver == Some(airband_core::agent::Deliver::Held)
        });
        (managed, session.is_some_and(|s| s.can_interrupt))
    };
    Ok(Json(crate::mcp::tools_json(&app.cfg(), managed, can_interrupt)))
}

/// MCP `tools/call` executed by the running tower on behalf of the calling session.
pub(super) async fn agent_mcp_call(State(app): State<Arc<App>>, Sent(ask): Sent<agent::at::McpCall>) -> Answer<agent::at::McpCall> {
    use crate::mcp::peers as tools;
    use super::super::peers;
    use airband_core::peer::local::McpCalled;
    let cfg = app.cfg();
    // These tools already have the tower and the original caller. Going back
    // through localhost would serialize the entire directory before filtering.
    let result = match ask.name.as_str() {
        "list_agents" if cfg.peers_on => match tools::Search::parse(ask.arguments) {
            Ok(search) => {
                let list = peers::outbound::list_on(&app, Some(&ask.from), search.computer.as_deref(), search.details).await;
                search.result(list)
            }
            Err(e) => Err(e),
        },
        "send_to_agent" if cfg.peers_on => match tools::messages(&ask.from, ask.arguments) {
            Ok(mut sends) if sends.len() == 1 => tools::receipt(peers::send(&app, sends.remove(0)).await),
            // one message to several agents: all sent at once, each as its own task, and answered together
            Ok(sends) => {
                let going: Vec<_> = sends.into_iter().map(|send| {
                    let (app, to) = (app.clone(), send.to.to_string());
                    (to, tokio::spawn(async move { tools::receipt(peers::send(&app, send).await) }))
                }).collect();
                let mut came = Vec::with_capacity(going.len());
                for (to, sent) in going {
                    came.push((to, sent.await.unwrap_or_else(|e| Err(format!("the send did not finish: {e}")))));
                }
                tools::receipts(came)
            }
            Err(e) => Err(e),
        },
        _ => tokio::task::spawn_blocking(move || crate::mcp::call_as(&cfg, &ask.from, &ask.name, ask.arguments))
            .await.unwrap_or_else(|e| Err(format!("mcp call failed: {e}"))),
    };
    Ok(Json(match result {
        Ok(v) => McpCalled { text: v.to_string(), is_error: false },
        Err(text) => McpCalled { text, is_error: true },
    }))
}

#[tokio::test]
async fn mcp_directory_and_send_keep_the_callers_reporting_line() {
    use airband_core::peer::local::{McpCall, Sender};
    use serde_json::json;
    // No listening server. Both requests must use this tower directly.
    let app = super::tests::app_with("mcp-directory", json!({"station":"desk","peers_on":true}));
    let (lead, hidden) = {
        let mut inner = app.change();
        for id in ["worker", "lead", "other"] {
            inner.check_in(&airband_core::agent::Agent {
                cwd: Some(format!("/work/{id}")), ..crate::adapters::agent_with(id, "test")
            }).unwrap();
        }
        inner.defined_as.insert("lead".into(), "editor".into());
        inner.reporting.insert("worker".into(), crate::tower::state::Reporting { worker: "writer".into(), lead: "editor".into() });
        (inner.find("lead").unwrap().callsign.text(), inner.find("other").unwrap().callsign.text())
    };
    let call = |name: &str, arguments| agent_mcp_call(State(app.clone()), Sent(McpCall {
        from: Sender { agent: Some("worker".into()), held: None, ancestors: vec![] },
        name: name.into(), arguments,
    }));
    let listed = call("list_agents", json!({})).await.unwrap().0;
    assert!(!listed.is_error);
    let v: serde_json::Value = serde_json::from_str(&listed.text).unwrap();
    let agents = v["computers"][0]["agents"].as_array().unwrap();
    assert_eq!(agents.len(), 1);
    assert_eq!(agents[0]["callsign"], lead);
    assert!(agents[0].get("agent").is_none());
    let miss = call("send_to_agent", json!({"to":"desk/missing","text":"check"})).await.unwrap().0;
    assert!(miss.is_error && miss.text.contains(&lead) && !miss.text.contains(&hidden), "{}", miss.text);
}

/// A conversation between agents on his computers, whole, for his phone: gone when this computer has none of it.
pub(super) async fn peer_thread(State(app): State<Arc<App>>, Path(id): Path<String>) -> Answer<at::Thread> {
    super::super::peers::thread(&app, &id).filter(|t| !t.turns.is_empty()).map(Json).ok_or(No(Refusal::Gone))
}
