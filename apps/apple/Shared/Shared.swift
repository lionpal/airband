// What the app and its notification extension both need: the pairing links in the Keychain, the team colours
// and the buttons a notification can carry in the folder they share. Nothing here decides anything.
import Foundation
import Security
import UserNotifications
#if os(iOS)
import UIKit
#endif

/// What a Keychain read found. A read that failed (the phone still locked since it started, or any other error)
/// is never taken as "nothing kept": what is kept is then never written over.
enum KeychainRead<T> {
    case found(T)
    case none
    case failed(OSStatus)
}

/// The pairing links are kept in a Keychain group the app and its notification extension share, so the
/// extension can open a sealed notification while the app is not running. His service keys are kept in a
/// group only the app can read. Everything is kept on this phone only: never in a backup, never restored elsewhere.
enum Keychain {
    /// The shared group, from the Info.plist (the team's prefix is filled in when the app is built).
    static let group = Bundle.main.object(forInfoDictionaryKey: "AirbandKeychainGroup") as? String
    /// The app's own group: only the app has it (the extension's Info.plist does not name one).
    static let privateGroup = Bundle.main.object(forInfoDictionaryKey: "AirbandKeychainPrivate") as? String

    /// Which group an item lives in. A build that does not name the group has no place for it: nothing is
    /// read from or written to another group in its stead.
    enum Place { case shared, appOnly }
    private static func named(_ place: Place) -> String? {
        let name = place == .shared ? group : privateGroup
        #if os(macOS)
        // a Mac build is signed with its groups or with none (one compiled here unsigned, to try): a group the
        // app is not signed with is no place for it
        return name.flatMap { signedGroups.contains($0) ? $0 : nil }
        #else
        return name.flatMap { $0.isEmpty ? nil : $0 }
        #endif
    }

    #if os(macOS)
    /// The Keychain groups this build was signed with, read from its own entitlements.
    private static let signedGroups: Set<String> = {
        guard let task = SecTaskCreateFromSelf(nil),
              let value = SecTaskCopyValueForEntitlement(task, "keychain-access-groups" as CFString, nil) else { return [] }
        return Set((value as? [String]) ?? [])
    }()
    #endif

    #if os(macOS)
    /// A Mac build signed with no group (one made here, to try) keeps what it is given for as long as it runs,
    /// and nothing after: the login keychain would ask him for his password each time the build changed, and a
    /// file would be readable by anything he runs. Paired again at its next start. A signed build keeps all of it
    /// in its groups, as the phone does.
    private static var held: [String: Data] = [:]
    private static let heldLock = NSLock()
    private static func heldKey(_ key: String, _ place: Place) -> String { (place == .shared ? "shared." : "app.") + key }
    #endif

    /// Where an item is looked for: nil with no group.
    private static func query(_ key: String, in place: Place) -> [String: Any]? {
        guard let name = named(place) else { return nil }
        var query: [String: Any] = [kSecClass as String: kSecClassGenericPassword, kSecAttrAccount as String: key, kSecAttrAccessGroup as String: name]
        #if os(macOS)
        // a group, as on the phone, is the data protection keychain's
        query[kSecUseDataProtectionKeychain as String] = true
        #endif
        return query
    }

