import Network
import XCTest

/// Drive the real pairing, HTTP client and Settings page. The first list and first
/// usage request never answer; a retry must recover without discarding listed accounts.
final class AccountsConnectionUITests: DemoTestCase {
    func testUnavailableComputerAndSlowUsageCanBothBeRetried() throws {
        let network = NWParameters.tcp
        network.requiredLocalEndpoint = .hostPort(host: "127.0.0.1", port: .any)
        let listener = try NWListener(using: network)
        let queue = DispatchQueue(label: "accounts fixture")
        let ready = expectation(description: "local tower listening")
        listener.stateUpdateHandler = { if case .ready = $0 { ready.fulfill() } }
        var names = 0, usage = 0
        var hanging: [NWConnection] = []
        listener.newConnectionHandler = { connection in
            connection.start(queue: queue)
            connection.receive(minimumIncompleteLength: 1, maximumLength: 16_384) { bytes, _, _, _ in
                let path = bytes.flatMap { String(data: $0, encoding: .utf8) }?.split(separator: " ").dropFirst().first ?? ""
                var status = "503 Service Unavailable"
                var body = "{}"
                if path.hasPrefix("/v1/radio/accounts") {
                    let isList = path.contains("names_only=true")
                    if isList { names += 1 } else { usage += 1 }
                    if (isList && names == 1) || (!isList && usage == 1) {
                        hanging.append(connection)
                        return
                    }
                    status = "200 OK"
                    // On the second usage request the tower returns names while the check finishes.
                    // Only a later names-only request sees the cached allowance.
                    let stamp = isList && usage >= 2 ? 12345 : 0
                    let limits = stamp > 0 ? #","limits":[{"name":"week","used":0.42}]"# : ""
                    body = """
                    {"schema":"airband.radio/9","checked_at":\(stamp),"accounts":[{"id":"a","label":"local@example.com","harness":"codex","live":true\(limits)}]}
                    """
                }
                let response = "HTTP/1.1 \(status)\r\nContent-Type: application/json\r\nContent-Length: \(body.utf8.count)\r\nConnection: close\r\n\r\n\(body)"
                connection.send(content: Data(response.utf8), completion: .contentProcessed { _ in connection.cancel() })
            }
        }
        listener.start(queue: queue)
        defer { queue.sync { listener.cancel(); hanging.forEach { $0.cancel() } } }
        wait(for: [ready], timeout: 5)
        let port = try XCTUnwrap(listener.port?.rawValue)
        app.launchArguments = ["-airband.onboarded", "YES", "-airband.devNoPush", "YES", "-airband.devPage", "Settings",
                               "-airband.devLink", "airband://pair?name=Test%20computer&url=http%3A%2F%2F127.0.0.1%3A\(port)&token=fixture"]
        #if targetEnvironment(simulator)
        // The fixture link survives the listener. Leave the simulator ready for the next demo.
        addTeardownBlock { [self] in
            app.terminate()
            app.launchArguments = ["-airband.devForget", "YES", "-airband.devNoPush", "YES"]
            app.launch()
            app.terminate()
        }
        #endif
        app.launch()
        let accounts = app.buttons["Accounts"]
        XCTAssertTrue(accounts.waitForExistence(timeout: 30))
        accounts.tap()
        let retry = app.buttons["Check again"]
        let listProblem = app.staticTexts["The computer didn’t answer. Check its connection and try again."]
        XCTAssertTrue(listProblem.waitForExistence(timeout: 25))
        retry.tap()
        let account = app.buttons["local@example.com, in use"]
        XCTAssertTrue(account.waitForExistence(timeout: 10))
        XCTAssertTrue(app.staticTexts["Usage didn’t arrive. Refresh to try again."].waitForExistence(timeout: 25))
        XCTAssertTrue(account.exists)
        retry.tap()
        XCTAssertTrue(retry.waitForExistence(timeout: 10))
        XCTAssertTrue(account.exists)
        queue.sync {
            XCTAssertEqual(names, 4)
            XCTAssertEqual(usage, 2)
        }
    }
}
