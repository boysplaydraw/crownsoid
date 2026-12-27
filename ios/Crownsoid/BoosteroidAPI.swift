import Foundation
import UIKit

enum BoosteroidError: LocalizedError {
    case message(String)
    case loginRequired
    case network(String)

    var errorDescription: String? {
        switch self {
        case .message(let msg): return msg
        case .loginRequired: return "Oturum doğrulanamadı. Lütfen yeniden giriş yap."
        case .network(let msg): return msg
        }
    }
}

struct GameItem: Identifiable, Equatable, Hashable {
    let id: Int64
    var name: String
    var description: String
    var coverURL: URL?
    var stores: [String]
    var genre: String
    var publisher: String

    var primaryStore: String {
        stores.first ?? "Boosteroid"
    }

    var initials: String {
        let chars = name
            .split(whereSeparator: { $0.isWhitespace })
            .compactMap { $0.first }
            .prefix(2)
        let out = String(chars).uppercased()
        return out.isEmpty ? "GM" : out
    }

    mutating func merge(with detail: GameItem) {
        if !detail.name.isEmpty { name = detail.name }
        if !detail.description.isEmpty { description = detail.description }
        if coverURL == nil { coverURL = detail.coverURL }
        if !detail.stores.isEmpty { stores = detail.stores }
        if !detail.genre.isEmpty { genre = detail.genre }
        if !detail.publisher.isEmpty { publisher = detail.publisher }
    }
}

struct UserProfile: Equatable {
    var loaded: Bool = false
    var displayName: String = ""
    var email: String = ""
    var country: String = ""
    var avatarURL: String = ""
    var subscriptionActive: Bool?
    var subscriptionPlan: String = ""
    var subscriptionStatus: String = ""
    var subscriptionUntil: String = ""

    var displayTitle: String {
        if !displayName.isEmpty { return displayName }
        if !email.isEmpty { return email.components(separatedBy: "@").first ?? "Boosteroid" }
        return "Boosteroid Hesabı"
    }

    var initials: String {
        let chars = displayTitle
            .split(whereSeparator: { $0.isWhitespace })
            .compactMap { $0.first }
            .prefix(2)
        let out = String(chars).uppercased()
        return out.isEmpty ? "BH" : out
    }

    mutating func merge(json value: Any) {
        if let arr = value as? [Any] {
            var bestScore = -1
            var bestObj: [String: Any]?
            for item in arr {
                guard let dict = item as? [String: Any] else { continue }
                let status = parseSubStatus(dict)
                let score = (status?.0 == true) ? 2 : (status != nil ? 1 : 0)
                if score > bestScore {
                    bestScore = score
                    bestObj = dict
                }
            }
            if let best = bestObj {
                mergeSubscriptionObject(best)
            }
            return
        }
        guard let dict = value as? [String: Any] else { return }

        if let dataObj = dict["data"] {
            if let nestedDict = dataObj as? [String: Any] {
                merge(json: nestedDict)
            } else if let nestedArr = dataObj as? [Any] {
                merge(json: nestedArr)
            }
        }
        if let userObj = dict["user"] as? [String: Any] {
            merge(json: userObj)
        }

        if displayName.isEmpty {
            if let full = BoosteroidParser.cleanText(dict["fullName"] ?? dict["full_name"] ?? dict["name"] ?? dict["displayName"] ?? dict["username"] ?? dict["nickname"], max: 64) {
                displayName = full
            } else {
                let first = BoosteroidParser.cleanText(dict["firstName"] ?? dict["first_name"], max: 32) ?? ""
                let last = BoosteroidParser.cleanText(dict["lastName"] ?? dict["last_name"], max: 32) ?? ""
                let joined = "\(first) \(last)".trimmingCharacters(in: .whitespaces)
                if !joined.isEmpty { displayName = joined }
            }
        }
        if email.isEmpty, let mail = BoosteroidParser.cleanText(dict["email"] ?? dict["mail"], max: 96) {
            email = mail
        }
        if country.isEmpty, let c = BoosteroidParser.cleanText(dict["country"] ?? dict["countryCode"] ?? dict["country_code"], max: 32) {
            country = c
        }
        if avatarURL.isEmpty {
            for k in ["avatar", "avatarUrl", "avatar_url", "photo", "photoUrl", "photo_url",
                      "picture", "pictureUrl", "picture_url", "profileImage", "profile_image",
                      "profilePicture", "profile_picture", "image", "imageUrl", "image_url"] {
                if let val = dict[k], let u = BoosteroidParser.extractURL(from: val, depth: 0) {
                    avatarURL = u.absoluteString
                    break
                }
            }
        }

        mergeSubscriptionObject(dict)

        for key in ["subscription", "activeSubscription", "active_subscription", "billingSubscription"] {
            if let sub = dict[key] { merge(json: sub) }
        }
        for key in ["subscriptions", "items", "results"] {
            if let arr = dict[key] as? [Any] { merge(json: arr) }
        }
    }

