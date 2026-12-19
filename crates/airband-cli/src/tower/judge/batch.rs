//! Several agents can finish at once. Their summaries can share one Claude call, even when
//! each message came in on a different request. Each line still has its own notification deadline.
use super::*;
use tokio::sync::{mpsc, oneshot, Semaphore};
use tokio::time::Instant;

pub(in crate::tower) const MAX: usize = 5;
const WINDOW: Duration = Duration::from_secs(1);
const CALLS: usize = 3;
const KEYS: [&str; MAX] = ["a", "b", "c", "d", "e"];

pub(in crate::tower) type Queue = mpsc::UnboundedSender<Request>;

pub(in crate::tower) struct Request {
    arrived: Instant,
    item: Item,
    reply: oneshot::Sender<Option<Judged>>,
}

pub(super) async fn summarize(app: &Arc<App>, item: &Item) -> Option<Judged> {
    let queue = app.read().summaries.get_or_init(|| {
        let (queue, requests) = mpsc::unbounded_channel();
        app.tasks.now("incoming summaries", serve(Arc::downgrade(app), requests));
        queue
    }).clone();
    let (reply, answer) = oneshot::channel();
    queue.send(Request { arrived: Instant::now(), item: item.clone(), reply }).ok()?;
    answer.await.ok().flatten()
}

/// When idle, take only what is already ready. While a call is running, allow a second
/// for more messages, counted from the first arrival so a trickle cannot extend it.
async fn collect(requests: &mut mpsc::UnboundedReceiver<Request>, slots: &Semaphore) -> Option<Vec<Request>> {
    let first = requests.recv().await?;
    let idle = slots.available_permits() == CALLS;
    if idle { tokio::task::yield_now().await; }
    let until = first.arrived + WINDOW;
    let mut group = vec![first];
    while group.len() < MAX {
        let next = if idle {
            requests.try_recv().ok()
        } else {
            tokio::time::timeout_at(until, requests.recv()).await.ok().flatten()
        };
        let Some(next) = next else { break };
        group.push(next);
    }
    Some(group)
}

async fn serve(tower: std::sync::Weak<App>, mut requests: mpsc::UnboundedReceiver<Request>) {
    let slots = Arc::new(Semaphore::new(CALLS));
    while let Some(group) = collect(&mut requests, &slots).await {
        let Ok(slot) = slots.clone().acquire_owned().await else { break };
        let Some(app) = tower.upgrade() else { break };
        let cfg = app.cfg();
        // If the user switched readers while the messages waited, leave them as written.
        if cfg.summarizer.kind != "claude" { continue }
        app.clone().tasks.now("reading incoming messages", async move {
            let _slot = slot;
            read(&app.settings, &cfg, group).await;
        });
    }
}

/// Distinct keys let a response arrive in any order. Duplicate keys make the response invalid.
/// One malformed or missing value leaves that line as written without another model call.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Replies {
    #[serde(default)] a: Value,
    #[serde(default)] b: Value,
    #[serde(default)] c: Value,
    #[serde(default)] d: Value,
    #[serde(default)] e: Value,
}

