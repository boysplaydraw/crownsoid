package dev.crownsoid;

import android.content.Context;
import android.media.AudioAttributes;
import android.media.AudioManager;
import android.net.Uri;
import android.os.SystemClock;
import java.nio.ByteBuffer;
import java.nio.charset.StandardCharsets;
import java.util.*;
import java.util.concurrent.*;
import java.util.function.Consumer;
import java.util.regex.*;
import okhttp3.*;
import org.json.*;
import org.webrtc.*;
import org.webrtc.audio.JavaAudioDeviceModule;
import static dev.crownsoid.Cloud.*;

final class Stream extends WebSocketListener implements PeerConnection.Observer {
    private final Launch ticket;
    private final int w,h,fps,mbps;
    private final double audioGain;
    private final String codec;
    private final boolean softwareDecoder;
    private boolean hdr,forceRelay;
    private String lang="en";
    private int keyboardCode=1033;
    private long startedAtMs;
    private double fpsSum,mbpsSum;
    private int sampleCount;
    private String lastCodec="",lastDecoder="",lastLost="0";
    static final class SessionSummary {
        final long durationSec;
        final double avgFps,avgMbps;
        final String lost,codec,decoder,gateway;
        SessionSummary(long durationSec,double avgFps,double avgMbps,String lost,String codec,String decoder,String gateway){
            this.durationSec=durationSec;this.avgFps=avgFps;this.avgMbps=avgMbps;
            this.lost=lost;this.codec=codec;this.decoder=decoder;this.gateway=gateway;
        }
    }
    void configureStream(boolean hdr,String lang,int keyboardCode,boolean forceRelay){
        this.hdr=hdr;
        this.lang=(lang==null || lang.isEmpty())?"en":lang;
        this.keyboardCode=keyboardCode>0?keyboardCode:1033;
        this.forceRelay=forceRelay;
    }
    SessionSummary buildSummary(){
        long dur=startedAtMs>0?Math.max(1,(SystemClock.elapsedRealtime()-startedAtMs)/1000L):0;
        double avgF=sampleCount>0?fpsSum/sampleCount:0;
        double avgM=sampleCount>0?mbpsSum/sampleCount:0;
        return new SessionSummary(dur,avgF,avgM,lastLost,
            lastCodec.isEmpty()?codec:lastCodec,lastDecoder,ticket.host);
    }
    private final String peer=UUID.randomUUID().toString();
    private final SurfaceViewRenderer view;
    private final EglBase egl;
    private final Consumer<String> failure,hud;
    private final Consumer<String> progress;
    private final ScheduledThreadPoolExecutor rtc=new ScheduledThreadPoolExecutor(1);
    private final Set<String> seen=new HashSet<>();
    private static final OkHttpClient WS_HTTP=HTTP.newBuilder().pingInterval(0,TimeUnit.MILLISECONDS)
        .callTimeout(0,TimeUnit.MILLISECONDS).build();
    private static final OkHttpClient ICE_HTTP=HTTP.newBuilder().protocols(Collections.singletonList(Protocol.HTTP_1_1))
        .callTimeout(6,TimeUnit.SECONDS).build();
    private final ScheduledThreadPoolExecutor signaling=new ScheduledThreadPoolExecutor(3);
    private final CountDownLatch gathered=new CountDownLatch(1);
    private final Queue<IceCandidate> local=new ConcurrentLinkedQueue<>();
    private final java.util.concurrent.atomic.AtomicInteger sent=new java.util.concurrent.atomic.AtomicInteger();
    private volatile int accepted,serverCount;
    private volatile boolean exchanging;
    private boolean relayAvailable,relayOnly;
    private volatile String iceState="NEW",serverIssue="",readIssue="",writeIssue="",candidateIssue="";
    private int readFailures;
    private final java.util.concurrent.atomic.AtomicInteger mapped=new java.util.concurrent.atomic.AtomicInteger();
    private final java.util.concurrent.atomic.AtomicInteger relayed=new java.util.concurrent.atomic.AtomicInteger();
    private final Context appContext;
    private JavaAudioDeviceModule audioModule;
    private PeerConnectionFactory factory;
    private PeerConnection pc;
    private DataChannel channel;
    private volatile WebSocket socket;
    private volatile boolean closed,connected,started;
    private VideoTrack attachedVideo;
    private final VideoSink videoSink;
    volatile boolean rendered;
    private int command;
    volatile int pad=-1;
    volatile Runnable padReady;
    volatile boolean visible=true;
    private double lastTime,lastBytes,lastFrames,lastDecode,lastPacketsReceived,lastPacketsLost,lastFramesReceived;
    private volatile long deadline;

