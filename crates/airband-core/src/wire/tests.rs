use super::*;

#[test]
fn what_both_protocols_carry_keeps_the_shape_each_version_reads() {
    // a task is said by an agent and passed on to a radio as it was said: the same keys and values for both
    let task = Task { id: "1".into(), title: "x".into(), status: TaskStatus::Active };
    assert_eq!(serde_json::to_value(&task).unwrap(), serde_json::json!({ "id": "1", "title": "x", "status": "active" }));
    for status in [TaskStatus::Todo, TaskStatus::Active, TaskStatus::Done] {
        let spelled = match status {
            TaskStatus::Todo => "todo",
            TaskStatus::Active => "active",
            TaskStatus::Done => "done",
        };
        assert_eq!(serde_json::to_value(status).unwrap(), spelled);
    }
    assert_eq!(serde_json::to_value(Refusal::told("no")).unwrap(), serde_json::json!({ "refusal": "told", "reason": "no" }));
}