    private mutating func mergeSubscriptionObject(_ dict: [String: Any]) {
        if let (active, label) = parseSubStatus(dict) {
            if subscriptionActive != true || active {
                subscriptionActive = active
                subscriptionStatus = label
            }
        }
        if subscriptionPlan.isEmpty {
            for k in ["planName", "plan_name", "planTitle", "plan_title", "tariffName", "tariff_name", "tariffTitle", "tariff_title", "subscriptionName", "subscription_name", "packageName", "productName", "tier"] {
                if let s = BoosteroidParser.cleanText(dict[k], max: 64) {
                    subscriptionPlan = s
                    break
                }
            }
            if subscriptionPlan.isEmpty {
                for nestedKey in ["billingPlan", "billing_plan", "billingTariff", "billing_tariff", "plan", "tariff"] {
                    if let nested = dict[nestedKey] as? [String: Any],
                       let s = BoosteroidParser.cleanText(nested["title"] ?? nested["name"] ?? nested["description"], max: 64) {
                        subscriptionPlan = s
                        break
                    }
                }
            }
        }
        if subscriptionUntil.isEmpty {
            for k in ["nextPaymentDatetime", "next_payment_datetime", "canceledDatetime", "canceled_datetime", "expiresAt", "expires_at", "expireAt", "endDate", "end_date", "validUntil", "valid_until", "renewalDate", "renewal_date", "nextBillingDate"] {
                if let d = BoosteroidParser.formatDate(dict[k]) {
                    subscriptionUntil = d
                    break
                }
            }
        }
    }

    private func parseSubStatus(_ dict: [String: Any]) -> (Bool, String)? {
        if let isActive = dict["isActive"] as? Bool {
            if let raw = (dict["statusCode"] ?? dict["status_code"] ?? dict["status"]) as? String,
               let parsed = statusFromString(raw) {
                return parsed
            }
            return (isActive, isActive ? "Aktif" : "Pasif")
        }
        if let raw = (dict["statusCode"] ?? dict["status_code"] ?? dict["status"] ?? dict["state"]) as? String {
            return statusFromString(raw)
        }
        return nil
    }

    private func statusFromString(_ raw: String) -> (Bool, String)? {
        switch raw.trimmingCharacters(in: .whitespacesAndNewlines).uppercased() {
        case "ACTIVE", "STATUS_ACTIVE", "PAID", "VALID", "ENABLED", "SUBSCRIBED", "SUCCEEDED":
            return (true, "Aktif")
        case "TRIAL", "TRIALING", "STATUS_TRIAL":
            return (true, "Deneme")
        case "CANCELLED", "CANCELED", "STATUS_CANCELLED", "STATUS_CANCELED":
            return (false, "İptal Edildi")
        case "EXPIRED", "ENDED", "OVERDUE", "STATUS_EXPIRED":
            return (false, "Süresi Doldu")
        case "INACTIVE", "NONE", "FREE", "UNPAID", "PAST_DUE", "SUSPENDED", "DISABLED":
            return (false, "Abonelik Yok")
        default:
            return nil
        }
    }

    static func fromJWT(_ authorization: String) -> UserProfile {
        var profile = UserProfile()
        let token = authorization
            .replacingOccurrences(of: "(?i)^bearer\\s+", with: "", options: .regularExpression)
            .trimmingCharacters(in: .whitespacesAndNewlines)
        let parts = token.split(separator: ".")
        guard parts.count == 3 else { return profile }
        var base64 = String(parts[1])
            .replacingOccurrences(of: "-", with: "+")
            .replacingOccurrences(of: "_", with: "/")
        let rem = base64.count % 4
        if rem > 0 { base64.append(String(repeating: "=", count: 4 - rem)) }
        guard let data = Data(base64Encoded: base64),
              let json = try? JSONSerialization.jsonObject(with: data) else { return profile }
        profile.merge(json: json)
        return profile
    }
}

enum BoosteroidParser {
    static let host = "https://cloud.boosteroid.com"
    static let userAgent = "Crownsoid/0.1 (compatible; BoosteroidAndroidTVClient tv.1.2.9)"

    static func cleanText(_ value: Any?, max: Int) -> String? {
        guard let str = value as? String else { return nil }
        let trimmed = str.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty, trimmed.unicodeScalars.allSatisfy({ !CharacterSet.controlCharacters.contains($0) }) else {
            return nil
        }
        return String(trimmed.prefix(max))
    }

    static func formatDate(_ value: Any?) -> String? {
        if let s = value as? String {
            let t = s.trimmingCharacters(in: .whitespacesAndNewlines)
            if t.count >= 10 {
                let prefix10 = String(t.prefix(10))
                if prefix10.range(of: "^\\d{4}-\\d{2}-\\d{2}$", options: .regularExpression) != nil {
                    return prefix10
                }
            }
            if let num = Int64(t) { return unixToYMD(num) }
        } else if let n = value as? NSNumber {
            return unixToYMD(n.int64Value)
        }
        return nil
    }

    static func unixToYMD(_ rawEpoch: Int64) -> String? {
        guard rawEpoch > 0 else { return nil }
        let secs = rawEpoch > 10_000_000_000 ? rawEpoch / 1000 : rawEpoch
        let date = Date(timeIntervalSince1970: TimeInterval(secs))
        let cal = Calendar(identifier: .gregorian)
        let comps = cal.dateComponents(in: TimeZone(secondsFromGMT: 0)!, from: date)
        guard let y = comps.year, let m = comps.month, let d = comps.day, (2000...2150).contains(y) else {
            return nil
        }
        return String(format: "%04d-%02d-%02d", y, m, d)
    }

