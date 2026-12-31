import SwiftUI
import WatchKit

/// Walkie-Talkie screen on Apple Watch:
/// - Opens immediately into Listening with a pulsing waveform ring.
/// - Double Tap or tapping the ring stops and sends immediately (also auto-stops on silence).
/// - Scroll the Digital Crown for silent quick chips (`Yes`, `No`, `Your call`, `Keep going`) or native dictation.
struct WalkieTalkieView: View {
    @EnvironmentObject private var session: WatchSessionModel
    @Environment(\.dismiss) private var dismiss
    @StateObject private var recorder = WatchAudioRecorder()
    let target: WalkieTarget?

    var body: some View {
        ScrollView {
            VStack(spacing: 10) {
                if let callsign = target?.callsign {
                    HStack(spacing: 6) {
                        if let badge = target?.badge {
                            WatchBadge(text: badge, colour: target?.colour, size: 18)
                        }
                        Text(callsign)
                            .font(.system(size: 12, weight: .semibold))
                            .foregroundStyle(WatchColours.soft)
                            .lineLimit(1)
                    }
                } else {
                    Text("Walkie-Talkie")
                        .font(.system(size: 12, weight: .semibold))
                        .foregroundStyle(WatchColours.soft)
                }

                // Pulsing mic / send ring bound to watchOS Double Tap.
                Button {
                    if recorder.isRecording {
                        if let pcm = recorder.finish() {
                            session.sendAudio(pcm, target: target)
                        }
                        dismiss()
                    } else {
                        recorder.start()
                    }
                } label: {
                    ZStack {
                        Circle()
                            .fill(WatchColours.signal.opacity(0.22))
                            .frame(width: 78 + recorder.level * 18, height: 78 + recorder.level * 18)
                            .animation(.easeOut(duration: 0.12), value: recorder.level)
                        Circle()
                            .fill(recorder.isRecording ? WatchColours.signal : WatchColours.raised)
                            .frame(width: 64, height: 64)
                        Image(systemName: recorder.isRecording ? "arrow.up" : "mic.fill")
                            .font(.system(size: 24, weight: .bold))
                            .foregroundStyle(recorder.isRecording ? WatchColours.ground : WatchColours.ink)
                    }
                }
                .buttonStyle(.plain)
                .handGestureShortcut(.primaryAction)
                .accessibilityLabel(recorder.isRecording ? "Send voice message" : "Start recording")

                if let err = recorder.errorMessage {
                    Text(err)
                        .font(.system(size: 11))
                        .foregroundStyle(WatchColours.danger)
                        .multilineTextAlignment(.center)
                } else if recorder.isRecording {
                    Text(String(format: "Listening \u{00B7} %.0fs", recorder.elapsed))
                        .font(.system(size: 12, weight: .medium))
                        .foregroundStyle(WatchColours.signal)
                }

                Button("Cancel", role: .cancel) {
                    recorder.cancel()
                    dismiss()
                }
                .font(.system(size: 12))
                .buttonStyle(.plain)
                .foregroundStyle(WatchColours.soft)

                Divider().padding(.vertical, 2)

                // Dictation / Scribble fallback (works cleanly when you want to see exact words first).
                TextFieldLink(prompt: Text("Reply")) {
                    Label("Dictate / Type", systemImage: "keyboard")
                        .font(.system(size: 12, weight: .semibold))
                        .frame(maxWidth: .infinity)
                } onSubmit: { text in
                    recorder.cancel()
                    session.sendText(text, target: target)
                    dismiss()
                }
                .buttonStyle(.bordered)

                // Quick silent chips for meetings / quiet rooms.
                VStack(spacing: 6) {
                    HStack(spacing: 6) {
                        quickChip("Yes")
                        quickChip("No")
                    }
                    HStack(spacing: 6) {
                        quickChip("Your call")
                        quickChip("Keep going")
                    }
                }
            }
            .padding(.horizontal, 6)
        }
        .onAppear {
            recorder.onAutoStop = { pcm in
                session.sendAudio(pcm, target: target)
                dismiss()
            }
            recorder.start()
        }
        .onDisappear {
            if recorder.isRecording {
                recorder.cancel()
            }
        }
    }

    private func quickChip(_ text: String) -> some View {
        Button(text) {
            recorder.cancel()
            session.sendText(text, target: target)
            dismiss()
        }
        .font(.system(size: 11, weight: .semibold))
        .frame(maxWidth: .infinity)
        .buttonStyle(.bordered)
    }
}
