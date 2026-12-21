package dev.crownsoid;

import java.net.InetAddress;
import java.net.InetSocketAddress;
import java.net.Socket;
import java.util.*;
import org.json.*;

final class SpeedTest {
    private static final String DEFAULT_HOST="cloud.boosteroid.com";
    private static final int DEFAULT_PORT=443;
    private static final int SAMPLES=3;
    private static final int CONNECT_TIMEOUT_MS=2500;
    private static final int MAX_GATEWAYS=6;

    static final class Gateway {
        final String label,host;
        final int port;
        Gateway(String label,String host,int port){
            this.label=label;this.host=host;this.port=port;
        }
    }

    static final class Result {
        final String label,host;
        final int avgMs,minMs,jitterMs;
        Result(String label,String host,int avgMs,int minMs,int jitterMs){
            this.label=label;this.host=host;this.avgMs=avgMs;this.minMs=minMs;this.jitterMs=jitterMs;
        }
    }

    static final class Report {
        final List<Result> servers;
        final Result best;
        final String quality,recommended;
        Report(List<Result> servers,Result best,String quality,String recommended){
            this.servers=servers;this.best=best;this.quality=quality;this.recommended=recommended;
        }
    }

    static boolean isBoosteroidHost(String raw){
        if(raw==null)return false;
        String h=raw.trim().toLowerCase(Locale.ROOT);
        if(h.isEmpty() || h.length()>253 || !h.endsWith(".boosteroid.com"))return false;
        return h.matches("^([a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?\\.)+boosteroid\\.com$");
    }

    private static Gateway extractGateway(String raw,JSONObject entry){
        if(raw==null)return null;
        String s=raw.trim().replaceFirst("(?i)^(https?|wss?)://","");
        int slash=s.indexOf('/');
        if(slash>=0)s=s.substring(0,slash);
        int q=s.indexOf('?');
        if(q>=0)s=s.substring(0,q);
        int hash=s.indexOf('#');
        if(hash>=0)s=s.substring(0,hash);
        if(s.isEmpty() || s.contains("@"))return null;
        String host=s;
        int port=DEFAULT_PORT;
        int colon=s.lastIndexOf(':');
        if(colon>0){
            host=s.substring(0,colon);
            try{
                port=Integer.parseInt(s.substring(colon+1));
                if(port<1 || port>65535)return null;
            }catch(NumberFormatException e){return null;}
        }
        host=host.toLowerCase(Locale.ROOT);
        if(!isBoosteroidHost(host))return null;
        String label="";
        if(entry!=null){
            label=Cloud.field(entry,"name","location","city","region","country");
        }
        if(label.isEmpty()){
            label=host.endsWith(".boosteroid.com")?host.substring(0,host.length()-".boosteroid.com".length()):host;
        }else if(label.length()>36){
            label=label.substring(0,36);
        }
        return new Gateway(label,host,port);
    }

    static List<Gateway> parseGateways(Object json){
        List<Gateway> out=new ArrayList<>();
        collectGateways(json,out,6);
        return out;
    }

    private static void addUnique(List<Gateway> out,Gateway g){
        if(g==null || out.size()>=MAX_GATEWAYS)return;
        for(Gateway old:out)if(old.host.equals(g.host) && old.port==g.port)return;
        out.add(g);
    }

    private static void collectGateways(Object val,List<Gateway> out,int depth){
        if(depth<=0 || val==null || out.size()>=MAX_GATEWAYS)return;
        if(val instanceof JSONArray){
            JSONArray arr=(JSONArray)val;
            for(int i=0;i<arr.length();i++)collectGateways(arr.opt(i),out,depth-1);
            return;
        }
        if(val instanceof String){
            addUnique(out,extractGateway((String)val,null));
            return;
        }
        if(val instanceof JSONObject){
            JSONObject obj=(JSONObject)val;
            for(String key:new String[]{"url","address","host","hostname","domain","gateway","gw"}){
                String s=obj.optString(key,"");
                if(!s.isEmpty()){
                    Gateway g=extractGateway(s,obj);
                    if(g!=null){addUnique(out,g);break;}
                }
            }
            for(String key:new String[]{"data","gateways","items","results","gateway","gw"}){
                Object child=obj.opt(key);
                if(child instanceof JSONArray || child instanceof JSONObject)
                    collectGateways(child,out,depth-1);
            }
        }
    }

    static String[] qualityForMs(int avgMs){
        if(avgMs<30)return new String[]{"Mükemmel","1080p/4K 60-120 FPS"};
        if(avgMs<=60)return new String[]{"İyi","1080p 60 FPS"};
        if(avgMs<=100)return new String[]{"Orta","720p/1080p 30-60 FPS"};
        return new String[]{"Yüksek gecikme","720p 30 FPS / düşük bitrate"};
    }

    private static Result probe(Gateway gw){
        try{
            InetAddress addr=InetAddress.getByName(gw.host);
            int min=Integer.MAX_VALUE,max=0,sum=0,ok=0;
            for(int i=0;i<SAMPLES;i++){
                long t0=System.nanoTime();
                try(Socket s=new Socket()){
                    s.connect(new InetSocketAddress(addr,gw.port),CONNECT_TIMEOUT_MS);
                    int ms=Math.max(1,(int)((System.nanoTime()-t0)/1_000_000L));
                    min=Math.min(min,ms);
                    max=Math.max(max,ms);
                    sum+=ms;
                    ok++;
                }catch(Exception ignored){}
            }
            if(ok==0)return null;
            return new Result(gw.label,gw.host,sum/ok,min,Math.max(0,max-min));
        }catch(Exception e){
            return null;
        }
    }

    static Report run(Cloud cloud){
        List<Gateway> gateways=new ArrayList<>();
        if(cloud!=null && cloud.signedIn()){
            try{
                gateways=parseGateways(cloud.get("/api/v1/streaming/gateways"));
            }catch(Exception ignored){}
        }
        if(gateways.isEmpty()){
            gateways.add(new Gateway("Boosteroid Bulut",DEFAULT_HOST,DEFAULT_PORT));
        }
        List<Result> results=new ArrayList<>();
        for(Gateway gw:gateways){
            Result r=probe(gw);
            if(r!=null)results.add(r);
        }
        results.sort(Comparator.comparingInt(r->r.avgMs));
        Result best=results.isEmpty()?null:results.get(0);
        String[] tier=best!=null?qualityForMs(best.avgMs):new String[]{"Ulaşılamadı","-"};
        return new Report(results,best,tier[0],tier[1]);
    }
}
