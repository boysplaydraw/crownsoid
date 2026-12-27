import Foundation

struct StreamTicket: Equatable {
    let appId: Int64
    let sid: String
    let host: String
    let query: String
}

struct ActiveSession: Equatable {
    let gameId: Int64
    let sessionId: String
    let name: String
}

enum LaunchManager {
    private static let endedStates: Set<String> = [
        "END", "ENDED", "TERMINATED", "CLOSED", "FINISHED", "EXPIRED",
        "STOPPED", "CANCELLED", "CANCELED", "INACTIVE", "OFFLINE", "DEALLOCATED"
    ]
    private static let waitingStates: Set<String> = [
        "EN", "QUEUE", "QUEUED", "WAIT", "WAITING", "PENDING",
        "INIT", "INITIALIZING", "STARTING", "CREATING", "NEW"
    ]

    static func gateway(from value: Any?, depth: Int = 5) -> String? {
        guard depth > 0, let value else { return nil }
        if let raw = value as? String {
            let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
            let stripped = trimmed
                .replacingOccurrences(of: "^(https|wss|http|ws)://", with: "", options: .regularExpression)
                .components(separatedBy: "/").first ?? ""
            let host = stripped.components(separatedBy: ":").first ?? ""
            if host != "cloud.boosteroid.com" && host.hasSuffix(".boosteroid.com") &&
                stripped.range(of: "^([a-z0-9-]+\\.)+boosteroid\\.com(:[0-9]{1,5})?$", options: .regularExpression) != nil {
                return stripped
            }
            return nil
        }
        if let arr = value as? [Any] {
            for item in arr {
                if let h = gateway(from: item, depth: depth - 1) { return h }
            }
        } else if let dict = value as? [String: Any] {
            for k in ["gateways", "gateway", "gw", "address", "url", "data", "items", "results", "host"] {
                if let h = gateway(from: dict[k], depth: depth - 1) { return h }
            }
        }
        return nil
    }

    static func extractSessionId(fromQuery query: String) -> String? {
        for part in query.split(separator: "&") {
            let kv = part.split(separator: "=", maxSplits: 1)
            guard kv.count == 2 else { continue }
            let key = kv[0].lowercased()
            if key == "sessionid" || key == "session" {
                let id = String(kv[1])
                if id.range(of: "^[a-zA-Z0-9_.-]{1,128}$", options: .regularExpression) != nil {
                    return id
                }
            }
        }
        return nil
    }

    static func collectActiveSessions(from value: Any?, into found: inout [String: ActiveSession], parentGame: Int64 = 0, parentName: String = "", depth: Int = 8) {
        guard depth > 0, let value else { return }
        if let arr = value as? [Any] {
            for item in arr { collectActiveSessions(from: item, into: &found, parentGame: parentGame, parentName: parentName, depth: depth - 1) }
            return
        }
        guard let dict = value as? [String: Any] else { return }
        let state = ["status", "sessionStatus", "state", "stage"]
            .map { BoosteroidParser.scalarString(dict[$0]).uppercased() }
            .first(where: { !$0.isEmpty }) ?? ""
        if endedStates.contains(state) || waitingStates.contains(state) { return }

        var gameStr = ["appId", "applicationId", "gameId", "app_id", "application_id"]
            .map { BoosteroidParser.scalarString(dict[$0]) }
            .first(where: { !$0.isEmpty }) ?? ""
        var name = ["appName", "applicationName", "gameName"]
            .map { BoosteroidParser.scalarString(dict[$0]) }
            .first(where: { !$0.isEmpty }) ?? ""
        for k in ["application", "app", "game"] {
            if let nested = dict[k] as? [String: Any] {
                if gameStr.isEmpty {
                    gameStr = ["appId", "applicationId", "id"]
                        .map { BoosteroidParser.scalarString(nested[$0]) }
                        .first(where: { !$0.isEmpty }) ?? ""
                }
                if name.isEmpty {
                    name = BoosteroidParser.cleanText(nested["name"] ?? nested["title"], max: 96) ?? ""
                }
            }
        }
        var gameId = parentGame
        if !gameStr.isEmpty {
            guard let parsed = Int64(gameStr) else { return }
            gameId = parsed
        }
        if name.isEmpty && gameId == parentGame { name = parentName }

        var sid = ["sessionId", "sessionID", "sid", "session_id"]
            .map { BoosteroidParser.scalarString(dict[$0]) }
            .first(where: { !$0.isEmpty }) ?? ""
        if sid.isEmpty {
            let q = ["queryString", "query", "sessionQuery", "streamingUrl", "redirectUrl", "url"]
                .map { BoosteroidParser.scalarString(dict[$0]) }
                .first(where: { !$0.isEmpty }) ?? ""
            let queryPart = q.contains("?") ? String(q.split(separator: "?", maxSplits: 1)[1]) : q
            sid = extractSessionId(fromQuery: queryPart) ?? ""
        }
        if sid.range(of: "^[a-zA-Z0-9_.-]{1,128}$", options: .regularExpression) != nil {
            let old = found[sid]
            if old == nil || old!.gameId == 0 || (old!.gameId == gameId && old!.name.isEmpty) {
                found[sid] = ActiveSession(gameId: gameId, sessionId: sid, name: name)
            }
        }
        for k in ["data", "items", "sessions", "activeSessions", "activeSession", "lastSession", "session", "results", "live"] {
            collectActiveSessions(from: dict[k], into: &found, parentGame: gameId, parentName: name, depth: depth - 1)
        }
    }