    static func scalarString(_ value: Any?) -> String {
        if let s = value as? String { return s.trimmingCharacters(in: .whitespacesAndNewlines) }
        if let n = value as? NSNumber {
            if CFGetTypeID(n) == CFBooleanGetTypeID() { return "" }
            return n.stringValue
        }
        return ""
    }

    static func canonicalStore(_ raw: String) -> String? {
        let lower = raw.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        if lower.isEmpty { return nil }
        if lower.contains("steam") { return "Steam" }
        if lower.contains("epic") { return "Epic Games" }
        if lower.contains("rockstar") { return "Rockstar Games Launcher" }
        if lower.contains("ubisoft") || lower.contains("uplay") { return "Ubisoft Connect" }
        if lower == "ea" || lower.contains("ea app") || lower.contains("ea_app") || lower.contains("ea-app") || lower.contains("origin") || lower.contains("electronic arts") { return "EA App" }
        if lower.contains("xbox") || lower.contains("microsoft") || lower.contains("game pass") || lower.contains("gamepass") { return "Xbox" }
        if lower.contains("battle.net") || lower.contains("battlenet") || lower.contains("blizzard") { return "Battle.net" }
        if lower.contains("wargaming") { return "Wargaming" }
        if lower.contains("riot") { return "Riot Games" }
        if lower == "gog" || lower.contains("gog.com") || lower.contains("gog galaxy") { return "GOG" }
        if lower.contains("standalone") || lower.contains("direct") { return "Standalone" }
        return nil
    }

    static func extractStores(from dict: [String: Any], title: String) -> [String] {
        var found: [String] = []
        func push(_ candidate: String) {
            guard let canon = canonicalStore(candidate), !found.contains(canon) else { return }
            found.append(canon)
        }
        func scan(_ val: Any?, depth: Int) {
            guard depth > 0, let val else { return }
            if let s = val as? String {
                push(s)
            } else if let arr = val as? [Any] {
                for item in arr.prefix(16) { scan(item, depth: depth - 1) }
            } else if let d = val as? [String: Any] {
                for k in ["name", "title", "label", "slug", "store", "launcher", "platform", "icon", "url", "src"] {
                    if let v = d[k] { scan(v, depth: depth - 1) }
                }
            }
        }
        let keys = ["store", "stores", "storeName", "store_name", "storeTitle", "gameStore", "gameStores",
                    "launcher", "launchers", "launcherName", "platform", "platforms", "platformName",
                    "gamePlatform", "distribution", "distributions", "provider", "providers",
                    "retailer", "drm", "client", "vendor", "marketplace", "storeIcon", "store_icon",
                    "launcherIcon", "platformIcon", "icons", "badges", "tags", "labels"]
        for k in keys {
            if let v = dict[k] { scan(v, depth: 3) }
        }
        if found.isEmpty {
            let trimmedTitle = title.trimmingCharacters(in: .whitespacesAndNewlines)
            if let open = trimmedTitle.lastIndex(of: "("), let close = trimmedTitle.lastIndex(of: ")"), open < close {
                let inside = String(trimmedTitle[trimmedTitle.index(after: open)..<close])
                push(inside)
            }
        }
        if found.isEmpty, let slug = dict["slug"] as? String {
            push(slug)
        }
        return found
    }

    static func findCoverURL(in dict: [String: Any]) -> URL? {
        let keys = ["cover", "coverUrl", "cover_url", "poster", "posterUrl", "poster_url",
                    "image", "imageUrl", "image_url", "thumbnail", "banner",
                    "backgroundImage", "background", "media", "images", "assets", "icon", "logo"]
        for k in keys {
            if let u = extractURL(from: dict[k], depth: 3) { return u }
        }
        return nil
    }

    static func isBoosteroidHost(_ raw: String) -> Bool {
        let hostOnly = raw.trimmingCharacters(in: .whitespacesAndNewlines)
            .lowercased()
            .components(separatedBy: ":").first ?? ""
        if hostOnly.isEmpty || hostOnly.count > 253 || !hostOnly.hasSuffix(".boosteroid.com") || hostOnly.contains("..") {
            return false
        }
        return hostOnly.split(separator: ".").allSatisfy { label in
            !label.isEmpty && !label.hasPrefix("-") && !label.hasSuffix("-") &&
            label.unicodeScalars.allSatisfy {
                ($0.value >= 97 && $0.value <= 122) || ($0.value >= 48 && $0.value <= 57) || $0.value == 45
            }
        }
    }

    static func isPublicHTTPSHost(_ raw: String) -> Bool {
        let h = raw.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        if h.isEmpty || h.count > 253 || !h.contains(".") || h.contains("..") || h.contains(":") {
            return false
        }
        if h == "localhost" || h.hasSuffix(".localhost") || h.hasSuffix(".local") || h.hasSuffix(".internal") {
            return false
        }
        if h.unicodeScalars.allSatisfy({ ($0.value >= 48 && $0.value <= 57) || $0.value == 46 }) {
            return false
        }
        return h.split(separator: ".").allSatisfy { label in
            !label.isEmpty && !label.hasPrefix("-") && !label.hasSuffix("-") &&
            label.unicodeScalars.allSatisfy {
                ($0.value >= 97 && $0.value <= 122) || ($0.value >= 48 && $0.value <= 57) || $0.value == 45
            }
        }
    }

