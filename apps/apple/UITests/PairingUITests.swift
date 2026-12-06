// A device added from one he already has, and his clients (docs/pairing-from-phone.md), driven as he drives them:
// in the demo, with the core's pretend clients and a pretend adding at the stage asked for (`-airband.devJoin`),
// and the owner's unlock answered by `-airband.devOwner` in place of Face ID. Each screen is kept as a screenshot
// attachment (`pair-…`), for the run's result bundle.
import XCTest

final class PairingUITests: DemoTestCase {
    /// The demo with pretend clients, and a pretend adding at `stage` when it is one.
    private func launchJoining(_ stage: String, _ extra: [String] = []) {
        app.launchArguments = ["-airband.onboarded", "YES", "-airband.devDemo", "YES", "-airband.devNoPush", "YES", "-airband.edgeSide", "left", "-airband.devJoin", stage] + extra
        app.launch()
    }

    private func shot(_ name: String) {
        let shot = XCTAttachment(screenshot: app.screenshot())
        shot.name = "pair-\(name)"
        shot.lifetime = .keepAlways
        add(shot)
    }

    private var title: XCUIElement { app.staticTexts["join-title"] }
    /// The confirmation's Disconnect, not a row's.
    private var confirm: XCUIElement { app.buttons.matching(NSPredicate(format: "label == 'Disconnect' AND NOT (identifier BEGINSWITH 'disconnect-')")).firstMatch }
    private var code: XCUIElement { app.staticTexts["join-code"] }

    private func openSettings() {
        let open = app.buttons["airband. Pairing."]
        XCTAssert(open.waitForExistence(timeout: 30), "the app did not open")
        open.tap()
        XCTAssert(app.navigationBars["Settings"].waitForExistence(timeout: 10), "Settings did not open")
    }

    /// Scroll Settings until `element` is on the screen.
    private func reveal(_ element: XCUIElement) {
        for _ in 0..<8 where !(element.exists && element.isHittable) {
            app.swipeUp()
        }
        XCTAssert(element.exists && element.isHittable, "\(element) is not in Settings")
    }

    func testSettingsListsHisClientsThisOneFirst() {
        launchJoining("clients")
        openSettings()
        let clients = app.buttons["Clients"]
        reveal(clients)
        clients.tap()
        let me = app.staticTexts["iPhone (this phone)"]
        XCTAssert(me.waitForExistence(timeout: 15), "the list does not show this phone")
        XCTAssert(app.staticTexts["PC"].exists && app.staticTexts["Mac"].exists, "the other clients are missing")
        XCTAssert(me.frame.minY < app.staticTexts["PC"].frame.minY, "this phone is not first")
        // every other client has Disconnect; this one has none
        XCTAssertEqual(app.buttons.matching(NSPredicate(format: "identifier BEGINSWITH 'disconnect-'")).count, 2, "Disconnect is not on each other client alone")
        shot("clients")
    }

    func testDisconnectAsksAndNeedsTheOwner() {
        launchJoining("clients", ["-airband.devOwner", "no"])
        openSettings()
        let clients = app.buttons["Clients"]
        reveal(clients)
        clients.tap()
        XCTAssert(app.staticTexts["PC"].waitForExistence(timeout: 15), "the list did not load")
        // this phone, then Mac, then PC
        app.buttons["disconnect-client-2"].tap()
        // the core's question, then its confirm
        XCTAssert(app.staticTexts["Disconnect PC?"].waitForExistence(timeout: 5), "Disconnect did not ask first")
        confirm.tap()
        // the unlock was refused: nothing was disconnected
        XCTAssert(steady(3) { self.app.staticTexts["PC"].exists && !self.app.staticTexts["clients-said"].exists }, "a client was disconnected without the owner's unlock")
    }

    func testDisconnectWithTheOwnerRemovesIt() {
        launchJoining("clients", ["-airband.devOwner", "yes"])
        openSettings()
        let clients = app.buttons["Clients"]
        reveal(clients)
        clients.tap()
        XCTAssert(app.staticTexts["PC"].waitForExistence(timeout: 15), "the list did not load")
        // this phone, then Mac, then PC
        app.buttons["disconnect-client-2"].tap()
        XCTAssert(app.staticTexts["Disconnect PC?"].waitForExistence(timeout: 5), "Disconnect did not ask first")
        confirm.tap()
        let said = app.staticTexts["clients-said"]
        XCTAssert(said.waitForExistence(timeout: 10), "nothing said after Disconnect")
        XCTAssert(said.label.hasPrefix("PC was disconnected"), "Disconnect said \(said.label)")
        XCTAssert(until(5) { !self.app.staticTexts["PC"].exists }, "the client is still listed")
    }

