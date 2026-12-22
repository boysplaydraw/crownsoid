package dev.crownsoid;

import android.content.*;
import android.net.Uri;
import android.security.keystore.*;
import android.util.Base64;
import java.security.KeyStore;
import javax.crypto.*;
import javax.crypto.spec.GCMParameterSpec;
import java.util.*;
import java.util.concurrent.TimeUnit;
import okhttp3.*;
import org.json.*;

final class Cloud {
    static final String HOST="https://cloud.boosteroid.com", APPS="/api/v1/boostore/applications";
    static final OkHttpClient HTTP=new OkHttpClient.Builder().followRedirects(false)
        .retryOnConnectionFailure(false).callTimeout(16,TimeUnit.SECONDS).pingInterval(15,TimeUnit.SECONDS).build();
    static class Problem extends Exception {
        Problem(String message){super(message);}
    }
    static final class LoginRequired extends Problem {
        LoginRequired(){super("Crownsoid hesabı doğrulanamadı. Tekrar giriş yap.");}
    }
    static String error(Exception ex){
        return ex instanceof Problem ? ex.getMessage() : "Bağlantı veya veri hatası ("+ex.getClass().getSimpleName()+")";
    }
    static JSONObject obj(Object... fields){
        JSONObject json=new JSONObject();
        try {for(int i=0;i<fields.length;i+=2) json.put((String)fields[i],fields[i+1]);}
        catch(JSONException e){throw new IllegalArgumentException(e);}
        return json;
    }
    static JSONObject object(Object val){return val instanceof JSONObject ? (JSONObject)val : obj();}
    static String field(Object val,String... keys){
        for(String k:keys){
            Object x=object(val).opt(k);
            if((x instanceof Number || x instanceof String) && !x.toString().trim().isEmpty())return x.toString().trim();
        }
        return "";
    }
    static Object data(Object o){return object(o).isNull("data")?o:object(o).opt("data");}
    static JSONArray array(Object v){
        if(v instanceof JSONArray)return (JSONArray)v;
        for(String k:new String[]{"data","items","applications","games","results","collections","sessions"}){
            Object child=object(v).opt(k);
            if(child instanceof JSONArray || child instanceof JSONObject){
                JSONArray a=array(child);
                if(a!=null)return a;
            }
        }
        return null;
    }
    static final class Reply {
        int status;
        Object json;
        int code(){return object(json).optInt("error_code",object(data(json)).optInt("error_code"));}
        Object ok() throws Problem {
            if(status<200 || status>=300) throw new Problem(status==401 ?
                "Oturum doğrulanamadı. Ayarlar’dan çıkış yapıp tekrar giriş yap." :
                "Sunucu yanıtı "+status+(code()>0?"  •  "+code():""));
            return json;
        }
    }
    static Request.Builder base(String url){
        return new Request.Builder().url(url).header("Origin",HOST)
            .header("User-Agent","Crownsoid/0.1 (compatible; BoosteroidAndroidTVClient tv.1.2.9)");
    }
    static Reply send(Request.Builder b,String body) throws Exception {
        return send(HTTP,b,body);
    }
    static Reply send(OkHttpClient http,Request.Builder b,String body) throws Exception {
        b.header("Accept","application/json");
        if(body!=null)b.post(RequestBody.create(MediaType.get("application/json"),body));
        try(Response r=http.newCall(b.build()).execute()){
            Reply reply=new Reply();
            reply.status=r.code();
            String s=r.peekBody(8388609L).string();
            if(s.length()>8388608)throw new Problem("Sunucu yanıtı çok büyük.");
            try{reply.json=new JSONTokener(s).nextValue();}
            catch(JSONException invalid){reply.json=obj();}
            return reply;
        }
    }
    private final SharedPreferences prefs;
    private volatile JSONObject login;
    private long[] ids=new long[3];
    Cloud(Context context){prefs=context.getSharedPreferences("account",0);}
    boolean signedIn(){return login!=null;}
    String token(){return field(login,"auth").replaceFirst("^Bearer ","");}
    private SecretKey key() throws Exception {
        KeyStore store=KeyStore.getInstance("AndroidKeyStore");
        store.load(null);
        String alias="crownsoid-session";
        if(store.containsAlias(alias))return (SecretKey)store.getKey(alias,null);
        KeyGenerator g=KeyGenerator.getInstance("AES","AndroidKeyStore");
        g.init(new KeyGenParameterSpec.Builder(alias,KeyProperties.PURPOSE_ENCRYPT|KeyProperties.PURPOSE_DECRYPT)
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM).setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE).build());
        return g.generateKey();
    }
    synchronized void restore() throws Exception {
        if(!prefs.contains("session"))return;
        Cipher c=Cipher.getInstance("AES/GCM/NoPadding");
        c.init(Cipher.DECRYPT_MODE,key(),new GCMParameterSpec(128,Base64.decode(prefs.getString("iv",""),0)));
        login=new JSONObject(new String(c.doFinal(Base64.decode(prefs.getString("session",""),0)),"UTF-8"));
    }
    synchronized void logout(){
        login=null;
        ids=new long[3];
        prefs.edit().clear().apply();
    }
    private synchronized void save(Object reply,JSONObject previous) throws Exception {
        if(login!=previous)throw new Problem("Oturum değişti.");
        Object d=data(reply);
        String auth=Uri.decode(field(d,"access_token")).trim().replaceFirst("(?i)^bearer[+ ]+","Bearer ");
        if(auth.isEmpty() || auth.equalsIgnoreCase("Bearer") || auth.contains("\n") || auth.contains("\r"))
            throw new Problem("Giriş anahtarı geçersiz.");
        if(auth.matches("[\\w-]+\\.[\\w-]+\\.[\\w-]+"))auth="Bearer "+auth;
        String refresh=field(d,"refresh_token"),extra=field(d,"user_data","authorization_data","boosteroid_auth");
        if(extra.isEmpty())extra=field(object(d).opt("user_data"),"boosteroid_auth","boosteroidAuth","authorization_data","authorizationData");
        JSONObject next=obj("auth",auth,"extra",extra.isEmpty()?field(previous,"extra"):extra,
            "refresh",refresh.isEmpty()?field(previous,"refresh"):refresh);
        Cipher c=Cipher.getInstance("AES/GCM/NoPadding");
        c.init(Cipher.ENCRYPT_MODE,key());
        byte[] secret=c.doFinal(next.toString().getBytes("UTF-8"));
        if(!prefs.edit().putString("session",Base64.encodeToString(secret,2)).putString("iv",Base64.encodeToString(c.getIV(),2)).commit())
            throw new Problem("Oturum kaydedilemedi.");
        login=next;
    }
    private Reply request(String path,String body,JSONObject session) throws Exception {
        Request.Builder b=base(HOST+path).header("Device-Name","Crownsoid Android").header("Nonce","0")
            .header("Device-Uniq-Id","").header("Cookie","boosteroid_entrypoint_source=1;boosteroid_entrypoint_page=1");
        if(session!=null){
            b.header("Authorization",session.getString("auth"));
            if(!field(session,"extra").isEmpty())b.header("Authorization-Data",field(session,"extra"));
        }
        return send(b,body);
    }
    static String approvalUrl(UUID uid){
        return HOST+"/api/v1/auth/login/qr-code/validate?auth-code="+uid.toString();
    }
    boolean poll(String uid,java.util.function.BooleanSupplier current) throws Exception {
        Reply reply=request("/api/v1/auth/login/qr-code/sync",obj("auth-code",uid,"clientId",6).toString(),null);
        if(reply.status==202 || reply.status==204 || (reply.status==401 && reply.code()==940199 &&
            object(reply.json).optInt("error_number")==10000119))return false;
        if(reply.status==401)throw new Problem("Oturum onayı reddedildi. Yeni giriş isteği oluştur.");
        if(!current.getAsBoolean())return false;
        save(reply.ok(),null);
        return true;
    }
    private final Object renewal=new Object();
    static boolean rejected(Reply r){
        if(r.status==401)return true;
        String msg=field(r.json,"message","error");
        if(msg.isEmpty())msg=field(data(r.json),"message","error");
        return (r.status==403 || r.status==200) && msg.matches("(?i)unauthenticated[.]?");
    }
    Reply call(String path,String body) throws Exception {
        JSONObject old=login;
        if(old==null)throw new Problem("Giriş yap.");
        Reply r=request(path,body,old);
        if(rejected(r)){
            synchronized(renewal){
                if(login!=old || field(old,"refresh").isEmpty())throw new LoginRequired();
                Reply fresh=request("/api/v1/auth/refresh-token",obj("refresh_token",field(old,"refresh")).toString(),null);
                if(rejected(fresh) || fresh.status==400 || fresh.status==403)throw new LoginRequired();
                save(fresh.ok(),old);
                old=login;
            }
            if(old==null)throw new LoginRequired();
            r=request(path,body,old);
            if(rejected(r))throw new LoginRequired();
        }
        return r;
    }
    Object get(String path) throws Exception {return call(path,null).ok();}
    static JSONObject game(Object v){
        JSONObject g=object(data(v));
        for(String k:new String[]{"application","app","game","item","entry"})
            if(g.optJSONObject(k)!=null)return g.optJSONObject(k);
        return g;
    }
    static long id(Object g){
        try{return Long.parseLong(field(g,"appId","applicationId","application_id","app_id","id","gameId"));}
        catch(Exception ex){return 0;}
    }
    static String title(Object g){return field(g,"name","title","displayName");}
    List<JSONObject> library(int tab) throws Exception {
        if(tab!=1 && ids[tab]==0){
            JSONArray list=array(get(APPS+"/collections"));
            if(list!=null)for(int i=0;i<list.length();i++){
                Object c=list.opt(i);
                String name=field(c,"name","title","collectionName","slug").toLowerCase(Locale.ROOT)
                    .replace("&","and").replaceAll("[\\s_-]","");
                long n=object(c).optLong("id",object(c).optLong("collectionId",object(c).optLong("value")));
                if(name.equals("library"))ids[0]=n;
                if(name.equals("installandplay") || (ids[2]==0 && (name.equals("installplay")||name.equals("install"))))ids[2]=n;
            }
            if(ids[tab]<=0)throw new Problem("Koleksiyon bulunamadı.");
        }
        String url=APPS+(tab==1?"/installed?":"?collection="+ids[tab]+"&");
        Map<Long,JSONObject> results=new LinkedHashMap<>();
        for(int page=1;page<=200;page++){
            if(Thread.interrupted())throw new InterruptedException();
            JSONArray a=array(get(url+"page="+page+"&paginate=50"));
            if(a==null)throw new Problem("Kütüphane yanıtı okunamadı.");
            int before=results.size();
            for(int i=0;i<a.length();i++){
                JSONObject g=game(a.opt(i));
                JSONObject outer=a.optJSONObject(i);
                if(outer!=null && outer!=g && Covers.find(g).isEmpty()){
                    String cover=Covers.find(outer);
                    if(!cover.isEmpty())g.put("coverUrl",cover);
                }
                if(outer!=null && outer!=g){
                    for(String k:new String[]{"store","stores","storeName","store_name","storeTitle","gameStore","gameStores",
                        "launcher","launchers","launcherName","platform","platforms","platformName","gamePlatform",
                        "distribution","distributions","provider","providers","retailer","drm","client","vendor","marketplace",
                        "storeIcon","store_icon","launcherIcon","platformIcon","icons","badges","tags","labels","slug"}){
                        if((!g.has(k) || g.isNull(k)) && outer.has(k) && !outer.isNull(k)){
                            g.put(k,outer.opt(k));
                        }
                    }
                }
                if(id(g)>0 && !title(g).isEmpty())results.put(id(g),g);
            }
            if(a.length()<50 || results.size()==before)break;
        }
        return new ArrayList<>(results.values());
    }
}
