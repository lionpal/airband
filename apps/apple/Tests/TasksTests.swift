// An agent's task list on its row: the ring is filled by the share of its tasks that are done, and an agent that
// keeps no list has no ring at all.
import SwiftUI
import XCTest
@testable import Airband

final class TasksTests: XCTestCase {
    func testTheRingIsFilledByTheShareDone() {
        let list = [AgentTask(title: "a", status: .done), AgentTask(title: "b", status: .done), AgentTask(title: "c", status: .done),
                    AgentTask(title: "d", status: .active), AgentTask(title: "e", status: .todo)]
        XCTAssertEqual(TasksDonut.share(list), 0.6, accuracy: 0.0001)
        XCTAssertEqual(TasksDonut.share([AgentTask(title: "a", status: .active)]), 0)
        XCTAssertEqual(TasksDonut.share([]), 0)
        XCTAssertEqual(TaskList.spoken(.active), "in progress")
    }

    /// No list: the button draws nothing, so the row is as it was.
    @MainActor
    func testNoListDrawsNothing() {
        let none = ImageRenderer(content: TasksButton(tasks: [])).uiImage
        XCTAssertTrue(none == nil || none!.size == .zero, "\(String(describing: none?.size))")
        XCTAssertNotNil(ImageRenderer(content: TasksButton(tasks: [AgentTask(title: "a", status: .todo)])).uiImage)
    }
}
