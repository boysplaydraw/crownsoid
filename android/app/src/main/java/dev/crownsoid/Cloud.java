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
import java.util.function.Consumer;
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
        if(extra.indexOf('\r')>=0 || extra.indexOf('\n')>=0)throw new Problem("Oturum verisi geçersiz.");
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
    List<JSONObject> library(int tab,Consumer<List<JSONObject>> onFirstPage) throws Exception {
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
        return readLibrary(page->array(get(url+"page="+page+"&paginate=50")),onFirstPage);
    }
    interface LibraryPage {JSONArray load(int page) throws Exception;}
    static List<JSONObject> readLibrary(LibraryPage pages,Consumer<List<JSONObject>> onFirstPage) throws Exception {
        Map<Long,JSONObject> results=new LinkedHashMap<>();
        for(int page=1;page<=200;page++){
            if(Thread.interrupted())throw new InterruptedException();
            JSONArray a=pages.load(page);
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
            if(page==1 && onFirstPage!=null)onFirstPage.accept(new ArrayList<>(results.values()));
        }
        return new ArrayList<>(results.values());
    }

    static final class Profile {
        boolean loaded;
        String displayName="";
        String email="";
        String country="";
        String avatarUrl="";
        Boolean subscriptionActive;
        String subscriptionPlan="";
        String subscriptionStatus="";
        String subscriptionUntil="";

        private static String cleanText(Object v,int max){
            if(!(v instanceof String))return "";
            String s=((String)v).trim();
            if(s.isEmpty())return "";
            for(int i=0;i<s.length();i++){
                if(Character.isISOControl(s.charAt(i)))return "";
            }
            return s.length()>max?s.substring(0,max):s;
        }

        private static String formatDate(Object v){
            if(v instanceof String){
                String s=((String)v).trim();
                if(s.length()>=10 && s.charAt(4)=='-' && s.charAt(7)=='-'){
                    String y=s.substring(0,4),m=s.substring(5,7),d=s.substring(8,10);
                    if(isDigits(y) && isDigits(m) && isDigits(d)){
                        return d+"."+m+"."+y;
                    }
                }
                if(isDigits(s)){
                    try{return unixToDmy(Long.parseLong(s));}
                    catch(NumberFormatException ignored){return "";}
                }
                return "";
            }
            if(v instanceof Number){
                return unixToDmy(((Number)v).longValue());
            }
            return "";
        }

        private static boolean isDigits(String s){
            if(s.isEmpty())return false;
            for(int i=0;i<s.length();i++){
                char c=s.charAt(i);
                if(c<'0' || c>'9')return false;
            }
            return true;
        }

        private static String unixToDmy(long raw){
            if(raw<=0)return "";
            long secs=raw>100000000000L?raw/1000L:raw;
            if(secs<946684800L || secs>4102444800L)return "";
            long z=secs/86400L+719468L;
            long era=(z>=0?z:z-146096L)/146097L;
            long doe=z-era*146097L;
            long yoe=(doe-doe/1460L+doe/36524L-doe/146096L)/365L;
            long y=yoe+era*400L;
            long doy=doe-(365L*yoe+yoe/4L-yoe/100L);
            long mp=(5L*doy+2L)/153L;
            long d=doy-(153L*mp+2L)/5L+1L;
            long m=mp<10L?mp+3L:mp-9L;
            if(m<=2L)y+=1L;
            return String.format(Locale.ROOT,"%02d.%02d.%04d",d,m,y);
        }

        private static Object[] parseSubStatus(Object v){
            if(!(v instanceof String))return null;
            String s=((String)v).trim().toUpperCase(Locale.ROOT);
            switch(s){
                case "ACTIVE": case "STATUS_ACTIVE": case "PAID": case "VALID": case "ENABLED": case "SUBSCRIBED": case "SUCCEEDED":
                    return new Object[]{Boolean.TRUE,"Aktif"};
                case "TRIAL": case "TRIALING": case "STATUS_TRIAL":
                    return new Object[]{Boolean.TRUE,"Deneme"};
                case "CANCELLED": case "CANCELED": case "STATUS_CANCELLED": case "STATUS_CANCELED":
                    return new Object[]{Boolean.FALSE,"İptal Edildi"};
                case "EXPIRED": case "ENDED": case "OVERDUE": case "STATUS_EXPIRED":
                    return new Object[]{Boolean.FALSE,"Süresi Doldu"};
                case "INACTIVE": case "NONE": case "FREE": case "UNPAID": case "PAST_DUE": case "SUSPENDED": case "DISABLED":
                    return new Object[]{Boolean.FALSE,"Abonelik Yok"};
                default:
                    return null;
            }
        }

        static Profile fromJwt(String auth){
            Profile p=new Profile();
            if(auth==null || auth.isEmpty())return p;
            String token=auth.trim().replaceFirst("(?i)^bearer\\s+","");
            String[] parts=token.split("\\.");
            if(parts.length<3 || parts[1].isEmpty())return p;
            try{
                String b64=parts[1];
                int rem=b64.length()%4;
                if(rem!=0)b64+="====".substring(rem);
                byte[] decoded=java.util.Base64.getUrlDecoder().decode(b64);
                Object parsed=new JSONTokener(new String(decoded,"UTF-8")).nextValue();
                if(parsed instanceof JSONObject)p.mergeJson(parsed);
            }catch(Exception ignored){}
            return p;
        }

        private void mergeSubscriptionObj(JSONObject obj){
            if(obj==null)return;
            if(subscriptionPlan.isEmpty()){
                for(String k:new String[]{"planName","plan_name","tariffName","tariff_name",
                        "subscriptionName","subscription_name","packageName","package_name",
                        "productName","product_name","tier"}){
                    String s=cleanText(obj.opt(k),64);
                    if(!s.isEmpty()){subscriptionPlan=s;break;}
                }
                if(subscriptionPlan.isEmpty()){
                    for(String nested:new String[]{"billingPlan","billing_plan","billingTariff","billing_tariff","plan","tariff","package","product"}){
                        Object sub=obj.opt(nested);
                        if(sub instanceof JSONObject){
                            JSONObject so=(JSONObject)sub;
                            for(String k:new String[]{"title","name","displayName","label","description","slug"}){
                                String s=cleanText(so.opt(k),64);
                                if(!s.isEmpty()){subscriptionPlan=s;break;}
                            }
                        }else{
                            String s=cleanText(sub,64);
                            if(!s.isEmpty())subscriptionPlan=s;
                        }
                        if(!subscriptionPlan.isEmpty())break;
                    }
                }
            }
            if(subscriptionActive==null){
                for(String k:new String[]{"isActive","is_active","active","hasSubscription","has_subscription",
                        "hasActiveSubscription","has_active_subscription","isSubscribed","is_subscribed","subscribed"}){
                    Object flag=obj.opt(k);
                    if(flag instanceof Boolean){
                        boolean on=(Boolean)flag;
                        subscriptionActive=on;
                        if(subscriptionStatus.isEmpty()){
                            subscriptionStatus=on?"Aktif":"Abonelik Yok";
                        }
                        break;
                    }
                }
            }
            for(String k:new String[]{"status","state","statusCode","status_code","subscriptionStatus","subscription_status"}){
                Object[] parsed=parseSubStatus(obj.opt(k));
                if(parsed!=null){
                    if(subscriptionActive==null)subscriptionActive=(Boolean)parsed[0];
                    if(subscriptionStatus.isEmpty() || "Aktif".equals(subscriptionStatus) || "Abonelik Yok".equals(subscriptionStatus)){
                        subscriptionStatus=(String)parsed[1];
                    }
                    break;
                }
            }
            if(subscriptionUntil.isEmpty()){
                for(String k:new String[]{"nextPaymentDatetime","next_payment_datetime",
                        "canceledDatetime","canceled_datetime",
                        "expiresAt","expires_at","endDate","end_date",
                        "validUntil","valid_until","activeUntil","active_until",
                        "nextBillingDate","next_billing_date","renewalDate","renewal_date",
                        "periodEnd","period_end","expiredAt","expired_at"}){
                    String d=formatDate(obj.opt(k));
                    if(!d.isEmpty()){subscriptionUntil=d;break;}
                }
            }
        }

        private void pickBestSubscription(JSONArray arr){
            if(arr==null)return;
            JSONObject activeCand=null,fallbackCand=null;
            int limit=Math.min(arr.length(),16);
            for(int i=0;i<limit;i++){
                JSONObject item=arr.optJSONObject(i);
                if(item==null)continue;
                if(fallbackCand==null)fallbackCand=item;
                Boolean act=null;
                for(String k:new String[]{"isActive","is_active","active"}){
                    Object f=item.opt(k);
                    if(f instanceof Boolean){act=(Boolean)f;break;}
                }
                if(act==null){
                    for(String k:new String[]{"status","state","statusCode","status_code"}){
                        Object[] parsed=parseSubStatus(item.opt(k));
                        if(parsed!=null){act=(Boolean)parsed[0];break;}
                    }
                }
                if(Boolean.TRUE.equals(act)){activeCand=item;break;}
            }
            JSONObject best=activeCand!=null?activeCand:fallbackCand;
            if(best!=null)mergeSubscriptionObj(best);
        }

        void mergeJson(Object root){
            List<JSONObject> nodes=new ArrayList<>();
            if(root instanceof JSONObject)nodes.add((JSONObject)root);
            Object unwrapped=data(root);
            if(unwrapped instanceof JSONObject && unwrapped!=root)nodes.add((JSONObject)unwrapped);
            int baseCount=nodes.size();
            for(int i=0;i<baseCount;i++){
                JSONObject base=nodes.get(i);
                for(String k:new String[]{"user","profile","account","user_data","userData"}){
                    JSONObject child=base.optJSONObject(k);
                    if(child!=null)nodes.add(child);
                }
            }
            for(JSONObject o:nodes){
                if(displayName.isEmpty()){
                    for(String k:new String[]{"displayName","display_name","fullName","full_name",
                            "name","nickname","username","preferred_username"}){
                        String s=cleanText(o.opt(k),64);
                        if(!s.isEmpty()){displayName=s;break;}
                    }
                    if(displayName.isEmpty()){
                        String first=cleanText(o.opt("firstName"),32);
                        if(first.isEmpty())first=cleanText(o.opt("first_name"),32);
                        String last=cleanText(o.opt("lastName"),32);
                        if(last.isEmpty())last=cleanText(o.opt("last_name"),32);
                        String full=(first+" "+last).trim();
                        if(!full.isEmpty())displayName=full;
                    }
                }
                if(email.isEmpty()){
                    for(String k:new String[]{"email","mail","userEmail","user_email"}){
                        String s=cleanText(o.opt(k),80);
                        if(s.contains("@")){email=s;break;}
                    }
                }
                if(country.isEmpty()){
                    for(String k:new String[]{"countryName","country_name","country",
                            "countryCode","country_code","region","locale"}){
                        String s=cleanText(o.opt(k),40);
                        if(!s.isEmpty()){country=s;break;}
                    }
                }
                if(avatarUrl.isEmpty()){
                    for(String k:new String[]{"avatar","avatarUrl","avatar_url",
                            "photo","photoUrl","photo_url","picture","pictureUrl","picture_url",
                            "profileImage","profile_image","profilePicture","profile_picture",
                            "image","imageUrl","image_url"}){
                        String u=Covers.validUrl(o.opt(k));
                        if(!u.isEmpty()){avatarUrl=u;break;}
                    }
                }
                mergeSubscriptionObj(o);
                for(String sk:new String[]{"activeSubscription","active_subscription","currentSubscription",
                        "current_subscription","subscription","membership","billing"}){
                    JSONObject sub=o.optJSONObject(sk);
                    if(sub!=null)mergeSubscriptionObj(sub);
                }
                for(String ak:new String[]{"subscriptions","items","results"}){
                    JSONArray arr=o.optJSONArray(ak);
                    if(arr!=null)pickBestSubscription(arr);
                }
            }
            if(unwrapped instanceof JSONArray)pickBestSubscription((JSONArray)unwrapped);
            else if(root instanceof JSONArray)pickBestSubscription((JSONArray)root);
        }
    }

    Profile fetchProfile(){
        Profile profile=Profile.fromJwt(field(login,"auth"));
        if(!signedIn()){profile.loaded=true;return profile;}
        for(String path:new String[]{"/api/v1/user","/api/v1/user/profile",
                "/api/v1/users/profile","/api/v1/auth/user","/api/v1/auth/me"}){
            try{
                Reply r=call(path,null);
                if(r.status==401 || r.status==403 || r.status==429)break;
                if(r.status==200 && r.json!=null){
                    profile.mergeJson(r.json);
                    break;
                }
            }catch(Exception ignored){}
        }
        if(profile.subscriptionActive==null || profile.subscriptionPlan.isEmpty() || profile.subscriptionUntil.isEmpty()){
            for(String path:new String[]{"/api/v1/payments/subscriptions/active",
                    "/api/v1/payments/subscriptions","/api/v1/billing/subscriptions",
                    "/api/v1/user/subscription","/api/v1/subscriptions/current"}){
                try{
                    Reply r=call(path,null);
                    if(r.status==401 || r.status==403 || r.status==429)break;
                    if(r.status==200 && r.json!=null){
                        profile.mergeJson(r.json);
                        if(profile.subscriptionActive!=null && !profile.subscriptionPlan.isEmpty() && !profile.subscriptionUntil.isEmpty())break;
                    }
                }catch(Exception ignored){}
            }
        }
        profile.loaded=true;
        return profile;
    }
}
