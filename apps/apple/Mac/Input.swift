// Which microphone a Mac listens with, as the phone chooses (Sources/Voice.swift): pressed with the Mac in front
// of him, its own built-in microphone, so Bluetooth headphones keep playing as they were and are not switched to
// their narrowband call microphone, which takes a second and the start of what he says. Hands free (a call
// listening for his reply), whatever the Mac's input is set to. A Mac with no microphone of its own (a desktop)
// uses its input as set. Nothing here stops the microphone opening: where a device cannot be set, the one the
// engine has is used.
import AVFoundation
import CoreAudio

enum MacInput {
    /// Point the engine's input at the built-in microphone (`builtIn`), or at the Mac's input as set. Before the
    /// engine starts, and before voice processing is turned on or off.
    static func choose(_ engine: AVAudioEngine, builtIn: Bool) {
        guard let unit = engine.inputNode.audioUnit, let want = builtIn ? ownMicrophone() ?? systemInput() : systemInput() else { return }
        var now = AudioDeviceID(0)
        var size = UInt32(MemoryLayout<AudioDeviceID>.size)
        if AudioUnitGetProperty(unit, kAudioOutputUnitProperty_CurrentDevice, kAudioUnitScope_Global, 0, &now, &size) == noErr, now == want { return }
        var device = want
        let status = AudioUnitSetProperty(unit, kAudioOutputUnitProperty_CurrentDevice, kAudioUnitScope_Global, 0, &device, UInt32(MemoryLayout<AudioDeviceID>.size))
        if status != noErr { NSLog("airband: the microphone could not be chosen (\(status)); the input as set is used") }
    }

    /// The Mac's input as set in System Settings.
    private static func systemInput() -> AudioDeviceID? {
        var address = AudioObjectPropertyAddress(mSelector: kAudioHardwarePropertyDefaultInputDevice, mScope: kAudioObjectPropertyScopeGlobal, mElement: kAudioObjectPropertyElementMain)
        var device = AudioDeviceID(0)
        var size = UInt32(MemoryLayout<AudioDeviceID>.size)
        guard AudioObjectGetPropertyData(AudioObjectID(kAudioObjectSystemObject), &address, 0, nil, &size, &device) == noErr, device != 0 else { return nil }
        return device
    }

    /// The Mac's own microphone: a built-in device that takes sound in. Nothing on a Mac without one.
    private static func ownMicrophone() -> AudioDeviceID? {
        var address = AudioObjectPropertyAddress(mSelector: kAudioHardwarePropertyDevices, mScope: kAudioObjectPropertyScopeGlobal, mElement: kAudioObjectPropertyElementMain)
        var size: UInt32 = 0
        guard AudioObjectGetPropertyDataSize(AudioObjectID(kAudioObjectSystemObject), &address, 0, nil, &size) == noErr else { return nil }
        var devices = [AudioDeviceID](repeating: 0, count: Int(size) / MemoryLayout<AudioDeviceID>.size)
        guard AudioObjectGetPropertyData(AudioObjectID(kAudioObjectSystemObject), &address, 0, nil, &size, &devices) == noErr else { return nil }
        return devices.first { builtIn($0) && takesSound($0) }
    }

    private static func builtIn(_ device: AudioDeviceID) -> Bool {
        var address = AudioObjectPropertyAddress(mSelector: kAudioDevicePropertyTransportType, mScope: kAudioObjectPropertyScopeGlobal, mElement: kAudioObjectPropertyElementMain)
        var transport: UInt32 = 0
        var size = UInt32(MemoryLayout<UInt32>.size)
        return AudioObjectGetPropertyData(device, &address, 0, nil, &size, &transport) == noErr && transport == kAudioDeviceTransportTypeBuiltIn
    }

    private static func takesSound(_ device: AudioDeviceID) -> Bool {
        var address = AudioObjectPropertyAddress(mSelector: kAudioDevicePropertyStreams, mScope: kAudioDevicePropertyScopeInput, mElement: kAudioObjectPropertyElementMain)
        var size: UInt32 = 0
        return AudioObjectGetPropertyDataSize(device, &address, 0, nil, &size) == noErr && size > 0
    }
}