    static func extractURL(from value: Any?, depth: Int) -> URL? {
        guard depth > 0, let value else { return nil }
        if let raw = value as? String {
            let s = raw.trimmingCharacters(in: .whitespacesAndNewlines)
            guard !s.isEmpty, s.count <= 4096 else { return nil }
            let normalized: String
            if s.hasPrefix("//") { normalized = "https:\(s)" }
            else if s.hasPrefix("/") { normalized = "\(host)\(s)" }
            else { normalized = s }
            guard normalized.hasPrefix("https://"),
                  normalized.unicodeScalars.allSatisfy({ $0.value > 0x20 && $0.value != 0x7f }),
                  let url = URL(string: normalized),
                  url.user == nil,
                  let h = url.host, isPublicHTTPSHost(h) else { return nil }
            return url
        }
        if let arr = value as? [Any] {
            for item in arr.prefix(16) {
                if let u = extractURL(from: item, depth: depth - 1) { return u }
            }
        } else if let d = value as? [String: Any] {
            for k in ["url", "src", "imageUrl", "cover", "poster", "medium", "large", "original", "image", "path"] {
                if let u = extractURL(from: d[k], depth: depth - 1) { return u }
            }
        }
        return nil
    }

    static func parseGame(_ raw: Any, outer: [String: Any]? = nil) -> GameItem? {
        guard let dict = raw as? [String: Any] else { return nil }
        var obj = dict
        for nestedKey in ["application", "app", "game", "item", "entry"] {
            if let nested = dict[nestedKey] as? [String: Any] {
                obj = nested
                break
            }
        }
        let idStr = ["appId", "applicationId", "application_id", "app_id", "id", "gameId"]
            .compactMap { let s = scalarString(obj[$0]); return s.isEmpty ? nil : s }
            .first ?? ""
        guard let id = Int64(idStr), id > 0 else { return nil }
        let name = ["name", "title", "displayName"]
            .compactMap { cleanText(obj[$0], max: 140) }
            .first ?? ""
        guard !name.isEmpty else { return nil }
        let desc = ["description", "about", "summary", "shortDescription", "short_description"]
            .compactMap { cleanText(obj[$0], max: 1800) }
            .first ?? ""
        var cover = findCoverURL(in: obj)
        if cover == nil, let dictOuter = outer { cover = findCoverURL(in: dictOuter) }
        if cover == nil { cover = findCoverURL(in: dict) }

        var stores = extractStores(from: obj, title: name)
        if stores.isEmpty { stores = extractStores(from: dict, title: name) }
        if stores.isEmpty, let dictOuter = outer { stores = extractStores(from: dictOuter, title: name) }

        let genre = cleanText(obj["genre"] ?? obj["genres"], max: 64) ?? ""
        let publisher = cleanText(obj["publisher"] ?? obj["developer"], max: 64) ?? ""
        return GameItem(id: id, name: name, description: desc, coverURL: cover, stores: stores, genre: genre, publisher: publisher)
    }

    static func unwrapArray(_ value: Any?, depth: Int = 5) -> [Any]? {
        guard depth > 0, let value else { return nil }
        if let arr = value as? [Any] { return arr }
        guard let dict = value as? [String: Any] else { return nil }
        for k in ["data", "applications", "items", "games", "results", "collections", "sessions"] {
            if let found = unwrapArray(dict[k], depth: depth - 1) { return found }
        }
        return nil
    }

    static func unwrapData(_ value: Any) -> Any {
        if let dict = value as? [String: Any], let data = dict["data"], !(data is NSNull) {
            return data
        }
        return value
    }

    static func parseTokens(from raw: Any, previous: SessionTokens? = nil) throws -> SessionTokens {
        let data = unwrapData(raw) as? [String: Any] ?? [:]
        guard let rawToken = data["access_token"] as? String else {
            throw BoosteroidError.message("Sunucu yanıtı doğrulanamadı.")
        }
        let decoded = (rawToken.removingPercentEncoding ?? rawToken).trimmingCharacters(in: .whitespacesAndNewlines)
        guard !decoded.isEmpty, !decoded.lowercased().elementsEqual("bearer"),
              !decoded.contains("\r"), !decoded.contains("\n") else {
            throw BoosteroidError.message("Giriş anahtarı geçersiz.")
        }
        var auth = decoded.replacingOccurrences(of: "(?i)^bearer[+ ]+", with: "Bearer ", options: .regularExpression)
        if auth.range(of: "^[\\w-]+\\.[\\w-]+\\.[\\w-]+$", options: .regularExpression) != nil {
            auth = "Bearer \(auth)"
        }
        let userObj = data["user_data"] as? [String: Any]
        let extraCandidates: [Any?] = [
            data["user_data"] as? String,
            userObj?["boosteroid_auth"],
            userObj?["boosteroidAuth"],
            userObj?["authorization_data"],
            userObj?["authorizationData"],
            data["authorization_data"],
            data["boosteroid_auth"]
        ]
        let extra = extraCandidates.compactMap { cleanText($0, max: 65536) }.first ?? previous?.authData
        let refresh = cleanText(data["refresh_token"], max: 65536) ?? previous?.refreshToken
        return SessionTokens(authorization: auth, authData: extra, refreshToken: refresh)
    }

    static func approvalURL(code: String) -> URL {
        URL(string: "\(host)/api/v1/auth/login/qr-code/validate?auth-code=\(code)")!
    }
}