    Stream(Context context,Launch ticket,int w,int h,int fps,int mbps,double audioGain,String codec,boolean softwareDecoder,SurfaceViewRenderer view,EglBase egl,
           Consumer<String> failure,Consumer<String> hud,Consumer<String> progress){
        this.appContext=context.getApplicationContext();
        this.ticket=ticket;this.w=w;this.h=h;this.fps=fps;this.mbps=mbps;
        this.audioGain=Math.max(0.5,Math.min(4.0,audioGain));
        this.softwareDecoder=softwareDecoder;
        this.view=view;this.egl=egl;this.failure=failure;this.hud=hud;this.progress=progress;
        String requested=ticket.reconnects%2==1?"H264":codec;
        if("H265".equals(requested) && !hasHevcDecoder())requested="H264";
        this.codec=requested;
        this.videoSink=frame->{if(!closed)view.onFrame(frame);};
    }
    private boolean hasHevcDecoder(){
        try{
            for(VideoCodecInfo info:decoderFactory().getSupportedCodecs())
                if("H265".equalsIgnoreCase(info.name))return true;
        }catch(RuntimeException | LinkageError unavailable){return false;}
        return false;
    }
    static String codecParam(String codec){
        return "H265".equals(codec)?"h265":"AV1".equals(codec)?"av1":"";
    }
    static String controlUrl(Launch ticket,int w,int h,int fps,String codec){
        return controlUrl(ticket,w,h,fps,codec,"en");
    }
    static String controlUrl(Launch ticket,int w,int h,int fps,String codec,String lang){
        String safeLang=(lang!=null && lang.matches("^[a-z]{2}$"))?lang:"en";
        return "wss://"+ticket.host+"/?"+ticket.query+"&x="+w+"&y="+h+"&lang="+safeLang+"&refreshRate="+fps+
            "&rtcEngine=webrtc&clientType=web&devType=desktop&os=a&rtcAudio=pcm"+
            (codecParam(codec).isEmpty()?"":"&codec="+codecParam(codec));
    }
    void open(){
        SessionLog.add("Stream","Bağlantı açılıyor: "+w+"×"+h+" @"+fps+" "+codec+" hdr="+hdr+" lang="+lang+" relay="+forceRelay);
        socket=WS_HTTP.newWebSocket(base(controlUrl(ticket,w,h,fps,codec,lang)).build(),this);
        rtc.scheduleWithFixedDelay(()->{
            if(!closed && connected && !rendered){
                send(obj("type","settings","action","ready"));
                send(obj("type","stream","action","page","is_visible",true));
            }
        },4,4,TimeUnit.SECONDS);
    }
    String waitingFor(){
        if(!started)return "Sunucudan yayın ayarları bekleniyor…";
        if(!connected)return "WebRTC bağlantısı bekleniyor…";
        return "Bağlantı kuruldu. İlk görüntü bekleniyor…";
    }
    private void fail(String reason){if(!closed){SessionLog.add("Stream","Hata: "+reason);failure.accept(reason);}}
    private void post(Runnable work){
        if(closed)return;
        try{rtc.execute(()->{if(!closed)work.run();});}catch(RejectedExecutionException ignored){}
    }
    public void onFailure(WebSocket s,Throwable t,Response r){
        String detail=r!=null?" (HTTP "+r.code()+")":t!=null?" ("+t.getClass().getSimpleName()+")":"";
        fail("Yayın sunucusu bağlantısı kesildi."+detail);
    }
    public void onClosing(WebSocket s,int code,String reason){s.close(1000,null);fail("Oturum kapandı.");}
    private void send(JSONObject o){if(!closed && socket!=null)socket.send(o.toString());}
    static void sendStatus(WebSocket socket,int fps,int mbps,String codec){
        sendStatus(socket,fps,mbps,codec,false,1033);
    }
    static void sendStatus(WebSocket socket,int fps,int mbps,String codec,boolean hdr,int keyboardCode){
        int kb=keyboardCode>0?keyboardCode:1033;
        socket.send(obj("type","keyboard","action","language","code",kb).toString());
        JSONObject p=obj("type","web","ver","crownsoid","gpu","unknown","proto",1,"framerate_max",fps,
            "bitrate_max",mbps*1000000,"hdr",hdr,"cursor_zip",false,"filler",false,"beta",0,
            "rtcEngine","webrtc","rtcAudio","pcm","network_type","unknown");
        if(!codecParam(codec).isEmpty())try{p.put("codec",codecParam(codec));}catch(JSONException e){throw new IllegalArgumentException(e);}
        socket.send(obj("type","stream","action","status","value","ok","params",p).toString());
        socket.send(obj("type","stream","action","refreshRate","value",fps).toString());
    }
    interface RumbleListener { void onRumble(int large, int small); }
    volatile RumbleListener rumbleListener;
    static int[] parseRumble(JSONObject m){
        if(m==null || !"controller".equals(m.optString("type")))return null;
        String act=m.optString("action").toLowerCase(Locale.ROOT);
        if(!("vibrate".equals(act) || "vibration".equals(act) || "rumble".equals(act) || "forcefeedback".equals(act)))return null;
        JSONObject src=m.optJSONObject("data")!=null?m.optJSONObject("data"):m;
        int lg=scaleMotor(src,"largeMotor","strongMagnitude","leftMotor","strong","large");
        int sm=scaleMotor(src,"smallMotor","weakMagnitude","rightMotor","weak","small");
        return new int[]{lg,sm};
    }
    private static int scaleMotor(JSONObject src,String... keys){
        for(String k:keys){
            if(!src.has(k) || src.isNull(k))continue;
            Object v=src.opt(k);
            if(v instanceof Double || v instanceof Float){
                double d=((Number)v).doubleValue();
                if(!Double.isFinite(d))continue;
                if(d>=0.0 && d<=1.0)return (int)Math.round(d*255.0);
                return (int)Math.max(0,Math.min(255,Math.round(d)));
            }
            if(v instanceof Number){
                return (int)Math.max(0,Math.min(255,((Number)v).longValue()));
            }
        }
        return 0;
    }
    public void onMessage(WebSocket s,String text){
        if(closed)return;
        try{
            JSONObject m=new JSONObject(text);
            String key=m.optString("type")+"/"+m.optString("action");
            switch(key){
            case "stream/getstatus":
                sendStatus(s,fps,mbps,codec,hdr,keyboardCode);break;
            case "settings/webrtc":
                if(!started){started=true;progress.accept("Görüntü ve ses kanalları kuruluyor…");post(this::connect);}break;
            case "controller/connected":
                pad=m.optInt("id",-1);
                Runnable ready=padReady;
                if(ready!=null)ready.run();
                break;
            default:
                if(key.startsWith("cursor/"))visible=m.optBoolean("isVisible",visible);
                else if(key.startsWith("controller/")){
                    int[] r=parseRumble(m);
                    RumbleListener rl=rumbleListener;
                    if(r!=null && rl!=null)rl.onRumble(r[0],r[1]);
                }
            }
        }catch(JSONException ignored){}
    }
    private Object api(String action,JSONObject payload) throws Exception {
        if(closed)throw new InterruptedException();
        String url="https://"+ticket.host.split(":")[0]+"/webrtc/api/"+action+"?"+
            ((action.equals("getParams")||action.equals("getIceServers"))?"":"peerid="+peer+"&")+
            "sessionId="+Uri.encode(ticket.sid);
        OkHttpClient client=action.equals("call")?HTTP:ICE_HTTP;
        Request.Builder request=base(url).header("Cache-Control","no-cache");
        return data(Cloud.send(client,request,payload==null?null:payload.toString()).ok());
    }
    static void parseServers(Object value,List<PeerConnection.IceServer> out,int depth){
        if(depth<=0 || value==null || out.size()>=32)return;
        if(value instanceof JSONArray){
            JSONArray list=(JSONArray)value;
            for(int i=0;i<Math.min(list.length(),32);i++)parseServers(list.opt(i),out,depth-1);
            return;
        }
        JSONObject entry=object(value);
        for(String k:new String[]{"iceServers","ice_servers","data","servers","iceConfig","rtcConfiguration"})
            if(entry.has(k))parseServers(entry.opt(k),out,depth-1);
        String user=field(entry,"username","user"),password=field(entry,"credential","password");
        JSONArray urls=entry.optJSONArray("urls");
        if(urls==null)urls=new JSONArray().put(value instanceof String?value:field(entry,"urls","url","uri"));
        for(int j=0;j<Math.min(urls.length(),8) && out.size()<32;j++){
            String url=urls.optString(j).trim().replaceFirst("(?i)^(stuns?|turns?)://","$1:");
            int schemeEnd=url.indexOf(':');
            if(schemeEnd>0)url=url.substring(0,schemeEnd).toLowerCase(Locale.ROOT)+url.substring(schemeEnd);
            int query=url.indexOf('?');
            if(query>=0){
                String head=url.substring(0,query).replaceFirst("/+$","");
                url=head+url.substring(query);
            }else url=url.replaceFirst("/+$","");
            if(!url.matches("^(stun|stuns|turn|turns):[^\\s/]+$"))continue;
            if(url.startsWith("turn") && (user.isEmpty() || password.isEmpty()))continue;
            out.add(PeerConnection.IceServer.builder(url).setUsername(user).setPassword(password).createIceServer());
        }
    }
    private static boolean hasTurnServer(List<PeerConnection.IceServer> servers){
        for(PeerConnection.IceServer server:servers)
            for(String url:server.urls){
                String lower=url.toLowerCase(Locale.ROOT);
                if(lower.startsWith("turn:") || lower.startsWith("turns:"))return true;
            }
        return false;
    }
    private static boolean containsServerUrl(List<PeerConnection.IceServer> servers,String target){
        for(PeerConnection.IceServer server:servers)
            for(String url:server.urls)if(url.equalsIgnoreCase(target))return true;
        return false;
    }
    private static void mergeServers(List<PeerConnection.IceServer> target,List<PeerConnection.IceServer> extra){
        for(PeerConnection.IceServer server:extra){
            boolean anyNew=false;
            for(String url:server.urls)if(!containsServerUrl(target,url)){anyNew=true;break;}
            if(anyNew)target.add(server);
        }
    }
    private List<PeerConnection.IceServer> servers(Object params) throws InterruptedException {
        List<PeerConnection.IceServer> out=new ArrayList<>();
        parseServers(params,out,5);
        for(int i=0;i<2 && !hasTurnServer(out) && !closed;i++){
            if(i>0)Thread.sleep(450);
            try{
                List<PeerConnection.IceServer> fetched=new ArrayList<>();
                parseServers(api("getIceServers",null),fetched,5);
                mergeServers(out,fetched);
                serverIssue="";
            }catch(InterruptedException cancel){throw cancel;}
            catch(Exception e){serverIssue=error(e);}
        }
        relayAvailable=hasTurnServer(out);
        serverCount=out.size();
        addFallbackServers(out);
        return out;
    }
    static void addFallbackServers(List<PeerConnection.IceServer> servers){
        for(String stun:new String[]{"stun:stun.l.google.com:19302","stun:stun2.l.google.com:19302"}){
            if(!containsServerUrl(servers,stun))
                servers.add(PeerConnection.IceServer.builder(stun).createIceServer());
        }
    }
    private static final class Sdp implements SdpObserver {
        private final CompletableFuture<SessionDescription> result=new CompletableFuture<>();
        public void onCreateSuccess(SessionDescription s){result.complete(s);}
        public void onSetSuccess(){result.complete(null);}
        public void onCreateFailure(String s){result.completeExceptionally(new Problem("WebRTC teklifi oluşturulamadı."));}
        public void onSetFailure(String s){result.completeExceptionally(new Problem("WebRTC tanımı uygulanamadı."));}
        SessionDescription waitFor() throws Exception {return result.get(8,TimeUnit.SECONDS);}
    }
    static String prefer(String sdp,String codec){
        Set<String> ids=new HashSet<>();
        Matcher m=Pattern.compile("(?im)^a=rtpmap:(\\d+) "+Pattern.quote(codec)+"/").matcher(sdp);
        while(m.find())ids.add(m.group(1));
        Matcher line=Pattern.compile("(?m)^m=video [^\\r\\n]+").matcher(sdp);
        if(ids.isEmpty() || !line.find())return sdp;
        String[] parts=line.group().split(" ");
        List<String> types=Arrays.asList(parts).subList(3,parts.length);
        types.sort(Comparator.comparingInt(pt->ids.contains(pt)?0:1));
        return sdp.substring(0,line.start())+String.join(" ",parts)+sdp.substring(line.end());
    }
    private VideoDecoderFactory decoderFactory(){
        if(!softwareDecoder)return new DefaultVideoDecoderFactory(egl.getEglBaseContext());
        VideoDecoderFactory sw=new SoftwareVideoDecoderFactory();
        VideoDecoderFactory platform=new PlatformSoftwareVideoDecoderFactory(egl.getEglBaseContext());
        return new VideoDecoderFactory(){
            public VideoDecoder createDecoder(VideoCodecInfo info){
                VideoDecoder decoder=sw.createDecoder(info);
                return decoder!=null?decoder:platform.createDecoder(info);
            }
            public VideoCodecInfo[] getSupportedCodecs(){
                Set<VideoCodecInfo> merged=new LinkedHashSet<>();
                Collections.addAll(merged,sw.getSupportedCodecs());
                Collections.addAll(merged,platform.getSupportedCodecs());
                return merged.toArray(new VideoCodecInfo[0]);
            }
        };
    }
    private synchronized void attachMedia(MediaStreamTrack track){
        if(closed || track==null)return;
        if(track instanceof AudioTrack){
            track.setEnabled(true);
            if(Math.abs(audioGain-1.0)>0.001)((AudioTrack)track).setVolume(audioGain);
            return;
        }
        if(!(track instanceof VideoTrack))return;
        track.setEnabled(true);
        VideoTrack video=(VideoTrack)track;
        if(video!=attachedVideo){
            if(attachedVideo!=null)attachedVideo.removeSink(videoSink);
            attachedVideo=video;
            attachedVideo.addSink(videoSink);
        }
    }
    static String filterOfferSdp(String sdp,boolean allowAv1){
        return filterOfferSdp(sdp,allowAv1?"AV1":"H264");
    }
    static String filterOfferSdp(String sdp,String preferred){
        if(sdp==null || sdp.isEmpty())return sdp;
        String eol=sdp.contains("\r\n")?"\r\n":"\n";
        List<String[]> allowed=new ArrayList<>();
        if("AV1".equals(preferred))allowed.add(new String[]{"video","av1"});
        if("H265".equals(preferred))allowed.add(new String[]{"video","h265"});
        allowed.add(new String[]{"video","h264"});
        allowed.add(new String[]{"video","rtx"});
        allowed.add(new String[]{"video","flexfec-03"});
        allowed.add(new String[]{"audio","red"});
        allowed.add(new String[]{"audio","opus"});
        String[] lines=sdp.split(Pattern.quote(eol),-1);
        List<List<String>> sections=new ArrayList<>();
        List<String> current=new ArrayList<>();
        for(String line:lines){
            if(line.startsWith("m=")){
                if(!current.isEmpty())sections.add(current);
                current=new ArrayList<>();
            }
            current.add(line);
        }
        if(!current.isEmpty())sections.add(current);
        Pattern aptPattern=Pattern.compile("apt=(\\d+)",Pattern.CASE_INSENSITIVE);
        Pattern profileIdPattern=Pattern.compile("profile-level-id=([0-9a-f]{6})",Pattern.CASE_INSENSITIVE);
        Pattern pktModePattern=Pattern.compile("packetization-mode=(\\d+)",Pattern.CASE_INSENSITIVE);
        Pattern av1ProfilePattern=Pattern.compile("profile=(\\d+)",Pattern.CASE_INSENSITIVE);
        List<String> rebuiltSections=new ArrayList<>();
        for(List<String> section:sections){
            String first=section.get(0);
            if(!first.startsWith("m=")){rebuiltSections.add(String.join(eol,section));continue;}
            String[] mParts=first.split(" ");
            String mediaType=mParts[0].substring(2);
            if(!"audio".equals(mediaType) && !"video".equals(mediaType)){
                rebuiltSections.add(String.join(eol,section));continue;
            }
            Map<String,String> codecMap=new LinkedHashMap<>();
            Map<String,String> fmtpMap=new LinkedHashMap<>();
            Map<String,String> rtxMap=new LinkedHashMap<>();
            Map<String,String[]> redMap=new LinkedHashMap<>();
            for(String line:section){
                if(line.startsWith("a=rtpmap:")){
                    String[] parts=line.substring(9).trim().split(" ",2);
                    if(parts.length==2){
                        String codecName=parts[1].split("/",2)[0].toLowerCase(Locale.ROOT);
                        codecMap.put(parts[0],codecName);
                    }
                }else if(line.startsWith("a=fmtp:")){
                    String body=line.substring(7).trim();
                    int sp=body.indexOf(' ');
                    if(sp>0){
                        String pt=body.substring(0,sp).trim();
                        String params=body.substring(sp+1);
                        fmtpMap.put(pt,params);
                        Matcher apt=aptPattern.matcher(params);
                        if(apt.find())rtxMap.put(pt,apt.group(1));
                        else if(params.trim().matches("^\\d+(?:/\\d+)+$"))redMap.put(pt,params.trim().split("/"));
                    }
                }
            }
            Set<String> allowedPayloads=new LinkedHashSet<>();
            for(Map.Entry<String,String> e:codecMap.entrySet()){
                String pt=e.getKey(),name=e.getValue();
                if("rtx".equals(name))continue;
                for(String[] a:allowed)if(a[0].equals(mediaType) && a[1].equals(name)){allowedPayloads.add(pt);break;}
            }
            Set<String> unfilteredPrimary=new LinkedHashSet<>(allowedPayloads);
            for(Map.Entry<String,String> e:fmtpMap.entrySet()){
                String pt=e.getKey(),params=e.getValue().toLowerCase(Locale.ROOT);
                String name=codecMap.get(pt);
                if("h264".equals(name)){
                    Matcher pid=profileIdPattern.matcher(params);
                    if(pid.find() && Integer.parseInt(pid.group(1).substring(0,2),16)>=0x64){
                        allowedPayloads.remove(pt);continue;
                    }
                    Matcher pm=pktModePattern.matcher(params);
                    if(pm.find() && Integer.parseInt(pm.group(1))==0){
                        allowedPayloads.remove(pt);
                    }
                }else if("av1".equals(name)){
                    Matcher prof=av1ProfilePattern.matcher(params);
                    if(prof.find() && Integer.parseInt(prof.group(1))!=0){
                        allowedPayloads.remove(pt);
                    }
                }
            }
            if(allowedPayloads.isEmpty())allowedPayloads.addAll(unfilteredPrimary);
            for(Map.Entry<String,String> rtx:rtxMap.entrySet())
                if(allowedPayloads.contains(rtx.getValue()))allowedPayloads.add(rtx.getKey());
            for(Map.Entry<String,String[]> red:redMap.entrySet()){
                boolean allOk=true;
                for(String p:red.getValue())if(!allowedPayloads.contains(p)){allOk=false;break;}
                if(allOk)allowedPayloads.add(red.getKey());
            }
            if(allowedPayloads.isEmpty()){rebuiltSections.add(String.join(eol,section));continue;}
            List<String> ordered=new ArrayList<>();
            for(String[] a:allowed)if(a[0].equals(mediaType))
                for(Map.Entry<String,String> e:codecMap.entrySet())
                    if(a[1].equals(e.getValue()) && allowedPayloads.contains(e.getKey()) && !ordered.contains(e.getKey()))
                        ordered.add(e.getKey());
            for(String pt:codecMap.keySet())if(allowedPayloads.contains(pt) && !ordered.contains(pt))ordered.add(pt);
            List<String> filtered=new ArrayList<>();
            StringBuilder header=new StringBuilder();
            for(int i=0;i<Math.min(3,mParts.length);i++){if(i>0)header.append(' ');header.append(mParts[i]);}
            for(String pt:ordered)header.append(' ').append(pt);
            filtered.add(header.toString());
            for(int i=1;i<section.size();i++){
                String line=section.get(i);
                if(line.startsWith("a=rtpmap:") || line.startsWith("a=fmtp:") || line.startsWith("a=rtcp-fb:")){
                    String pt=line.substring(line.indexOf(':')+1).split(" ",2)[0].trim();
                    if(!allowedPayloads.contains(pt))continue;
                }
                if("audio".equals(mediaType) && line.startsWith("a=fmtp:") && !line.contains("stereo=1"))
                    line=line.replace("useinbandfec=1","useinbandfec=1;stereo=1;maxaveragebitrate=128000");
                filtered.add(line);
            }
            rebuiltSections.add(String.join(eol,filtered));
        }
        String out=String.join(eol,rebuiltSections);
        return out.replaceAll("(?m)^a=extmap:\\d+(?:/[a-z]+)? (?:urn:ietf:params:rtp-hdrext:(?:ssrc-audio-level|sdes:mid|sdes:rtp-stream-id|sdes:repaired-rtp-stream-id|toffset)|urn:3gpp:video-orientation)\\r?\\n","");
    }
    private void connect(){
        try{
            Object params=null;
            try{params=api("getParams",null);}catch(java.io.IOException|Problem ignored){}
            PeerConnection.RTCConfiguration cfg=new PeerConnection.RTCConfiguration(servers(params));
            cfg.sdpSemantics=PeerConnection.SdpSemantics.UNIFIED_PLAN;
            cfg.bundlePolicy=PeerConnection.BundlePolicy.BALANCED;
            cfg.continualGatheringPolicy=PeerConnection.ContinualGatheringPolicy.GATHER_CONTINUALLY;
            cfg.enableIceGatheringOnAnyAddressPorts=true;
            relayOnly=relayAvailable && (forceRelay || ticket.reconnects%2==1);
            SessionLog.add("ICE","Röle="+relayOnly+" (sunucu="+serverCount+", turn="+relayAvailable+")");
            if(relayOnly)cfg.iceTransportsType=PeerConnection.IceTransportsType.RELAY;
            String preferred=codec;
            if("H264".equalsIgnoreCase(field(params,"codec")) || "H264".equalsIgnoreCase(field(data(params),"codec")))preferred="H264";
            if(closed)return;
            AudioManager am=(AudioManager)appContext.getSystemService(Context.AUDIO_SERVICE);
            if(am!=null)am.setMode(AudioManager.MODE_NORMAL);
            AudioAttributes audioAttrs=new AudioAttributes.Builder()
                .setUsage(AudioAttributes.USAGE_MEDIA)
                .setContentType(AudioAttributes.CONTENT_TYPE_MUSIC)
                .build();
            audioModule=JavaAudioDeviceModule.builder(appContext)
                .setAudioAttributes(audioAttrs)
                .setUseStereoOutput(true)
                .setUseLowLatency(true)
                .setUseHardwareAcousticEchoCanceler(false)
                .setUseHardwareNoiseSuppressor(false)
                .createAudioDeviceModule();
            factory=PeerConnectionFactory.builder()
                .setAudioDeviceModule(audioModule)
                .setVideoDecoderFactory(decoderFactory())
                .setVideoEncoderFactory(new DefaultVideoEncoderFactory(egl.getEglBaseContext(),false,true))
                .createPeerConnectionFactory();
            pc=factory.createPeerConnection(cfg,this);
            if(pc==null)throw new Problem("WebRTC başlatılamadı.");
            RtpTransceiver.RtpTransceiverInit rx=new RtpTransceiver.RtpTransceiverInit(RtpTransceiver.RtpTransceiverDirection.RECV_ONLY);
            MediaStreamTrack.MediaType videoType=MediaStreamTrack.MediaType.MEDIA_TYPE_VIDEO;
            MediaStreamTrack.MediaType audioType=MediaStreamTrack.MediaType.MEDIA_TYPE_AUDIO;
            RtpTransceiver audio=pc.addTransceiver(audioType,rx);
            RtpTransceiver video=pc.addTransceiver(videoType,rx);
            attachMedia(audio.getReceiver().track());
            attachMedia(video.getReceiver().track());
            channel=pc.createDataChannel("ClientDataChannel",new DataChannel.Init());
            Sdp create=new Sdp(),set=new Sdp(),remote=new Sdp();
            pc.createOffer(create,new MediaConstraints());
            String raw=create.waitFor().description;
            if(!raw.toUpperCase(Locale.ROOT).contains(" "+preferred+"/90000"))preferred="H264";
            String offer=filterOfferSdp(raw,preferred);
            try{
                pc.setLocalDescription(set,new SessionDescription(SessionDescription.Type.OFFER,offer));
                set.waitFor();
            }catch(Exception rejected){
                Sdp fallback=new Sdp();
                String alt=prefer(raw,preferred);
                pc.setLocalDescription(fallback,new SessionDescription(SessionDescription.Type.OFFER,alt));
                fallback.waitFor();
            }
            // Include the first candidates in the offer even on gateways with limited trickle ICE.
            gathered.await(1200,TimeUnit.MILLISECONDS);
            if(closed)return;
            progress.accept("WebRTC teklifi gönderiliyor…");
            JSONObject reply=object(api("call",obj("type","offer","sdp",pc.getLocalDescription().description)));
            if(reply.optJSONObject("answer")!=null)reply=reply.getJSONObject("answer");
            String answer=reply.optString("sdp");
            if(!"answer".equals(reply.optString("type")) || !answer.startsWith("v=0") ||
                !answer.contains("a=fingerprint:") || !answer.contains("m=video "))throw new Problem("WebRTC yanıtı geçersiz.");
            pc.setRemoteDescription(remote,new SessionDescription(SessionDescription.Type.ANSWER,answer));
            remote.waitFor();
            if(closed || connected)return;
            deadline=SystemClock.elapsedRealtime()+45000;
            exchanging=true;
            IceCandidate candidate;
            while((candidate=local.poll())!=null)sendLocal(candidate,0);
            if(!signaling.isShutdown())signaling.execute(this::pollRemote);
            rtc.scheduleWithFixedDelay(this::monitor,0,1,TimeUnit.SECONDS);
        }catch(Exception e){if(!connected)fail(error(e));}
    }
    static void collectCandidates(Object value,List<IceCandidate> result,int depth){
        if(depth<=0 || result.size()>=256)return;
        if(value instanceof JSONArray){
            JSONArray array=(JSONArray)value;
            for(int i=0;i<Math.min(256,array.length());i++)collectCandidates(array.opt(i),result,depth-1);
            return;
        }
        JSONObject item=object(value);
        String line=value instanceof String?((String)value).trim():field(item,"candidate");
        if(line.startsWith("a="))line=line.substring(2);
        if(line.startsWith("candidate:") && line.length()<4096 && !line.contains("\r") && !line.contains("\n")){
            int idx=item.optInt("sdpMLineIndex",0);
            String mid=field(item,"sdpMid");
            if(idx>=0 && idx<32)result.add(new IceCandidate(mid.isEmpty()?Integer.toString(idx):mid,idx,line));
            return;
        }
        for(String key:new String[]{"data","candidate","candidates","iceCandidates"})
            if(item.has(key))collectCandidates(item.opt(key),result,depth-1);
    }
    private void sendLocal(IceCandidate c,int attempt){
        if(closed || connected)return;
        try{
            signaling.schedule(()->{
                if(closed || connected || !exchanging)return;
                try{
                    api("addIceCandidate",obj("candidate",c.sdp,"sdpMid",c.sdpMid,"sdpMLineIndex",c.sdpMLineIndex));
                    sent.incrementAndGet();
                    writeIssue="";
                }catch(Exception e){
                    writeIssue="Gönderim: "+error(e);
                    if(attempt<2)sendLocal(c,attempt+1);
                }
            },attempt*500L,TimeUnit.MILLISECONDS);
        }catch(RejectedExecutionException stopped){}
    }
    static long pollDelay(int failures){
        return failures<=0?450:Math.min(4000,500L << Math.min(failures,3));
    }
    private void pollRemote(){
        if(closed || connected || !exchanging)return;
        try{
            List<IceCandidate> batch=new ArrayList<>();
            collectCandidates(api("getIceCandidate",null),batch,6);
            readIssue="";
            readFailures=0;
            if(!batch.isEmpty())post(()->{
                for(IceCandidate c:batch){
                    String key=c.sdpMid+"/"+c.sdpMLineIndex+"/"+c.sdp;
                    if(seen.size()>=256 || seen.contains(key))continue;
                    if(pc.addIceCandidate(c)){seen.add(key);accepted++;candidateIssue="";}
                    else candidateIssue="Uzak ICE adayı reddedildi.";
                }
            });
        }catch(Exception e){
            readFailures++;
            readIssue="Aday alımı: "+error(e);
        }
        if(!closed && !connected && exchanging)try{
            signaling.schedule(this::pollRemote,pollDelay(readFailures),TimeUnit.MILLISECONDS);
        }catch(RejectedExecutionException stopped){}
    }
    private String diagnostics(){
        String route=relayOnly?"TURN":"ICE";
        String state=route+" "+iceState+" • Gönderilen "+sent.get()+" • Alınan "+accepted+
            "\nBoosteroid ICE sunucusu "+serverCount+" • NAT "+mapped.get()+" • Röle "+relayed.get();
        if(!serverIssue.isEmpty())state+="\nSunucu listesi: "+serverIssue;
        if(!readIssue.isEmpty())state+="\n"+readIssue;
        if(!writeIssue.isEmpty())state+="\n"+writeIssue;
        if(!candidateIssue.isEmpty())state+="\n"+candidateIssue;
        return state;
    }
    private void monitor(){
        if(closed || connected || !exchanging)return;
        if(pc.connectionState()==PeerConnection.PeerConnectionState.CONNECTED){
            onConnectionChange(PeerConnection.PeerConnectionState.CONNECTED);return;
        }
        if(SystemClock.elapsedRealtime()>=deadline){
            exchanging=false;
            fail("WebRTC bağlantı süresi doldu.\n"+diagnostics());
        }else progress.accept("Yayın bağlantısı kuruluyor…\n"+diagnostics());
    }
    public void onIceCandidate(IceCandidate c){
        if(closed || connected)return;
        if(c.sdp.contains(" typ srflx"))mapped.incrementAndGet();
        if(c.sdp.contains(" typ relay"))relayed.incrementAndGet();
        if(mapped.get()>0 || relayed.get()>0)candidateIssue="";
        local.add(c);
        if(exchanging){
            IceCandidate next;
            while((next=local.poll())!=null)sendLocal(next,0);
        }
    }
    public void onIceCandidateError(IceCandidateErrorEvent event){
        if(!closed && !connected && mapped.get()==0 && relayed.get()==0)
            candidateIssue="STUN/TURN bağlantı hatası "+event.errorCode;
    }
    public void onIceConnectionChange(PeerConnection.IceConnectionState state){
        iceState=state.name();
        if(state==PeerConnection.IceConnectionState.FAILED)fail("WebRTC bağlantısı kurulamadı.\n"+diagnostics());
        else if((state==PeerConnection.IceConnectionState.CONNECTED || state==PeerConnection.IceConnectionState.COMPLETED)
            && !connected && pc!=null && pc.connectionState()==PeerConnection.PeerConnectionState.CONNECTED){
            onConnectionChange(PeerConnection.PeerConnectionState.CONNECTED);
        }
    }
    public synchronized void onConnectionChange(PeerConnection.PeerConnectionState state){
        if(state==PeerConnection.PeerConnectionState.FAILED)fail("Yayın bağlantısı kesildi.\n"+diagnostics());
        if(state!=PeerConnection.PeerConnectionState.CONNECTED || connected || closed)return;
        connected=true;
        exchanging=false;
        signaling.shutdownNow();
        progress.accept("İlk görüntü bekleniyor…");
        post(()->{
            send(obj("type","settings","action","ready"));
            send(obj("type","stream","action","page","is_visible",true));
            input(obj("type","keyboard","action","connected"));
            input(obj("type","mouse","action","connected","LeftBtnState",false,"RightBtnState",false,"MiddleBtnState",false));
            send(obj("type","cursor","action","missed"));
            rtc.scheduleWithFixedDelay(()->{if(!closed)pc.getStats(this::stats);},1,1,TimeUnit.SECONDS);
        });
    }
    public void onTrack(RtpTransceiver transceiver){
        if(transceiver!=null && transceiver.getReceiver()!=null)attachMedia(transceiver.getReceiver().track());
    }
    public void onAddTrack(RtpReceiver receiver,MediaStream[] streams){
        if(receiver!=null)attachMedia(receiver.track());
    }
    public void onDataChannel(DataChannel dc){}
    public void onSignalingChange(PeerConnection.SignalingState s){}
    public void onIceConnectionReceivingChange(boolean x){}
    public void onIceGatheringChange(PeerConnection.IceGatheringState s){
        if(s==PeerConnection.IceGatheringState.COMPLETE)gathered.countDown();
    }
    public void onIceCandidatesRemoved(IceCandidate[] candidates){}
    public void onRenegotiationNeeded(){}
    public void onAddStream(MediaStream s){}
    public void onRemoveStream(MediaStream s){}

