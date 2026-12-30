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
        let open = app.buttons["airband"]
        XCTAssert(open.waitForExistence(timeout: 30), "the app did not open")
        open.tap()
        let settings = app.buttons["Settings"]
        XCTAssert(settings.waitForExistence(timeout: 10), "tapping the airband logo did not open the menu")
        settings.tap()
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
        // the clients are listed in Settings itself: the last one's Disconnect in view brings them all
        _ = app.staticTexts["iPhone (this phone)"].waitForExistence(timeout: 15)
        reveal(app.buttons["disconnect-client-2"])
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
        // the clients are listed in Settings itself: the last one's Disconnect in view brings them all
        _ = app.staticTexts["iPhone (this phone)"].waitForExistence(timeout: 15)
        reveal(app.buttons["disconnect-client-2"])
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
        // the clients are listed in Settings itself: the last one's Disconnect in view brings them all
        _ = app.staticTexts["iPhone (this phone)"].waitForExistence(timeout: 15)
        reveal(app.buttons["disconnect-client-2"])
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

    /// Add a computer offers only the ways for a computer `airband pair` was run on, and its scan opens the camera.
    func testAddAComputerOffersTheComputerWaysAndScans() {
        launchJoining("clients")
        openSettings()
        let add = app.buttons["Add a computer"]
        reveal(add)
        shot("settings-entry")
        add.tap()
        let scan = app.buttons["Scan a code"]
        XCTAssert(scan.waitForExistence(timeout: 10), "Add a computer has no Scan a code")
        XCTAssert(app.buttons["Paste a link"].exists, "Add a computer has no Paste a link")
        XCTAssertFalse(app.buttons["Invite a new device"].exists || app.buttons["Paste an invitation"].exists, "Add a computer offers a device's ways")
        shot("add-computer")
        scan.tap()
        // the simulator may ask for the camera: either way the scanner is up, with its close and its paste
        addUIInterruptionMonitor(withDescription: "camera") { alert in
            alert.buttons.element(boundBy: 0).tap()
            return true
        }
        XCTAssert(app.buttons["Close"].waitForExistence(timeout: 10), "the scanner did not open")
        XCTAssert(app.buttons["Paste a link instead"].exists, "the scanner offers no paste")
    }

    /// Add a device, under Devices beside Clients, offers only the ways for another airband app.
    func testAddADeviceOffersTheDeviceWays() {
        launchJoining("clients")
        openSettings()
        let add = app.buttons["Add a device"]
        reveal(add)
        XCTAssert(app.staticTexts["Devices"].exists || app.otherElements["Devices"].exists, "no Devices heading")
        // his clients are listed right there, above the way to add another
        XCTAssert(app.buttons["disconnect-client-2"].frame.minY < add.frame.minY, "the clients are not listed above Add a device")
        add.tap()
        let invite = app.buttons["Invite a new device"]
        XCTAssert(invite.waitForExistence(timeout: 10), "Add a device has no Invite a new device")
        XCTAssert(app.buttons["Scan a code"].exists, "Add a device has no Scan a code")
        XCTAssert(app.buttons["Paste an invitation"].exists, "Add a device has no Paste an invitation")
        XCTAssertFalse(app.buttons["Paste a link"].exists, "Add a device offers a computer's way")
        shot("add-device")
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

    /// He copies an invitation and leaves its screen to send the link: it goes on, and when the new device comes
    /// the phone asks to add it over the chat, with the check code, Add (behind the owner's unlock) and Cancel.
    func testAnInvitationHeLeftAsksOverTheChatWhenTheDeviceComes() {
        // the pretend new device comes five seconds after he leaves the invitation's screen: time to go back twice and close Settings
        launchJoining("inviter-showing", ["-airband.devArrive", "5", "-airband.devOwner", "yes"])
        // waiting for a device, it is drawn only on its own screen
        XCTAssert(steady(2) { !self.title.exists }, "the waiting invitation covers the chat")
        openSettings()
        let add = app.buttons["Add a device"]
        reveal(add)
        add.tap()
        let invite = app.buttons["Invite a new device"]
        XCTAssert(until(10) { invite.isHittable }, "Add a device has no Invite a new device")
        invite.tap()
        XCTAssert(until(10) { self.title.exists && self.title.label == "Scan this on the new device" }, "the invitation is not shown")
        // its picture may be read out with it
        app.buttons.matching(NSPredicate(format: "label CONTAINS 'Copy invitation link'")).firstMatch.tap()
        XCTAssert(app.buttons.matching(NSPredicate(format: "label CONTAINS 'Copied'")).firstMatch.waitForExistence(timeout: 5), "Copy did not copy")
        // he leaves to send it: back to Settings, and Settings closed, onto the chat
        app.navigationBars.buttons["Add a device"].tap()
        XCTAssert(app.navigationBars.buttons["Settings"].waitForExistence(timeout: 5), "back did not reach Add a device")
        app.navigationBars.buttons["Settings"].tap()
        app.navigationBars["Settings"].buttons["Done"].tap()
        XCTAssert(app.navigationBars["Settings"].waitForNonExistence(timeout: 5), "Settings did not close")
        // the new device comes: the adding is asked over the chat
        XCTAssert(until(15) { self.title.exists && self.title.label == "Add PC?" }, "the phone did not ask to add the device that came")
        XCTAssert(code.exists && code.label.range(of: #"^\d{3} \d{3}$"#, options: .regularExpression) != nil, "no check code: \(code.label)")
        XCTAssert(app.buttons["Add"].exists && app.buttons["Cancel"].exists, "no Add and Cancel")
        XCTAssertFalse(app.navigationBars["Settings"].exists, "it was not asked over the chat")
        shot("invite-arrived")
        app.buttons["Add"].tap()
        XCTAssert(until(15) { self.title.label == "PC was added" }, "the owner said yes and it was not added: \(title.label)")
        app.buttons["Done"].tap()
        XCTAssert(title.waitForNonExistence(timeout: 5), "Done did not close it")
    }

    /// The first run's way in for one who has airband on a computer already.
    func testFirstRunOffersTheWayIn() {
        // a new phone: nothing paired, and no demo kept from the test before, which counts as a computer
        app.launchArguments = ["-airband.onboarded", "NO", "-airband.devNoPush", "YES", "-airband.devForget", "YES"]
        app.launch()
        let way = app.buttons["Already using airband?"]
        XCTAssert(way.waitForExistence(timeout: 30), "the first run does not offer it")
        shot("first-run")
        // on the first screen alone: choose a coding agent before Continue enables
        let claude = app.buttons["Claude Code"]
        XCTAssert(claude.waitForExistence(timeout: 10), "the first screen did not list Claude Code")
        claude.tap()
        app.buttons["Continue"].tap()
        XCTAssert(app.buttons["Back"].waitForExistence(timeout: 10), "Continue did not go on")
        XCTAssert(way.waitForNonExistence(timeout: 5), "the second screen offers it too")
        shot("first-run-second")
        app.buttons["Back"].tap()
        XCTAssert(way.waitForExistence(timeout: 10), "going back does not offer it again")
        way.tap()
        addUIInterruptionMonitor(withDescription: "camera") { alert in
            alert.buttons.element(boundBy: 0).tap()
            return true
        }
        XCTAssert(app.buttons["Close"].waitForExistence(timeout: 10), "it did not open the scanner")
    }
}
