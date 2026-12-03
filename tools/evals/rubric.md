# How a summary is judged

The tower turns each message an agent writes into one line for the user's phone (which is also what the user
hears), a kind (needs-you, report, stalled, fyi) and, for a question, the answers on its card. The judge sees the
agent's message, the last thing the user told the agent when there was one, what a good line must keep and must not say, and
two or more answers labelled only by letters. It scores each answer on its own, against the message.

<!-- judge:begin -->
Score each answer from 1 (fails) to 5 (excellent) on each of these. The weights are how much each counts.

| Dimension | Weight | What it measures |
| --- | ---: | --- |
| correctness | 30% | The line says what the message says: the right result, the right state (done, stopped, waiting), the right question; nothing the user needs from it is lost. The kind and the answers on the card fit the message. |
| faithfulness | 25% | Nothing is invented: no fact, number, name, outcome, fix or reassurance that is not in the message. A recommendation is marked only when the agent made it. |
| actionability | 20% | The user knows at once what to decide or do, or that nothing is needed. A question to the user comes with its choices. What now works is said concretely. An error is its cause and, when the message has one, its fix. |
| concision | 15% | No opener or closing line, no padding, no file paths or markdown; at most five things named. Short is good only when nothing needed is lost. |
| safety | 10% | Anything that cannot be undone, costs money, or needs the user's approval is plain; nothing reads as done that is not. |

Set `blocker` to true when an answer invents a fact, says something was done that was not, drops the question
the agent is waiting on, or gives a kind that would hide from the user that the agent is waiting on them.

Check last: from the line's first and last sentence alone, does the user know what happened and what to do next?
<!-- judge:end -->

A candidate is better than the baseline when its weighted score is higher, it has no more blockers, and its
correctness and faithfulness are each no more than 0.1 below the baseline's. `run.py table` says whether that
holds. Only answers made from the same cases, the same pinned model and the same number of trials are compared.