private final class NoRedirectDelegate: NSObject, URLSessionTaskDelegate {
    func urlSession(
        _ session: URLSession,
        task: URLSessionTask,
        willPerformHTTPRedirection response: HTTPURLResponse,
        newRequest request: URLRequest,
        completionHandler: @escaping (URLRequest?) -> Void
    ) {
        completionHandler(nil)
    }
}

private actor TokenRefreshCoordinator {
    private var inFlight: Task<SessionTokens, Error>?

    func refresh(
        failedToken: SessionTokens,
        api: BoosteroidAPI
    ) async throws -> SessionTokens {
        if let current = api.currentTokens, current.authorization != failedToken.authorization {
            return current
        }
        if let task = inFlight {
            return try await task.value
        }
        guard let refreshToken = failedToken.refreshToken, !refreshToken.isEmpty else {
            throw BoosteroidError.loginRequired
        }
        let task = Task<SessionTokens, Error> {
            let rBody = try JSONSerialization.data(withJSONObject: ["refresh_token": refreshToken])
            let (rStatus, rJson, _) = try await api.rawCloud(path: "/api/v1/auth/refresh-token", method: "POST", body: rBody)
            guard rStatus == 200 else { throw BoosteroidError.loginRequired }
            let next = try BoosteroidParser.parseTokens(from: rJson, previous: failedToken)
            api.setTokens(next)
            return next
        }
        inFlight = task
        defer { inFlight = nil }
        return try await task.value
    }
}

final class BoosteroidAPI {
    static let shared = BoosteroidAPI()

    let session: URLSession
    private let redirectDelegate = NoRedirectDelegate()
    private let refreshCoordinator = TokenRefreshCoordinator()
    private var tokens: SessionTokens?
    private var collectionIds: [Int: Int64] = [:]
    private let tokenQueue = DispatchQueue(label: "dev.crownsoid.tokens")

    init() {
        let cfg = URLSessionConfiguration.ephemeral
        cfg.timeoutIntervalForRequest = 14
        cfg.timeoutIntervalForResource = 20
        cfg.httpShouldSetCookies = false
        self.session = URLSession(configuration: cfg, delegate: redirectDelegate, delegateQueue: nil)
        self.tokens = KeychainVault.loadSession()
    }

    var isSignedIn: Bool {
        tokenQueue.sync { tokens != nil }
    }

    var currentTokens: SessionTokens? {
        tokenQueue.sync { tokens }
    }

    func setTokens(_ next: SessionTokens?) {
        tokenQueue.sync {
            tokens = next
            if let next {
                _ = KeychainVault.saveSession(next)
            } else {
                collectionIds.removeAll()
                KeychainVault.clearSession()
            }
        }
    }

    func makeRequest(url: URL, method: String = "GET", body: Data? = nil, headers: [String: String] = [:]) -> URLRequest {
        var req = URLRequest(url: url)
        req.httpMethod = method
        req.setValue(BoosteroidParser.host, forHTTPHeaderField: "Origin")
        req.setValue("application/json", forHTTPHeaderField: "Accept")
        req.setValue(BoosteroidParser.userAgent, forHTTPHeaderField: "User-Agent")
        req.setValue("Crownsoid iOS", forHTTPHeaderField: "Device-Name")
        req.setValue("", forHTTPHeaderField: "Device-Uniq-Id")
        req.setValue("0", forHTTPHeaderField: "Nonce")
        req.setValue("boosteroid_entrypoint_source=1;boosteroid_entrypoint_page=1", forHTTPHeaderField: "Cookie")
        for (k, v) in headers {
            req.setValue(v, forHTTPHeaderField: k)
        }
        if let body {
            req.setValue("application/json", forHTTPHeaderField: "Content-Type")
            req.httpBody = body
        }
        return req
    }

    func rawCloud(path: String, method: String? = nil, body: Data? = nil, withAuth: SessionTokens? = nil) async throws -> (Int, Any, Data) {
        guard let url = URL(string: BoosteroidParser.host + path) else {
            throw BoosteroidError.message("Geçersiz API adresi.")
        }
        var hdrs: [String: String] = [:]
        if let auth = withAuth {
            hdrs["Authorization"] = auth.authorization
            if let extra = auth.authData, !extra.isEmpty {
                hdrs["Authorization-Data"] = extra
            }
        }
        let httpMethod = method ?? (body != nil ? "POST" : "GET")
        let req = makeRequest(url: url, method: httpMethod, body: body, headers: hdrs)
        let (data, response) = try await session.data(for: req)
        guard let http = response as? HTTPURLResponse else {
            throw BoosteroidError.network("Geçersiz sunucu yanıtı.")
        }
        if data.count > 8 * 1024 * 1024 {
            throw BoosteroidError.message("Sunucu yanıtı çok büyük.")
        }
        let parsed = (try? JSONSerialization.jsonObject(with: data)) ?? [:]
        return (http.statusCode, parsed, data)
    }