    /// Keeps `bytes` under `key`: the item is changed in place, so a failed write never leaves nothing kept.
    /// Returns whether it was kept.
    static func write(_ key: String, _ bytes: Data, in place: Place) -> Bool {
        #if os(macOS)
        if named(place) == nil {
            heldLock.lock()
            defer { heldLock.unlock() }
            held[heldKey(key, place)] = bytes
            return true
        }
        #endif
        guard let query = query(key, in: place) else { return false }
        let fields: [String: Any] = [
            kSecValueData as String: bytes,
            // readable with the screen locked, while driving; on this phone only
            kSecAttrAccessible as String: kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly,
        ]
        let changed = SecItemUpdate(query as CFDictionary, fields as CFDictionary)
        if changed == errSecSuccess { return true }
        guard changed == errSecItemNotFound else { return false }
        return SecItemAdd(query.merging(fields) { $1 } as CFDictionary, nil) == errSecSuccess
    }
    static func read(_ key: String, in place: Place) -> KeychainRead<Data> {
        #if os(macOS)
        if named(place) == nil {
            heldLock.lock()
            defer { heldLock.unlock() }
            return held[heldKey(key, place)].map { .found($0) } ?? .none
        }
        #endif
        guard var query = query(key, in: place) else { return .failed(errSecMissingEntitlement) }
        query[kSecReturnData as String] = true
        var out: AnyObject?
        let status = SecItemCopyMatching(query as CFDictionary, &out)
        if status == errSecItemNotFound { return .none }
        guard status == errSecSuccess, let data = out as? Data else { return .failed(status) }
        return .found(data)
    }
    static func delete(_ key: String, in place: Place) -> Bool {
        #if os(macOS)
        if named(place) == nil {
            heldLock.lock()
            defer { heldLock.unlock() }
            held[heldKey(key, place)] = nil
            return true
        }
        #endif
        guard let query = query(key, in: place) else { return false }
        let status = SecItemDelete(query as CFDictionary)
        return status == errSecSuccess || status == errSecItemNotFound
    }
    /// Every computer's pairing link, as the core reads them from the Keychain.
    static func links() -> KeychainRead<[String]> {
        switch pairingLinks(vault: KeychainVault.shared) {
        case .found(let links): .found(links)
        case .nothing: .none
        case .failed(let status): .failed(status)
        }
    }
    @discardableResult
    static func keepLinks(_ links: [String]) -> Bool { keepPairingLinks(vault: KeychainVault.shared, links: links) }
}

/// The Keychain as the core asks for it: bytes under a name, in one of the two groups. What the bytes are, and
/// what is never written over, is the core's (`vault.rs`).
final class KeychainVault: Vault {
    static let shared = KeychainVault()
    private static func place(_ place: SecretPlace) -> Keychain.Place {
        switch place {
        case .shared: .shared
        case .appOnly: .appOnly
        }
    }
    func read(place: SecretPlace, name: String) -> SecretRead {
        switch Keychain.read(name, in: Self.place(place)) {
        case .found(let bytes): .found(bytes: bytes)
        case .none: .nothing
        case .failed(let status): .failed(status: status)
        }
    }
    func write(place: SecretPlace, name: String, bytes: Data) -> Bool { Keychain.write(name, bytes, in: Self.place(place)) }
    func delete(place: SecretPlace, name: String) -> Bool { Keychain.delete(name, in: Self.place(place)) }
}

/// The folder the app and its extension share (the App Group's container), through the core: each team's colour
/// and the sets of buttons a notification can carry. Nothing secret is kept there. None in a build that names no
/// group, or is not signed with it: then no colours are shown and a question carries only its reply box.
enum Together {
    static let folder: SharedFolder? = {
        #if os(macOS)
        // a Mac app has no extensions to share with: the folder is one of its own, beside the core's
        let dir = RadioModel.ownFolder.appendingPathComponent("shared")
        guard (try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)) != nil else { return nil }
        return SharedFolder(dir: dir.path)
        #else
        guard let group = Bundle.main.object(forInfoDictionaryKey: "AirbandAppGroup") as? String, !group.isEmpty,
              let dir = FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: group) else { return nil }
        return SharedFolder(dir: dir.path)
        #endif
    }()
    /// Each team's colour as the phone chose it, for the extension to show the same.
    static func teamColours() -> [String: UInt8] {
        folder?.colours() ?? [:]
    }
}

/// The buttons on a notification. iOS wants each set of buttons registered ahead under a name (a category):
/// the fixed sets are registered when the app starts, and a question's own answers by the extension just
/// before it shows the question. A button says only which answer it is; the words are in the notification.
enum NoticeButtons {
    static let reply = "airband.reply"
    static let permit = "airband.permit"
    /// A request for leave shown by its opening: Deny and the reply box, and no Allow under part of a command.
    static let permitAfterReading = "airband.permit.read"
    static let failed = "airband.failed"
    static let typed = noticeReplyId()

