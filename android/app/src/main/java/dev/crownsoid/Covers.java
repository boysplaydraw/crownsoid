package dev.crownsoid;

import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.util.LruCache;
import android.widget.ImageView;
import org.json.*;
import java.io.*;
import java.net.URL;
import javax.net.ssl.HttpsURLConnection;
import java.util.concurrent.*;

final class Covers {
    private static final String[] KEYS={"cover","coverUrl","cover_url","poster","posterUrl","poster_url",
        "image","imageUrl","image_url","thumbnail","banner","backgroundImage","background","media","images","assets","icon","logo"};
    static String find(JSONObject game){
        for(String key:KEYS){
            String url=value(game.opt(key),0);
            if(!url.isEmpty())return url;
        }
        return "";
    }
    static boolean isPublicHost(String host){
        if(host==null)return false;
        String h=host.trim().toLowerCase(java.util.Locale.ROOT);
        if(h.isEmpty() || h.length()>253 || !h.contains(".") || h.contains(".."))return false;
        if(h.equals("localhost") || h.endsWith(".localhost") || h.endsWith(".local") || h.endsWith(".internal"))return false;
        if(h.matches("[0-9.]+") || h.contains(":"))return false;
        return h.matches("([a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?\\.)+[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?");
    }
    static String validUrl(Object obj){
        return value(obj,0);
    }
    private static String value(Object obj,int depth){
        if(depth>3)return "";
        if(obj instanceof String){
            String s=((String)obj).trim();
            if(s.startsWith("//"))s="https:"+s;
            else if(s.startsWith("/"))s="https://cloud.boosteroid.com"+s;
            if(!s.startsWith("https://") || s.length()>=4096)return "";
            for(int i=0;i<s.length();i++){char c=s.charAt(i);if(c<=0x20 || c==0x7f)return "";}
            try{
                URL parsed=new URL(s);
                if(parsed.getUserInfo()!=null || !isPublicHost(parsed.getHost()))return "";
                return s;
            }catch(Exception bad){return "";}
        }
        if(obj instanceof JSONObject){
            for(String key:new String[]{"url","src","imageUrl","cover","poster","medium","large","original","image","path"}){
                String s=value(((JSONObject)obj).opt(key),depth+1);
                if(!s.isEmpty())return s;
            }
        }else if(obj instanceof JSONArray){
            JSONArray a=(JSONArray)obj;
            for(int i=0;i<Math.min(16,a.length());i++){
                String s=value(a.opt(i),depth+1);
                if(!s.isEmpty())return s;
            }
        }
        return "";
    }
    private final LruCache<String,Bitmap> cache=new LruCache<String,Bitmap>(12*1024*1024){
        protected int sizeOf(String key,Bitmap b){return b.getAllocationByteCount();}
    };
    private final ThreadPoolExecutor pool=new ThreadPoolExecutor(3,3,15,TimeUnit.SECONDS,
        new ArrayBlockingQueue<>(32),new ThreadPoolExecutor.DiscardOldestPolicy());
    void clearCache(){cache.evictAll();}
    void close(){pool.shutdownNow();cache.evictAll();}
    void bind(ImageView view,String url){
        view.setTag(url);
        Bitmap cached=cache.get(url);
        view.setImageBitmap(cached);
        if(cached!=null || url.isEmpty())return;
        pool.execute(()->{
            if(pool.isShutdown())return;
            try{
                Bitmap b=cache.get(url);
                if(b==null)b=download(url);
                if(b==null || pool.isShutdown())return;
                cache.put(url,b);
                final Bitmap loaded=b;
                view.post(()->{
                    if(!pool.isShutdown() && url.equals(view.getTag()))view.setImageBitmap(loaded);
                });
            }catch(IOException | RuntimeException ignored){}
        });
    }
    private static Bitmap download(String url)throws IOException{
        URL parsed=new URL(url);
        if(!"https".equalsIgnoreCase(parsed.getProtocol()) || parsed.getUserInfo()!=null || !isPublicHost(parsed.getHost()))return null;
        HttpsURLConnection c=(HttpsURLConnection)parsed.openConnection();
        c.setInstanceFollowRedirects(false);
        c.setConnectTimeout(5000);c.setReadTimeout(7000);
        c.setRequestProperty("Accept","image/webp,image/jpeg,image/png");
        try{
            if(c.getResponseCode()!=200 || c.getContentLength()>4194304)return null;
            try(InputStream in=c.getInputStream();ByteArrayOutputStream out=new ByteArrayOutputStream()){
                byte[] buf=new byte[16384];
                for(int n;(n=in.read(buf))!=-1;){
                    if(out.size()+n>4194304 || Thread.currentThread().isInterrupted())return null;
                    out.write(buf,0,n);
                }
                byte[] bytes=out.toByteArray();
                BitmapFactory.Options opt=new BitmapFactory.Options();
                opt.inJustDecodeBounds=true;
                BitmapFactory.decodeByteArray(bytes,0,bytes.length,opt);
                if(opt.outWidth<=0 || opt.outHeight<=0 || Math.max(opt.outWidth,opt.outHeight)>8192)return null;
                opt.inJustDecodeBounds=false;
                opt.inSampleSize=1;
                while(Math.max(opt.outWidth,opt.outHeight)/opt.inSampleSize>640)opt.inSampleSize*=2;
                return BitmapFactory.decodeByteArray(bytes,0,bytes.length,opt);
            }
        }finally{c.disconnect();}
    }
}
