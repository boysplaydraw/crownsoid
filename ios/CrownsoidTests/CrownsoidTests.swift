import XCTest
import WebRTC
@testable import Crownsoid

final class CrownsoidTests: XCTestCase {
    func testProfileAndSubscriptionParsing() {
        var profile = UserProfile()
        let userJSON = """
        {"data":{"firstName":"Ali","lastName":"Yılmaz","email":"ali@example.com","country":"TR"}}
        """
        let subJSON = """
        [{"isActive":true,"statusCode":"STATUS_ACTIVE","nextPaymentDatetime":"2027-01-25 14:30:00","billingPlan":{"title":"Ultra"},"billingTariff":{"title":"Ultra Monthly"}}]
        """
        profile.merge(json: try! JSONSerialization.jsonObject(with: Data(userJSON.utf8)))
        profile.merge(json: try! JSONSerialization.jsonObject(with: Data(subJSON.utf8)))

        XCTAssertEqual(profile.displayName, "Ali Yılmaz")
        XCTAssertEqual(profile.email, "ali@example.com")
        XCTAssertEqual(profile.country, "TR")
        XCTAssertEqual(profile.subscriptionActive, true)
        XCTAssertEqual(profile.subscriptionStatus, "Aktif")
        XCTAssertEqual(profile.subscriptionPlan, "Ultra")
        XCTAssertEqual(profile.subscriptionUntil, "2027-01-25")
    }

    func testStoreExtractionAndMultiStore() {
        let dict: [String: Any] = [
            "name": "Red Dead Redemption 2",
            "stores": [["name": "Steam"], ["name": "Rockstar Games Launcher"]]
        ]
        let stores = BoosteroidParser.extractStores(from: dict, title: "Red Dead Redemption 2")
        XCTAssertEqual(stores, ["Steam", "Rockstar Games Launcher"])
        XCTAssertEqual(BoosteroidParser.extractStores(from: [:], title: "Grand Theft Auto IV (Steam)"), ["Steam"])
    }

    func testIceServerNormalizationAndGoogleFallback() {
        let payload: [String: Any] = [
            "iceServers": [
                ["urls": "turn://turn.example.com:3478", "username": "u", "credential": "p"],
                ["urls": "stun://stun.example.com:3478"]
            ]
        ]
        var servers: [RTCIceServer] = []
        StreamSDP.parseIceServers(from: payload, into: &servers)
        XCTAssertTrue(StreamSDP.hasTurnServer(servers))
        StreamSDP.addFallbackServers(into: &servers)
        XCTAssertTrue(servers.contains { $0.urlStrings.contains("stun:stun.l.google.com:19302") })
    }

    func testFilterOfferSdpPrefersCodecAndStereoOpus() {
        let raw = [
            "v=0",
            "m=video 9 UDP/TLS/RTP/SAVPF 96 97",
            "a=rtpmap:96 H264/90000",
            "a=fmtp:96 packetization-mode=1;profile-level-id=42e01f",
            "a=rtpmap:97 H265/90000",
            "m=audio 9 UDP/TLS/RTP/SAVPF 111",
            "a=rtpmap:111 opus/48000/2",
            "a=fmtp:111 minptime=10;useinbandfec=1"
        ].joined(separator: "\r\n")
        let filtered = StreamSDP.filterOfferSdp(raw, preferred: "H265")
        XCTAssertTrue(filtered.contains("m=video 9 UDP/TLS/RTP/SAVPF 97 96"))
        XCTAssertTrue(filtered.contains("stereo=1;maxaveragebitrate=128000"))
    }

