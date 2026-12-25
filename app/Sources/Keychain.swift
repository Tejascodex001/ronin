import Foundation
import Security

/// Keys of AI services. They live in the macOS Keychain and nowhere else: not in the settings file, the log, an error text or a command line.
/// Without an Apple developer team in the signature, macOS ties an item to the very build that made it. So after an update it asks you once for each key;
/// then the item is made anew by the new build, and it stays quiet until the next update.
enum Keys {
    /// The tests keep their made-up keys here, so they never touch the real Keychain.
    nonisolated(unsafe) static var fake: [String: String]?
    nonisolated(unsafe) private static var seen: [String: String] = [:]
    /// What you said no to. Without this, macOS would ask again at every question.
    nonisolated(unsafe) private static var refused: Set<String> = []
    /// The fingerprint of this build, kept as the item's comment.
    private static let build: String = {
        var c: SecCode?, s: SecStaticCode?, i: CFDictionary?; guard SecCodeCopySelf([], &c) == errSecSuccess, let c, SecCodeCopyStaticCode(c, [], &s) == errSecSuccess, let s, SecCodeCopySigningInformation(s, [], &i) == errSecSuccess else { return "" }
        return ((i as? [String: Any])?[kSecCodeInfoUnique as String] as? Data ?? Data()).map { String(format: "%02x", $0) }.joined()
    }()
    private static let lock = NSLock(), service = "Ronin brain key"
    private static func query(_ a: String) -> [String: Any] { [kSecClass as String: kSecClassGenericPassword, kSecAttrService as String: service, kSecAttrAccount as String: a] }
    /// The server is part of the name, so a changed address can never be handed the key of the old one.
    private static func name(_ m: Mind) -> String { "\(m.id)@\(m.host)" }

    static func read(_ m: Mind) -> String? {
        let n = name(m); if let fake { return fake[m.id] ?? fake[n] }
        if let k = lock.withLock({ seen[n] }) { return k }; if lock.withLock({ refused.contains(n) }) { return nil }
        var q = query(n), out: CFTypeRef?; q[kSecReturnData as String] = true; q[kSecReturnAttributes as String] = true
        let s = SecItemCopyMatching(q as CFDictionary, &out)
        guard s == errSecSuccess, let o = out as? [String: Any], let d = o[kSecValueData as String] as? Data else { if s != errSecItemNotFound { lock.withLock { _ = refused.insert(n) } }; return nil }
        let k = String(decoding: d, as: UTF8.self); lock.withLock { seen[n] = k }
        if o[kSecAttrComment as String] as? String != build { _ = put(k, n, o[kSecAttrLabel as String] as? String ?? "Ronin") }; return k
    }
    /// Always a new item: one that is only changed would go on belonging to the build that first made it.
    private static func put(_ k: String, _ n: String, _ label: String) -> OSStatus {
        SecItemDelete(query(n) as CFDictionary)
        return SecItemAdd(query(n).merging([kSecValueData as String: Data(k.utf8), kSecAttrLabel as String: label, kSecAttrComment as String: build]) { $1 } as CFDictionary, nil)
    }
    /// What is wrong with it, or nil when it was saved.
    static func save(_ raw: String, _ m: Mind) -> String? {
        let k = raw.trimmed, n = name(m)
        guard !k.isEmpty, k.count < 4000, k.unicodeScalars.allSatisfy({ $0.value > 32 && $0.value < 127 }) else { return "That doesn't look like a key. It should be one word, without spaces." }
        if fake != nil { fake?[n] = k; return nil }
        let s = put(k, n, "Ronin: \(m.name)")
        guard s == errSecSuccess else { return "The Keychain didn't take the key: \(SecCopyErrorMessageString(s, nil) as String? ?? "error \(s)")." }
        lock.withLock { seen[n] = k; refused.remove(n) }; return nil
    }
    static func forget(_ m: Mind) { let n = name(m); if fake != nil { fake?[n] = nil; return }; lock.withLock { seen[n] = nil }; SecItemDelete(query(n) as CFDictionary) }
    /// Servers like to repeat a part of the key in their error. Nothing that looks like one is shown.
    static func scrub(_ s: String, _ key: String?) -> String {
        var t = s; if let key, key.count > 3 { t = t.replacingOccurrences(of: key, with: "…") }
        return t.replacing(regex: "\\b(?:sk|pk|rk|gsk|xai|key|AIza|hf|tok)[-_A-Za-z0-9]*[-_*.][-_*.A-Za-z0-9]{4,}|\\bAIza\\S{8,}|[Bb]earer\\s+\\S+|\\S*\\*{3,}\\S*", with: "…")
    }
}