    private static var type: UNTextInputNotificationAction {
        UNTextInputNotificationAction(identifier: typed, title: labelWords(label: .reply), options: [], textInputButtonTitle: "Send", textInputPlaceholder: "Message")
    }
    static var fixed: [UNNotificationCategory] {
        [
            UNNotificationCategory(identifier: reply, actions: [type], intentIdentifiers: [], options: []),
            // Allow lets something run on his computer: the phone must be unlocked for it (a glance, with Face ID).
            UNNotificationCategory(identifier: permit, actions: [
                UNNotificationAction(identifier: noticeAllowId(), title: labelWords(label: .allow), options: [.authenticationRequired]),
                UNNotificationAction(identifier: noticeDenyId(), title: labelWords(label: .deny), options: [.destructive]), type,
            ], intentIdentifiers: [], options: []),
            UNNotificationCategory(identifier: permitAfterReading, actions: [
                UNNotificationAction(identifier: noticeDenyId(), title: labelWords(label: .deny), options: [.destructive]), type,
            ], intentIdentifiers: [], options: []),
            UNNotificationCategory(identifier: failed, actions: [], intentIdentifiers: [], options: []),
        ] + waitingSet
    }
    #if os(macOS)
    /// An agent waiting on him during a call, on a Mac, which has no lock screen banner for it: Answer, aloud.
    static let waiting = "airband.waiting"
    private static var waitingSet: [UNNotificationCategory] {
        [UNNotificationCategory(identifier: waiting, actions: [UNNotificationAction(identifier: noticeAloudId(), title: labelWords(label: .answer), options: [.foreground])], intentIdentifiers: [], options: [])]
    }
    #else
    private static var waitingSet: [UNNotificationCategory] { [] }
    #endif
    /// The registered name of the set the core chose for a notification.
    static func name(for set: NoticeButtonSet, options: [String]) -> String {
        switch set {
        case .permit: return permit
        case .permitAfterReading: return permitAfterReading
        case .answers: return name(for: options)
        case .reply: return reply
        }
    }
    /// The name for a set of answers: the same answers always get the same name.
    static func name(for options: [String]) -> String { noticeAnswersName(options: options) }
    static func category(for options: [String]) -> UNNotificationCategory {
        // as many as the system shows, each with the id the core reads back
        let buttons = noticeAnswers(options: options).map { UNNotificationAction(identifier: $0.id, title: $0.title, options: []) }
        return UNNotificationCategory(identifier: name(for: options), actions: buttons + [type], intentIdentifiers: [], options: [])
    }
    /// Register the fixed sets and the answer sets kept in the shared folder, newest first, with `adding` put
    /// first among them. The app and its extension both register, each the whole of what is kept. Nothing is
    /// locked while the system is asked: once it has them, the number of the last change kept says whether the
    /// other kept one meanwhile, and then they are registered again as they are now. Calls back with whether
    /// `adding` is registered; with no shared folder nothing of it is.
    static func register(adding options: [String]? = nil, then done: @escaping (Bool) -> Void = { _ in }) {
        guard let folder = Together.folder, let kept = folder.answerSets(adding: options) else {
            UNUserNotificationCenter.current().setNotificationCategories(Set(fixed))
            return done(options == nil)
        }
        let wanted = Set((options.map { [name(for: $0)] } ?? []) + fixed.map(\.identifier))
        set(kept, in: folder, wanted: wanted, then: done)
    }
    /// Hands the system these sets and reads them back; again, as they are now, while another change has been
    /// kept since or they are not all there, as many times as the core says.
    private static func set(_ kept: AnswerSets, in folder: SharedFolder, wanted: Set<String>, tried: UInt32 = 1, then done: @escaping (Bool) -> Void) {
        let center = UNUserNotificationCenter.current()
        center.setNotificationCategories(Set(fixed + kept.sets.map(category(for:))))
        center.getNotificationCategories { have in
            let registered = wanted.isSubset(of: Set(have.map(\.identifier)))
            let current = folder.answerSetsRev() == kept.rev
            guard noticeRegisterAgain(registered: registered, current: current, tried: tried), let now = folder.answerSets(adding: nil) else { return done(registered) }
            set(now, in: folder, wanted: wanted, tried: tried + 1, then: done)
        }
    }
}

/// An agent's badge as a picture: its two characters on its team's colour. The system shows it in a circle, so
/// the colour fills the square and the characters keep to the middle.
func badgeImage(_ text: String, colour: UInt8?, side: CGFloat = 160) -> Data? {
    badgePicture(text, fill: TeamColours.ui(colour), side: side, corner: 0, letters: 0.4, scale: 1).pngData()
}
