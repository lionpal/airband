#if os(iOS)
import SwiftUI
import UIKit

/// Direct imperative handle to the persistently mounted `ComposerField.Box` so tapping the keyboard button
/// focuses the already-warm `UITextView` directly in the tap handler without tearing down and recreating the
/// text view or calling `becomeFirstResponder()` during a zero-frame SwiftUI mount pass.
@MainActor final class ComposerController {
    fileprivate weak var box: ComposerField.Box?

    func focus() {
        guard let box else { return }
        box.isHidden = false
        box.isAccessibilityElement = true
        box.isUserInteractionEnabled = true
        box.wantFocus = true
        box.focusIfNeeded()
    }

    func blur() {
        guard let box else { return }
        box.wantFocus = false
        if box.isFirstResponder {
            box.resignFirstResponder()
        }
    }
}

/// Native UIKit multi-line text input for the iOS composer.
/// Kept persistently mounted in the view hierarchy so UIKit's `UITextView` and its remote keyboard session
/// stay warm in memory across open/close cycles instead of cold-starting on every tap.
struct ComposerField: UIViewRepresentable {
    @Binding var text: String
    let placeholder: String
    @Binding var focused: Bool
    var visible: Bool = true
    var controller: ComposerController? = nil

    static let minHeight: CGFloat = 54
    private static let font = UIFont.systemFont(ofSize: 17)
    private static let horizontalInset: CGFloat = 14
    private static let verticalInset: CGFloat = max(12, floor((minHeight - font.lineHeight) / 2))
    private static let maxLines: CGFloat = 4
    private static let maxHeight: CGFloat = ceil(font.lineHeight * maxLines) + verticalInset * 2

    func makeCoordinator() -> Coordinator { Coordinator(self) }

    func makeUIView(context: Context) -> Box {
        let view = Box()
        view.delegate = context.coordinator
        view.font = Self.font
        view.textColor = UIColor(Palette.ink)
        view.tintColor = UIColor(Palette.signal)
        view.backgroundColor = .clear
        view.keyboardAppearance = .dark
        view.isScrollEnabled = false
        view.textContainer.lineFragmentPadding = 0
        view.textContainerInset = UIEdgeInsets(
            top: Self.verticalInset,
            left: Self.horizontalInset,
            bottom: Self.verticalInset,
            right: Self.horizontalInset
        )
        view.setContentHuggingPriority(.defaultLow, for: .horizontal)
        view.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        view.setPlaceholder(placeholder)
        view.text = text
        if !text.isEmpty {
            let end = (text as NSString).length
            view.selectedRange = NSRange(location: end, length: 0)
            view.placeCaretAtEnd = true
        }
        view.updatePlaceholder()
        view.isHidden = !visible
        view.isAccessibilityElement = visible
        view.isUserInteractionEnabled = visible
        view.wantFocus = focused && visible
        controller?.box = view
        return view
    }

    func updateUIView(_ uiView: Box, context: Context) {
        context.coordinator.parent = self
        controller?.box = uiView
        if uiView.isHidden != !visible {
            uiView.isHidden = !visible
        }
        if uiView.isAccessibilityElement != visible {
            uiView.isAccessibilityElement = visible
        }
        if uiView.isUserInteractionEnabled != visible {
            uiView.isUserInteractionEnabled = visible
        }
        uiView.setPlaceholder(placeholder)
        if uiView.text != text {
            if text.isEmpty {
                // Clear active IME marked text too so nothing lingers visually after Send.
                uiView.unmarkText()
                uiView.text = ""
                uiView.updatePlaceholder()
                uiView.invalidateIntrinsicContentSize()
            } else if uiView.markedTextRange == nil {
                uiView.text = text
                let end = (text as NSString).length
                uiView.selectedRange = NSRange(location: end, length: 0)
                uiView.updatePlaceholder()
                uiView.invalidateIntrinsicContentSize()
            }
        }
        let shouldFocus = focused && visible
        uiView.wantFocus = shouldFocus
        if shouldFocus {
            uiView.focusIfNeeded()
        } else if uiView.isFirstResponder {
            uiView.resignFirstResponder()
        }
    }

