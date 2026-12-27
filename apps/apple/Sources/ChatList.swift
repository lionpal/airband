#if os(iOS)
import SwiftUI
import UIKit

// The chat on a phone or an iPad, as a list of UIKit's (a collection view), the way a chat is built on iOS.
//
// Each line is a row with its message's id. When the chat changes, the list is told which rows came, went or
// changed, and touches only those: a line that comes in below is added below, and nothing he is reading moves.
// The list keeps where it stands itself. At the end of the chat it stays at the end as lines come and as the
// room for it changes (the keyboard, the box he types in); scrolled back, it stays where he left it. A row is
// still drawn by the same SwiftUI views as before (Messages.swift), hosted in its cell.

/// One row of the chat: which it is, what it is drawn from (the row is drawn again only when that differs), and
/// its view.
struct ChatItem {
    let id: String
    let from: [AnyHashable]
    let view: AnyView
}

/// The way the screen around the chat moves it: to its end, or to one of its lines.
@MainActor final class ChatPilot {
    fileprivate weak var list: ChatList.Coordinator?
    fileprivate var pendingFoot: CGFloat = 0
    /// To the end of the chat, which it then keeps to as lines come.
    func toEnd(animated: Bool) { list?.toEnd(animated: animated) }
    /// A line brought into view, at the top of the screen or its middle. The chat no longer keeps to its end.
    func show(_ message: String, top: Bool, animated: Bool) { list?.show("m:" + message, top: top, animated: animated) }
    /// The chat stays where it is as lines come or grow, until he goes back to its end.
    func stay() { list?.follow(false) }
    /// Update the bottom inset height directly on UIKit without triggering a SwiftUI ChatRows rebuild.
    func setFoot(_ foot: CGFloat) {
        pendingFoot = foot
        list?.setFoot(foot)
    }
}

struct ChatList: UIViewRepresentable {
    /// Which chat this is: another one is a list begun afresh, at its end.
    let chat: String
    let items: [ChatItem]
    /// A chat shorter than the screen rests at the bottom of it, above the box he types in; this one at the top
    /// (an agent's chat with only its card).
    let atTop: Bool
    /// How tall the buttons over the bottom of the chat are: its end rests above them, and its lines run on
    /// under them as he scrolls.
    let foot: CGFloat
    /// The left edge is the swipe's (back from a chat, the drawer from everyone's): a touch that starts there
    /// scrolls the chat or pulls the edge, and never reaches the line under it.
    let edge: Bool
    let pilot: ChatPilot
    /// Whether the chat keeps to its end, and whether its end is on screen.
    let ended: (Bool, Bool) -> Void
    /// Whether he is scrolling it himself (his finger, or the glide after it).
    let byHand: (Bool) -> Void
    /// The messages on screen, by id.
    let seen: (Set<String>) -> Void

    func makeCoordinator() -> Coordinator { Coordinator() }

    func makeUIView(context: Context) -> Rows {
        let size = NSCollectionLayoutSize(widthDimension: .fractionalWidth(1), heightDimension: .estimated(96))
        let group = NSCollectionLayoutGroup.vertical(layoutSize: size, subitems: [NSCollectionLayoutItem(layoutSize: size)])
        let rows = Rows(frame: .zero, collectionViewLayout: UICollectionViewCompositionalLayout(section: NSCollectionLayoutSection(group: group)))
        rows.backgroundColor = .clear
        rows.allowsSelection = false
        rows.alwaysBounceVertical = true
        rows.keyboardDismissMode = .interactive
        rows.contentInsetAdjustmentBehavior = .always
        rows.selfSizingInvalidation = .enabledIncludingConstraints
        rows.accessibilityIdentifier = "chat"
        let coordinator = context.coordinator
        let cell = UICollectionView.CellRegistration<UICollectionViewCell, String> { [weak coordinator] cell, _, id in
            cell.backgroundConfiguration = .clear()
            // by its line's id: a cell is used again for another line, and what the row kept of the line before
            // (opened, waited for) is not the new line's
            cell.contentConfiguration = UIHostingConfiguration { coordinator?.items[id]?.view.id(id) }.margins(.all, 0)
        }
        coordinator.source = UICollectionViewDiffableDataSource<Int, String>(collectionView: rows) { rows, at, id in
            rows.dequeueConfiguredReusableCell(using: cell, for: at, item: id)
        }
        coordinator.rows = rows
        coordinator.foot = pilot.pendingFoot
        rows.delegate = coordinator
        rows.pilot = coordinator
        pilot.list = coordinator
        return rows
    }

    func updateUIView(_ rows: Rows, context: Context) {
        let c = context.coordinator
        (c.ended, c.byHand, c.seen) = (ended, byHand, seen)
        pilot.list = c
        c.atTop = atTop
        if pilot.pendingFoot > 0 && abs(c.foot - pilot.pendingFoot) > 0.5 {
            c.foot = pilot.pendingFoot
            rows.setNeedsLayout()
        } else if foot > 0 && abs(c.foot - foot) > 0.5 {
            c.foot = foot
            rows.setNeedsLayout()
        }
        rows.edge = edge
        c.take(chat: chat, items: items)
    }

