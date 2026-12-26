import Foundation
import Security

struct SessionTokens: Codable, Equatable {
    var authorization: String
    var authData: String?
    var refreshToken: String?
}

struct ResumeBookmark: Codable, Equatable {
    var gameId: Int64
    var sessionId: String
}

final class KeychainVault {
    private static let service = "dev.crownsoid.Crownsoid"
    private static let sessionAccount = "boosteroid-session"
    private static let resumeAccount = "boosteroid-resume"

    static func saveSession(_ tokens: SessionTokens) -> Bool {
        guard let data = try? JSONEncoder().encode(tokens) else { return false }
        return write(data, account: sessionAccount)
    }

    static func loadSession() -> SessionTokens? {
        guard let data = read(account: sessionAccount) else { return nil }
        return try? JSONDecoder().decode(SessionTokens.self, from: data)
    }

    static func clearSession() {
        delete(account: sessionAccount)
        delete(account: resumeAccount)
    }

    static func saveResume(gameId: Int64, sessionId: String) {
        let bookmark = ResumeBookmark(gameId: gameId, sessionId: sessionId)
        if let data = try? JSONEncoder().encode(bookmark) {
            _ = write(data, account: resumeAccount)
        }
    }

    static func loadResume() -> ResumeBookmark? {
        guard let data = read(account: resumeAccount) else { return nil }
        return try? JSONDecoder().decode(ResumeBookmark.self, from: data)
    }

    static func clearResume() {
        delete(account: resumeAccount)
    }

    private static func write(_ data: Data, account: String) -> Bool {
        let query: [CFString: Any] = [
            kSecClass: kSecClassGenericPassword,
            kSecAttrService: service,
            kSecAttrAccount: account
        ]
        SecItemDelete(query as CFDictionary)
        var attrs = query
        attrs[kSecValueData] = data
        attrs[kSecAttrAccessible] = kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
        return SecItemAdd(attrs as CFDictionary, nil) == errSecSuccess
    }

    private static func read(account: String) -> Data? {
        let query: [CFString: Any] = [
            kSecClass: kSecClassGenericPassword,
            kSecAttrService: service,
            kSecAttrAccount: account,
            kSecReturnData: true,
            kSecMatchLimit: kSecMatchLimitOne
        ]
        var result: AnyObject?
        let status = SecItemCopyMatching(query as CFDictionary, &result)
        guard status == errSecSuccess else { return nil }
        return result as? Data
    }

    private static func delete(account: String) {
        let query: [CFString: Any] = [
            kSecClass: kSecClassGenericPassword,
            kSecAttrService: service,
            kSecAttrAccount: account
        ]
        SecItemDelete(query as CFDictionary)
    }
}