    func testAddADeviceOffersEveryWayAndScans() {
        launchJoining("clients")
        openSettings()
        let add = app.buttons["Add a device"]
        reveal(add)
        shot("settings-entry")
        add.tap()
        // one page with every way: scan, paste, and invite (a computer is paired in the demo)
        let scan = app.buttons["Scan a code"]
        XCTAssert(scan.waitForExistence(timeout: 10), "Add a device has no Scan a code")
        XCTAssert(app.buttons["Paste a link"].exists, "Add a device has no Paste a link")
        XCTAssert(app.buttons["Invite a new device"].exists, "Add a device has no Invite a new device")
        shot("add-device")
        scan.tap()
        // the simulator may ask for the camera: either way the scanner is up, with its close and its paste
        addUIInterruptionMonitor(withDescription: "camera") { alert in
            alert.buttons.element(boundBy: 0).tap()
            return true
        }
        XCTAssert(app.buttons["Close"].waitForExistence(timeout: 10), "the scanner did not open")
        XCTAssert(app.buttons["Paste a link instead"].exists, "the scanner offers no paste")
    }

    /// The new phone scanned an invitation: it shows the check code and waits, with nothing to say yes to.
    func testCheckingShowsTheCodeAndWaits() {
        launchJoining("joiner-checking")
        XCTAssert(title.waitForExistence(timeout: 30), "the adding is not shown")
        XCTAssertEqual(title.label, "Add this phone on PC")
        XCTAssert(code.exists && code.label.range(of: #"^\d{3} \d{3}$"#, options: .regularExpression) != nil, "no check code: \(code.label)")
        XCTAssert(app.buttons["Cancel"].exists, "no Cancel")
        XCTAssertFalse(app.buttons["Add"].exists || app.buttons["It matches"].exists, "a yes where the phone only waits")
        shot("first-run-checking")
        app.buttons["Cancel"].tap()
        XCTAssert(title.waitForNonExistence(timeout: 5), "Cancel did not close it")
    }

    /// His phone scanned a PC's code: it asks to add it, with the code, Add and Cancel.
    func testAskingShowsTheCodeAndYesAndNo() {
        launchJoining("inviter-asking", ["-airband.devOwner", "yes"])
        XCTAssert(title.waitForExistence(timeout: 30), "the adding is not shown")
        XCTAssertEqual(title.label, "Add PC?")
        XCTAssert(code.exists && code.label.range(of: #"^\d{3} \d{3}$"#, options: .regularExpression) != nil, "no check code: \(code.label)")
        XCTAssert(app.buttons["Add"].exists && app.buttons["Cancel"].exists, "no Add and Cancel")
        shot("confirm")
        app.buttons["Add"].tap()
        XCTAssert(until(15) { self.title.label == "PC was added" }, "the owner said yes and it was not added: \(title.label)")
        XCTAssert(app.buttons["Done"].exists, "no Done once it was added")
        shot("added")
    }

    /// Add needs the owner's unlock: refused, nothing happens.
    func testAddNeedsTheOwner() {
        launchJoining("inviter-asking", ["-airband.devOwner", "no"])
        XCTAssert(title.waitForExistence(timeout: 30), "the adding is not shown")
        app.buttons["Add"].tap()
        XCTAssert(steady(4) { self.title.label == "Add PC?" && self.app.buttons["Add"].exists }, "it went on without the owner's unlock: \(title.label)")
    }

    /// The first run's way in for one who has airband on a computer already.
    func testFirstRunOffersTheWayIn() {
        app.launchArguments = ["-airband.onboarded", "NO", "-airband.devNoPush", "YES"]
        app.launch()
        let way = app.buttons["Already using airband on a computer?"]
        XCTAssert(way.waitForExistence(timeout: 30), "the first run does not offer it")
        shot("first-run")
        way.tap()
        addUIInterruptionMonitor(withDescription: "camera") { alert in
            alert.buttons.element(boundBy: 0).tap()
            return true
        }
        XCTAssert(app.buttons["Close"].waitForExistence(timeout: 10), "it did not open the scanner")
    }
}
