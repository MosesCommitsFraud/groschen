import Foundation
import GroschenCore
import Security

/// The key of this device stays on this iPhone: it is not part of backups and does not move to a new one. Only the app
/// itself can read it; the extensions never talk to the server.
nonisolated final class Keychain: Secrets {
    private func query(_ name: String) -> [CFString: Any] {
        [kSecClass: kSecClassGenericPassword, kSecAttrService: Bundle.main.bundleIdentifier ?? "groschen", kSecAttrAccount: name]
    }

    func read(name: String) -> Data? {
        var q = query(name)
        q[kSecReturnData] = true
        var found: CFTypeRef?
        return SecItemCopyMatching(q as CFDictionary, &found) == errSecSuccess ? found as? Data : nil
    }

    func write(name: String, value: Data?) -> Bool {
        let gone = SecItemDelete(query(name) as CFDictionary)
        guard let value else { return gone == errSecSuccess || gone == errSecItemNotFound }
        var q = query(name)
        q[kSecValueData] = value
        // readable in the background, for sending after the first unlock
        q[kSecAttrAccessible] = kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
        return SecItemAdd(q as CFDictionary, nil) == errSecSuccess
    }
}

/// The preview has nothing to keep.
nonisolated final class NoSecrets: Secrets {
    func read(name: String) -> Data? { nil }
    func write(name: String, value: Data?) -> Bool { true }
}

/// Passes the core's calls, which come from any thread and often several at once, on to the main thread as one.
nonisolated final class Changes: GroschenCore.Observer {
    private let pass: AsyncStream<Void>.Continuation
    let stream: AsyncStream<Void>

    init() {
        (stream, pass) = AsyncStream.makeStream(bufferingPolicy: .bufferingNewest(1))
    }

    func changed() { pass.yield() }
}
