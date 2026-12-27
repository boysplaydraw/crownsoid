import Foundation
import AVFoundation
import CoreGraphics
import WebRTC
import Combine

struct StreamSDP {
    static func codecParam(_ codec: String) -> String {
        switch codec.uppercased() {
        case "H265", "HEVC": return "h265"
        case "AV1": return "av1"
        default: return ""
        }
    }

    static func controlURL(ticket: StreamTicket, width: Int, height: Int, fps: Int, codec: String, lang: String) -> URL? {
        let safeLang = lang.range(of: "^[a-z]{2}$", options: .regularExpression) != nil ? lang : "en"
        let cp = codecParam(codec)
        let suffix = cp.isEmpty ? "" : "&codec=\(cp)"
        return URL(string: "wss://\(ticket.host)/?\(ticket.query)&x=\(width)&y=\(height)&lang=\(safeLang)&refreshRate=\(fps)&rtcEngine=webrtc&clientType=web&devType=desktop&os=a&rtcAudio=pcm\(suffix)")
    }

    static func parseIceServers(from value: Any?, into out: inout [RTCIceServer], depth: Int = 5) {
        guard depth > 0, let value, out.count < 32 else { return }
        if let arr = value as? [Any] {
            for item in arr.prefix(32) { parseIceServers(from: item, into: &out, depth: depth - 1) }
            return
        }
        if let rawStr = value as? String {
            if let norm = normalizeIceURL(rawStr) {
                out.append(RTCIceServer(urlStrings: [norm]))
            }
            return
        }
        guard let dict = value as? [String: Any] else { return }
        for k in ["iceServers", "ice_servers", "data", "servers", "iceConfig", "rtcConfiguration"] {
            if let nested = dict[k] { parseIceServers(from: nested, into: &out, depth: depth - 1) }
        }
        let user = (dict["username"] as? String ?? dict["user"] as? String ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
        let pass = (dict["credential"] as? String ?? dict["password"] as? String ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
        var rawURLs: [String] = []
        if let list = dict["urls"] as? [Any] {
            rawURLs = list.compactMap { $0 as? String }
        } else {
            for k in ["urls", "url", "uri"] {
                if let s = dict[k] as? String, !s.isEmpty { rawURLs.append(s); break }
            }
        }
        for raw in rawURLs.prefix(8) where out.count < 32 {
            guard let norm = normalizeIceURL(raw) else { continue }
            if norm.hasPrefix("turn") && (user.isEmpty || pass.isEmpty) { continue }
            if user.isEmpty && pass.isEmpty {
                out.append(RTCIceServer(urlStrings: [norm]))
            } else {
                out.append(RTCIceServer(urlStrings: [norm], username: user, credential: pass))
            }
        }
    }

    static func normalizeIceURL(_ raw: String) -> String? {
        var url = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        url = url.replacingOccurrences(of: "^(stuns?|turns?)://", with: "$1:", options: [.regularExpression, .caseInsensitive])
        guard let colon = url.firstIndex(of: ":") else { return nil }
        let scheme = url[..<colon].lowercased()
        url = scheme + url[colon...]
        if let q = url.firstIndex(of: "?") {
            let head = String(url[..<q]).replacingOccurrences(of: "/+$", with: "", options: .regularExpression)
            url = head + String(url[q...])
        } else {
            url = url.replacingOccurrences(of: "/+$", with: "", options: .regularExpression)
        }
        guard url.range(of: "^(stun|stuns|turn|turns):[^\\s/]+$", options: .regularExpression) != nil else { return nil }
        return url
    }

    static func hasTurnServer(_ servers: [RTCIceServer]) -> Bool {
        servers.contains { server in
            server.urlStrings.contains { u in
                let l = u.lowercased()
                return l.hasPrefix("turn:") || l.hasPrefix("turns:")
            }
        }
    }

    static func addFallbackServers(into servers: inout [RTCIceServer]) {
        for stun in ["stun:stun.l.google.com:19302", "stun:stun2.l.google.com:19302"] {
            let exists = servers.contains { $0.urlStrings.contains { $0.caseInsensitiveCompare(stun) == .orderedSame } }
            if !exists {
                servers.append(RTCIceServer(urlStrings: [stun]))
            }
        }
    }

    static func collectCandidates(from value: Any?, into out: inout [(String, Int32, String)], depth: Int = 6) {
        guard depth > 0, let value, out.count < 256 else { return }
        if let arr = value as? [Any] {
            for item in arr.prefix(256) { collectCandidates(from: item, into: &out, depth: depth - 1) }
            return
        }
        if let rawStr = value as? String {
            var line = rawStr.trimmingCharacters(in: .whitespacesAndNewlines)
            if line.hasPrefix("a=") { line = String(line.dropFirst(2)) }
            if line.hasPrefix("candidate:") && line.count < 4096 && !line.contains("\r") && !line.contains("\n") {
                out.append(("0", 0, line))
            }
            return
        }
        guard let dict = value as? [String: Any] else { return }
        if let rawLine = dict["candidate"] as? String {
            var line = rawLine.trimmingCharacters(in: .whitespacesAndNewlines)
            if line.hasPrefix("a=") { line = String(line.dropFirst(2)) }
            if line.hasPrefix("candidate:") && line.count < 4096 && !line.contains("\r") && !line.contains("\n") {
                let idx = (dict["sdpMLineIndex"] as? NSNumber)?.int32Value ?? 0
                let mid = (dict["sdpMid"] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines)
                if idx >= 0 && idx < 32 {
                    out.append(((mid?.isEmpty == false ? mid! : String(idx)), idx, line))
                }
                return
            }
        }
        for k in ["data", "candidate", "candidates", "iceCandidates"] {
            if let nested = dict[k] { collectCandidates(from: nested, into: &out, depth: depth - 1) }
        }
    }

    static func filterOfferSdp(_ sdp: String, preferred: String) -> String {
        guard !sdp.isEmpty else { return sdp }
        let eol = sdp.contains("\r\n") ? "\r\n" : "\n"
        var allowed: [(String, String)] = []
        let pref = preferred.uppercased()
        if pref == "AV1" { allowed.append(("video", "av1")) }
        if pref == "H265" || pref == "HEVC" { allowed.append(("video", "h265")) }
        allowed.append(("video", "h264"))
        allowed.append(("video", "rtx"))
        allowed.append(("video", "flexfec-03"))
        allowed.append(("audio", "red"))
        allowed.append(("audio", "opus"))

        let lines = sdp.components(separatedBy: eol)
        var sections: [[String]] = []
        var current: [String] = []
        for line in lines {
            if line.hasPrefix("m=") {
                if !current.isEmpty { sections.append(current) }
                current = []
            }
            current.append(line)
        }
        if !current.isEmpty { sections.append(current) }

        var rebuilt: [String] = []
        for section in sections {
            guard let first = section.first, first.hasPrefix("m=") else {
                rebuilt.append(section.joined(separator: eol))
                continue
            }
            let mParts = first.split(separator: " ").map(String.init)
            let mediaType = String(mParts[0].dropFirst(2))
            guard mediaType == "audio" || mediaType == "video" else {
                rebuilt.append(section.joined(separator: eol))
                continue
            }
            var codecMap: [String: String] = [:]
            var codecOrder: [String] = []
            var fmtpMap: [String: String] = [:]
            var rtxMap: [String: String] = [:]
            var redMap: [String: [String]] = [:]

            for line in section {
                if line.hasPrefix("a=rtpmap:") {
                    let body = String(line.dropFirst(9)).trimmingCharacters(in: .whitespaces)
                    let parts = body.split(separator: " ", maxSplits: 1).map(String.init)
                    if parts.count == 2 {
                        let pt = parts[0]
                        let cname = parts[1].split(separator: "/", maxSplits: 1).first.map { $0.lowercased() } ?? ""
                        codecMap[pt] = cname
                        codecOrder.append(pt)
                    }
                } else if line.hasPrefix("a=fmtp:") {
                    let body = String(line.dropFirst(7)).trimmingCharacters(in: .whitespaces)
                    let parts = body.split(separator: " ", maxSplits: 1).map(String.init)
                    if parts.count == 2 {
                        let pt = parts[0]
                        let params = parts[1]
                        fmtpMap[pt] = params
                        if let r = params.range(of: "apt=(\\d+)", options: [.regularExpression, .caseInsensitive]) {
                            let aptVal = String(params[r]).replacingOccurrences(of: "apt=", with: "", options: .caseInsensitive)
                            rtxMap[pt] = aptVal
                        } else if params.trimmingCharacters(in: .whitespaces).range(of: "^\\d+(?:/\\d+)+$", options: .regularExpression) != nil {
                            redMap[pt] = params.trimmingCharacters(in: .whitespaces).components(separatedBy: "/")
                        }
                    }
                }
            }

            var allowedPts = Set<String>()
            for pt in codecOrder {
                guard let name = codecMap[pt], name != "rtx" else { continue }
                if allowed.contains(where: { $0.0 == mediaType && $0.1 == name }) {
                    allowedPts.insert(pt)
                }
            }
            let unfiltered = allowedPts
            for (pt, paramsRaw) in fmtpMap {
                let params = paramsRaw.lowercased()
                guard let name = codecMap[pt] else { continue }
                if name == "h264" {
                    if let r = params.range(of: "profile-level-id=([0-9a-f]{6})", options: .regularExpression) {
                        let hex = String(params[r]).replacingOccurrences(of: "profile-level-id=", with: "")
                        if let byteVal = Int(hex.prefix(2), radix: 16), byteVal >= 0x64 {
                            allowedPts.remove(pt)
                            continue
                        }
                    }
                    if params.contains("packetization-mode=0") {
                        allowedPts.remove(pt)
                    }
                } else if name == "av1" {
                    if let r = params.range(of: "profile=(\\d+)", options: .regularExpression) {
                        let prof = String(params[r]).replacingOccurrences(of: "profile=", with: "")
                        if prof != "0" { allowedPts.remove(pt) }
                    }
                }
            }
            if allowedPts.isEmpty { allowedPts = unfiltered }
            for (rtxPt, target) in rtxMap where allowedPts.contains(target) {
                allowedPts.insert(rtxPt)
            }
            for (redPt, targets) in redMap where targets.allSatisfy({ allowedPts.contains($0) }) {
                allowedPts.insert(redPt)
            }
            if allowedPts.isEmpty {
                rebuilt.append(section.joined(separator: eol))
                continue
            }

            var ordered: [String] = []
            for pair in allowed where pair.0 == mediaType {
                for pt in codecOrder where codecMap[pt] == pair.1 && allowedPts.contains(pt) && !ordered.contains(pt) {
                    ordered.append(pt)
                }
            }
            for pt in codecOrder where allowedPts.contains(pt) && !ordered.contains(pt) {
                ordered.append(pt)
            }

            var filtered: [String] = []
            let headerPrefix = mParts.prefix(3).joined(separator: " ")
            filtered.append(([headerPrefix] + ordered).joined(separator: " "))
            for line in section.dropFirst() {
                if line.hasPrefix("a=rtpmap:") || line.hasPrefix("a=fmtp:") || line.hasPrefix("a=rtcp-fb:") {
                    let colonIdx = line.index(after: line.firstIndex(of: ":")!)
                    let pt = line[colonIdx...].split(separator: " ", maxSplits: 1).first.map(String.init) ?? ""
                    if !allowedPts.contains(pt) { continue }
                }
                var outLine = line
                if mediaType == "audio" && line.hasPrefix("a=fmtp:") && !line.contains("stereo=1") {
                    outLine = line.replacingOccurrences(of: "useinbandfec=1", with: "useinbandfec=1;stereo=1;maxaveragebitrate=128000")
                }
                filtered.append(outLine)
            }
            rebuilt.append(filtered.joined(separator: eol))
        }
        return rebuilt.joined(separator: eol)
    }

    static func parseRumble(from dict: [String: Any]) -> (Int, Int)? {
        guard (dict["type"] as? String) == "controller" else { return nil }
        let act = (dict["action"] as? String ?? "").lowercased()
        guard ["vibrate", "vibration", "rumble", "forcefeedback"].contains(act) else { return nil }
        let src = (dict["data"] as? [String: Any]) ?? dict
        func motor(_ keys: [String]) -> Int {
            for k in keys {
                guard let n = src[k] as? NSNumber else { continue }
                let d = n.doubleValue
                if !d.isFinite { continue }
                if d > 0 && d <= 1.0 && (k.contains("Magnitude") || d < 1.0) {
                    return Int((d * 255.0).rounded())
                }
                return max(0, min(255, Int(d.rounded())))
            }
            return 0
        }
        return (
            motor(["largeMotor", "strongMagnitude", "leftMotor", "strong", "large"]),
            motor(["smallMotor", "weakMagnitude", "rightMotor", "weak", "small"])
        )
    }
}

private final class FrameObserver: NSObject, RTCVideoRenderer {
    weak var target: RTCVideoRenderer?
    var onFirstFrame: ((Int, Int) -> Void)?
    private var reportedSize: (Int, Int) = (0, 0)

    func setSize(_ size: CGSize) {
        target?.setSize(size)
    }

    func renderFrame(_ frame: RTCVideoFrame?) {
        if let frame {
            let w = Int(frame.width)
            let h = Int(frame.height)
            if w > 0 && h > 0 && (w, h) != reportedSize {
                reportedSize = (w, h)
                onFirstFrame?(w, h)
            }
        }
        target?.renderFrame(frame)
    }
}

final class StreamManager: NSObject, ObservableObject, @unchecked Sendable {
    @Published var statusText = "Hazırlanıyor…"
    @Published var errorMessage: String?
    @Published var rendered = false
    @Published var connected = false
    @Published var hudDetailed = ""
    @Published var hudSingleLine = ""
    @Published var videoWidth = 1920
    @Published var videoHeight = 1080
    @Published var remoteCursorVisible = true
    @Published var padIndex = -1
    @Published var ending = false

    let ticket: StreamTicket
    let width: Int
    let height: Int
    let fps: Int
    let mbps: Int
    let codec: String
    let hdr: Bool
    let langCode: String
    let keyboardLcid: Int
    let forceRelay: Bool

    var onPadReady: (() -> Void)?
    var onRumble: ((Int, Int) -> Void)?
    var onEnded: (() -> Void)?

    private let peerId = UUID().uuidString
    private let rtcQueue = DispatchQueue(label: "dev.crownsoid.webrtc")
    private var ws: URLSessionWebSocketTask?
    private var factory: RTCPeerConnectionFactory?
    private var pc: RTCPeerConnection?
    private var dataChannel: RTCDataChannel?
    private var videoTrack: RTCVideoTrack?
    private let observer = FrameObserver()

    private let stateLock = NSLock()
    private var _closed = false
    private var _started = false
    private var _exchanging = false
    private var _commandId = 0
    private var connectedFlag = false
    private var seenCandidates = Set<String>()
    private var _pendingLocal: [RTCIceCandidate] = []
    private var pollTimer: DispatchSourceTimer?
    private var statsTimer: DispatchSourceTimer?

    private var isClosed: Bool { stateLock.lock(); defer { stateLock.unlock() }; return _closed }
    private var isExchanging: Bool { stateLock.lock(); defer { stateLock.unlock() }; return _exchanging }
    private var isConnectedInternal: Bool { stateLock.lock(); defer { stateLock.unlock() }; return connectedFlag }
    private func nextCommandId() -> Int {
        stateLock.lock(); defer { stateLock.unlock() }
        let id = _commandId
        _commandId += 1
        return id
    }

    private var lastStatsTime: Double = 0
    private var lastBytes: Double = 0
    private var lastFrames: Double = 0
    private var lastDecode: Double = 0
    private var lastPacketsRx: Double = 0
    private var lastPacketsLost: Double = 0
    private var lastFramesRx: Double = 0

    init(ticket: StreamTicket, settings: SettingsStore) {
        self.ticket = ticket
        self.width = settings.resolution.width
        self.height = settings.resolution.height
        self.fps = settings.fps
        self.mbps = settings.bitrateMbps
        self.codec = settings.codecWireName
        self.hdr = settings.hdrEnabled
        self.langCode = settings.keyboardLanguage.langCode
        self.keyboardLcid = settings.keyboardLanguage.lcid
        self.forceRelay = settings.forceRelay
        super.init()
        observer.onFirstFrame = { [weak self] w, h in
            DispatchQueue.main.async {
                guard let self, !self.isClosed else { return }
                self.videoWidth = w
                self.videoHeight = h
                if !self.rendered {
                    self.rendered = true
                    self.statusText = ""
                }
            }
        }
    }

    func attach(metalView: RTCMTLVideoView) {
        observer.target = metalView
    }

    func start() {
        configureAudioSession()
        guard let url = StreamSDP.controlURL(ticket: ticket, width: width, height: height, fps: fps, codec: codec, lang: langCode) else {
            fail("Geçersiz yayın adresi.")
            return
        }
        DispatchQueue.main.async {
            self.statusText = "Yayın sunucusuna bağlanılıyor…"
        }
        var req = URLRequest(url: url)
        req.setValue(BoosteroidParser.host, forHTTPHeaderField: "Origin")
        req.setValue(BoosteroidParser.userAgent, forHTTPHeaderField: "User-Agent")
        let socket = BoosteroidAPI.shared.session.webSocketTask(with: req)
        ws = socket
        socket.resume()
        receiveLoop(socket)
    }

    private func configureAudioSession() {
        let rtcAudio = RTCAudioSession.sharedInstance()
        rtcAudio.lockForConfiguration()
        defer { rtcAudio.unlockForConfiguration() }
        do {
            try rtcAudio.setCategory(AVAudioSession.Category.playback.rawValue, with: [.mixWithOthers, .allowBluetooth, .allowBluetoothA2DP])
            try rtcAudio.setMode(AVAudioSession.Mode.moviePlayback.rawValue)
            try rtcAudio.setActive(true)
        } catch {
            // Audio session fallback stays non-fatal
        }
    }

    private func receiveLoop(_ socket: URLSessionWebSocketTask) {
        socket.receive { [weak self] result in
            guard let self, !self.isClosed else { return }
            switch result {
            case .success(let msg):
                if case .string(let text) = msg {
                    self.handleControlMessage(text)
                }
                self.receiveLoop(socket)
            case .failure(let err):
                if !self.isClosed && !self.ending {
                    self.fail("Yayın sunucusu bağlantısı kesildi (\(err.localizedDescription)).")
                }
            }
        }
    }

    private func handleControlMessage(_ text: String) {
        guard let data = text.data(using: .utf8),
              let dict = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else { return }
        let key = "\(dict["type"] as? String ?? "")/\(dict["action"] as? String ?? "")"
        switch key {
        case "stream/getstatus":
            sendControlStatus()
        case "settings/webrtc":
            let shouldStart: Bool = {
                stateLock.lock(); defer { stateLock.unlock() }
                if _started { return false }
                _started = true
                return true
            }()
            if shouldStart {
                DispatchQueue.main.async { self.statusText = "Görüntü ve ses kanalları kuruluyor…" }
                rtcQueue.async { [weak self] in self?.setupPeerConnection() }
            }
        case "controller/connected":
            let id = (dict["id"] as? NSNumber)?.intValue ?? -1
            DispatchQueue.main.async {
                self.padIndex = id
                self.onPadReady?()
            }
        default:
            if key.hasPrefix("cursor/"), let vis = dict["isVisible"] as? Bool {
                DispatchQueue.main.async { self.remoteCursorVisible = vis }
            } else if let rumble = StreamSDP.parseRumble(from: dict) {
                DispatchQueue.main.async { self.onRumble?(rumble.0, rumble.1) }
            }
        }
    }

    private func sendWS(_ dict: [String: Any]) {
        guard !isClosed, let socket = ws,
              let data = try? JSONSerialization.data(withJSONObject: dict),
              let str = String(data: data, encoding: .utf8) else { return }
        socket.send(.string(str)) { _ in }
    }

    private func sendControlStatus() {
        sendWS(["type": "keyboard", "action": "language", "code": keyboardLcid])
        var params: [String: Any] = [
            "type": "web", "ver": "crownsoid", "gpu": "unknown", "proto": 1,
            "framerate_max": fps, "bitrate_max": mbps * 1_000_000, "hdr": hdr,
            "cursor_zip": false, "filler": false, "beta": 0,
            "rtcEngine": "webrtc", "rtcAudio": "pcm", "network_type": "unknown"
        ]
        let cp = StreamSDP.codecParam(codec)
        if !cp.isEmpty { params["codec"] = cp }
        sendWS(["type": "stream", "action": "status", "value": "ok", "params": params])
        sendWS(["type": "stream", "action": "refreshRate", "value": fps])
    }

    func sendInput(_ payload: [String: Any]) {
        guard isConnectedInternal && !isClosed else { return }
        var obj = payload
        obj["id_cmd"] = nextCommandId()
        obj["from_udp"] = false
        sendWS(obj)

        obj["from_udp"] = true
        if let dc = dataChannel, dc.readyState == .open, dc.bufferedAmount < 65536,
           let data = try? JSONSerialization.data(withJSONObject: obj) {
            dc.sendData(RTCDataBuffer(data: data, isBinary: false))
        }
    }

    private func webrtcAPI(_ action: String, payload: [String: Any]? = nil) async throws -> Any {
        let hostOnly = ticket.host.components(separatedBy: ":").first ?? ticket.host
        guard hostOnly != "cloud.boosteroid.com",
              BoosteroidParser.isBoosteroidHost(hostOnly),
              ticket.sid.range(of: "^[a-zA-Z0-9_.-]{1,128}$", options: .regularExpression) != nil else {
            throw BoosteroidError.message("Geçersiz yayın sunucusu veya oturum kimliği.")
        }
        let encodedSid = ticket.sid.addingPercentEncoding(withAllowedCharacters: .urlQueryAllowed) ?? ticket.sid
        let peerPart = (action == "getParams" || action == "getIceServers") ? "" : "peerid=\(peerId)&"
        guard let url = URL(string: "https://\(hostOnly)/webrtc/api/\(action)?\(peerPart)sessionId=\(encodedSid)") else {
            throw BoosteroidError.message("Geçersiz WebRTC adresi.")
        }
        let body = try payload.map { try JSONSerialization.data(withJSONObject: $0) }
        let req = BoosteroidAPI.shared.makeRequest(
            url: url,
            method: body != nil ? "POST" : "GET",
            body: body,
            headers: ["Cache-Control": "no-cache"]
        )
        let (data, resp) = try await BoosteroidAPI.shared.session.data(for: req)
        guard let http = resp as? HTTPURLResponse, (200...299).contains(http.statusCode) else {
            let code = (resp as? HTTPURLResponse)?.statusCode ?? 0
            throw BoosteroidError.message("WebRTC API hatası (HTTP \(code)).")
        }
        let parsed = (try? JSONSerialization.jsonObject(with: data)) ?? [:]
        return BoosteroidParser.unwrapData(parsed)
    }

    private func setupPeerConnection() {
        Task {
            do {
                let params = try? await webrtcAPI("getParams")
                var servers: [RTCIceServer] = []
                StreamSDP.parseIceServers(from: params, into: &servers)
                if !StreamSDP.hasTurnServer(servers) {
                    if let extra = try? await webrtcAPI("getIceServers") {
                        StreamSDP.parseIceServers(from: extra, into: &servers)
                    }
                }
                let hasTurn = StreamSDP.hasTurnServer(servers)
                StreamSDP.addFallbackServers(into: &servers)

                guard !isClosed else { return }

                RTCInitializeSSL()
                let decoderFactory = RTCDefaultVideoDecoderFactory()
                let encoderFactory = RTCDefaultVideoEncoderFactory()
                let fac = RTCPeerConnectionFactory(encoderFactory: encoderFactory, decoderFactory: decoderFactory)
                self.factory = fac

                let cfg = RTCConfiguration()
                cfg.iceServers = servers
                cfg.sdpSemantics = .unifiedPlan
                cfg.bundlePolicy = .balanced
                cfg.continualGatheringPolicy = .gatherContinually
                cfg.iceTransportPolicy = (forceRelay && hasTurn) ? .relay : .all

                let constraints = RTCMediaConstraints(mandatoryConstraints: nil, optionalConstraints: nil)
                guard let peer = fac.peerConnection(with: cfg, constraints: constraints, delegate: self) else {
                    fail("WebRTC bağlantısı başlatılamadı.")
                    return
                }
                self.pc = peer

                let rxInit = RTCRtpTransceiverInit()
                rxInit.direction = .recvOnly
                if let audioTr = peer.addTransceiver(of: .audio, init: rxInit),
                   let track = audioTr.receiver.track {
                    track.isEnabled = true
                }
                if let videoTr = peer.addTransceiver(of: .video, init: rxInit),
                   let vt = videoTr.receiver.track as? RTCVideoTrack {
                    vt.isEnabled = true
                    self.videoTrack = vt
                    vt.add(self.observer)
                }

                let dcCfg = RTCDataChannelConfiguration()
                self.dataChannel = peer.dataChannel(forLabel: "ClientDataChannel", configuration: dcCfg)

                let offerSdp = try await withCheckedThrowingContinuation { (cont: CheckedContinuation<RTCSessionDescription, Error>) in
                    peer.offer(for: constraints) { sdp, err in
                        if let err { cont.resume(throwing: err) }
                        else if let sdp { cont.resume(returning: sdp) }
                        else { cont.resume(throwing: BoosteroidError.message("WebRTC teklifi oluşturulamadı.")) }
                    }
                }
                let filteredSdp = StreamSDP.filterOfferSdp(offerSdp.sdp, preferred: codec)
                let finalOffer = RTCSessionDescription(type: .offer, sdp: filteredSdp)
                do {
                    try await setLocal(peer, finalOffer)
                } catch {
                    try await setLocal(peer, offerSdp)
                }

                // Wait briefly for initial ICE candidates so gateways without trickle ICE succeed.
                try? await Task.sleep(nanoseconds: 1_000_000_000)
                guard !isClosed, let localSdp = peer.localDescription?.sdp else { return }

                DispatchQueue.main.async { self.statusText = "WebRTC teklifi gönderiliyor…" }
                let callReply = try await webrtcAPI("call", payload: ["type": "offer", "sdp": localSdp])
                var answerDict = callReply as? [String: Any] ?? [:]
                if let nested = answerDict["answer"] as? [String: Any] { answerDict = nested }
                guard (answerDict["type"] as? String) == "answer",
                      let answerSdp = answerDict["sdp"] as? String,
                      answerSdp.hasPrefix("v=0"),
                      answerSdp.contains("m=video ") else {
                    fail("WebRTC yanıtı geçersiz.")
                    return
                }
                try await setRemote(peer, RTCSessionDescription(type: .answer, sdp: answerSdp))
                guard !isClosed else { return }

                let buffered: [RTCIceCandidate] = {
                    stateLock.lock(); defer { stateLock.unlock() }
                    _exchanging = true
                    let copy = _pendingLocal
                    _pendingLocal.removeAll()
                    return copy
                }()
                for c in buffered { sendLocalCandidate(c) }
                startCandidatePolling()
            } catch {
                if !isClosed && !isConnectedInternal {
                    fail(error.localizedDescription)
                }
            }
        }
    }

    private func setLocal(_ peer: RTCPeerConnection, _ desc: RTCSessionDescription) async throws {
        try await withCheckedThrowingContinuation { (cont: CheckedContinuation<Void, Error>) in
            peer.setLocalDescription(desc) { err in
                if let err { cont.resume(throwing: err) } else { cont.resume() }
            }
        }
    }

    private func setRemote(_ peer: RTCPeerConnection, _ desc: RTCSessionDescription) async throws {
        try await withCheckedThrowingContinuation { (cont: CheckedContinuation<Void, Error>) in
            peer.setRemoteDescription(desc) { err in
                if let err { cont.resume(throwing: err) } else { cont.resume() }
            }
        }
    }

    private func sendLocalCandidate(_ c: RTCIceCandidate) {
        guard !isClosed && !isConnectedInternal else { return }
        Task {
            _ = try? await webrtcAPI("addIceCandidate", payload: [
                "candidate": c.sdp,
                "sdpMid": c.sdpMid ?? "0",
                "sdpMLineIndex": Int(c.sdpMLineIndex)
            ])
        }
    }

    private func startCandidatePolling() {
        pollTimer?.cancel()
        let timer = DispatchSource.makeTimerSource(queue: rtcQueue)
        timer.schedule(deadline: .now() + .milliseconds(400), repeating: .milliseconds(650))
        timer.setEventHandler { [weak self] in
            guard let self, !self.isClosed, !self.isConnectedInternal, self.isExchanging else { return }
            Task {
                guard let raw = try? await self.webrtcAPI("getIceCandidate") else { return }
                var batch: [(String, Int32, String)] = []
                StreamSDP.collectCandidates(from: raw, into: &batch)
                guard !batch.isEmpty, let peer = self.pc else { return }
                self.rtcQueue.async {
                    for (mid, idx, line) in batch {
                        let key = "\(mid)/\(idx)/\(line)"
                        if self.seenCandidates.contains(key) || self.seenCandidates.count >= 256 { continue }
                        self.seenCandidates.insert(key)
                        let cand = RTCIceCandidate(sdp: line, sdpMLineIndex: idx, sdpMid: mid)
                        peer.add(cand) { _ in }
                    }
                }
            }
        }
        pollTimer = timer
        timer.resume()
    }

    private func startStatsPolling() {
        statsTimer?.cancel()
        let timer = DispatchSource.makeTimerSource(queue: rtcQueue)
        timer.schedule(deadline: .now() + .seconds(1), repeating: .seconds(1))
        timer.setEventHandler { [weak self] in
            guard let self, !self.isClosed, let peer = self.pc else { return }
            peer.statistics { [weak self] report in
                self?.processStats(report)
            }
        }
        statsTimer = timer
        timer.resume()
    }

    private func processStats(_ report: RTCStatisticsReport) {
        var rttMs = Double.nan
        for s in report.statistics.values where s.type == "candidate-pair" {
            if let nom = s.values["nominated"] as? NSNumber, nom.boolValue,
               let rtt = s.values["currentRoundTripTime"] as? NSNumber {
                rttMs = rtt.doubleValue * 1000.0
            }
        }
        for s in report.statistics.values where s.type == "inbound-rtp" {
            guard (s.values["kind"] as? String) == "video" else { continue }
            let nowUs = Double(s.timestamp_us)
            let bytes = (s.values["bytesReceived"] as? NSNumber)?.doubleValue ?? 0
            let frames = (s.values["framesDecoded"] as? NSNumber)?.doubleValue ?? 0
            let framesRx = (s.values["framesReceived"] as? NSNumber)?.doubleValue ?? 0
            let decode = (s.values["totalDecodeTime"] as? NSNumber)?.doubleValue ?? 0
            let pktsRx = (s.values["packetsReceived"] as? NSNumber)?.doubleValue ?? 0
            let pktsLost = (s.values["packetsLost"] as? NSNumber)?.doubleValue ?? 0
            let fpsNow = (s.values["framesPerSecond"] as? NSNumber)?.doubleValue ?? Double.nan
            let jitterMs = ((s.values["jitter"] as? NSNumber)?.doubleValue ?? Double.nan) * 1000.0
            let w = (s.values["frameWidth"] as? NSNumber)?.intValue ?? videoWidth
            let h = (s.values["frameHeight"] as? NSNumber)?.intValue ?? videoHeight
            let dropped = (s.values["framesDropped"] as? NSNumber)?.intValue ?? 0

            let mbpsNow = (lastStatsTime > 0 && nowUs > lastStatsTime) ? (bytes - lastBytes) * 8.0 / (nowUs - lastStatsTime) : Double.nan
            let decMs = (frames > lastFrames) ? (decode - lastDecode) * 1000.0 / (frames - lastFrames) : Double.nan

            if lastStatsTime > 0 && nowUs > lastStatsTime {
                let dt = (nowUs - lastStatsTime) / 1_000_000.0
                let pktDiff = pktsRx - lastPacketsRx
                let lossPct = pktDiff > 0 ? max(0, (pktsLost - lastPacketsLost) * 100.0 / pktDiff) : 0
                sendWS([
                    "type": "stream", "action": "bitrate",
                    "realBitrate": max(0, Int64(((bytes - lastBytes) * 8.0 / dt).rounded())),
                    "framerateDecoded": max(0, Int64(((frames - lastFrames) / dt).rounded())),
                    "framerateReceived": max(0, Int64(((framesRx - lastFramesRx) / dt).rounded())),
                    "lossPacket": lossPct,
                    "time": Int64(Date().timeIntervalSince1970 * 1000)
                ])
            }
            lastStatsTime = nowUs
            lastBytes = bytes
            lastFrames = frames
            lastFramesRx = framesRx
            lastDecode = decode
            lastPacketsRx = pktsRx
            lastPacketsLost = pktsLost

            let fmt = { (v: Double) in v.isFinite ? String(format: "%.1f", v) : "–" }
            let single = "\(w)×\(h)  \(fmt(fpsNow)) FPS  \(fmt(mbpsNow)) Mbps  RTT \(fmt(rttMs)) ms"
            let detailed = "\(codec)  \(w)×\(h)  \(fmt(fpsNow)) FPS  \(fmt(mbpsNow)) Mbps\nRTT \(fmt(rttMs)) ms  Jitter \(fmt(jitterMs)) ms  Decode \(fmt(decMs)) ms\nKayıp \(Int(pktsLost)) paket  Atlanan \(dropped) kare"
            DispatchQueue.main.async {
                self.hudSingleLine = single
                self.hudDetailed = detailed
            }
        }
    }

    private func markConnected() {
        let shouldMark: Bool = {
            stateLock.lock(); defer { stateLock.unlock() }
            if connectedFlag || _closed { return false }
            connectedFlag = true
            _exchanging = false
            return true
        }()
        guard shouldMark else { return }
        DispatchQueue.main.async {
            self.connected = true
            self.statusText = "İlk görüntü bekleniyor…"
        }
        pollTimer?.cancel()
        pollTimer = nil
        sendWS(["type": "settings", "action": "ready"])
        sendWS(["type": "stream", "action": "page", "is_visible": true])
        sendInput(["type": "keyboard", "action": "connected"])
        sendInput(["type": "mouse", "action": "connected", "LeftBtnState": false, "RightBtnState": false, "MiddleBtnState": false])
        sendWS(["type": "cursor", "action": "missed"])
        startStatsPolling()
    }

    private func fail(_ msg: String) {
        DispatchQueue.main.async {
            guard !self.isClosed else { return }
            self.errorMessage = msg
            self.statusText = ""
        }
    }

    func disconnect() {
        let shouldClose: Bool = {
            stateLock.lock(); defer { stateLock.unlock() }
            if _closed { return false }
            _closed = true
            _exchanging = false
            return true
        }()
        guard shouldClose else { return }
        pollTimer?.cancel()
        pollTimer = nil
        statsTimer?.cancel()
        statsTimer = nil
        ws?.cancel(with: .normalClosure, reason: nil)
        ws = nil
        let hostOnly = ticket.host.components(separatedBy: ":").first ?? ticket.host
        let sid = ticket.sid.addingPercentEncoding(withAllowedCharacters: .urlQueryAllowed) ?? ticket.sid
        if hostOnly != "cloud.boosteroid.com",
           BoosteroidParser.isBoosteroidHost(hostOnly),
           let url = URL(string: "https://\(hostOnly)/webrtc/api/hangup?peerid=\(peerId)&sessionId=\(sid)") {
            let req = BoosteroidAPI.shared.makeRequest(url: url, method: "GET")
            Task { _ = try? await BoosteroidAPI.shared.session.data(for: req) }
        }
        rtcQueue.async { [weak self] in
            guard let self else { return }
            self.videoTrack?.remove(self.observer)
            self.videoTrack = nil
            self.dataChannel?.close()
            self.dataChannel = nil
            self.pc?.close()
            self.pc = nil
            self.factory = nil
        }
        let rtcAudio = RTCAudioSession.sharedInstance()
        rtcAudio.lockForConfiguration()
        try? rtcAudio.setActive(false)
        rtcAudio.unlockForConfiguration()
    }

    func terminateSession() {
        guard !ending else { return }
        ending = true
        sendWS(["type": "settings", "action": "terminating"])
        let appId = ticket.appId
        let sid = ticket.sid
        disconnect()
        Task {
            _ = await LaunchManager.endSession(appId: appId, sessionId: sid)
            KeychainVault.clearResume()
            await MainActor.run {
                self.onEnded?()
            }
        }
    }
}

extension StreamManager: RTCPeerConnectionDelegate {
    nonisolated func peerConnection(_ peerConnection: RTCPeerConnection, didChange stateChanged: RTCSignalingState) {}

    nonisolated func peerConnection(_ peerConnection: RTCPeerConnection, didAdd stream: RTCMediaStream) {}

    nonisolated func peerConnection(_ peerConnection: RTCPeerConnection, didRemove stream: RTCMediaStream) {}

    nonisolated func peerConnectionShouldNegotiate(_ peerConnection: RTCPeerConnection) {}

    nonisolated func peerConnection(_ peerConnection: RTCPeerConnection, didChange newState: RTCIceConnectionState) {
        if newState == .failed {
            Task { @MainActor [weak self] in
                self?.fail("WebRTC ICE bağlantısı kurulamadı.")
            }
        } else if newState == .connected || newState == .completed {
            rtcQueue.async { [weak self] in
                self?.markConnected()
            }
        }
    }

    nonisolated func peerConnection(_ peerConnection: RTCPeerConnection, didChange newState: RTCIceGatheringState) {}

    nonisolated func peerConnection(_ peerConnection: RTCPeerConnection, didGenerate candidate: RTCIceCandidate) {
        let shouldSend: Bool = {
            stateLock.lock(); defer { stateLock.unlock() }
            if _closed || connectedFlag { return false }
            if _exchanging { return true }
            _pendingLocal.append(candidate)
            return false
        }()
        if shouldSend {
            sendLocalCandidate(candidate)
        }
    }

    nonisolated func peerConnection(_ peerConnection: RTCPeerConnection, didRemove candidates: [RTCIceCandidate]) {}

    nonisolated func peerConnection(_ peerConnection: RTCPeerConnection, didOpen dataChannel: RTCDataChannel) {}

    nonisolated func peerConnection(_ peerConnection: RTCPeerConnection, didAdd rtpReceiver: RTCRtpReceiver, streams mediaStreams: [RTCMediaStream]) {
        if let vt = rtpReceiver.track as? RTCVideoTrack {
            rtcQueue.async { [weak self] in
                guard let self, !self.isClosed else { return }
                vt.isEnabled = true
                if self.videoTrack !== vt {
                    self.videoTrack?.remove(self.observer)
                    self.videoTrack = vt
                    vt.add(self.observer)
                }
            }
        } else if let at = rtpReceiver.track as? RTCAudioTrack {
            at.isEnabled = true
        }
    }
}