    func testInputEncodingAndMouseStickCurve() {
        XCTAssertEqual(InputController.charToVk("a")?.0, 65)
        XCTAssertEqual(InputController.charToVk("a")?.1, false)
        XCTAssertEqual(InputController.charToVk("A")?.1, true)
        XCTAssertEqual(InputController.charToVk("ğ")?.0, 71)
        XCTAssertEqual(InputController.mouseStickDelta(0), 0)
        XCTAssertEqual(InputController.mouseStickDelta(1.0), 1.0, accuracy: 0.001)
        XCTAssertLessThan(InputController.mouseStickDelta(0.5), 0.5)
        let rumble = StreamSDP.parseRumble(from: ["type": "controller", "action": "vibrate", "largeMotor": 200, "smallMotor": 100])
        XCTAssertEqual(rumble?.0, 200)
        XCTAssertEqual(rumble?.1, 100)
    }

    func testReleaseUpdaterVersionAndIPA() {
        XCTAssertTrue(ReleaseUpdater.isNewer(current: "0.1.20", candidate: "v0.1.21"))
        XCTAssertFalse(ReleaseUpdater.isNewer(current: "0.1.21", candidate: "v0.1.21"))
        let sample = """
        [
          {"tag_name":"v0.1.22","draft":false,"prerelease":false,"html_url":"https://github.com/boysplaydraw/crownsoid/releases/tag/v0.1.22","body":"- **Yeni** iOS build","assets":[
            {"name":"Crownsoid-ios.ipa","size":1234567,"browser_download_url":"https://github.com/boysplaydraw/crownsoid/releases/download/v0.1.22/Crownsoid-ios.ipa"}
          ]}
        ]
        """
        let (newer, log) = ReleaseUpdater.parseReleases(Data(sample.utf8), currentVersion: "0.1.21")
        XCTAssertEqual(newer?.tag, "v0.1.22")
        XCTAssertEqual(newer?.ipaURL?.lastPathComponent, "Crownsoid-ios.ipa")
        XCTAssertEqual(log.first?.notes.first, "• Yeni iOS build")
    }

    func testSecurityUrlAndHostValidation() {
        XCTAssertFalse(BoosteroidParser.isPublicHTTPSHost("127.0.0.1"))
        XCTAssertFalse(BoosteroidParser.isPublicHTTPSHost("169.254.169.254"))
        XCTAssertFalse(BoosteroidParser.isPublicHTTPSHost("10.0.0.1"))
        XCTAssertFalse(BoosteroidParser.isPublicHTTPSHost("localhost"))
        XCTAssertFalse(BoosteroidParser.isPublicHTTPSHost("internal.local"))
        XCTAssertFalse(BoosteroidParser.isPublicHTTPSHost("bad..example.com"))
        XCTAssertTrue(BoosteroidParser.isPublicHTTPSHost("cdn.boosteroid.com"))

        XCTAssertTrue(BoosteroidParser.isBoosteroidHost("fra-1.boosteroid.com"))
        XCTAssertFalse(BoosteroidParser.isBoosteroidHost("boosteroid.com.evil.com"))
        XCTAssertFalse(BoosteroidParser.isBoosteroidHost("bad..boosteroid.com"))
        XCTAssertFalse(BoosteroidParser.isBoosteroidHost("-bad.boosteroid.com"))

        XCTAssertTrue(ReleaseUpdater.isAllowedDownloadURL(URL(string: "https://github.com/boysplaydraw/crownsoid/releases/download/v0.1.21/Crownsoid-ios.ipa")!))
        XCTAssertTrue(ReleaseUpdater.isAllowedDownloadURL(URL(string: "https://objects.githubusercontent.com/abc/Crownsoid-ios.ipa")!))
        XCTAssertFalse(ReleaseUpdater.isAllowedDownloadURL(URL(string: "http://github.com/a/b.ipa")!))
        XCTAssertFalse(ReleaseUpdater.isAllowedDownloadURL(URL(string: "https://evil.example/Crownsoid-ios.ipa")!))
        XCTAssertFalse(ReleaseUpdater.isAllowedDownloadURL(URL(string: "https://github.com@evil.example/Crownsoid-ios.ipa")!))
    }
}