    func pollQR(code: String) async throws -> SessionTokens? {
        let payload = try JSONSerialization.data(withJSONObject: ["auth-code": code, "clientId": 6])
        let (status, json, _) = try await rawCloud(path: "/api/v1/auth/login/qr-code/sync", method: "POST", body: payload)
        switch status {
        case 200:
            let next = try BoosteroidParser.parseTokens(from: json)
            setTokens(next)
            return next
        case 202, 204:
            return nil
        case 401:
            if let dict = json as? [String: Any],
               (dict["error_code"] as? NSNumber)?.intValue == 940199,
               (dict["error_number"] as? NSNumber)?.intValue == 10000119 {
                return nil
            }
            throw BoosteroidError.message("QR onayı reddedildi. Yeni kod oluştur.")
        case 403:
            throw BoosteroidError.message("Boosteroid QR erişimini reddetti (403).")
        case 429:
            throw BoosteroidError.message("Çok fazla istek (429). Daha sonra tekrar dene.")
        default:
            throw BoosteroidError.message("Beklenmeyen QR yanıtı (HTTP \(status)).")
        }
    }

    func call(path: String, method: String? = nil, body: Data? = nil) async throws -> (Int, Any) {
        guard var auth = currentTokens else { throw BoosteroidError.loginRequired }
        var (status, json, _) = try await rawCloud(path: path, method: method, body: body, withAuth: auth)
        if isUnauthenticated(status: status, json: json) {
            auth = try await refreshCoordinator.refresh(failedToken: auth, api: self)
            (status, json, _) = try await rawCloud(path: path, method: method, body: body, withAuth: auth)
            if isUnauthenticated(status: status, json: json) {
                throw BoosteroidError.loginRequired
            }
        }
        return (status, json)
    }

    private func isUnauthenticated(status: Int, json: Any) -> Bool {
        if status == 401 { return true }
        let dict = json as? [String: Any]
        let inner = BoosteroidParser.unwrapData(json) as? [String: Any]
        let msg = (dict?["message"] as? String ?? dict?["error"] as? String ?? inner?["message"] as? String ?? "").lowercased()
        return (status == 403 || status == 200) && (msg == "unauthenticated" || msg == "unauthenticated.")
    }

    func fetchProfile() async -> UserProfile {
        guard let tokens = currentTokens else { return UserProfile(loaded: true) }
        var profile = UserProfile.fromJWT(tokens.authorization)
        let endpoints = [
            "/api/v1/user",
            "/api/v1/payments/subscriptions/active",
            "/api/v1/payments/subscriptions",
            "/api/v1/user/profile",
            "/api/v1/profile"
        ]
        for path in endpoints {
            guard let (status, json) = try? await call(path: path), status == 200 else { continue }
            profile.merge(json: json)
            if !profile.displayName.isEmpty && !profile.email.isEmpty &&
                profile.subscriptionActive != nil && !profile.subscriptionPlan.isEmpty && !profile.subscriptionUntil.isEmpty {
                break
            }
        }
        profile.loaded = true
        return profile
    }

    func fetchLibrary(tab: Int) async throws -> [GameItem] {
        var urlPrefix = "/api/v1/boostore/applications/installed?"
        if tab != 1 {
            var cid = tokenQueue.sync { collectionIds[tab] }
            if cid == nil {
                let (st, json) = try await call(path: "/api/v1/boostore/applications/collections")
                guard st == 200, let list = BoosteroidParser.unwrapArray(json) else {
                    throw BoosteroidError.message("Koleksiyon listesi alınamadı.")
                }
                for entry in list {
                    guard let d = entry as? [String: Any] else { continue }
                    let rawName = ((d["name"] as? String) ?? (d["title"] as? String) ?? (d["slug"] as? String) ?? "")
                        .lowercased()
                        .replacingOccurrences(of: "&", with: "and")
                        .replacingOccurrences(of: "[\\s_-]", with: "", options: .regularExpression)
                    let idNum = (d["id"] as? NSNumber)?.int64Value ?? (d["collectionId"] as? NSNumber)?.int64Value ?? 0
                    if rawName == "library" && idNum > 0 {
                        tokenQueue.sync { collectionIds[0] = idNum }
                    }
                    if (rawName == "installandplay" || rawName == "installplay" || rawName == "install") && idNum > 0 {
                        tokenQueue.sync {
                            if collectionIds[2] == nil || rawName == "installandplay" {
                                collectionIds[2] = idNum
                            }
                        }
                    }
                }
                cid = tokenQueue.sync { collectionIds[tab] }
            }
            guard let resolvedId = cid, resolvedId > 0 else {
                throw BoosteroidError.message("Koleksiyon bulunamadı.")
            }
            urlPrefix = "/api/v1/boostore/applications?collection=\(resolvedId)&"
        }

        var map: [Int64: GameItem] = [:]
        var ordered: [Int64] = []
        for page in 1...100 {
            let (st, json) = try await call(path: "\(urlPrefix)page=\(page)&paginate=50")
            guard st == 200 else {
                throw BoosteroidError.message(st == 403 ? "Boosteroid kütüphane erişimine izin vermedi (403)." : "Kütüphane alınamadı (HTTP \(st)).")
            }
            guard let arr = BoosteroidParser.unwrapArray(json) else {
                throw BoosteroidError.message("Kütüphane yanıtı okunamadı.")
            }
            let before = ordered.count
            for entry in arr {
                guard let item = BoosteroidParser.parseGame(entry, outer: entry as? [String: Any]) else { continue }
                if map[item.id] == nil {
                    ordered.append(item.id)
                }
                map[item.id] = item
            }
            if arr.count < 50 || ordered.count == before { break }
        }
        return ordered.compactMap { map[$0] }
    }

