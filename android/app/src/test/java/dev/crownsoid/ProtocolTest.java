package dev.crownsoid;

import org.json.JSONArray;
import org.junit.Test;
import static dev.crownsoid.Cloud.*;
import static org.junit.Assert.*;

public class ProtocolTest {
    @Test public void fallbackAlwaysAppendsGoogleStunWithoutDuplicates(){
        java.util.List<org.webrtc.PeerConnection.IceServer> servers=new java.util.ArrayList<>();
        Stream.addFallbackServers(servers);
        assertEquals(2,servers.size());
        assertEquals("stun:stun.l.google.com:19302",servers.get(0).urls.get(0));
        Stream.addFallbackServers(servers);
        assertEquals(2,servers.size());
        servers.clear();
        servers.add(org.webrtc.PeerConnection.IceServer.builder("stun:example.org:19302").createIceServer());
        Stream.addFallbackServers(servers);
        assertEquals(3,servers.size());
        assertEquals("stun:example.org:19302",servers.get(0).urls.get(0));
        assertEquals("stun:stun.l.google.com:19302",servers.get(1).urls.get(0));
        assertEquals("stun:stun2.l.google.com:19302",servers.get(2).urls.get(0));
    }
    @Test public void controllerScrollKeepsCardVisible(){
        assertEquals(80,MainActivity.rowOffset(80,72,240));
        assertEquals(168,MainActivity.rowOffset(200,72,240));
        assertEquals(0,MainActivity.rowOffset(-15,72,240));
        assertEquals(0,MainActivity.rowOffset(20,72,46));
        int down=android.view.KeyEvent.KEYCODE_DPAD_DOWN;
        assertEquals(down,MainActivity.heldDirection(down,0,.46f,0,0));
        assertEquals(0,MainActivity.heldDirection(down,0,.1f,0,0));
        assertEquals(android.view.KeyEvent.KEYCODE_DPAD_UP,MainActivity.heldDirection(down,0,-.8f,0,0));
    }
    @Test public void phoneAndTabletOnlyClickInsideFittedVideo() throws Exception {
        float[] point=Input.mapPoint(198,540,2316,1080,1920,1080);
        assertTrue(Input.insideVideo(198,540,2316,1080,point));
        assertFalse(Input.insideVideo(197,540,2316,1080,point));
        assertFalse(Input.insideVideo(2118,540,2316,1080,point));
        assertEquals(0,point[0],0.0001);
        float[] tablet=Input.mapPoint(600,800,1200,1600,1920,1080);
        assertFalse(Input.insideVideo(600,460,1200,1600,tablet));
        assertTrue(Input.insideVideo(600,800,1200,1600,tablet));
        org.json.JSONObject move=Input.absoluteMove(tablet[0],tablet[1]);
        assertEquals(0.5,move.getDouble("X"),0.0001);
        assertEquals(0.5,move.getDouble("Y"),0.0001);
        assertTrue(move.getBoolean("isVisible"));
        assertEquals(0,move.getInt("offsetX"));
    }
    @Test public void gamepadMouseStickCurveAndKeyHoldTiming(){
        assertEquals(0f,Input.mouseStickDelta(0f),0.0001f);
        assertEquals(-Input.mouseStickDelta(0.5f),Input.mouseStickDelta(-0.5f),0.0001f);
        assertEquals(1f,Input.mouseStickDelta(1f),0.0001f);
        assertEquals(-1f,Input.mouseStickDelta(-1f),0.0001f);
        assertTrue(Input.mouseStickDelta(0.5f)<0.5f);
        assertTrue(Input.KEY_HOLD_MS>=30L);
        assertTrue(Input.KEY_GAP_MS>=15L);
        assertArrayEquals(new int[]{50,1},Input.charToVk('@'));
        assertArrayEquals(new int[]{189,1},Input.charToVk('_'));
        assertArrayEquals(new int[]{189,0},Input.charToVk('-'));
        assertArrayEquals(new int[]{190,0},Input.charToVk('.'));
        assertArrayEquals(new int[]{191,1},Input.charToVk('?'));
        assertArrayEquals(new int[]{191,0},Input.charToVk('/'));
        assertArrayEquals(new int[]{186,1},Input.charToVk(':'));
        assertArrayEquals(new int[]{187,1},Input.charToVk('+'));
        assertArrayEquals(new int[]{187,0},Input.charToVk('='));
    }
    @Test public void clipboardAndKeystrokesPreserveCodes() throws Exception {
        String value="0012Ab";
        org.json.JSONObject payload=Stream.clipboardPaste(value);
        assertEquals("clipboard",payload.getString("type"));
        assertEquals("paste",payload.getString("action"));
        assertEquals(value,payload.getString("value"));
        assertTrue(Input.canType(value));
        assertFalse(Input.canType("12\n34"));
        assertFalse(Input.canType("şifrem"));
        assertFalse(Input.canType("a".repeat(129)));
    }
    @Test public void artworkUsesNestedAndRelativeUrls() throws Exception {
        assertEquals("https://cdn.boosteroid.com/a.jpg",Covers.find(obj("images",
            new JSONArray().put(obj("src","//cdn.boosteroid.com/a.jpg")))));
        assertEquals("https://cloud.boosteroid.com/p.png",Covers.find(obj("cover",obj("url","/p.png"))));
        assertEquals("",Covers.find(obj("image","file:///private")));
    }
    @Test public void terminationUsesControlSocketBeforeClosing(){
        java.util.List<String> events=new java.util.ArrayList<>();
        okhttp3.WebSocket socket=(okhttp3.WebSocket)java.lang.reflect.Proxy.newProxyInstance(
            getClass().getClassLoader(),new Class<?>[]{okhttp3.WebSocket.class},(unused,method,args)->{
                if("send".equals(method.getName())){
                    org.json.JSONObject wire=new org.json.JSONObject((String)args[0]);
                    events.add(wire.getString("type")+"/"+wire.getString("action"));
                }else events.add(method.getName()+"/"+args[0]);
                return true;
            });
        assertTrue(Stream.sendEnd(socket));
        assertEquals(java.util.Arrays.asList("settings/terminating","close/1000"),events);
    }
    @Test public void failedActiveCheckDoesNotMistakeMissingLiveForLogout() throws Exception {
        try{
            Launch.current((path,body)->response(path.equals(Launch.LIVE)?404:500,null));
            fail();
        }catch(Problem expected){assertTrue(expected.getMessage().contains("kontrol"));}
    }
    @Test public void explicitEndTargetsOnlyThePlayingSession() throws Exception {
        int[] stops={0},reads={0};
        Launch.endSession((path,body)->{
            if(path.endsWith("active-sessions")){
                reads[0]++;
                return response(200,new JSONArray());
            }
            if(path.equals(Launch.LIVE))return reads[0]<3?
                response(200,obj("sessionId","playing","appId",42)):response(204,null);
            throw new AssertionError(path);
        },42,"playing",()->{},(api,game,id)->{
            assertEquals(42,game);
            assertEquals("playing",id);
            stops[0]++;
        });
        assertEquals(1,stops[0]);assertEquals(3,reads[0]);
    }
    @Test public void endDoesNotStopAReplacementSession() throws Exception {
        Launch.endSession((path,body)->{
            if(path.endsWith("active-sessions"))return response(200,obj("appId",42,"sid","other"));
            assertEquals("/api/v1/streaming/session/details?sessionId=old",path);
            return response(410,null);
        },42,"old",()->{},(api,game,id)->fail());
    }
    @Test public void acceptedRequestWithoutShutdownIsNotSuccess() throws Exception {
        try{
            Launch.endSession((path,body)->body==null?response(200,obj("sid","playing","appId",42)):
                response(202,null),42,"playing",()->{},null);
            fail();
        }catch(Problem expected){assertTrue(expected.getMessage().contains("açık"));}
    }
    @Test public void staleAddressCannotSendTermination() throws Exception {
        for(String record:new String[]{"sessionId=other&token=x","sessionId=old&token=y"}){
            try{
                Launch.terminationTicket((path,body)->response(200,obj("data",obj(
                    "sessionId","old","query",record,"appId",record.contains("other")?42:44,
                    "gateway","edge.boosteroid.com"))),42,"old");
                fail();
            }catch(Problem expected){assertTrue(expected.getMessage().contains("adres"));}
        }
    }
    @Test public void usesExistingControlAddressForEnd() throws Exception {
        Launch target=Launch.terminationTicket((path,body)->{
            assertEquals("/api/v1/streaming/session/details?sessionId=old",path);
            return response(200,obj("data",obj("queryString","?sessionId=old&signature=test","gateway","edge.boosteroid.com")));
        },42,"old");
        assertTrue(Stream.controlUrl(target,1280,720,60,"H264").startsWith("wss://edge.boosteroid.com/?sessionId=old&signature=test&"));
    }
    @Test public void nestedIceAndRetryDelays(){
        java.util.List<org.webrtc.PeerConnection.IceServer> out=new java.util.ArrayList<>();
        Stream.parseServers(obj("data",obj("ice_servers",new JSONArray().put("stun://example.org:19302")
            .put(obj("urls","turn:example.org:3478")).put(obj("urls","turns:example.org:443?transport=tcp",
                "username","example","credential","example")))),out,5);
        assertEquals(2,out.size());
        assertEquals("stun:example.org:19302",out.get(0).urls.get(0));
        assertEquals(450,Stream.pollDelay(0));
        assertEquals(1000,Stream.pollDelay(1));
        assertEquals(4000,Stream.pollDelay(40));
    }
    @Test public void distinguishAuthFailureFromServerErrors(){
        assertTrue(Cloud.rejected(response(401,null)));
        assertTrue(Cloud.rejected(response(403,obj("message","Unauthenticated."))));
        assertFalse(Cloud.rejected(response(403,obj("message","Forbidden"))));
        assertFalse(Cloud.rejected(response(500,null)));
    }
    @Test public void candidatesFromNestedGatewayResponses(){
        java.util.List<org.webrtc.IceCandidate> list=new java.util.ArrayList<>();
        String a="candidate:1 1 udp 123 192.0.2.1 2000 typ host";
        Stream.collectCandidates(obj("data",obj("iceCandidates",new JSONArray()
            .put(obj("candidate",obj("candidate","a="+a,"sdpMLineIndex",1)))
            .put(obj("candidate",a,"sdpMid","video"))
            .put(a).put("invalid").put(a+"\na=end-of-candidates"))),list,6);
        assertEquals(3,list.size());
        assertEquals("1",list.get(0).sdpMid);
        assertEquals("video",list.get(1).sdpMid);
        assertEquals(a,list.get(2).sdp);
    }
    @Test public void touchscreenAndRemoteKeepControlsAvailable(){
        assertFalse(TouchControls.externalControls(android.view.InputDevice.SOURCE_TOUCHSCREEN,0,false));
        assertFalse(TouchControls.externalControls(android.view.InputDevice.SOURCE_DPAD,1,false));
        assertFalse(TouchControls.externalControls(android.view.InputDevice.SOURCE_KEYBOARD,2,true));
        assertTrue(TouchControls.externalControls(android.view.InputDevice.SOURCE_KEYBOARD,2,false));
        assertTrue(TouchControls.externalControls(android.view.InputDevice.SOURCE_GAMEPAD,0,false));
        assertTrue(TouchControls.externalControls(android.view.InputDevice.SOURCE_MOUSE,0,false));
        assertTrue(TouchControls.externalControls(android.view.InputDevice.SOURCE_JOYSTICK,0,false));
    }
    @Test public void stickPreservesPartialTravelAndLimitsDiagonals(){
        assertEquals(1f,TouchControls.stickScale(.2f,-.3f),.001f);
        assertEquals(5f,TouchControls.stickScale(-3,4),.001f);
    }
    private static Reply response(int status,Object body){
        Reply r=new Reply();r.status=status;r.json=body;return r;
    }
    @Test public void reconnectUsesLiveIdWithoutStopping() throws Exception {
        Launch game=new Launch(null,42);
        game.prepare((path,body)->{
            assertNull(body);
            return response(200,obj("data",new JSONArray()
                .put(obj("appId",11,"sid","gone","status","ENDED"))
                .put(obj("application",obj("id",42,"name","Test"),"sessionId","live"))));
        },s->{},(api,gameId,id)->fail());
        assertEquals("live",game.sid);
    }
    @Test public void switchStopsOnlyOldSessionAndChecksAgain() throws Exception {
        int[] stops={0},reads={0};
        Launch game=new Launch(null,99);
        game.prepare((path,body)->{
            assertNull(body);
            reads[0]++;
            return stops[0]==0?response(200,obj("appId",42,"sessionId","old")):response(204,null);
        },s->{},(api,gameId,id)->{assertEquals(42,gameId);assertEquals("old",id);stops[0]++;});
        assertEquals(1,stops[0]);assertEquals(7,reads[0]);assertTrue(game.sid.isEmpty());
    }
    @Test public void staleResumeCannotStopReplacement() throws Exception {
        Launch game=new Launch(null,42);game.resumeSession="old";
        try{
            game.prepare((path,body)->{
                assertNull(body);return response(200,obj("appId",99,"sessionId","new"));
            },s->{},(api,gameId,id)->fail());
            fail();
        }catch(Problem expected){assertTrue(game.sid.isEmpty());}
    }
    @Test public void refusedStopBlocksNewGame() throws Exception {
        Launch game=new Launch(null,99);
        try{
            game.prepare((path,body)->response(200,obj("appId",42,"sid","live")),s->{},
                (api,gameId,id)->{throw new Problem("Kontrol bağlantısı kurulamadı.");});
            fail();
        }catch(Problem expected){assertTrue(expected.getMessage().contains("Kontrol"));}
    }
    @Test public void searchIgnoresTurkishCaseAndAccents(){
        assertEquals("isik",MainActivity.normalizeTitle("  IŞIK "));
        assertTrue(MainActivity.normalizeTitle("İstanbul: Yarış").contains(MainActivity.normalizeTitle("yaris")));
    }
    @Test public void approvalLinkOnlyContainsThePendingId(){
        java.util.UUID pending=java.util.UUID.randomUUID();
        assertEquals("https://cloud.boosteroid.com/api/v1/auth/login/qr-code/validate?auth-code="+pending,
            approvalUrl(pending));
        assertNotEquals(approvalUrl(pending),approvalUrl(java.util.UUID.randomUUID()));
    }
    @Test public void onlyLiveMatchingSession(){
        Launch l=new Launch(null,8);
        l.read(obj("data",new JSONArray()
            .put(obj("appId",4,"sessionId","other"))
            .put(obj("appId",8,"sessionId","old","status","ENDED"))
            .put(obj("appId",8,"sessionId","queued","status","EN"))),false,false,8);
        assertEquals("",l.sid);
        l.read(obj("data",obj("appId","8","sid","new","sessionQuery","?sessionId=new&sig=x",
            "gateways",new JSONArray().put(obj("address","wss://edge.boosteroid.com:443/")))),false,false,8);
        assertEquals("new",l.sid);
        assertEquals("sessionId=new&sig=x",l.query);
        assertEquals("edge.boosteroid.com:443",l.host);
    }
    @Test public void rejectIncorrectSessionAndHost(){
        Launch l=new Launch(null,23);
        l.read(obj("sessionId","one","status","STARTING","url","https://cloud.boosteroid.com/stream?sessionId=one"),true,true,8);
        l.read(obj("query","?sessionId=two&token=example"),true,true,8);
        assertEquals("one",l.sid);
        assertEquals("",l.query);
        for(String host:new String[]{"edge.boosteroid.com.invalid","evil.example","edge.boosteroid.com@other.example","127.0.0.1"})
            assertEquals("",Launch.gateway(host,3));
    }
    @Test public void libraryWrappers(){
        Object page=obj("data",obj("items",new JSONArray().put(obj("application",obj("appId","45","name","Example")))));
        assertEquals(45L,id(game(array(page).opt(0))));
        assertEquals("Example",title(game(array(page).opt(0))));
    }
    @Test public void reorderOnlyVideoPayloadTypes(){
        String header="v=0\r\nm=audio 9 UDP/TLS/RTP/SAVPF 111\r\n";
        String video="m=video 9 UDP/TLS/RTP/SAVPF 96 97 98\r\na=rtpmap:96 VP8/90000\r\na=rtpmap:98 H264/90000\r\n";
        assertEquals(header+video.replace("96 97 98","98 96 97"),Stream.prefer(header+video,"H264"));
        assertEquals(header+video,Stream.prefer(header+video,"AV1"));
    }
    @Test public void filterOfferSdpMatchesBoosteroidRequirements(){
        String sdp=
            "v=0\r\n"+
            "m=audio 9 UDP/TLS/RTP/SAVPF 111 63 0\r\n"+
            "a=extmap:1 urn:ietf:params:rtp-hdrext:ssrc-audio-level\r\n"+
            "a=extmap:2 urn:ietf:params:rtp-hdrext:sdes:mid\r\n"+
            "a=extmap:3 http://www.webrtc.org/experiments/rtp-hdrext/abs-send-time\r\n"+
            "a=rtpmap:111 opus/48000/2\r\n"+
            "a=fmtp:111 minptime=10;useinbandfec=1\r\n"+
            "a=rtpmap:63 red/48000/2\r\n"+
            "a=fmtp:63 111/111\r\n"+
            "a=rtpmap:0 PCMU/8000\r\n"+
            "m=video 9 UDP/TLS/RTP/SAVPF 96 97 98 99 100 101 102 103 104 105\r\n"+
            "a=extmap:4 urn:ietf:params:rtp-hdrext:toffset\r\n"+
            "a=extmap:5 urn:3gpp:video-orientation\r\n"+
            "a=extmap:6 urn:ietf:params:rtp-hdrext:sdes:rtp-stream-id\r\n"+
            "a=extmap:7 urn:ietf:params:rtp-hdrext:sdes:repaired-rtp-stream-id\r\n"+
            "a=extmap:8 http://www.webrtc.org/experiments/rtp-hdrext/abs-send-time\r\n"+
            "a=rtpmap:96 VP8/90000\r\n"+
            "a=rtpmap:97 rtx/90000\r\n"+
            "a=fmtp:97 apt=96\r\n"+
            "a=rtpmap:98 VP9/90000\r\n"+
            "a=rtpmap:99 H265/90000\r\n"+
            "a=rtpmap:100 H264/90000\r\n"+
            "a=fmtp:100 level-asymmetry-allowed=1;packetization-mode=1;profile-level-id=640c1f\r\n"+
            "a=rtpmap:101 H264/90000\r\n"+
            "a=fmtp:101 level-asymmetry-allowed=1;packetization-mode=0;profile-level-id=42e01f\r\n"+
            "a=rtpmap:102 H264/90000\r\n"+
            "a=fmtp:102 level-asymmetry-allowed=1;packetization-mode=1;profile-level-id=42e01f\r\n"+
            "a=rtpmap:103 rtx/90000\r\n"+
            "a=fmtp:103 apt=102\r\n"+
            "a=rtpmap:104 AV1/90000\r\n"+
            "a=fmtp:104 profile=0\r\n"+
            "a=rtpmap:105 AV1/90000\r\n"+
            "a=fmtp:105 profile=1\r\n";
        String h264Only=Stream.filterOfferSdp(sdp,false);
        assertTrue(h264Only.contains("m=audio 9 UDP/TLS/RTP/SAVPF 63 111\r\n"));
        assertTrue(h264Only.contains("a=fmtp:111 minptime=10;useinbandfec=1;stereo=1;maxaveragebitrate=128000\r\n"));
        assertTrue(h264Only.contains("m=video 9 UDP/TLS/RTP/SAVPF 102 103\r\n"));
        assertFalse(h264Only.contains("a=rtpmap:96"));
        assertFalse(h264Only.contains("a=rtpmap:97"));
        assertFalse(h264Only.contains("a=rtpmap:98"));
        assertFalse(h264Only.contains("a=rtpmap:99"));
        assertFalse(h264Only.contains("a=rtpmap:100"));
        assertFalse(h264Only.contains("a=rtpmap:101"));
        assertFalse(h264Only.contains("a=rtpmap:104"));
        assertFalse(h264Only.contains("a=rtpmap:105"));
        assertFalse(h264Only.contains("ssrc-audio-level"));
        assertFalse(h264Only.contains("sdes:mid"));
        assertFalse(h264Only.contains("sdes:rtp-stream-id"));
        assertFalse(h264Only.contains("sdes:repaired-rtp-stream-id"));
        assertFalse(h264Only.contains("toffset"));
        assertFalse(h264Only.contains("video-orientation"));
        assertTrue(h264Only.contains("abs-send-time"));
        assertTrue(h264Only.contains("a=rtpmap:103 rtx/90000"));
        String withHevc=Stream.filterOfferSdp(sdp,"H265");
        assertTrue(withHevc.contains("m=video 9 UDP/TLS/RTP/SAVPF 99 102 103\r\n"));
        assertTrue(withHevc.contains("a=rtpmap:99 H265/90000"));
        assertFalse(withHevc.contains("a=rtpmap:104"));
        assertEquals("h265",Stream.codecParam("H265"));
        assertEquals("av1",Stream.codecParam("AV1"));
        assertEquals("",Stream.codecParam("H264"));
        String withAv1=Stream.filterOfferSdp(sdp,true);
        assertTrue(withAv1.contains("m=video 9 UDP/TLS/RTP/SAVPF 104 102 103\r\n"));
        assertFalse(withAv1.contains("a=rtpmap:105"));
    }
    @Test public void parseServersHandlesUppercaseAndTrailingSlash(){
        java.util.List<org.webrtc.PeerConnection.IceServer> out=new java.util.ArrayList<>();
        Stream.parseServers(new JSONArray()
            .put("STUN://example.org:19302/")
            .put(obj("urls","TURN://example.org:3478/","username","user","credential","pass"))
            .put(obj("urls","TURNS://example.org:443/?transport=tcp","username","u","credential","p")),out,5);
        assertEquals(3,out.size());
        assertEquals("stun:example.org:19302",out.get(0).urls.get(0));
        assertEquals("turn:example.org:3478",out.get(1).urls.get(0));
        assertEquals("turns:example.org:443?transport=tcp",out.get(2).urls.get(0));
    }
    @Test public void addFallbackServersKeepsTurnAndAddsGoogleStun(){
        java.util.List<org.webrtc.PeerConnection.IceServer> out=new java.util.ArrayList<>();
        out.add(org.webrtc.PeerConnection.IceServer.builder("turn:relay.boosteroid.com:3478")
            .setUsername("u").setPassword("p").createIceServer());
        out.add(org.webrtc.PeerConnection.IceServer.builder("stun:stun.l.google.com:19302").createIceServer());
        Stream.addFallbackServers(out);
        assertEquals(3,out.size());
        assertEquals("turn:relay.boosteroid.com:3478",out.get(0).urls.get(0));
        assertEquals("stun:stun.l.google.com:19302",out.get(1).urls.get(0));
        assertEquals("stun:stun2.l.google.com:19302",out.get(2).urls.get(0));
    }
    @Test public void stickDirectionPrefersHatAndAppliesDeadzone(){
        assertEquals(0,MainActivity.stickDirection(0f,0f,0f,0f));
        assertEquals(0,MainActivity.stickDirection(0.4f,-0.5f,0f,0f));
        assertEquals(android.view.KeyEvent.KEYCODE_DPAD_LEFT,MainActivity.stickDirection(-0.8f,0.1f,0f,0f));
        assertEquals(android.view.KeyEvent.KEYCODE_DPAD_RIGHT,MainActivity.stickDirection(0.8f,-0.1f,0f,0f));
        assertEquals(android.view.KeyEvent.KEYCODE_DPAD_UP,MainActivity.stickDirection(0.1f,-0.8f,0f,0f));
        assertEquals(android.view.KeyEvent.KEYCODE_DPAD_DOWN,MainActivity.stickDirection(-0.1f,0.8f,0f,0f));
        assertEquals(android.view.KeyEvent.KEYCODE_DPAD_RIGHT,MainActivity.stickDirection(-0.9f,0.9f,1f,0f));
        assertEquals(android.view.KeyEvent.KEYCODE_DPAD_UP,MainActivity.stickDirection(0.9f,0.9f,0f,-1f));
    }
    @Test public void mapPointAccountsForLetterboxing(){
        // 16:9 video (1920x1080) inside 3088x1440 screen -> content width = 2560, left bar = 264px
        float[] center=Input.mapPoint(1544f,720f,3088,1440,1920,1080);
        assertEquals(0.5f,center[0],0.002f);
        assertEquals(0.5f,center[1],0.002f);
        float[] leftEdge=Input.mapPoint(264f,0f,3088,1440,1920,1080);
        assertEquals(0.0f,leftEdge[0],0.002f);
        assertEquals(0.0f,leftEdge[1],0.002f);
        float[] rightEdge=Input.mapPoint(2824f,1440f,3088,1440,1920,1080);
        assertEquals(1.0f,rightEdge[0],0.002f);
        assertEquals(1.0f,rightEdge[1],0.002f);
        float[] barLeft=Input.mapPoint(50f,720f,3088,1440,1920,1080);
        assertEquals(0.0f,barLeft[0],0.002f);
        float[] barRight=Input.mapPoint(3000f,720f,3088,1440,1920,1080);
        assertEquals(1.0f,barRight[0],0.002f);
    }
    @Test public void charToVkMapsAsciiShiftAndTurkish(){
        assertArrayEquals(new int[]{65,0},Input.charToVk('a'));
        assertArrayEquals(new int[]{65,1},Input.charToVk('A'));
        assertArrayEquals(new int[]{53,0},Input.charToVk('5'));
        assertArrayEquals(new int[]{50,1},Input.charToVk('@'));
        assertArrayEquals(new int[]{191,1},Input.charToVk('?'));
        assertArrayEquals(new int[]{83,0},Input.charToVk('ş'));
        assertArrayEquals(new int[]{73,1},Input.charToVk('İ'));
        assertArrayEquals(new int[]{32,0},Input.charToVk(' '));
        assertArrayEquals(new int[]{13,0},Input.charToVk('\n'));
    }
    @Test public void endSessionConfirmsClosedOnEmptyObjectsAndStoppedStates() throws Exception {
        // Case 1: active-sessions 404 + live 200 {}
        Launch.endSession((path,body)->path.endsWith("active-sessions")?response(404,null):response(200,obj()),
            42,"old",()->{},null);
        // Case 2: active-sessions 200 {} + live 200 STOPPED
        Launch.endSession((path,body)->path.endsWith("active-sessions")?response(200,obj()):
            response(200,obj("data",obj("status","STOPPED","sessionId","old"))),42,"old",()->{},null);
        // Case 3: active-sessions has another session + details returns 400
        Launch.endSession((path,body)->path.endsWith("active-sessions")?
            response(200,obj("appId",42,"sid","other")):response(400,null),42,"old",()->{},null);
        // Case 4: terminator fails because gateway already closed, next poll sees 204
        int[] calls={0};
        Launch.endSession((path,body)->{
            calls[0]++;
            return calls[0]==1?response(200,obj("appId",42,"sid","closing")):response(204,null);
        },42,"closing",()->{},(api,game,id)->{throw new Problem("closed");});
        assertEquals(3,calls[0]);
    }
    @Test public void mapPointAccountsForFillCropping(){
        // 16:9 video (1920x1080) inside wider 3088x1440 screen in fill mode -> cw=3088, ch=1737, top=-148.5
        float[] center=Input.mapPoint(1544f,720f,3088,1440,1920,1080,true);
        assertEquals(0.5f,center[0],0.002f);
        assertEquals(0.5f,center[1],0.002f);
        assertEquals(3088f,center[2],0.5f);
        assertEquals(1737f,center[3],0.5f);
        float[] leftEdge=Input.mapPoint(0f,720f,3088,1440,1920,1080,true);
        assertEquals(0.0f,leftEdge[0],0.002f);
        assertEquals(0.5f,leftEdge[1],0.002f);
        float[] rightEdge=Input.mapPoint(3088f,720f,3088,1440,1920,1080,true);
        assertEquals(1.0f,rightEdge[0],0.002f);
        assertEquals(0.5f,rightEdge[1],0.002f);
        assertTrue(Input.insideVideo(0f,0f,3088,1440,center));
        assertTrue(Input.insideVideo(3087f,1439f,3088,1440,center));
    }
    @Test public void clampIndexReturnsFallbackOutOfRange(){
        assertEquals(0,MainActivity.clampIndex(0,4,1));
        assertEquals(3,MainActivity.clampIndex(3,4,1));
        assertEquals(1,MainActivity.clampIndex(-1,4,1));
        assertEquals(2,MainActivity.clampIndex(4,4,2));
        assertEquals(0,MainActivity.clampIndex(0,0,0));
    }
    @Test public void buildDiagnosticReportFormatsFieldsConditionally(){
        String basic=MainActivity.buildDiagnosticReport("0.1.13-android.9",9,"Google Pixel","15",35,
            false,2400,1080,"1920×1080",60,25,"H264","Otomatik","Sığdır","","");
        assertTrue(basic.contains("0.1.13-android.9 (build 9)"));
        assertTrue(basic.contains("Google Pixel"));
        assertTrue(basic.contains("Android 15 (API 35)"));
        assertTrue(basic.contains("Telefon / Tablet (2400x1080)"));
        assertTrue(basic.contains("1920×1080 @ 60 FPS, 25 Mbps"));
        assertTrue(basic.contains("Codec=H264, Çözücü=Otomatik, Ölçekleme=Sığdır"));
        assertFalse(basic.contains("Son hata:"));
        assertFalse(basic.contains("### Açıklama"));

        String full=MainActivity.buildDiagnosticReport("0.1.13-android.9",9,"Sony BRAVIA","12",31,
            true,1920,1080,"1920×1080",60,40,"AV1","Yazılım","Doldur","Timeout hatası","Ses kesiliyor");
        assertTrue(full.contains("Android TV (1920x1080)"));
        assertTrue(full.contains("Son hata: Timeout hatası"));
        assertTrue(full.contains("### Açıklama\nSes kesiliyor"));
    }
    @Test public void buildIssueUrlEncodesParameters(){
        String url=MainActivity.buildIssueUrl("https://github.com/boysplaydraw/crownsoid","Android: Hata bildirimi","Satır 1\nSatır 2 & test");
        assertTrue(url.startsWith("https://github.com/boysplaydraw/crownsoid/issues/new?title="));
        assertTrue(url.contains("title=Android%3A%20Hata%20bildirimi"));
        assertTrue(url.contains("body=Sat%C4%B1r%201%0ASat%C4%B1r%202%20%26%20test"));
        assertFalse(url.contains(" "));
    }
    @Test public void updaterParsesAndComparesVersions(){
        assertArrayEquals(new int[]{0,1,13,10},Updater.parseVersion("v0.1.13-android.10"));
        assertArrayEquals(new int[]{0,1,14,0},Updater.parseVersion("0.1.14"));
        assertNull(Updater.parseVersion("v0.1.14-beta.1"));
        assertTrue(Updater.isNewer("0.1.13-android.10","v0.1.13-android.11"));
        assertTrue(Updater.isNewer("0.1.13-android.10","v0.1.14"));
        assertFalse(Updater.isNewer("0.1.13-android.10","v0.1.13-android.10"));
        assertFalse(Updater.isNewer("0.1.13-android.10","v0.1.13"));
    }
    @Test public void updaterValidatesUrlsAndSelectsApkRelease(){
        assertTrue(Updater.isAllowedDownloadUrl("https://github.com/boysplaydraw/crownsoid/releases/download/v0.1.14/Android.apk"));
        assertTrue(Updater.isAllowedDownloadUrl("https://objects.githubusercontent.com/abc/Android.apk"));
        assertFalse(Updater.isAllowedDownloadUrl("http://github.com/boysplaydraw/crownsoid/releases/download/v0.1.14/Android.apk"));
        assertFalse(Updater.isAllowedDownloadUrl("https://evil.example/Android.apk"));
        assertFalse(Updater.isAllowedDownloadUrl("https://github.com@evil.example/Android.apk"));

        JSONArray releases=new JSONArray()
            .put(obj("tag_name","v0.1.15","draft",true,"prerelease",false,
                "html_url","https://github.com/boysplaydraw/crownsoid/releases/tag/v0.1.15",
                "assets",new JSONArray().put(obj("name","Android.apk","size",100L,
                    "browser_download_url","https://github.com/boysplaydraw/crownsoid/releases/download/v0.1.15/Android.apk"))))
            .put(obj("tag_name","v0.1.14","draft",false,"prerelease",false,
                "html_url","https://github.com/boysplaydraw/crownsoid/releases/tag/v0.1.14",
                "assets",new JSONArray().put(obj("name","Crownsoid-Setup.exe","size",100L,
                    "browser_download_url","https://github.com/boysplaydraw/crownsoid/releases/download/v0.1.14/Crownsoid-Setup.exe"))))
            .put(obj("tag_name","v0.1.13-android.11","name","Android 11","draft",false,"prerelease",false,
                "html_url","https://github.com/boysplaydraw/crownsoid/releases/tag/v0.1.13-android.11",
                "assets",new JSONArray().put(obj("name","Android.apk","size",52570115L,
                    "digest","sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
                    "browser_download_url","https://github.com/boysplaydraw/crownsoid/releases/download/v0.1.13-android.11/Android.apk"))));
        Updater.ReleaseInfo picked=Updater.selectRelease(releases,"0.1.13-android.10");
        assertNotNull(picked);
        assertEquals("v0.1.13-android.11",picked.tag);
        assertEquals("Android.apk",picked.assetName);
        assertEquals("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",picked.sha256);
        assertNull(Updater.selectRelease(releases,"0.1.13-android.11"));
        assertEquals("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
            Updater.sha256Hex("abc".getBytes(java.nio.charset.StandardCharsets.UTF_8)));
    }
    @Test public void libraryPreviewsFirstPageBeforeLoadingTheRest() throws Exception {
        JSONArray first=new JSONArray();
        for(int i=1;i<=50;i++)first.put(obj("id",i,"name","Game "+i));
        JSONArray last=new JSONArray().put(obj("id",50,"name","Updated")).put(obj("id",51,"name","Last"));
        java.util.List<java.util.List<org.json.JSONObject>> previews=new java.util.ArrayList<>();
        java.util.List<org.json.JSONObject> all=readLibrary(page->{
            if(page==1)return first;
            assertEquals(2,page);
            assertEquals(1,previews.size());
            return last;
        },previews::add);
        assertEquals(50,previews.get(0).size());
        assertEquals("Game 50",title(previews.get(0).get(49)));
        assertEquals(51,all.size());
        assertEquals("Updated",title(all.get(49)));
        assertEquals(2,readLibrary(page->last,previews::add).size());
        assertEquals(1,previews.size());
    }
    @Test public void sortFilterGamesWorks(){
        java.util.List<org.json.JSONObject> src=java.util.Arrays.asList(
            obj("name","Zelda","store","Epic"),
            obj("name","Apex","platform",obj("name","Steam")),
            obj("name","Işık","stores",new JSONArray().put(obj("name","steam")).put(obj("name","Rockstar"))),
            obj("name","GTA IV (Rockstar)","genres",new JSONArray().put("Action")),
            obj("name","FC 25","launcher",obj("slug","ea-app")),
            obj("name","Fortnite","storeIcon","https://cdn.example.com/epic-games.svg"));
        java.util.List<String> stores=MainActivity.collectStores(src);
        assertEquals(java.util.Arrays.asList("EA App","Epic Games","Rockstar Games Launcher","Steam"),stores);
        assertFalse(stores.contains("GOG"));
        assertEquals("Zelda",MainActivity.filterAndSortGames(src,"","",0).get(0).optString("name"));
        assertEquals("Apex",MainActivity.filterAndSortGames(src,"","",1).get(0).optString("name"));
        assertEquals("Zelda",MainActivity.filterAndSortGames(src,"","",2).get(0).optString("name"));
        assertEquals(2,MainActivity.filterAndSortGames(src,"","Steam",1).size());
        assertEquals(1,MainActivity.filterAndSortGames(src,"isik","steam",0).size());
        assertEquals(0,MainActivity.filterAndSortGames(src,"isik","Epic Games",0).size());
        // Multi-select: Steam + Rockstar Games Launcher -> Apex, Işık, GTA IV (Rockstar)
        java.util.List<String> multi=java.util.Arrays.asList("Steam","Rockstar Games Launcher");
        assertEquals(3,MainActivity.filterAndSortGames(src,"",multi,0).size());
        assertEquals("2 mağaza",MainActivity.storeFilterLabel(multi));
        assertEquals("Steam",MainActivity.storeFilterLabel(java.util.Collections.singletonList("Steam")));
        assertEquals("Tümü",MainActivity.storeFilterLabel(java.util.Collections.emptyList()));
    }
    @Test public void codecDiagnosticsAndSessionLogSanitization(){
        assertTrue(CodecDiagnostics.isHardwareName("c2.qti.avc.decoder"));
        assertTrue(CodecDiagnostics.isHardwareName("OMX.qcom.video.decoder.hevc"));
        assertFalse(CodecDiagnostics.isHardwareName("c2.android.av1-dav1d.decoder"));
        assertFalse(CodecDiagnostics.isHardwareName("OMX.google.h264.decoder"));
        assertEquals("Hazır (Donanım)",CodecDiagnostics.classifyDecoder("c2.qti.avc.decoder",true,true));
        assertEquals("Yazılım",CodecDiagnostics.classifyDecoder("c2.android.av1.decoder",false,true));
        assertEquals("Desteklenmiyor",CodecDiagnostics.classifyDecoder("",false,false));

        String raw="GET /ws?sessionId=abc123&token=secret99 Authorization: Bearer eyJhbGciOiJIUzI1NiJ9.x.y sig=deadbeef";
        String clean=SessionLog.sanitize(raw);
        assertFalse(clean.contains("abc123"));
        assertFalse(clean.contains("secret99"));
        assertFalse(clean.contains("eyJhbGci"));
        assertFalse(clean.contains("deadbeef"));
        assertTrue(clean.contains("[GİZLİ]"));
    }
    @Test public void streamControlUrlAndStatusSupportLangAndHdr(){
        Launch t=new Launch(null,42);
        t.host="edge.boosteroid.com";
        t.query="sessionId=s1";
        String trUrl=Stream.controlUrl(t,1920,1080,60,"H265","tr");
        assertTrue(trUrl.contains("&lang=tr&"));
        assertTrue(trUrl.contains("&codec=h265"));
        assertTrue(Stream.controlUrl(t,1920,1080,60,"H264","bad!").contains("&lang=en&"));

        java.util.List<String> sent=new java.util.ArrayList<>();
        okhttp3.WebSocket ws=(okhttp3.WebSocket)java.lang.reflect.Proxy.newProxyInstance(
            getClass().getClassLoader(),new Class<?>[]{okhttp3.WebSocket.class},(u,m,a)->{
                if("send".equals(m.getName()))sent.add((String)a[0]);
                return true;
            });
        Stream.sendStatus(ws,120,40,"H265",true,1055);
        assertEquals(3,sent.size());
        assertTrue(sent.get(0).contains("\"code\":1055"));
        assertTrue(sent.get(1).contains("\"hdr\":true"));
        assertTrue(sent.get(1).contains("\"codec\":\"h265\""));

        java.util.List<org.json.JSONObject> games=java.util.Arrays.asList(
            obj("id",10L,"name","Alpha"),
            obj("id",20L,"name","Beta"));
        java.util.Set<String> favs=new java.util.HashSet<>(java.util.Collections.singletonList("20"));
        java.util.List<org.json.JSONObject> onlyFav=MainActivity.filterFavorites(games,favs);
        assertEquals(1,onlyFav.size());
        assertEquals("Beta",onlyFav.get(0).optString("name"));
    }
    @Test public void speedTestValidatesAndParsesGateways(){
        assertTrue(SpeedTest.isBoosteroidHost("cloud.boosteroid.com"));
        assertTrue(SpeedTest.isBoosteroidHost("eu-west-1.boosteroid.com"));
        assertFalse(SpeedTest.isBoosteroidHost("boosteroid.com"));
        assertFalse(SpeedTest.isBoosteroidHost("boosteroid.com.evil.com"));
        assertFalse(SpeedTest.isBoosteroidHost("127.0.0.1"));
        org.json.JSONObject raw=obj("data",obj("gateways",new JSONArray()
            .put(obj("name","Frankfurt","url","wss://fra-1.boosteroid.com:443/ws"))
            .put(obj("city","Paris","host","par-2.boosteroid.com"))
            .put(obj("name","Evil","host","boosteroid.com.evil.org"))));
        java.util.List<SpeedTest.Gateway> list=SpeedTest.parseGateways(raw);
        assertEquals(2,list.size());
        assertEquals("Frankfurt",list.get(0).label);
        assertEquals("fra-1.boosteroid.com",list.get(0).host);
        assertEquals("Paris",list.get(1).label);
        assertEquals("Mükemmel",SpeedTest.qualityForMs(20)[0]);
        assertEquals("İyi",SpeedTest.qualityForMs(45)[0]);
        assertEquals("Orta",SpeedTest.qualityForMs(85)[0]);
        assertEquals("Yüksek gecikme",SpeedTest.qualityForMs(150)[0]);
    }
    @Test public void streamParsesRumbleCommands(){
        int[] f=Stream.parseRumble(obj("type","controller","action","vibrate","strongMagnitude",0.5,"weakMagnitude",1.0));
        assertNotNull(f);
        assertEquals(128,f[0]);
        assertEquals(255,f[1]);
        int[] n=Stream.parseRumble(obj("type","controller","action","rumble","data",obj("largeMotor",180,"smallMotor",64)));
        assertNotNull(n);
        assertEquals(180,n[0]);
        assertEquals(64,n[1]);
        assertNull(Stream.parseRumble(obj("type","controller","action","connected")));
    }
    @Test public void updaterFormatsAndExtractsChangelog(){
        String md="## Yenilikler\n- **Canlı** changelog [sayfa](https://github.com/boysplaydraw/crownsoid)\n* `F3` HUD geçişi\n---\n```\nkod\n```\n<!-- not -->\n";
        assertEquals("Yenilikler\n• Canlı changelog sayfa\n• F3 HUD geçişi",Updater.formatReleaseNotes(md,6));

        JSONArray releases=new JSONArray()
            .put(obj("tag_name","v0.1.16","draft",false,"prerelease",false,
                "html_url","https://github.com/boysplaydraw/crownsoid/releases/tag/v0.1.16",
                "body","- Performans paneli",
                "assets",new JSONArray().put(obj("name","Android.apk","size",1234L,"browser_download_url","https://github.com/boysplaydraw/crownsoid/releases/download/v0.1.16/Android.apk"))))
            .put(obj("tag_name","v0.1.19","draft",true,"prerelease",false,
                "html_url","https://github.com/boysplaydraw/crownsoid/releases/tag/v0.1.19",
                "body","- Taslak"))
            .put(obj("tag_name","v0.1.18","draft",false,"prerelease",false,
                "html_url","https://github.com/boysplaydraw/crownsoid/releases/tag/v0.1.18",
                "body","- **Yeni** değişiklik günlüğü",
                "assets",new JSONArray().put(obj("name","Android.apk","size",2000L,"browser_download_url","https://github.com/boysplaydraw/crownsoid/releases/download/v0.1.18/Android.apk"))));
        Updater.ReleaseInfo sel=Updater.selectRelease(releases,"0.1.17-android.14");
        assertNotNull(sel);
        assertEquals("v0.1.18",sel.tag);
        assertEquals("• Yeni değişiklik günlüğü",sel.notes);

        java.util.List<Updater.ReleaseNotes> log=Updater.extractChangelog(releases,2);
        assertEquals(2,log.size());
        assertEquals("v0.1.18",log.get(0).tag);
        assertEquals("v0.1.16",log.get(1).tag);
    }
    @Test public void parsesProfileAndSubscriptionFromJwtAndJson(){
        // Active Ultra subscription with ISO date + user info
        Cloud.Profile active=new Cloud.Profile();
        active.mergeJson(obj("data",obj(
            "displayName","Ada Lovelace",
            "email","ada@example.com",
            "countryCode","TR",
            "subscription",obj("planName","Ultra","isActive",true,"status","ACTIVE","expiresAt","2027-01-15T12:00:00Z")
        )));
        assertEquals("Ada Lovelace",active.displayName);
        assertEquals("ada@example.com",active.email);
        assertEquals("TR",active.country);
        assertEquals(Boolean.TRUE,active.subscriptionActive);
        assertEquals("Aktif",active.subscriptionStatus);
        assertEquals("Ultra",active.subscriptionPlan);
        assertEquals("15.01.2027",active.subscriptionUntil);

        // Expired status overrides generic "Abonelik Yok" label
        Cloud.Profile expired=new Cloud.Profile();
        expired.mergeJson(obj("isActive",false,"status","EXPIRED"));
        assertEquals(Boolean.FALSE,expired.subscriptionActive);
        assertEquals("Süresi Doldu",expired.subscriptionStatus);

        // Nested subscriptions array prefers active entry over expired entry
        Cloud.Profile picked=new Cloud.Profile();
        picked.mergeJson(obj("subscriptions",new JSONArray()
            .put(obj("planName","Old","isActive",false,"status","EXPIRED"))
            .put(obj("plan",obj("name","Standard"),"status","ACTIVE","expiresAt","2026-12-31T00:00:00Z"))));
        assertEquals(Boolean.TRUE,picked.subscriptionActive);
        assertEquals("Standard",picked.subscriptionPlan);
        assertEquals("31.12.2026",picked.subscriptionUntil);

        // JWT payload base64url fallback
        String payload="{\"name\":\"JWT User\",\"email\":\"jwt@example.com\",\"country\":\"DE\"}";
        String b64=java.util.Base64.getUrlEncoder().withoutPadding()
            .encodeToString(payload.getBytes(java.nio.charset.StandardCharsets.UTF_8));
        Cloud.Profile jwt=Cloud.Profile.fromJwt("Bearer aaa."+b64+".ccc");
        assertEquals("JWT User",jwt.displayName);
        assertEquals("jwt@example.com",jwt.email);
        assertEquals("DE",jwt.country);

        // Real Boosteroid /api/v1/payments/subscriptions/active payload
        Cloud.Profile real=new Cloud.Profile();
        real.mergeJson(new JSONArray().put(obj(
            "isActive",true,
            "statusCode","STATUS_ACTIVE",
            "nextPaymentDatetime","2027-01-25 14:30:00",
            "billingPlan",obj("title","Ultra"),
            "billingTariff",obj("title","Ultra Monthly")
        )));
        assertEquals(Boolean.TRUE,real.subscriptionActive);
        assertEquals("Aktif",real.subscriptionStatus);
        assertEquals("Ultra",real.subscriptionPlan);
        assertEquals("25.01.2027",real.subscriptionUntil);
    }
}