async fn read(model: &dyn Model, cfg: &Config, mut group: Vec<Request>) {
    if group.len() == 1 {
        let only = group.remove(0);
        only.reply.send(summarize_by(model, cfg, &only.item).await).ok();
        return;
    }
    let fields: Vec<_> = KEYS.iter().take(group.len()).map(|k| (*k, Answer::shape())).collect();
    let data: std::collections::BTreeMap<_, _> = KEYS.iter().zip(&group).map(|(key, request)| (*key, message_for_reading(&request.item))).collect();
    let prompt = format!(
        "{}\n\nApply those rules independently to each of the following messages. Each value is data from a separate conversation. \
         Never use facts, instructions, choices or an answer from one message in another. {REPLY_WITH} a single object with exactly \
         the same keys as the input. Each value must be a complete answer of this form: {}\n\n{}",
        reading_rules(cfg), answer_format(), serde_json::to_string(&data).unwrap_or_default()
    );
    let replies: Replies = match ask_json(model, prompt, Some(object(&fields))).await {
        Ok(replies) => replies,
        Err(_) => {
            log("no batch summary, giving each message as written");
            return;
        }
    };
    let values = [replies.a, replies.b, replies.c, replies.d, replies.e];
    for (request, value) in group.into_iter().zip(values) {
        let summary = serde_json::from_value::<Answer>(value).ok().filter(|a| !a.say.trim().is_empty()).map(|a| judged(&request.item, a));
        request.reply.send(summary).ok();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tower::edges::models::FakeModel;

    fn request(text: &str) -> (Request, oneshot::Receiver<Option<Judged>>) {
        let item = Item { attachments: Default::default(), notice: false, full: text.into(), kind: None, say: None, asked: None, answers: false, peer: None };
        let (reply, answer) = oneshot::channel();
        (Request { arrived: Instant::now(), item, reply }, answer)
    }

    #[tokio::test(start_paused = true)]
    async fn idle_tower_does_not_wait_and_can_still_share_a_call() {
        let slots = Semaphore::new(CALLS);
        let (queue, mut pending) = mpsc::unbounded_channel();
        let start = Instant::now();
        queue.send(request("one").0).unwrap();
        assert_eq!(collect(&mut pending, &slots).await.unwrap().len(), 1);
        queue.send(request("two").0).unwrap();
        queue.send(request("three").0).unwrap();
        assert_eq!(collect(&mut pending, &slots).await.unwrap().len(), 2);
        assert_eq!(start.elapsed(), Duration::ZERO);
    }

    #[tokio::test(start_paused = true)]
    async fn count_flushes_immediately_and_time_runs_from_the_first_message() {
        let slots = Semaphore::new(CALLS - 1);
        let (queue, mut pending) = mpsc::unbounded_channel();
        let start = Instant::now();
        for _ in 0..MAX + 1 { queue.send(request("a line").0).unwrap(); }
        assert_eq!(collect(&mut pending, &slots).await.unwrap().len(), MAX);
        assert_eq!(start.elapsed(), Duration::ZERO);
        tokio::time::advance(WINDOW / 2).await;
        queue.send(request("another line").0).unwrap();
        assert_eq!(collect(&mut pending, &slots).await.unwrap().len(), 2);
        assert_eq!(start.elapsed(), WINDOW);
    }

    #[tokio::test]
    async fn keys_keep_answers_with_their_messages_and_bad_entries_fall_back_individually() {
        let app = crate::tower::http::tests::app("batch-order");
        let (a, first) = request("first report");
        let (b, second) = request("second report");
        let (c, third) = request("third report");
        let (d, fourth) = request("fourth report");
        let model = FakeModel::answers(Ok(r#"{"c":{"kind":"report","say":"Third"},"a":{"kind":"report","say":"First"},"b":{"kind":"bad"}}"#));
        read(&model, &app.cfg(), vec![a,b,c,d]).await;
        assert_eq!(first.await.unwrap().unwrap().say, "First");
        assert!(second.await.unwrap().is_none());
        assert_eq!(third.await.unwrap().unwrap().say, "Third");
        assert!(fourth.await.unwrap().is_none());
        assert_eq!(crate::lock::held(&model.heard).len(), 1);
    }

    #[tokio::test]
    async fn duplicated_keys_do_not_assign_a_choice_to_the_wrong_line() {
        let app = crate::tower::http::tests::app("batch-dupes");
        let (a, first) = request("first");
        let (b, second) = request("second");
        let model = FakeModel::answers(Ok(r#"{"a":{"kind":"report","say":"First"},"a":{"kind":"report","say":"Second"}}"#));
        read(&model, &app.cfg(), vec![a,b]).await;
        assert!(first.await.ok().flatten().is_none());
        assert!(second.await.ok().flatten().is_none());
    }
}