    static JSONObject clipboardPaste(String text){
        return obj("type","clipboard","action","paste","value",text);
    }
    boolean paste(String text){
        WebSocket ws=socket;
        return !closed && connected && ws!=null && !text.isEmpty() && text.length()<=2048
            && ws.send(clipboardPaste(text).toString());
    }
    synchronized void input(JSONObject json){
        if(!connected || closed)return;
        try{
            json.put("id_cmd",command++).put("from_udp",false);
            send(json);
            String msg=json.put("from_udp",true).toString();
            post(()->{
                if(channel!=null && channel.state()==DataChannel.State.OPEN && channel.bufferedAmount()<65536)
                    channel.send(new DataChannel.Buffer(ByteBuffer.wrap(msg.getBytes(StandardCharsets.UTF_8)),false));
            });
        }catch(JSONException ignored){}
    }
    private static double num(Map<String,Object> map,String key){
        Object v=map.get(key);
        return v instanceof Number?((Number)v).doubleValue():Double.NaN;
    }
    private static String val(double v){return Double.isFinite(v)?String.format(Locale.US,"%.1f",v):"–";}
    private void stats(RTCStatsReport report){
        Map<String,RTCStats> all=report.getStatsMap();
        double rtt=Double.NaN;
        for(RTCStats s:all.values())if("candidate-pair".equals(s.getType()) && Boolean.TRUE.equals(s.getMembers().get("nominated")))
            rtt=num(s.getMembers(),"currentRoundTripTime")*1000;
        for(RTCStats s:all.values()){
            Map<String,Object> m=s.getMembers();
            if(!"inbound-rtp".equals(s.getType()) || !"video".equals(m.get("kind")))continue;
            double time=s.getTimestampUs(),bytes=num(m,"bytesReceived"),frames=num(m,"framesDecoded"),decode=num(m,"totalDecodeTime");
            double framesReceived=num(m,"framesReceived"),packetsReceived=num(m,"packetsReceived"),packetsLost=num(m,"packetsLost");
            double mb=lastTime>0?(bytes-lastBytes)*8/(time-lastTime):Double.NaN;
            double ms=frames>lastFrames?(decode-lastDecode)*1000/(frames-lastFrames):Double.NaN;
            if(lastTime>0 && time>lastTime){
                double elapsedSec=(time-lastTime)/1_000_000.0;
                long realBitrate=Math.max(0,Math.round((bytes-lastBytes)*8/elapsedSec));
                long decodedFps=Math.max(0,Math.round((frames-lastFrames)/elapsedSec));
                long receivedFps=Math.max(0,Math.round((framesReceived-lastFramesReceived)/elapsedSec));
                double packetDiff=packetsReceived-lastPacketsReceived;
                double lossPct=packetDiff>0 && Double.isFinite(packetsLost) && Double.isFinite(lastPacketsLost)
                    ?Math.max(0,(packetsLost-lastPacketsLost)*100.0/packetDiff):0;
                send(obj("type","stream","action","bitrate","realBitrate",realBitrate,
                    "framerateDecoded",decodedFps,"framerateReceived",receivedFps,
                    "lossPacket",lossPct,"time",System.currentTimeMillis()));
            }
            lastTime=time;lastBytes=bytes;lastFrames=frames;lastDecode=decode;
            lastFramesReceived=framesReceived;lastPacketsReceived=packetsReceived;lastPacketsLost=packetsLost;
            RTCStats fmt=all.get(m.get("codecId"));
            String name=fmt==null?"":String.valueOf(fmt.getMembers().get("mimeType")).replace("video/","");
            if(startedAtMs==0)startedAtMs=SystemClock.elapsedRealtime();
            double curFps=num(m,"framesPerSecond");
            if(Double.isFinite(curFps) && Double.isFinite(mb) && curFps>0){
                fpsSum+=curFps;mbpsSum+=mb;sampleCount++;
            }
            if(!name.isEmpty())lastCodec=name;
            String decName=String.valueOf(m.getOrDefault("decoderImplementation",""));
            if(!decName.isEmpty())lastDecoder=decName;
            lastLost=String.valueOf(m.getOrDefault("packetsLost","0"));
            if(!rendered){
                progress.accept("Bağlantı kuruldu. İlk görüntü bekleniyor…\n"+name+" • Paket "+
                    m.getOrDefault("packetsReceived","0")+" • Kare "+m.getOrDefault("framesReceived","0")+
                    " / Çözülen "+m.getOrDefault("framesDecoded","0")+
                    (decName.isEmpty()?"":" • "+decName));
            }
            hud.accept(String.format(Locale.US,"%s  %s×%s  %s FPS   %s Mbps\nRTT %s ms   Jitter %s ms   Decode %s ms\nKayıp %s paket   Atlanan %s kare   %s",
                name,m.getOrDefault("frameWidth","–"),m.getOrDefault("frameHeight","–"),val(num(m,"framesPerSecond")),val(mb),
                val(rtt),val(num(m,"jitter")*1000),val(ms),m.getOrDefault("packetsLost","–"),m.getOrDefault("framesDropped","–"),
                m.getOrDefault("decoderImplementation","")));
        }
    }
    private boolean graceful;
    static boolean sendEnd(WebSocket ws){
        if(!ws.send(obj("type","settings","action","terminating").toString()))return false;
        return ws.close(1000,"End session");
    }
    boolean terminate(){
        if(closed || graceful || socket==null)return false;
        graceful=sendEnd(socket);
        return graceful;
    }
    // A library action has no running player. Connect only to the selected session's
    // control socket, without enqueueing, starting a machine or creating a media peer.
    static void terminateRemote(Launch.SessionApi api,long game,String id) throws Exception {
        Launch ticket=Launch.terminationTicket(api,game,id);
        if(ticket==null)return;
        if(Thread.currentThread().isInterrupted())throw new InterruptedException();
        CompletableFuture<Boolean> sent=new CompletableFuture<>();
        WebSocket control=WS_HTTP.newWebSocket(base(controlUrl(ticket,1280,720,60,"H264")).build(),
            new WebSocketListener(){
                public void onMessage(WebSocket ws,String text){
                    if(sent.isDone())return;
                    try{
                        JSONObject m=new JSONObject(text);
                        String key=m.optString("type")+"/"+m.optString("action");
                        if("stream/getstatus".equals(key))sendStatus(ws,60,20,"H264");
                        else if("settings/webrtc".equals(key))sent.complete(sendEnd(ws));
                    }catch(JSONException invalid){/* Ignore unrelated control messages. */}
                }
                public void onClosing(WebSocket ws,int code,String reason){
                    ws.close(1000,null);
                    sent.complete(false);
                }
                public void onFailure(WebSocket ws,Throwable error,Response response){sent.complete(false);}
            });
        boolean queued=false;
        try{
            queued=sent.get(18,TimeUnit.SECONDS);
            if(!queued)throw new Problem("Önceki oyunun kontrol bağlantısı kapandı. Tekrar dene.");
        }catch(TimeoutException timeout){
            throw new Problem("Önceki oyunun kontrol sunucusu yanıt vermedi.");
        }finally{
            if(!queued){sent.cancel(false);control.cancel();}
        }
    }
    void hangup(){
        String url="https://"+ticket.host.split(":")[0]+"/webrtc/api/hangup?peerid="+peer+
            "&sessionId="+Uri.encode(ticket.sid);
        try{Cloud.send(ICE_HTTP,base(url),null);}
        catch(Exception ignored){/* The account API verifies whether the game has ended. */}
    }
    void close(){
        if(closed)return;
        closed=true;
        gathered.countDown();
        signaling.shutdownNow();
        if(socket!=null && !graceful)socket.cancel();
        rtc.execute(()->{
            synchronized(this){
                if(attachedVideo!=null){attachedVideo.removeSink(videoSink);attachedVideo=null;}
            }
            if(channel!=null)channel.dispose();
            if(pc!=null)pc.dispose();
            if(factory!=null)factory.dispose();
            if(audioModule!=null){audioModule.release();audioModule=null;}
            new android.os.Handler(android.os.Looper.getMainLooper()).post(()->{view.release();egl.release();});
        });
        rtc.setExecuteExistingDelayedTasksAfterShutdownPolicy(false);
        rtc.shutdown();
    }
}