    private struct Signal {
        var token: String?
        var sid: String?
        var query: String?
        var host: String?
        var waiting = false

        mutating func read(_ value: Any?, appId: Int64, trusted: Bool, allocation: Bool, depth: Int = 8) {
            guard depth > 0, let value else { return }
            if let arr = value as? [Any] {
                for item in arr { read(item, appId: appId, trusted: trusted, allocation: allocation, depth: depth - 1) }
                return
            }
            guard let dict = value as? [String: Any] else { return }
            var gameStr = ["appId", "applicationId", "gameId", "app_id", "application_id"]
                .map { BoosteroidParser.scalarString(dict[$0]) }
                .first(where: { !$0.isEmpty }) ?? ""
            if gameStr.isEmpty {
                for k in ["application", "app", "game"] {
                    if let nested = dict[k] as? [String: Any] {
                        gameStr = ["appId", "applicationId", "id"]
                            .map { BoosteroidParser.scalarString(nested[$0]) }
                            .first(where: { !$0.isEmpty }) ?? ""
                        if !gameStr.isEmpty { break }
                    }
                }
            }
            if !gameStr.isEmpty && Int64(gameStr) != appId { return }
            let state = ["status", "sessionStatus", "state", "stage"]
                .map { BoosteroidParser.scalarString(dict[$0]).uppercased() }
                .first(where: { !$0.isEmpty }) ?? ""
            if endedStates.contains(state) || state == "TIMEOUT" || state == "FAILED" || state == "ERROR" { return }
            let authorized = trusted || !gameStr.isEmpty
            let isWait = waitingStates.contains(state)
            if authorized {
                let rawQ = ["queryString", "query", "sessionQuery", "streamingUrl", "redirectUrl", "url"]
                    .map { BoosteroidParser.scalarString(dict[$0]) }
                    .first(where: { !$0.isEmpty }) ?? ""
                let q = rawQ.contains("?") ? String(rawQ.split(separator: "?", maxSplits: 1)[1]) : rawQ
                let foundSid = ["sessionId", "sessionID", "sid", "session_id"]
                    .map { BoosteroidParser.scalarString(dict[$0]) }
                    .first(where: { !$0.isEmpty }) ?? extractSessionId(fromQuery: q)
                if let existing = sid, let foundSid, existing != foundSid { return }
                if token == nil {
                    let t = ["sessionToken", "token"]
                        .map { BoosteroidParser.scalarString(dict[$0]) }
                        .first(where: { $0.count >= 8 && $0.count < 16384 })
                    if let t { token = t }
                }
                waiting = waiting || isWait
                if !isWait || allocation {
                    if let foundSid, foundSid.range(of: "^[a-zA-Z0-9_.-]{1,128}$", options: .regularExpression) != nil {
                        sid = foundSid
                    }
                    if !q.isEmpty && !q.contains("://") && !q.contains("#") && !q.contains("\r") && !q.contains("\n") &&
                        (q.contains("&") || q.contains("token=")) {
                        if let qid = extractSessionId(fromQuery: q), let sid, qid != sid {
                            // mismatched query
                        } else {
                            query = q
                        }
                    }
                    for k in ["gateways", "gateway", "gw"] {
                        if let h = gateway(from: dict[k], depth: 5) { host = h; break }
                    }
                }
            }
            for (k, v) in dict {
                if !["gateways", "gateway", "gw", "user", "application", "game"].contains(k) {
                    read(v, appId: appId, trusted: authorized, allocation: allocation, depth: depth - 1)
                }
            }
        }
    }

