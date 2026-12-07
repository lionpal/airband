// Option-Space talks from anywhere on the Mac, not only with airband in front: the same as Talk in the Chat menu
// (open the microphone, and again send). A hot key the system holds for the app, which asks him for nothing: no
// Accessibility permission, as watching every key he types would need. While airband is in front the system
// hands the key here too, so it does the one thing either way.
import Carbon.HIToolbox
import SwiftUI

enum TalkKey {
    nonisolated(unsafe) private static var key: EventHotKeyRef?

    static func register() {
        guard key == nil else { return }
        var pressed = EventTypeSpec(eventClass: OSType(kEventClassKeyboard), eventKind: UInt32(kEventHotKeyPressed))
        InstallEventHandler(GetApplicationEventTarget(), { _, _, _ in
            DispatchQueue.main.async {
                MainActor.assumeIsolated {
                    let model = RadioModel.shared
                    // as the menu's Talk: not before a computer is paired, nor while the microphone cannot open
                    guard model.paired, model.micOpens || model.listening else { return }
                    Task { await model.talk() }
                }
            }
            return noErr
        }, 1, &pressed, nil, nil)
        // "ABND": the app's own
        RegisterEventHotKey(UInt32(kVK_Space), UInt32(optionKey), EventHotKeyID(signature: 0x41424E44, id: 1), GetApplicationEventTarget(), 0, &key)
    }
}