    func fetchGameDetails(id: Int64) async throws -> GameItem? {
        let (st, json) = try await call(path: "/api/v1/boostore/applications/\(id)")
        guard st == 200 else { return nil }
        return BoosteroidParser.parseGame(BoosteroidParser.unwrapData(json), outer: json as? [String: Any])
    }

    func fetchGateways() async throws -> [String] {
        let (st, json) = try await call(path: "/api/v1/streaming/gateways")
        guard st == 200 else { throw BoosteroidError.message("Ağ geçitleri alınamadı (HTTP \(st)).") }
        var hosts: [String] = []
        func scan(_ val: Any?, depth: Int) {
            guard depth > 0, let val else { return }
            if let s = val as? String {
                let h = s.trimmingCharacters(in: .whitespacesAndNewlines)
                    .lowercased()
                    .replacingOccurrences(of: "^(https|wss|http|ws)://", with: "", options: .regularExpression)
                    .components(separatedBy: "/").first ?? ""
                let name = h.components(separatedBy: ":").first ?? ""
                if name != "cloud.boosteroid.com" && BoosteroidParser.isBoosteroidHost(name) && !hosts.contains(h) {
                    hosts.append(h)
                }
            } else if let arr = val as? [Any] {
                for item in arr { scan(item, depth: depth - 1) }
            } else if let d = val as? [String: Any] {
                for k in ["gateways", "gateway", "gw", "address", "host", "hostname", "url", "data", "items", "results"] {
                    if let v = d[k] { scan(v, depth: depth - 1) }
                }
            }
        }
        scan(json, depth: 5)
        return hosts
    }
}

final class CoverImageLoader {
    static let shared = CoverImageLoader()
    private let cache = NSCache<NSString, UIImage>()
    private let redirectDelegate = NoRedirectDelegate()
    private let session: URLSession

    init() {
        cache.countLimit = 120
        let cfg = URLSessionConfiguration.default
        cfg.timeoutIntervalForRequest = 10
        cfg.httpShouldSetCookies = false
        self.session = URLSession(configuration: cfg, delegate: redirectDelegate, delegateQueue: nil)
    }

    func image(for url: URL) async -> UIImage? {
        guard url.scheme?.lowercased() == "https",
              url.user == nil,
              let host = url.host,
              BoosteroidParser.isPublicHTTPSHost(host) else { return nil }
        let key = url.absoluteString as NSString
        if let cached = cache.object(forKey: key) { return cached }
        var req = URLRequest(url: url)
        req.setValue("image/webp,image/jpeg,image/png,*/*", forHTTPHeaderField: "Accept")
        guard let (data, resp) = try? await session.data(for: req),
              let http = resp as? HTTPURLResponse, http.statusCode == 200,
              data.count <= 4 * 1024 * 1024,
              let img = UIImage(data: data) else { return nil }
        cache.setObject(img, forKey: key)
        return img
    }
}

struct GatewayPing: Identifiable {
    let id = UUID()
    let host: String
    let ms: Int
}

@MainActor
final class SpeedTester: ObservableObject {
    @Published var running = false
    @Published var results: [GatewayPing] = []
    @Published var summary = "Boosteroid sunucu gecikmesini ölç."

    func start() {
        guard !running else { return }
        running = true
        results = []
        summary = "Ağ geçitleri alınıyor…"
        Task {
            do {
                let hosts = try await BoosteroidAPI.shared.fetchGateways()
                let targets = Array(hosts.prefix(6))
                guard !targets.isEmpty else {
                    summary = "Ağ geçidi bulunamadı."
                    running = false
                    return
                }
                var measured: [GatewayPing] = []
                for host in targets {
                    guard BoosteroidParser.isBoosteroidHost(host),
                          let url = URL(string: "https://\(host)/") else { continue }
                    let start = CFAbsoluteTimeGetCurrent()
                    var req = URLRequest(url: url)
                    req.httpMethod = "HEAD"
                    req.timeoutInterval = 3.5
                    _ = try? await BoosteroidAPI.shared.session.data(for: req)
                    let ms = max(1, Int((CFAbsoluteTimeGetCurrent() - start) * 1000))
                    measured.append(GatewayPing(host: host, ms: ms))
                }
                measured.sort { $0.ms < $1.ms }
                results = measured
                if let best = measured.first {
                    summary = "En hızlı: \(best.host) (\(best.ms) ms)"
                } else {
                    summary = "Sunuculara ulaşılamadı."
                }
            } catch {
                summary = error.localizedDescription
            }
            running = false
        }
    }
}

struct ReleaseEntry: Identifiable, Equatable {
    var id: String { tag }
    let tag: String
    let htmlURL: URL
    let ipaURL: URL?
    let ipaSize: Int64
    let notes: [String]
}

@MainActor
final class ReleaseUpdater: ObservableObject {
    static let repoURL = URL(string: "https://github.com/boysplaydraw/crownsoid")!
    private static let apiURL = URL(string: "https://api.github.com/repos/boysplaydraw/crownsoid/releases?per_page=15")!

    @Published var checking = false
    @Published var status = "Mevcut sürüm: v\(SettingsStore.appVersion)"
    @Published var available: ReleaseEntry?
    @Published var changelog: [ReleaseEntry] = []

