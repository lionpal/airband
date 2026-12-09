//! Codex can ask through an agent message while the turn continues. A desktop reply names
//! the original item and question index, even when it comes in a later turn.
use super::*;
use crate::adapters::{Answer, Asking};
use airband_core::agent::Asked;
use serde_json::json;
use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

#[derive(Clone)]
struct Question {
    agent: Agent,
    key: String,
    asked: Asked,
    open: Arc<AtomicBool>,
}

#[derive(Default)]
pub(super) struct Pending {
    questions: HashMap<String, Question>,
    asking: Arc<Mutex<Asking>>,
}

impl Pending {
    pub(super) fn observe(&mut self, agent: &Agent, turn: &Value) {
        self.read_items(agent, turn);
        let jobs = self
            .questions
            .iter()
            .filter(|(key, q)| q.agent.id == agent.id && !crate::lock::held(&self.asking).done(key))
            .map(|(key, q)| (key.clone(), q.clone()))
            .collect::<Vec<_>>();
        crate::adapters::put_each(&self.asking, jobs, ask);
    }

    fn read_items(&mut self, agent: &Agent, turn: &Value) {
        let items = turn["items"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default();
        let mut found = Vec::new();
        let mut answered = std::collections::HashSet::new();
        for item in items {
            if item["type"] == "userMessage" {
                for part in item["content"].as_array().into_iter().flatten() {
                    if let Some(replies) = part["text"].as_str().and_then(replies) {
                        answered.extend(replies);
                    }
                }
            } else if item["type"] == "agentMessage"
                && item["delivery"] == "async"
                && let Some(id) = item["id"].as_str()
            {
                for (index, q) in item["questions"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .enumerate()
                {
                    let Some(title) = q["title"].as_str().map(str::trim).filter(|v| !v.is_empty())
                    else {
                        continue;
                    };
                    let key = json!(["request_user_input_async", id, index]).to_string();
                    let choices = q["options"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(Value::as_str)
                        .map(String::from)
                        .collect();
                    found.push((
                        key,
                        Asked {
                            text: title.to_owned(),
                            choices,
                            multiple: false,
                        },
                    ));
                }
            }
        }
        self.retain(|q| q.agent.id != agent.id || !answered.contains(&q.key));
        for (key, asked) in found {
            if !answered.contains(&key) {
                self.questions
                    .entry(owner(&agent.id, &key))
                    .or_insert_with(|| Question {
                        agent: agent.clone(),
                        key,
                        asked,
                        open: Arc::new(AtomicBool::new(true)),
                    });
            }
        }
    }

    fn retain(&mut self, keep: impl Fn(&Question) -> bool) {
        self.questions.retain(|_, q| {
            let stays = keep(q);
            if !stays {
                q.open.store(false, Ordering::Release);
            }
            stays
        });
        crate::lock::held(&self.asking).keep_only(|key| self.questions.contains_key(key));
    }

    pub(super) fn keep_sessions(&mut self, agents: &[Agent]) {
        self.retain(|q| agents.iter().any(|a| a.id == q.agent.id));
    }
}

fn owner(agent: &str, key: &str) -> String {
    format!("{agent}/{key}")
}

fn replies(text: &str) -> Option<Vec<String>> {
    let body = text
        .trim()
        .strip_prefix("<send_user_message_question_reply>")?
        .strip_suffix("</send_user_message_question_reply>")?;
    let values: Vec<Value> = serde_json::from_str(body).ok()?;
    Some(
        values
            .iter()
            .filter_map(|v| v["questionItemId"].as_str().map(String::from))
            .collect(),
    )
}

fn ask(q: Question, asking: Arc<Mutex<Asking>>) {
    let key = owner(&q.agent.id, &q.key);
    let still = || {
        if q.open.load(Ordering::Acquire) {
            Still::Waiting
        } else {
            Still::Settled
        }
    };
    let outcome = (|| {
        let mut request = crate::adapters::leave::asking(
            q.agent.clone(),
            "request_user_input_async",
            &json!({"question": q.asked.text}),
            std::slice::from_ref(&q.asked),
            crate::adapters::leave::Rest::AtKeyboard,
        )?;
        request.question_behavior = Some(airband_core::agent::QuestionBehavior::Nonblocking);
        if still() != Still::Waiting {
            return Some(Answer::Unanswered);
        }
        let mut answers = match crate::adapters::ask_each_while(
            &request,
            std::slice::from_ref(&q.asked),
            Some(&still),
        ) {
            Ok(answers) => answers,
            Err(other) => return Some(other),
        };
        if still() != Still::Waiting {
            return Some(Answer::Unanswered);
        }
        // A desktop answer may have arrived since the last watcher poll.
        let latest = Server::with_experimental_api(true)?.ask(
            "thread/turns/list",
            json!({"threadId":q.agent.id,"limit":1,"itemsView":"full"}),
        )?;
        let settled = latest["data"][0]["items"]
            .as_array()?
            .iter()
            .filter(|i| i["type"] == "userMessage")
            .flat_map(|i| i["content"].as_array().into_iter().flatten())
            .filter_map(|p| p["text"].as_str().and_then(replies))
            .flatten()
            .any(|k| k == q.key);
        if settled {
            return Some(Answer::Unanswered);
        }
        let reply = json!([{"questionItemId":q.key,"question":q.asked.text,"answer":answers.pop()?.said()}]);
        deliver(
            &q.agent.id,
            &format!(
                "<send_user_message_question_reply>\n{reply}\n</send_user_message_question_reply>"
            ),
        )
        .ok()?;
        Some(Answer::Said(true, String::new()))
    })();
    crate::lock::held(&asking).over(&key, &key, outcome.as_ref());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn questions_arriving_during_the_same_working_turn_remain_until_answered() {
        let a = crate::adapters::agent_with("one", NAME);
        let mut pending = Pending::default();
        let mut turn = json!({"id":"turn","status":"inProgress","items":[]});
        pending.read_items(&a, &turn);
        let item = json!({"type":"agentMessage","id":"call","delivery":"async","text":"Summary","questions":[{"title":"Publish?","options":["Publish","Wait"]},{"title":"Which branch?"}]});
        turn["items"] = json!([item]);
        pending.read_items(&a, &turn);
        pending.read_items(&a, &turn);
        assert_eq!(pending.questions.len(), 2);
        let key = json!(["request_user_input_async", "call", 0]).to_string();
        let question = pending.questions[&owner("one", &key)].clone();
        assert_eq!(question.asked.choices, ["Publish", "Wait"]);
        let reply = json!([{"questionItemId":key,"answer":"Wait"}]);
        let next = json!({"items":[{"type":"userMessage","content":[{"type":"text","text":format!("<send_user_message_question_reply>\n{reply}\n</send_user_message_question_reply>")}]}]});
        pending.read_items(&crate::adapters::agent_with("two", NAME), &next);
        assert!(question.open.load(Ordering::Acquire));
        pending.read_items(&a, &next);
        assert!(!question.open.load(Ordering::Acquire));
        assert_eq!(pending.questions.len(), 1);
        pending.keep_sessions(&[]);
        assert!(pending.questions.is_empty());
    }
}