    /// The collection view: it says when it has been laid out, which is when the chat is kept to its end.
    final class Rows: UICollectionView {
        fileprivate weak var pilot: Coordinator?
        fileprivate var edge = false
        override func hitTest(_ point: CGPoint, with event: UIEvent?) -> UIView? {
            let hit = super.hitTest(point, with: event)
            // at the left edge the touch is the list's own (it scrolls), not the line's (a name there is a button)
            if edge, hit != nil, convert(point, to: nil).x < Drawer.edge { return self }
            return hit
        }
        override func layoutSubviews() {
            super.layoutSubviews()
            pilot?.laidOut()
        }
    }

    @MainActor final class Coordinator: NSObject, UICollectionViewDelegate {
        fileprivate var source: UICollectionViewDiffableDataSource<Int, String>!
        fileprivate weak var rows: Rows?
        fileprivate var items: [String: ChatItem] = [:]
        private var order: [String] = []
        private var chat: String?
        fileprivate var atTop = false
        fileprivate var foot: CGFloat = 0
        fileprivate var ended: (Bool, Bool) -> Void = { _, _ in }
        fileprivate var byHand: (Bool) -> Void = { _ in }
        fileprivate var seen: (Set<String>) -> Void = { _ in }
        /// The chat keeps to its end: he is there, and has not scrolled away himself.
        private var following = true
        private var hand = false
        private var decelWatch = 0
        /// A glide of this list's own is under way (to the end, or to a line): it is not cut short by keeping to the end.
        private var gliding = false
        /// The next keeping to the end glides there: a line came in.
        private var glideNext = false
        private var told: (Bool, Bool)?
        private var toldSeen: Set<String> = []
        private var laying = false

        // MARK: what the chat holds

        fileprivate func take(chat: String, items new: [ChatItem]) {
            guard let rows else { return }
            var ids: [String] = []
            var changed: [String] = []
            var now: [String: ChatItem] = [:]
            ids.reserveCapacity(new.count)
            for item in new where now[item.id] == nil {
                ids.append(item.id)
                if let old = items[item.id], old.from != item.from { changed.append(item.id) }
                now[item.id] = item
            }
            let fresh = chat != self.chat
            guard fresh || ids != order || !changed.isEmpty else { return }
            let longer = !fresh && ids.count > order.count && ids.last != order.last
            (self.chat, items, order) = (chat, now, ids)
            var snapshot = NSDiffableDataSourceSnapshot<Int, String>()
            snapshot.appendSections([0])
            snapshot.appendItems(ids)
            if fresh {
                // another chat: begun afresh, at its end; never carry an in-flight hand scroll across chats
                handed(false)
                following = true
                (gliding, glideNext) = (false, false)
                source.applySnapshotUsingReloadData(snapshot)
            } else {
                snapshot.reconfigureItems(changed)
                glideNext = longer && following && rows.window != nil && UIApplication.shared.applicationState == .active && !UIAccessibility.isReduceMotionEnabled
                source.apply(snapshot, animatingDifferences: false)
            }
            rows.setNeedsLayout()
        }

        // MARK: where it stands

        private func endY(_ rows: UICollectionView) -> CGFloat {
            let inset = rows.adjustedContentInset
            return max(-inset.top, rows.contentSize.height - rows.bounds.height + inset.bottom)
        }

        /// After each layout: a short chat is put at the bottom of its room, a chat he is at the end of is kept
        /// there, and the screen around is told how the chat stands.
        fileprivate func laidOut() {
            guard let rows, !laying, rows.bounds.height > 0 else { return }
            laying = true
            defer { laying = false }
            let safe = rows.safeAreaInsets
            // the buttons stand over the bottom of the list: that much of it is inset, with the screen's own
            // edge below them when the list reaches it (it does not while the keyboard is up)
            var under = foot
            if let window = rows.window, window.bounds.height - rows.convert(rows.bounds, to: window).maxY < 1 { under += window.safeAreaInsets.bottom }
            let more = max(0, under - safe.bottom)
            if abs(rows.contentInset.bottom - more) > 0.5 {
                rows.contentInset.bottom = more
                rows.verticalScrollIndicatorInsets.bottom = more
            }
            let free = rows.bounds.height - safe.top - safe.bottom - more - rows.contentSize.height
            let top = atTop ? 0 : max(0, free)
            if abs(rows.contentInset.top - top) > 0.5 { rows.contentInset.top = top }
            if following, !hand, !gliding {
                let end = endY(rows)
                if abs(rows.contentOffset.y - end) > 0.5 {
                    if glideNext, end - rows.contentOffset.y < rows.bounds.height {
                        gliding = true
                        UIView.animate(withDuration: 0.2, delay: 0, options: [.curveEaseOut, .allowUserInteraction, .beginFromCurrentState]) {
                            rows.contentOffset.y = end
                        } completion: { [weak self] _ in
                            self?.gliding = false
                            rows.setNeedsLayout()
                        }
                    } else {
                        rows.contentOffset.y = end
                    }
                }
            }
            glideNext = false
            tell(rows)
        }