    static func currentActiveSession(api: BoosteroidAPI = .shared) async throws -> ActiveSession? {
        var found: [String: ActiveSession] = [:]
        var reachable = false
        for path in ["/api/v1/streaming/user/active-sessions", "/api/v1/streaming/user/last-session/live"] {
            guard let (st, json) = try? await api.call(path: path) else { continue }
            if st == 401 || st == 403 { throw BoosteroidError.loginRequired }
            if st == 404 || st == 204 { reachable = true; continue }
            if (200...299).contains(st) {
                reachable = true
                collectActiveSessions(from: json, into: &found)
            }
        }
        guard reachable else { throw BoosteroidError.message("Aktif oturumlar kontrol edilemedi.") }
        guard let first = found.values.first else { return nil }
        if first.gameId > 0 { return first }
        let encoded = first.sessionId.addingPercentEncoding(withAllowedCharacters: .urlQueryAllowed) ?? first.sessionId
        if let (st, json) = try? await api.call(path: "/api/v1/streaming/session/details?sessionId=\(encoded)", method: "POST", body: Data("null".utf8)),
           (200...299).contains(st) {
            var enriched: [String: ActiveSession] = [:]
            if var d = BoosteroidParser.unwrapData(json) as? [String: Any] {
                d["sessionId"] = first.sessionId
                collectActiveSessions(from: d, into: &enriched)
            }
            if let resolved = enriched[first.sessionId], resolved.gameId > 0 { return resolved }
        }
        return first
    }

    static func fetchDetails(api: BoosteroidAPI = .shared, appId: Int64, sessionId: String) async throws -> StreamTicket? {
        let encoded = sessionId.addingPercentEncoding(withAllowedCharacters: .urlQueryAllowed) ?? sessionId
        let (st, json) = try await api.call(path: "/api/v1/streaming/session/details?sessionId=\(encoded)", method: "POST", body: Data("null".utf8))
        if st == 404 || st == 410 { return nil }
        guard (200...299).contains(st) else { return nil }
        var sig = Signal()
        sig.sid = sessionId
        sig.read(json, appId: appId, trusted: true, allocation: true)
        guard let query = sig.query, !query.isEmpty else { return nil }
        var host = sig.host
        if host == nil {
            host = (try? await api.fetchGateways())?.first
        }
        guard let resolvedHost = host, !resolvedHost.isEmpty else { return nil }
        return StreamTicket(appId: appId, sid: sessionId, host: resolvedHost, query: query)
    }

    static func terminateRemote(api: BoosteroidAPI = .shared, appId: Int64, sessionId: String) async {
        guard let ticket = try? await fetchDetails(api: api, appId: appId, sessionId: sessionId) else { return }
        let urlStr = "wss://\(ticket.host)/?\(ticket.query)&x=1280&y=720&lang=en&refreshRate=60&rtcEngine=webrtc&clientType=web&devType=desktop&os=a&rtcAudio=pcm"
        guard let url = URL(string: urlStr) else { return }
        var req = URLRequest(url: url)
        req.setValue(BoosteroidParser.host, forHTTPHeaderField: "Origin")
        req.setValue(BoosteroidParser.userAgent, forHTTPHeaderField: "User-Agent")
        let ws = api.session.webSocketTask(with: req)
        ws.resume()
        let deadline = Date().addingTimeInterval(14)
        var sentTerm = false
        while Date() < deadline && !sentTerm {
            do {
                let msg = try await ws.receive()
                guard case .string(let text) = msg,
                      let data = text.data(using: .utf8),
                      let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else { continue }
                let type = obj["type"] as? String ?? ""
                let action = obj["action"] as? String ?? ""
                if type == "stream" && action == "getstatus" {
                    let params: [String: Any] = [
                        "type": "web", "ver": "crownsoid", "gpu": "unknown", "proto": 1,
                        "framerate_max": 60, "bitrate_max": 20_000_000, "hdr": false,
                        "cursor_zip": false, "filler": false, "beta": 0,
                        "rtcEngine": "webrtc", "rtcAudio": "pcm", "network_type": "unknown"
                    ]
                    let statusJSON: [String: Any] = ["type": "stream", "action": "status", "value": "ok", "params": params]
                    if let d = try? JSONSerialization.data(withJSONObject: statusJSON), let s = String(data: d, encoding: .utf8) {
                        try? await ws.send(.string(s))
                    }
                } else if type == "settings" && action == "webrtc" {
                    let term = "{\"type\":\"settings\",\"action\":\"terminating\"}"
                    try? await ws.send(.string(term))
                    sentTerm = true
                }
            } catch {
                break
            }
        }
        ws.cancel(with: .normalClosure, reason: nil)
    }