    func sizeThatFits(_ proposal: ProposedViewSize, uiView: Box, context: Context) -> CGSize? {
        let width = proposal.width.flatMap { $0.isFinite && $0 > 0 ? $0 : nil }
            ?? (uiView.bounds.width > 0 ? uiView.bounds.width : 240)
        // While kept warm behind the microphone buttons, stay at minimum height so multi-line drafts never
        // inflate the button row.
        guard visible else {
            return CGSize(width: width, height: Self.minHeight)
        }
        let measured = uiView.sizeThatFits(CGSize(width: max(40, width), height: .greatestFiniteMagnitude)).height
        let clamped = min(Self.maxHeight, max(Self.minHeight, ceil(measured)))
        let scroll = measured > Self.maxHeight + 1
        if uiView.isScrollEnabled != scroll {
            uiView.isScrollEnabled = scroll
        }
        return CGSize(width: width, height: clamped)
    }

    final class Box: UITextView {
        var wantFocus = false
        var placeCaretAtEnd = false
        private var pendingFocus = false
        private let placeholderLabel: UILabel = {
            let label = UILabel()
            label.font = ComposerField.font
            label.textColor = UIColor(Palette.quiet)
            label.numberOfLines = 1
            label.lineBreakMode = .byTruncatingTail
            label.isUserInteractionEnabled = false
            label.isAccessibilityElement = false
            return label
        }()

        override init(frame: CGRect, textContainer: NSTextContainer?) {
            super.init(frame: frame, textContainer: textContainer)
            addSubview(placeholderLabel)
        }

        required init?(coder: NSCoder) { fatalError("init(coder:) has not been implemented") }

        func setPlaceholder(_ text: String) {
            if placeholderLabel.text != text {
                placeholderLabel.text = text
                // Name the text view after the same destination the placeholder shows.
                accessibilityLabel = text
            }
        }

        func updatePlaceholder() {
            placeholderLabel.isHidden = !text.isEmpty
        }

        override func layoutSubviews() {
            super.layoutSubviews()
            let inset = textContainerInset
            let pad = textContainer.lineFragmentPadding
            let x = inset.left + pad
            let width = max(0, bounds.width - x - inset.right - pad)
            let height = ceil(ComposerField.font.lineHeight)
            let frame = CGRect(x: x, y: inset.top, width: width, height: height)
            if placeholderLabel.frame != frame {
                placeholderLabel.frame = frame
            }
            if wantFocus, !isFirstResponder, !isHidden, window != nil, bounds.width > 0, bounds.height > 0 {
                scheduleFocus()
            }
        }

        override func didMoveToWindow() {
            super.didMoveToWindow()
            if window != nil, wantFocus, !isHidden, !isFirstResponder {
                scheduleFocus()
            }
        }

        func focusIfNeeded() {
            guard window != nil, wantFocus, !isHidden, !isFirstResponder else { return }
            // Only focus synchronously when the text view is already laid out with a valid frame; during a fresh
            // mount (`bounds == .zero`), wait one runloop turn so UIKit's keyboard surface never stalls blank.
            if bounds.width > 0, bounds.height > 0 {
                let moveEnd = placeCaretAtEnd
                placeCaretAtEnd = false
                if becomeFirstResponder() {
                    if moveEnd { moveCaretToEnd() }
                    return
                }
                placeCaretAtEnd = moveEnd
            }
            scheduleFocus()
        }

        private func scheduleFocus() {
            guard !pendingFocus else { return }
            pendingFocus = true
            DispatchQueue.main.async { [weak self] in
                guard let self else { return }
                self.pendingFocus = false
                guard self.window != nil, self.wantFocus, !self.isHidden, !self.isFirstResponder else { return }
                let moveEnd = self.placeCaretAtEnd
                self.placeCaretAtEnd = false
                if self.becomeFirstResponder(), moveEnd {
                    self.moveCaretToEnd()
                }
            }
        }

        private func moveCaretToEnd() {
            let end = ((text ?? "") as NSString).length
            selectedRange = NSRange(location: end, length: 0)
        }
    }

    @MainActor final class Coordinator: NSObject, UITextViewDelegate {
        var parent: ComposerField
        init(_ parent: ComposerField) { self.parent = parent }

        func textViewDidChange(_ textView: UITextView) {
            if let box = textView as? Box { box.updatePlaceholder() }
            textView.invalidateIntrinsicContentSize()
            let next = textView.text ?? ""
            if parent.text != next {
                parent.text = next
            }
        }

        func textViewDidBeginEditing(_ textView: UITextView) {
            if let box = textView as? Box { box.placeCaretAtEnd = false }
            if !parent.focused {
                DispatchQueue.main.async { self.parent.focused = true }
            }
        }

        func textViewDidEndEditing(_ textView: UITextView) {
            if parent.focused {
                DispatchQueue.main.async { self.parent.focused = false }
            }
        }
    }
}
#endif