    nonisolated static func parseVersion(_ raw: String) -> (Int, Int, Int, Int)? {
        var s = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        if s.lowercased().hasPrefix("v") { s.removeFirst() }
        let parts = s.components(separatedBy: "-android.")
        let core = parts[0]
        let androidBuild = parts.count > 1 ? Int(parts[1]) ?? -1 : 0
        if androidBuild < 0 || core.contains("-") { return nil }
        let nums = core.split(separator: ".").compactMap { Int($0) }
        guard nums.count >= 2 && nums.count <= 3 else { return nil }
        return (nums[0], nums[1], nums.count == 3 ? nums[2] : 0, androidBuild)
    }

    nonisolated static func isNewer(current: String, candidate: String) -> Bool {
        guard let c = parseVersion(current), let n = parseVersion(candidate) else { return false }
        return n > c
    }

    nonisolated static func cleanNotes(_ body: String, maxLines: Int = 6) -> [String] {
        var out: [String] = []
        var inFence = false
        for raw in body.components(separatedBy: .newlines) {
            if out.count >= maxLines { break }
            var line = raw.trimmingCharacters(in: .whitespaces)
            if line.hasPrefix("```") { inFence.toggle(); continue }
            if inFence || line.isEmpty || line.hasPrefix("<!--") || line == "---" { continue }
            line = line.replacingOccurrences(of: "^#+\\s*", with: "", options: .regularExpression)
            line = line.replacingOccurrences(of: "^[-*+•]\\s*", with: "", options: .regularExpression)
            line = line.replacingOccurrences(of: "\\*\\*|__|`|\\[(.*?)\\]\\(.*?\\)", with: "$1", options: .regularExpression)
            line = line.trimmingCharacters(in: .whitespaces)
            if !line.isEmpty { out.append("• \(line)") }
        }
        return out
    }

    nonisolated static func isAllowedDownloadURL(_ url: URL) -> Bool {
        guard url.scheme?.lowercased() == "https",
              url.user == nil,
              let host = url.host?.lowercased(),
              url.absoluteString.unicodeScalars.allSatisfy({ $0.value > 0x20 && $0.value != 0x7f }) else {
            return false
        }
        return [
            "github.com",
            "objects.githubusercontent.com",
            "release-assets.githubusercontent.com",
            "github-releases.githubusercontent.com"
        ].contains(host)
    }

    nonisolated static func parseReleases(_ data: Data, currentVersion: String) -> (ReleaseEntry?, [ReleaseEntry]) {
        guard let arr = (try? JSONSerialization.jsonObject(with: data)) as? [[String: Any]] else {
            return (nil, [])
        }
        var entries: [((Int, Int, Int, Int), ReleaseEntry)] = []
        for item in arr {
            if (item["draft"] as? Bool) == true || (item["prerelease"] as? Bool) == true { continue }
            guard let tag = item["tag_name"] as? String,
                  let ver = parseVersion(tag),
                  let htmlStr = item["html_url"] as? String,
                  htmlStr == "https://github.com/boysplaydraw/crownsoid" || htmlStr.hasPrefix("https://github.com/boysplaydraw/crownsoid/"),
                  let htmlURL = URL(string: htmlStr) else { continue }
            var ipaURL: URL?
            var ipaSize: Int64 = 0
            if let assets = item["assets"] as? [[String: Any]] {
                for a in assets {
                    let name = (a["name"] as? String ?? "").lowercased()
                    let dl = a["browser_download_url"] as? String ?? ""
                    if name.hasSuffix(".ipa"), let u = URL(string: dl), isAllowedDownloadURL(u) {
                        ipaURL = u
                        ipaSize = (a["size"] as? NSNumber)?.int64Value ?? 0
                        break
                    }
                }
            }
            let notes = cleanNotes(item["body"] as? String ?? "")
            entries.append((ver, ReleaseEntry(tag: tag, htmlURL: htmlURL, ipaURL: ipaURL, ipaSize: ipaSize, notes: notes)))
        }
        entries.sort { $0.0 > $1.0 }
        let newer = entries.first {
            isNewer(current: currentVersion, candidate: $0.1.tag) &&
            ($0.1.ipaURL != nil || !$0.1.tag.lowercased().contains("-android."))
        }?.1
        return (newer, Array(entries.prefix(3).map { $0.1 }))
    }

    func check() {
        guard !checking else { return }
        checking = true
        status = "GitHub üzerinden güncelleme denetleniyor…"
        Task {
            do {
                var req = URLRequest(url: Self.apiURL)
                req.setValue("Crownsoid-iOS/\(SettingsStore.appVersion)", forHTTPHeaderField: "User-Agent")
                req.setValue("application/vnd.github+json", forHTTPHeaderField: "Accept")
                let (data, resp) = try await URLSession.shared.data(for: req)
                guard let http = resp as? HTTPURLResponse, http.statusCode == 200 else {
                    status = "GitHub kontrolü başarısız."
                    checking = false
                    return
                }
                let (newer, log) = Self.parseReleases(data, currentVersion: SettingsStore.appVersion)
                changelog = log
                available = newer
                status = newer != nil ? "Yeni sürüm hazır: \(newer!.tag)" : "Güncel sürümdesiniz (v\(SettingsStore.appVersion))"
            } catch {
                status = "Güncelleme hatası: \(error.localizedDescription)"
            }
            checking = false
        }
    }
}