    static func endSession(api: BoosteroidAPI = .shared, appId: Int64, sessionId: String, progress: ((String) -> Void)? = nil) async -> Bool {
        progress?("Oturum sonlandırılıyor…")
        await terminateRemote(api: api, appId: appId, sessionId: sessionId)
        for _ in 0..<24 {
            try? await Task.sleep(nanoseconds: 1_200_000_000)
            if let active = try? await currentActiveSession(api: api) {
                if active.sessionId != sessionId { return true }
                progress?("Oturumun kapanması bekleniyor…")
            } else {
                return true
            }
        }
        return false
    }

    static func launch(
        api: BoosteroidAPI = .shared,
        appId: Int64,
        resumeSession: String? = nil,
        progress: @escaping (String) -> Void
    ) async throws -> StreamTicket {
        progress("Aktif oturum kontrol ediliyor…")
        if let active = try await currentActiveSession(api: api) {
            try Task.checkCancellation()
            if active.gameId == appId {
                progress("Açık oyuna yeniden bağlanılıyor…")
                if let ticket = try await fetchDetails(api: api, appId: appId, sessionId: active.sessionId) {
                    KeychainVault.saveResume(gameId: appId, sessionId: ticket.sid)
                    return ticket
                }
            } else {
                if resumeSession != nil {
                    throw BoosteroidError.message("Bu oturum artık açık değil. Oyunu yeniden başlatabilirsin.")
                }
                progress("Önceki oyun kapatılıyor…")
                let closed = await endSession(api: api, appId: active.gameId, sessionId: active.sessionId, progress: progress)
                if !closed {
                    throw BoosteroidError.message("Önceki oturum hâlâ açık görünüyor. Biraz sonra tekrar dene.")
                }
            }
        }
        try Task.checkCancellation()
        progress("Boosteroid sunucu sırası isteniyor…")
        let enqueueBody = try JSONSerialization.data(withJSONObject: ["appId": appId])
        let (enqStatus, enqJson) = try await api.call(path: "/api/v2/streaming/session/enqueue", method: "POST", body: enqueueBody)
        guard (200...299).contains(enqStatus) else {
            if enqStatus == 403 { throw BoosteroidError.message("Boosteroid erişimi reddetti. Aboneliğini kontrol et.") }
            if enqStatus == 409 { throw BoosteroidError.message("Hesapta başka bir etkin oturum veya sıra var.") }
            throw BoosteroidError.message("Oturum sırası alınamadı (HTTP \(enqStatus)).")
        }
        var sig = Signal()
        sig.read(enqJson, appId: appId, trusted: true, allocation: false)

        if sig.sid == nil {
            progress("Sıra ve sanal makine hazırlanıyor…")
            let deadline = Date().addingTimeInterval(150)
            while sig.sid == nil && Date() < deadline {
                try Task.checkCancellation()
                try await Task.sleep(nanoseconds: 2_000_000_000)
                if let (st, liveJson) = try? await api.call(path: "/api/v1/streaming/user/last-session/live"), (200...299).contains(st) {
                    sig.read(liveJson, appId: appId, trusted: true, allocation: false)
                }
                if sig.sid == nil, let token = sig.token {
                    let startBody = try JSONSerialization.data(withJSONObject: ["appId": appId, "sessionToken": token])
                    if let (st, stJson) = try? await api.call(path: "/api/v2/streaming/session/start", method: "POST", body: startBody),
                       (200...299).contains(st) {
                        sig.read(stJson, appId: appId, trusted: true, allocation: true)
                    }
                }
            }
        }
        guard let sessionId = sig.sid else {
            throw BoosteroidError.message("Oturum başlatma zaman aşımına uğradı.")
        }
        progress("Oturum adresi alınıyor…")
        if let query = sig.query, !query.isEmpty {
            var host = sig.host ?? ""
            if host.isEmpty {
                host = (try? await api.fetchGateways())?.first ?? ""
            }
            if !host.isEmpty {
                KeychainVault.saveResume(gameId: appId, sessionId: sessionId)
                return StreamTicket(appId: appId, sid: sessionId, host: host, query: query)
            }
        }
        for _ in 0..<25 {
            try Task.checkCancellation()
            if let ticket = try await fetchDetails(api: api, appId: appId, sessionId: sessionId) {
                KeychainVault.saveResume(gameId: appId, sessionId: ticket.sid)
                return ticket
            }
            try await Task.sleep(nanoseconds: 1_500_000_000)
        }
        throw BoosteroidError.message("Yayın sunucusu bilgileri alınamadı.")
    }
}
