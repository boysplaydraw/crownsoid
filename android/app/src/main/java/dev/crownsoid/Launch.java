package dev.crownsoid;

import android.net.Uri;
import android.os.SystemClock;
import java.util.*;
import java.util.concurrent.*;
import java.util.function.Consumer;
import okhttp3.*;
import org.json.*;
import static dev.crownsoid.Cloud.*;

final class Launch {
    static final String USER="/api/v1/streaming/user/",LIVE=USER+"last-session/live",V2="/api/v2/streaming/session/";
    private static final String ENDED="END|ENDED|TERMINATED|CLOSED|FINISHED|EXPIRED|STOPPED|CANCELLED|CANCELED|INACTIVE|OFFLINE|DEALLOCATED";
    final Cloud cloud;
    final long app;
    String sid="",token="",query="",host="";
    String resumeSession;
    int reconnects;
    void refreshAddress() throws Exception {
        check();
        Reply response=cloud.call("/api/v1/streaming/session/details?sessionId="+Uri.encode(sid),"null");
        if(response.status==404 || response.status==410)throw new Problem("Oturum artık açık değil.");
        Launch fresh=new Launch(cloud,app);
        fresh.sid=sid;
        fresh.read(response.ok(),true,true,8);
        check();
        if(!fresh.query.isEmpty()){
            query=fresh.query;
            if(!fresh.host.isEmpty())host=fresh.host;
        }
    }
    volatile boolean cancelled;
    Launch(Cloud cloud,long app){this.cloud=cloud;this.app=app;}
    private void check() throws InterruptedException {if(cancelled)throw new InterruptedException();}
    static final class Active {
        final long game;
        final String session,name;
        Active(long game,String session,String name){
            this.game=game;this.session=session;this.name=name;
        }
    }
    static void collect(Object value,Map<String,Active> found,long parent,String parentName,int depth){
        if(depth<=0)return;
        if(value instanceof JSONArray){
            JSONArray a=(JSONArray)value;
            for(int i=0;i<a.length();i++)collect(a.opt(i),found,parent,parentName,depth-1);
            return;
        }
        if(!(value instanceof JSONObject))return;
        JSONObject v=(JSONObject)value;
        String state=field(v,"status","sessionStatus","state","stage").toUpperCase(Locale.ROOT);
        if(state.matches(ENDED+"|EN|QUEUE|QUEUED|WAIT|WAITING|PENDING"))return;
        String game=field(v,"appId","applicationId","gameId","app_id","application_id");
        String name=field(v,"appName","applicationName","gameName");
        for(String key:new String[]{"application","app","game"}){
            Object nested=v.opt(key);
            if(game.isEmpty())game=field(nested,"appId","applicationId","id");
            if(name.isEmpty())name=title(nested);
        }
        long id=parent;
        if(!game.isEmpty())try{id=Long.parseLong(game);}catch(NumberFormatException invalid){return;}
        if(name.isEmpty() && id==parent)name=parentName;
        String session=field(v,"sessionId","sessionID","sid","session_id");
        if(session.isEmpty()){
            String q=field(v,"queryString","query","sessionQuery","streamingUrl","redirectUrl","url");
            for(String part:q.substring(q.indexOf('?')+1).split("&")){
                if(part.matches("(?i)session(id)?=[a-zA-Z0-9_.-]{1,512}")){
                    session=part.substring(part.indexOf('=')+1);break;
                }
            }
        }
        if(session.matches("[a-zA-Z0-9_.-]{1,512}")){
            Active old=found.get(session);
            if(old==null || old.game==0 || (old.game==id && old.name.isEmpty()))
                found.put(session,new Active(id,session,name));
        }
        for(String key:new String[]{"data","items","sessions","activeSessions","activeSession","lastSession","session","results","live"})
            collect(v.opt(key),found,id,name,depth-1);
    }
    interface SessionApi { Reply call(String path,String body) throws Exception; }
    interface Terminator { void terminate(SessionApi api,long game,String id) throws Exception; }
    interface Delay { void waitForUpdate() throws InterruptedException; }
    static void endSession(SessionApi api,long game,String target,Delay delay,Terminator terminator) throws Exception {
        if(!target.matches("[a-zA-Z0-9_.-]{1,512}"))throw new Problem("Oturum kimliği geçersiz.");
        boolean sent=terminator==null;
        Exception termError=null;
        long start=System.nanoTime();
        for(int attempt=0;attempt<36 && System.nanoTime()-start<55_000_000_000L;attempt++){
            if(attempt>0)delay.waitForUpdate();
            Reply reply=api.call(USER+"active-sessions",null);
            Map<String,Active> found=new LinkedHashMap<>();
            if(reply.status==200)collect(data(reply.json),found,0,"",8);
            boolean empty=reply.status==204 || reply.status==404 || (reply.status==200 && found.isEmpty());
            if(empty){
                Reply live=api.call(LIVE,null);
                if(live.status==404 || live.status==204)return;
                if(live.status==200){
                    if(object(live.json).has("data") && object(live.json).isNull("data"))return;
                    collect(live.json,found,0,"",8);
                    if(found.isEmpty())return;
                }
            }
            Active match=found.get(target);
            if(match==null){
                Reply details=api.call("/api/v1/streaming/session/details?sessionId="+target,"null");
                if(details.status==404 || details.status==410 || details.status==400 || details.status==422)return;
                Object body=data(details.ok());
                String id=field(body,"sessionId","sessionID","sid","session_id");
                if(!id.isEmpty() && !target.equals(id))break;
                String state=field(body,"status","sessionStatus","state","stage").toUpperCase(Locale.ROOT);
                if(state.matches(ENDED))return;
                collect(body,found,0,"",8);
                match=found.get(target);
                if(match==null && empty)return;
            }
            if(match!=null && match.game>0 && match.game!=game)
                throw new Problem("Aktif oyun değişti. Diğer oturuma dokunulmadı.");
            if(match!=null && termError!=null)throw termError;
            if(match!=null && !sent){
                sent=true;
                try{
                    terminator.terminate(api,game,target);
                }catch(LoginRequired expired){throw expired;}
                catch(InterruptedException cancel){throw cancel;}
                catch(Exception e){termError=e;}
                start=System.nanoTime();
            }
        }
        throw new Problem("Önceki oyun hâlâ açık veya kayıtları eşitleniyor. Biraz sonra tekrar dene.");
    }
    static Launch terminationTicket(SessionApi api,long game,String target) throws Exception {
        if(!target.matches("[a-zA-Z0-9_.-]{1,512}"))throw new Problem("Oturum kimliği geçersiz.");
        Reply details=api.call("/api/v1/streaming/session/details?sessionId="+target,"null");
        if(details.status==404 || details.status==410)return null;
        Launch ticket=new Launch(null,game);
        ticket.sid=target;
        ticket.read(details.ok(),true,true,8);
        if(ticket.query.isEmpty())throw new Problem("Bu oturumun yayın adresi doğrulanamadı.");
        if(ticket.host.isEmpty())ticket.host=gateway(api.call("/api/v1/streaming/gateways",null).ok(),6);
        if(ticket.host.isEmpty())throw new Problem("Oturumun yayın sunucusu bulunamadı.");
        return ticket;
    }
    static Active current(SessionApi api) throws Exception {
        return current(api,false);
    }
    private static Active current(SessionApi api,boolean confirming) throws Exception {
        Map<String,Active> found=new LinkedHashMap<>();
        boolean available=false,activeMissing=false;
        for(String path:new String[]{USER+"active-sessions",LIVE}){
            Reply reply;
            try{reply=api.call(path,null);}catch(java.io.IOException offline){
                if(confirming)throw offline;
                continue;
            }
            if(reply.status==401 || reply.status==403)reply.ok();
            if(reply.status==404){
                if(path.equals(LIVE))available|=activeMissing;
                else activeMissing=true;
                continue;
            }
            if(reply.status<200 || reply.status>=300){
                if(confirming && reply.status!=404)reply.ok();
                continue;
            }
            available=true;
            collect(reply.json,found,0,"",8);
        }
        if(!available)throw new Problem("Aktif oturumlar kontrol edilemedi.");
        if(found.size()>1)throw new Problem("Birden fazla aktif oturum var. Boosteroid üzerinden kontrol et.");
        if(found.isEmpty())return null;
        Active a=found.values().iterator().next();
        if(a.game<=0){
            Reply details=api.call("/api/v1/streaming/session/details?sessionId="+a.session,"null");
            Object body=data(details.ok());
            if(body instanceof JSONObject){
                JSONObject copy=new JSONObject(body.toString());
                copy.put("sessionId",a.session);
                collect(copy,found,0,"",8);
            }
            a=found.get(a.session);
            if(a.game<=0)throw new Problem("Aktif oturumun oyunu belirlenemedi.");
        }
        return a;
    }
    void prepare(SessionApi api,Consumer<String> note,Terminator terminate) throws Exception {
        note.accept("Aktif oturum kontrol ediliyor…");
        Active active=current(api);
        check();
        if(resumeSession!=null && (active==null || active.game!=app || !resumeSession.equals(active.session)))
            throw new Problem("Bu oturum artık açık değil. Kütüphaneden oyunu yeniden başlatabilirsin.");
        if(active==null)return;
        if(active.game==app){
            sid=active.session;
            note.accept("Açık oyuna yeniden bağlanılıyor…");
            return;
        }
        note.accept("Önceki oyun kapatılıyor…");
        endSession(api,active.game,active.session,()->{
            check();Thread.sleep(1200);
        },(service,game,id)->{
            check();
            terminate.terminate(service,game,id);
            note.accept("Önceki oturumun kapanması bekleniyor…");
        });
        check();
        Active next=current(api,true);
        check();
        if(next==null)return;
        if(next.game==app){sid=next.session;return;}
        throw new Problem("Hesapta açık bir oyun var. Yeni oturum başlatılmadı.");
    }
    static String gateway(Object value,int depth){
        if(depth<=0 || value==null)return "";
        if(value instanceof String){
            String h=value.toString().toLowerCase(Locale.ROOT).replaceFirst("^(wss|https)://","").split("/",-1)[0];
            return h.matches("([a-z0-9-]+\\.)+boosteroid\\.com(:[0-9]{1,5})?")?h:"";
        }
        if(value instanceof JSONArray){
            JSONArray a=(JSONArray)value;
            for(int i=0;i<a.length();i++){String h=gateway(a.opt(i),depth-1);if(!h.isEmpty())return h;}
        }else for(String k:new String[]{"gateways","gateway","gw","address","url","data","host"}){
            String h=gateway(object(value).opt(k),depth-1);
            if(!h.isEmpty())return h;
        }
        return "";
    }
    void read(Object value,boolean trusted,boolean allocated,int depth){
        if(depth<=0)return;
        if(value instanceof JSONArray){
            JSONArray a=(JSONArray)value;
            for(int i=0;i<a.length();i++)read(a.opt(i),trusted,allocated,depth-1);
            return;
        }
        if(!(value instanceof JSONObject))return;
        JSONObject v=(JSONObject)value;
        String game=field(v,"appId","applicationId","gameId","app_id","application_id");
        for(String key:new String[]{"application","app","game"})
            if(game.isEmpty())game=field(v.opt(key),"appId","applicationId","id");
        if(!game.isEmpty() && !game.equals(Long.toString(app)))return;
        String state=field(v,"status","sessionStatus","state","stage").toUpperCase(Locale.ROOT);
        if(state.matches("END|ENDED|FINISHED|TERMINATED|TIMEOUT|EXPIRED|FAILED|ERROR|CANCELLED|CANCELED|CLOSED"))return;
        trusted|=!game.isEmpty();
        if(trusted){
            String q=field(v,"queryString","query","sessionQuery","streamingUrl","redirectUrl","url");
            q=q.substring(q.indexOf('?')+1);
            String id=field(v,"sessionId","sessionID","sid","session_id");
            String qid=null;
            for(String part:q.split("&")){
                int mark=part.indexOf('=');
                if(mark>0 && part.substring(0,mark).matches("(?i)session(id)?")){
                    qid=part.substring(mark+1);break;
                }
            }
            if(id.isEmpty() && qid!=null)id=qid;
            if(!sid.isEmpty() && !id.isEmpty() && !sid.equals(id))return;
            String t=field(v,"sessionToken","token");
            if(token.isEmpty() && t.length()>=8 && t.length()<16384)token=t;
            if(allocated || !state.matches("EN|QUEUE|QUEUED|WAIT|WAITING|PENDING|INIT|INITIALIZING|STARTING|CREATING|NEW")){
                if(id.matches("[a-zA-Z0-9_.-]{1,512}"))sid=id;
                if((qid==null || sid.equals(qid)) && !q.contains("://") && q.length()<=16384 && !q.contains("#")
                    && !q.contains("\r") && !q.contains("\n") && (q.contains("&") || q.contains("token=") || q.split("\\.").length==3))query=q;
                for(String k:new String[]{"gateways","gateway","gw"}){
                    String h=gateway(v.opt(k),5);
                    if(!h.isEmpty()){host=h;break;}
                }
            }
        }
        for(Iterator<String> it=v.keys();it.hasNext();){
            String k=it.next();
            if(!k.matches("gateways|gateway|gw|user|application|game"))read(v.opt(k),trusted,allocated,depth-1);
        }
    }
    private WebSocket listen(BlockingQueue<String> messages) throws LoginRequired {
        try{
            String id=field(data(cloud.get("/api/v1/user")),"id","userId");
            if(id.isEmpty())return null;
            return HTTP.newWebSocket(base("wss://cloud.boosteroid.com/ws?uid="+Uri.encode(id)+"&token="+Uri.encode(cloud.token())).build(),
                new WebSocketListener(){
                    public void onMessage(WebSocket ws,String s){messages.offer(s);}
                });
        }catch(LoginRequired expired){throw expired;}
        catch(Exception ignored){return null;}
    }
    void open(Consumer<String> note) throws Exception {
        boolean queued=false;
        WebSocket ws=null;
        try{
            prepare(cloud::call,note,Stream::terminateRemote);
            check();
            if(sid.isEmpty()){
                token=query=host="";
                BlockingQueue<String> messages=new ArrayBlockingQueue<>(128);
                ws=listen(messages);
                check();
                String post=obj("appId",app).toString();
                note.accept("Boosteroid sırası bekleniyor…");
                Reply r=cloud.call(V2+"enqueue",post);
                boolean legacy=r.code()==340006;
                if(!legacy){read(r.ok(),true,false,8);queued=true;}
                long until=SystemClock.elapsedRealtime()+900000,next=0;
                while(!legacy && token.isEmpty() && sid.isEmpty()){
                    check();
                    if(SystemClock.elapsedRealtime()>until)throw new Problem("Sıra süresi doldu.");
                    String message=messages.poll(200,TimeUnit.MILLISECONDS);
                    if(message!=null)try{read(new JSONTokener(message).nextValue(),true,false,8);}catch(JSONException ignored){}
                    if(SystemClock.elapsedRealtime()>=next){
                        if(ws!=null)ws.send("{\"type\":\"ping\"}");
                        for(String path:new String[]{LIVE,USER+"active-sessions"}){
                            check();
                            if(!sid.isEmpty() || !token.isEmpty())break;
                            try{read(cloud.get(path),false,false,8);}catch(LoginRequired expired){throw expired;}catch(Exception ignored){}
                        }
                        next=SystemClock.elapsedRealtime()+4000;
                    }
                }
                check();
                if(!token.isEmpty() || legacy){
                    if(!legacy){
                        r=cloud.call(V2+"start",obj("appId",app,"sessionToken",token).toString());
                        legacy=r.code()==340006;
                    }
                    if(legacy)r=cloud.call("/api/v1/streaming/session/start",post);
                    Object payload=r.ok();
                    queued=false;
                    sid=query=host="";
                    read(payload,true,true,8);
                }
                if(!sid.isEmpty())queued=false;
            }
            check();
            if(sid.isEmpty())throw new Problem("Oturum numarası alınamadı.");
            note.accept("Yayın sunucusu hazırlanıyor…");
            long end=SystemClock.elapsedRealtime()+60000;
            while(query.isEmpty() && SystemClock.elapsedRealtime()<end){
                check();
                Reply details=cloud.call("/api/v1/streaming/session/details?sessionId="+Uri.encode(sid),"null");
                if(details.status==401 || details.status==403)details.ok();
                if(details.status==200)read(details.json,true,true,8);
                if(query.isEmpty())Thread.sleep(2000);
            }
            check();
            if(host.isEmpty())host=gateway(cloud.get("/api/v1/streaming/gateways"),6);
            if(host.isEmpty() || query.isEmpty())throw new Problem("Yayın adresi alınamadı.");
        }finally{
            if(ws!=null)ws.cancel();
            if(queued)try{cloud.call(V2+"dequeue","{}");}catch(Exception ignored){}
        }
    }
}