        private func endShown(_ rows: UICollectionView) -> Bool { rows.contentOffset.y >= endY(rows) - 11 }

        private func tell(_ rows: UICollectionView) {
            let now = (following, following || endShown(rows))
            if told == nil || told! != now {
                told = now
                // not in the middle of SwiftUI's own pass over the screen
                DispatchQueue.main.async { [weak self] in
                    guard let self, let told = self.told, told == now else { return }
                    self.ended(now.0, now.1)
                }
            }
            // a message is on screen when a good part of it is
            let window = CGRect(x: 0, y: rows.contentOffset.y + rows.adjustedContentInset.top, width: rows.bounds.width, height: rows.bounds.height - rows.adjustedContentInset.top - rows.adjustedContentInset.bottom)
            var ids = Set<String>()
            for cell in rows.visibleCells {
                guard let at = rows.indexPath(for: cell), let id = source.itemIdentifier(for: at), id.hasPrefix("m:") else { continue }
                let part = cell.frame.intersection(window).height
                if part >= min(cell.frame.height, window.height) * 0.3 { ids.insert(String(id.dropFirst(2))) }
            }
            if ids != toldSeen {
                toldSeen = ids
                DispatchQueue.main.async { [weak self] in
                    guard let self, self.toldSeen == ids else { return }
                    self.seen(ids)
                }
            }
        }

        fileprivate func follow(_ on: Bool) {
            following = on
            if let rows { on ? rows.setNeedsLayout() : tell(rows) }
        }

        fileprivate func setFoot(_ height: CGFloat) {
            guard abs(foot - height) > 0.5 else { return }
            foot = height
            rows?.setNeedsLayout()
        }

        fileprivate func toEnd(animated: Bool) {
            guard let rows else { return }
            handed(false)
            following = true
            if animated, !UIAccessibility.isReduceMotionEnabled, let last = order.indices.last {
                gliding = true
                rows.scrollToItem(at: IndexPath(item: last, section: 0), at: .bottom, animated: true)
                // the glide's end is not always told (nothing to move): a moment on it has ended
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.4) { [weak self] in
                    self?.gliding = false
                    rows.setNeedsLayout()
                }
            } else {
                rows.setNeedsLayout()
            }
        }

        fileprivate func show(_ id: String, top: Bool, animated: Bool) {
            guard let rows, let at = source.indexPath(for: id) else { return }
            handed(false)
            following = false
            rows.layoutIfNeeded()
            rows.scrollToItem(at: at, at: top ? .top : .centeredVertically, animated: animated && !UIAccessibility.isReduceMotionEnabled)
            if !animated {
                // the lines between were of a guessed height until now: once laid out, it is brought there exactly
                rows.layoutIfNeeded()
                rows.scrollToItem(at: at, at: top ? .top : .centeredVertically, animated: false)
            }
            tell(rows)
        }

        // MARK: his own scrolling

        private func handed(_ on: Bool) {
            guard hand != on else { return }
            hand = on
            byHand(on)
        }

        func scrollViewWillBeginDragging(_ scrollView: UIScrollView) {
            gliding = false
            handed(true)
            decelWatch += 1
            watchDeceleration(decelWatch)
        }

        func scrollViewDidScroll(_ scrollView: UIScrollView) {
            guard let rows, !laying else { return }
            // under his finger, he is at the end only while its end is on screen
            if hand { following = endShown(rows) }
            tell(rows)
        }

        func scrollViewDidEndDragging(_ scrollView: UIScrollView, willDecelerate: Bool) {
            if !willDecelerate {
                stopped()
            } else {
                // UIKit can drop `scrollViewDidEndDecelerating` when deceleration is interrupted by a tap or
                // snapshot update; verify shortly after and clear `hand` if the scroll view is already still.
                decelWatch += 1
                let mine = decelWatch
                watchDeceleration(mine)
            }
        }

        private func watchDeceleration(_ token: Int) {
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.5) { [weak self] in
                guard let self, self.decelWatch == token, self.hand, let rows = self.rows else { return }
                if !rows.isDragging && !rows.isDecelerating {
                    self.stopped()
                } else {
                    self.watchDeceleration(token)
                }
            }
        }

        func scrollViewDidEndDecelerating(_ scrollView: UIScrollView) { stopped() }

        func scrollViewDidScrollToTop(_ scrollView: UIScrollView) { stopped() }

        func scrollViewDidEndScrollingAnimation(_ scrollView: UIScrollView) {
            gliding = false
            scrollView.setNeedsLayout()
        }

        private func stopped() {
            guard let rows else { return }
            if hand { following = endShown(rows) }
            handed(false)
            rows.setNeedsLayout()
        }
    }
}
#endif
