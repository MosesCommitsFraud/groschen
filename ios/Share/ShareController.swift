import SwiftUI
import UIKit

/// The start of the share extension. It only puts files into the inbox; the app makes a receipt of them, and it alone
/// talks to the server.
@objc(ShareController)
final class ShareController: UIViewController {
    private var items: SharedItems?
    private var isDone = false

    override func viewDidLoad() {
        super.viewDidLoad()
        view.backgroundColor = .clear
        let host = UIHostingController(rootView: card(.loading))
        host.view.backgroundColor = .clear
        addChild(host)
        host.view.frame = view.bounds
        host.view.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        view.addSubview(host.view)
        host.didMove(toParent: self)
        Task {
            let providers = (extensionContext?.inputItems as? [NSExtensionItem] ?? []).flatMap { $0.attachments ?? [] }
            do {
                guard let inbox = Inbox.group else { throw SharedItems.Problem.noGroup }
                let items = try await SharedItems.collect(providers, into: inbox)
                // given up while a large file was copied
                guard !isDone else { return inbox.remove(items.folder) }
                self.items = items
                host.rootView = card(.ready(items))
            } catch {
                host.rootView = card(.failed(error.localizedDescription))
            }
        }
    }

    private func card(_ content: ShareCard.Content) -> ShareCard {
        ShareCard(content: content) { [weak self] in self?.add($0) } cancel: { [weak self] in self?.cancel() }
    }

    private func add(_ note: String) {
        guard !isDone, let items, let inbox = Inbox.group else { return }
        isDone = true
        do {
            try items.hand(to: inbox, id: EntryID.new(), note: note)
            extensionContext?.completeRequest(returningItems: nil)
        } catch {
            extensionContext?.cancelRequest(withError: error)
        }
    }

    private func cancel() {
        guard !isDone else { return }
        isDone = true
        if let items { Inbox.group?.remove(items.folder) }
        extensionContext?.cancelRequest(withError: CocoaError(.userCancelled))
    }
}
