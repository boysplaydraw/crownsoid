#include <stdint.h>
#include <stdbool.h>
#include <stdio.h>
#include <errno.h>
#include <string.h>
#include <stdlib.h>
#include <SDL2/SDL.h>
#include <orbis/Sysmodule.h>
#include <orbis/UserService.h>
#include <orbis/SystemService.h>
#include <orbis/SaveData.h>
#include <orbis/Net.h>
#define sceSslTerm sdkUnspecifiedSslTerm
#include <orbis/Ssl.h>
#undef sceSslTerm
extern int sceSslTerm(int);
#undef M_PI
// The 0.5.4 SDK lists these two symbols without their argument types.
#define sceHttpSetAutoRedirect sdkUnspecifiedAutoRedirect
#define sceHttpSetRecvTimeOut sdkUnspecifiedRecvTimeout
#include <orbis/Http.h>
#undef sceHttpSetAutoRedirect
#undef sceHttpSetRecvTimeOut
extern int sceHttpSetAutoRedirect(int, int);
extern int sceHttpSetRecvTimeOut(int, uint32_t);
extern int sceRandomGetRandomNumber(void *, size_t);
#define STB_TRUETYPE_IMPLEMENTATION
#define STBTT_STATIC
#include <stb/stb_truetype.h>

static SDL_Window *window;
static SDL_Surface *surface;
static SDL_Renderer *renderer;
static SDL_Joystick *pad;
static stbtt_fontinfo font[2];
static int net_pool=-1, ssl=-1, http=-1, rng=-1, uid=-1;
static bool saves;
extern int32_t sceKernelRename(const char *,const char *);
extern int32_t sceKernelMkdir(const char *,int);
extern int32_t sceKernelChmod(const char *,int);
static int storage_error;
int storage_status(void){return storage_error;}
static int previous_axis=-1;
static SDL_atomic_t ui_stick_nav;
void ui_set_stick_nav(int enabled){SDL_AtomicSet(&ui_stick_nav,enabled?1:0);}
extern int crown_main(void);
extern int ps4_crypto_init(void);
// Rust uses panic=abort. Do not allow an unwind across this FFI boundary.
_Noreturn void rust_eh_personality(void){abort();}

int entropy_bytes(void *out, size_t n) {
    if (rng < 0 || !out) return -1;
    unsigned char *p = (unsigned char *)out;
    while (n > 0) {
        size_t chunk = n > 64 ? 64 : n;
        if (sceRandomGetRandomNumber(p, chunk) < 0) return -1;
        p += chunk;
        n -= chunk;
    }
    return 0;
}
int entropy(void *out) { return entropy_bytes(out, 16); }
uint32_t ticks(void) {return SDL_GetTicks();}
void pause_ms(int ms) { SDL_Delay(ms); }

static int network_init(void) {
    sceSysmoduleLoadModuleInternal(ORBIS_SYSMODULE_INTERNAL_NET);
    sceSysmoduleLoadModuleInternal(ORBIS_SYSMODULE_INTERNAL_HTTP);
    sceSysmoduleLoadModuleInternal(ORBIS_SYSMODULE_INTERNAL_SSL);
    sceNetInit();
    net_pool=sceNetPoolCreate("Crownsoid",2*1024*1024,0);
    if(net_pool<0)return -1;
    ssl=sceSslInit(1024*1024);
    if(ssl<0)return -1;
    http=sceHttpInit(net_pool,ssl,4*1024*1024);
    return http;
}

// Single persistent worker owns these buffers while busy is set.
#define MAX_REPLY (8*1024*1024)
static struct {
    char url[1024], authorization[16384], extra[16384], body[32768];
    unsigned char data[MAX_REPLY];
    int code,len,github,ping;
    SDL_atomic_t busy,done,stop;
    SDL_Thread *thread;
} job;

static int is_valid_boosteroid_host(const char *h) {
    if(!h || !*h)return 0;
    size_t len=strlen(h);
    const char *suf=".boosteroid.com";
    size_t slen=strlen(suf);
    if(len<=slen || len>253)return 0;
    for(size_t i=0;i<slen;i++){
        unsigned char a=(unsigned char)h[len-slen+i];
        unsigned char b=(unsigned char)suf[i];
        if(a>='A'&&a<='Z')a=(unsigned char)(a+32);
        if(a!=b)return 0;
    }
    int dot_prev=1;
    unsigned char prev=0;
    for(size_t i=0;i<len;i++){
        unsigned char c=(unsigned char)h[i];
        if(c=='.'){
            if(dot_prev || prev=='-')return 0;
            dot_prev=1;
        }else if((c>='a'&&c<='z')||(c>='A'&&c<='Z')||(c>='0'&&c<='9')||c=='-'){
            if(dot_prev && c=='-')return 0;
            dot_prev=0;
        }else{
            return 0;
        }
        prev=c;
    }
    return !dot_prev && prev!='-';
}

static int is_safe_api_path(const char *path, const char *prefix, size_t max_len) {
    if(!path || !prefix)return 0;
    size_t plen=strlen(prefix);
    size_t len=strlen(path);
    if(len<plen || len>max_len || strncmp(path,prefix,plen)!=0)return 0;
    if(strstr(path,"..")!=NULL)return 0;
    for(size_t i=0;i<len;i++){
        unsigned char c=(unsigned char)path[i];
        if(c<=0x20 || c==0x7f)return 0;
    }
    return 1;
}

extern int net_resolve(const char *host, uint32_t *out_ip_be);

static void run_ping_test_once(void) {
    job.code=0;
    job.len=0;
    char csv[1024];
    strncpy(csv,job.body,sizeof(csv)-1);
    csv[sizeof(csv)-1]=0;
    int off=snprintf((char*)job.data,MAX_REPLY,"[");
    int first=1,count=0;
    char *saveptr=NULL;
    char *tok=strtok_r(csv,",",&saveptr);
    while(tok && count<4){
        if(is_valid_boosteroid_host(tok)){
            count++;
            uint32_t ip=0;
            if(net_resolve(tok,&ip)==0 && ip!=0){
                uint32_t min_ms=0xffffffffu,max_ms=0,sum_ms=0;
                int ok=0;
                for(int s=0;s<3;s++){
                    int fd=sceNetSocket("crown-ping",ORBIS_NET_AF_INET,ORBIS_NET_SOCK_STREAM,0);
                    if(fd<0)continue;
                    OrbisNetSockaddr addr={0};
                    addr.len=sizeof(addr);
                    addr.sa_family=ORBIS_NET_AF_INET;
                    uint16_t p=sceNetHtons(443);
                    memcpy(addr.sa_data,&p,2);
                    memcpy(addr.sa_data+2,&ip,4);
                    uint32_t t0=ticks();
                    int rc=sceNetConnect(fd,&addr,sizeof(addr));
                    uint32_t dt=ticks()-t0;
                    sceNetSocketClose(fd);
                    if(rc>=0){
                        if(dt==0)dt=1;
                        if(dt<min_ms)min_ms=dt;
                        if(dt>max_ms)max_ms=dt;
                        sum_ms+=dt;
                        ok++;
                    }
                }
                if(ok>0 && off<MAX_REPLY-160){
                    uint32_t avg=sum_ms/(uint32_t)ok;
                    uint32_t jit=max_ms>=min_ms?max_ms-min_ms:0;
                    off+=snprintf((char*)job.data+off,MAX_REPLY-off,
                        "%s{\"host\":\"%s\",\"avg\":%u,\"min\":%u,\"jitter\":%u}",
                        first?"":",",tok,avg,min_ms,jit);
                    first=0;
                }
            }
        }
        tok=strtok_r(NULL,",",&saveptr);
    }
    if(off<MAX_REPLY-2){
        off+=snprintf((char*)job.data+off,MAX_REPLY-off,"]");
    }
    job.len=off;
    job.code=200;
    job.ping=0;
    memset(job.body,0,sizeof job.body);
}

static void run_ui_http_once(void) {
    int t=-1,c=-1,r=-1,code=0;
    job.code=job.len=0;
    if(http<0)goto finish;
    const char *ua=job.github?"Crownsoid-PS4/0.1.21":"Crownsoid/0.1 (compatible; BoosteroidAndroidTVClient tv.1.2.9)";
    t=sceHttpCreateTemplate(http,ua,ORBIS_HTTP_VERSION_1_1,0);
    if(t<0)goto finish;
    // Keep system TLS verification enabled, and never forward account headers.
    if(sceHttpSetAutoRedirect(t,0)<0)goto finish;
    sceHttpSetResolveTimeOut(t,6000000);
    sceHttpSetConnectTimeOut(t,10000000);
    sceHttpSetRecvTimeOut(t,15000000);
    sceHttpSetSendTimeOut(t,10000000);
    c=sceHttpCreateConnectionWithURL(t,job.url,0);
    if(c<0)goto finish;
    size_t n=job.github?0:strlen(job.body);
    r=sceHttpCreateRequestWithURL(c,n?ORBIS_METHOD_POST:ORBIS_METHOD_GET,job.url,n);
    if(r<0)goto finish;
    #define HEADER(k,v) do{if(sceHttpAddRequestHeader(r,k,v,0)<0)goto finish;}while(0)
    if(job.github){
        HEADER("Accept","application/vnd.github+json");
        HEADER("Accept-Encoding","identity");
    }else{
        HEADER("Accept","application/json");
        HEADER("Accept-Encoding","identity");
        HEADER("Content-Type","application/json");
        HEADER("Origin","https://cloud.boosteroid.com");
        HEADER("Device-Name","Crownsoid PS4");
        HEADER("Device-Uniq-Id","");
        HEADER("Nonce","0");
        HEADER("Cookie","boosteroid_entrypoint_source=1;boosteroid_entrypoint_page=1");
        if(job.authorization[0]) HEADER("Authorization",job.authorization);
        if(job.extra[0]) HEADER("Authorization-Data",job.extra);
    }
    if(sceHttpSendRequest(r,n?job.body:NULL,n)<0 || sceHttpGetStatusCode(r,&code)<0)goto finish;
    for(;;){
        if(job.len==MAX_REPLY)goto finish;
        int count=sceHttpReadData(r,job.data+job.len,MAX_REPLY-job.len);
        if(count<0)goto finish;
        if(!count)break;
        job.len+=count;
    }
    job.code=code;
finish:
    if(r>=0)sceHttpDeleteRequest(r);
    if(c>=0)sceHttpDeleteConnection(c);
    if(t>=0)sceHttpDeleteTemplate(t);
    job.github=0;
    job.ping=0;
    memset(job.authorization,0,sizeof job.authorization);
    memset(job.extra,0,sizeof job.extra);
    memset(job.body,0,sizeof job.body);
}

static int worker_loop(void *unused) {
    (void)unused;
    while(!SDL_AtomicGet(&job.stop)){
        if(!SDL_AtomicGet(&job.busy)){
            pause_ms(5);
            continue;
        }
        if(job.ping) run_ping_test_once();
        else run_ui_http_once();
        SDL_AtomicSet(&job.done,1);
        SDL_AtomicSet(&job.busy,0);
    }
    return 0;
}

int begin_request(const char *path,const char *auth,const char *extra,const char *body) {
    if(http<0)return -1;
    if(SDL_AtomicGet(&job.busy) || SDL_AtomicGet(&job.done))return -2;
    if(!is_safe_api_path(path,"/api/",900))return -3;
    if(strlen(auth)>=sizeof job.authorization || strlen(extra)>=sizeof job.extra
        || strlen(body)>=sizeof job.body || strpbrk(auth,"\r\n") || strpbrk(extra,"\r\n"))return -4;
    if(!job.thread){
        SDL_AtomicSet(&job.stop,0);
        job.thread=SDL_CreateThreadWithStackSize(worker_loop,"crown-http",512*1024,NULL);
        if(!job.thread)job.thread=SDL_CreateThread(worker_loop,"crown-http",NULL);
        if(!job.thread)return -5;
    }
    snprintf(job.url,sizeof job.url,"https://cloud.boosteroid.com%s",path);
    strcpy(job.authorization,auth);
    strcpy(job.extra,extra);
    strcpy(job.body,body);
    job.github=0;
    job.ping=0;
    job.code=job.len=0;
    SDL_AtomicSet(&job.done,0);
    SDL_AtomicSet(&job.busy,1);
    return 0;
}

int begin_update_check(void) {
    if(http<0)return -1;
    if(SDL_AtomicGet(&job.busy) || SDL_AtomicGet(&job.done))return -2;
    if(!job.thread){
        SDL_AtomicSet(&job.stop,0);
        job.thread=SDL_CreateThreadWithStackSize(worker_loop,"crown-http",512*1024,NULL);
        if(!job.thread)job.thread=SDL_CreateThread(worker_loop,"crown-http",NULL);
        if(!job.thread)return -5;
    }
    snprintf(job.url,sizeof job.url,"https://api.github.com/repos/boysplaydraw/crownsoid/releases?per_page=10");
    job.authorization[0]=0;
    job.extra[0]=0;
    job.body[0]=0;
    job.github=1;
    job.ping=0;
    job.code=job.len=0;
    SDL_AtomicSet(&job.done,0);
    SDL_AtomicSet(&job.busy,1);
    return 0;
}

int begin_ping_test(const char *hosts_csv) {
    if(net_pool<0 || !hosts_csv || strlen(hosts_csv)>1000)return -1;
    if(SDL_AtomicGet(&job.busy) || SDL_AtomicGet(&job.done))return -2;
    if(!job.thread){
        SDL_AtomicSet(&job.stop,0);
        job.thread=SDL_CreateThreadWithStackSize(worker_loop,"crown-http",512*1024,NULL);
        if(!job.thread)job.thread=SDL_CreateThread(worker_loop,"crown-http",NULL);
        if(!job.thread)return -5;
    }
    strncpy(job.body,hosts_csv,sizeof(job.body)-1);
    job.body[sizeof(job.body)-1]=0;
    job.authorization[0]=0;
    job.extra[0]=0;
    job.github=0;
    job.ping=1;
    job.code=job.len=0;
    SDL_AtomicSet(&job.done,0);
    SDL_AtomicSet(&job.busy,1);
    return 0;
}

int poll_request(const unsigned char **output,int *len) {
    if(!SDL_AtomicGet(&job.done))return -1;
    SDL_AtomicSet(&job.done,0);
    *output=job.data;
    *len=job.len;
    return job.code;
}
void forget_reply(void) {memset(job.data,0,job.len);job.len=0;}

// Thread-safe synchronous API request for streaming thread; never touches UI job slot.
int api_http_request(const char *path,const char *auth,const char *extra,const char *body,
                     unsigned char *out_buf,int out_cap,int *out_len) {
    if(http<0 || !path || !out_buf || out_cap<=0 || !out_len)return -1;
    *out_len=0;
    if(!is_safe_api_path(path,"/api/",900))return -2;
    const char *a=auth?auth:"";
    const char *e=extra?extra:"";
    const char *b=body?body:"";
    if(strpbrk(a,"\r\n") || strpbrk(e,"\r\n"))return -3;
    char url[1024];
    int ulen=snprintf(url,sizeof url,"https://cloud.boosteroid.com%s",path);
    if(ulen<=0 || ulen>=(int)sizeof url)return -4;

    int t=-1,c=-1,r=-1,code=0,got=0;
    size_t n=strlen(b);
    t=sceHttpCreateTemplate(http,"Crownsoid/0.1 (compatible; BoosteroidAndroidTVClient tv.1.2.9)",ORBIS_HTTP_VERSION_1_1,0);
    if(t<0){code=-10;goto done;}
    if(sceHttpSetAutoRedirect(t,0)<0){code=-11;goto done;}
    sceHttpSetResolveTimeOut(t,6000000);
    sceHttpSetConnectTimeOut(t,10000000);
    sceHttpSetRecvTimeOut(t,15000000);
    sceHttpSetSendTimeOut(t,10000000);
    c=sceHttpCreateConnectionWithURL(t,url,0);
    if(c<0){code=-12;goto done;}
    r=sceHttpCreateRequestWithURL(c,n?ORBIS_METHOD_POST:ORBIS_METHOD_GET,url,n);
    if(r<0){code=-13;goto done;}
    #define API_HDR(k,v) do{if(sceHttpAddRequestHeader(r,k,v,0)<0){code=-14;goto done;}}while(0)
    API_HDR("Accept","application/json");
    API_HDR("Accept-Encoding","identity");
    API_HDR("Content-Type","application/json");
    API_HDR("Origin","https://cloud.boosteroid.com");
    API_HDR("Device-Name","Crownsoid PS4");
    API_HDR("Device-Uniq-Id","");
    API_HDR("Nonce","0");
    API_HDR("Cookie","boosteroid_entrypoint_source=1;boosteroid_entrypoint_page=1");
    if(a[0]) API_HDR("Authorization",a);
    if(e[0]) API_HDR("Authorization-Data",e);
    #undef API_HDR
    if(sceHttpSendRequest(r,n?b:NULL,n)<0){code=-15;goto done;}
    if(sceHttpGetStatusCode(r,&code)<0){code=-16;goto done;}
    while(got<out_cap){
        int count=sceHttpReadData(r,out_buf+got,(size_t)(out_cap-got));
        if(count<0){code=-17;goto done;}
        if(!count)break;
        got+=count;
    }
    *out_len=got;
done:
    if(r>=0)sceHttpDeleteRequest(r);
    if(c>=0)sceHttpDeleteConnection(c);
    if(t>=0)sceHttpDeleteTemplate(t);
    return code;
}

static SDL_mutex *storage_guard;

static int storage_file_rw(const char *dir,int user_id,unsigned char *bytes,int len,int write_mode) {
    sceKernelMkdir(dir,0700);
    char path[128]={0},temp[128]={0};
    snprintf(path,sizeof path,"%s/session_%d.bin",dir,user_id);
    snprintf(temp,sizeof temp,"%s/session_%d.tmp",dir,user_id);
    if(write_mode){
        if(len==0){
            remove(path);
            remove(temp);
            storage_error=0;
            return 0;
        }
        FILE *fp=fopen(temp,"wb");
        if(!fp){storage_error=-3;return -1;}
        size_t wrote=fwrite(bytes,1,(size_t)len,fp);
        fflush(fp);
        int closed=fclose(fp);
        if(closed!=0 || wrote!=(size_t)len){
            remove(temp);
            storage_error=-4;
            return -1;
        }
        sceKernelChmod(temp,0600);
        if(sceKernelRename(temp,path)<0){
            remove(temp);
            storage_error=-5;
            return -1;
        }
        storage_error=0;
        return len;
    }else{
        FILE *fp=fopen(path,"rb");
        if(!fp){
            if(errno==ENOENT){storage_error=0;return 0;}
            storage_error=-6;
            return -1;
        }
        int rc=(int)fread(bytes,1,(size_t)len,fp);
        int bad=ferror(fp) || rc==len;
        fclose(fp);
        if(bad){storage_error=-7;return -1;}
        storage_error=0;
        return rc;
    }
}

// Try per-user PS4 SaveData first; on fake-signed GoldHEN PKGs where sceSaveDataMount2
// fails (e.g. 0x809F0008), fall back cleanly to /data/crownsoid (or /download0/crownsoid).
int storage(unsigned char *bytes,int len,int write_mode) {
    int current=-1;
    if(storage_guard) SDL_LockMutex(storage_guard);
    int rc=-1;
    int sd_err=sceUserServiceGetInitialUser(&current);
    // Never fall back to a shared user 0 or the previous user's credentials.
    if(sd_err<0 || current<0 || (uid>=0 && current!=uid)){
        storage_error=-8;
        goto finish;
    }
    uid=current;
    {
        if(!saves){
            sd_err=sceSaveDataInitialize3(0);
            saves=sd_err>=0;
        }
        OrbisSaveDataMount2 mount={0};
        union { OrbisSaveDataMountResult value; uint64_t space[8]; } result={0};
        OrbisSaveDataDirName name={"Crownsoid"};
        mount.userId=uid;
        mount.dirName=&name;
        mount.blocks=ORBIS_SAVE_DATA_BLOCKS_MIN2;
        mount.mountMode=ORBIS_SAVE_DATA_MOUNT_MODE_RDWR|ORBIS_SAVE_DATA_MOUNT_MODE_CREATE2;
        sd_err=sceSaveDataMount2(&mount,&result.value);
        if(sd_err>=0){
            saves=true;
            char path[96]={0},temp[96]={0};
            snprintf(path,sizeof path,"%s/session",result.value.mountPathName);
            snprintf(temp,sizeof temp,"%s/session.tmp",result.value.mountPathName);
            if(write_mode){
                if(len==0){
                    remove(path);
                    remove(temp);
                    rc=0;
                }else{
                    FILE *fp=fopen(temp,"wb");
                    if(fp){
                        size_t wrote=fwrite(bytes,1,(size_t)len,fp);
                        if(!fclose(fp) && wrote==(size_t)len && sceKernelRename(temp,path)>=0)rc=len;
                        else remove(temp);
                    }
                }
            }else{
                FILE *fp=fopen(path,"rb");
                if(fp){
                    rc=(int)fread(bytes,1,(size_t)len,fp);
                    if(ferror(fp) || rc==len)rc=-1;
                    fclose(fp);
                }else if(errno==ENOENT)rc=0;
            }
            OrbisSaveDataMountPoint point={0};
            memcpy(point.data,result.value.mountPathName,sizeof point.data);
            int um=sceSaveDataUmount(&point);
            if(um<0 && rc>=0)rc=-1;
        }
    }
    if(write_mode){
        if(len==0){
            storage_file_rw("/data/crownsoid",uid,bytes,0,1);
            storage_file_rw("/download0/crownsoid",uid,bytes,0,1);
            if(rc>=0){storage_error=0;goto finish;}
            rc=0;storage_error=0;goto finish;
        }
        if(rc==len){
            storage_error=0;
            goto finish;
        }
        rc=storage_file_rw("/data/crownsoid",uid,bytes,len,1);
        if(rc<0)rc=storage_file_rw("/download0/crownsoid",uid,bytes,len,1);
    }else{
        if(rc>0){
            storage_error=0;
            goto finish;
        }
        int f1=storage_file_rw("/data/crownsoid",uid,bytes,len,0);
        if(f1>0){rc=f1;storage_error=0;goto finish;}
        int f2=storage_file_rw("/download0/crownsoid",uid,bytes,len,0);
        if(f2>0){rc=f2;storage_error=0;goto finish;}
        if(rc==0 || f1==0 || f2==0){rc=0;storage_error=0;}
        else{rc=-1;}
    }
finish:
    if(storage_guard) SDL_UnlockMutex(storage_guard);
    return rc;
}

void rect(int x,int y,int w,int h,uint32_t rgb) {
    SDL_Rect box={x,y,w,h};
    SDL_SetRenderDrawColor(renderer,rgb>>16,rgb>>8,rgb,255);
    SDL_RenderFillRect(renderer,&box);
}

static inline void blend_px(uint32_t *dst,uint32_t rgb,int alpha) {
    if(alpha<=0)return;
    if(alpha>=255){*dst=0xff000000u|(rgb&0xffffffu);return;}
    uint32_t a=(uint32_t)alpha,ia=255u-a,bg=*dst;
    uint32_t rb=(((rgb&0xff00ffu)*a+(bg&0xff00ffu)*ia)>>8)&0xff00ffu;
    uint32_t g=(((rgb&0x00ff00u)*a+(bg&0x00ff00u)*ia)>>8)&0x00ff00u;
    *dst=0xff000000u|rb|g;
}

static inline int corner_inside(int dx,int dy,int r) {
    return dx*dx+dy*dy<=r*r;
}

void rrect(int x,int y,int w,int h,int radius,uint32_t rgb,int alpha) {
    if(!surface || w<=0 || h<=0 || alpha<=0)return;
    if(alpha>255)alpha=255;
    if(radius<0)radius=0;
    if(radius>w/2)radius=w/2;
    if(radius>h/2)radius=h/2;
    int y0=y<0?0:y, y1=(y+h)>surface->h?surface->h:(y+h);
    int x0=x<0?0:x, x1=(x+w)>surface->w?surface->w:(x+w);
    int r2=radius*radius;
    for(int py=y0;py<y1;py++){
        uint32_t *line=(uint32_t*)((uint8_t*)surface->pixels+py*surface->pitch);
        int ry=py-y;
        int cy=-1;
        if(ry<radius)cy=radius-1-ry;
        else if(ry>=h-radius)cy=ry-(h-radius);
        if(cy<0){
            for(int px=x0;px<x1;px++)blend_px(&line[px],rgb,alpha);
        }else{
            int cy2=cy*cy;
            for(int px=x0;px<x1;px++){
                int rx=px-x;
                int cx=-1;
                if(rx<radius)cx=radius-1-rx;
                else if(rx>=w-radius)cx=rx-(w-radius);
                if(cx<0 || cx*cx+cy2<=r2)blend_px(&line[px],rgb,alpha);
            }
        }
    }
}

void rrect_border(int x,int y,int w,int h,int radius,uint32_t rgb,int alpha) {
    if(!surface || w<=2 || h<=2 || alpha<=0)return;
    if(alpha>255)alpha=255;
    if(radius<0)radius=0;
    if(radius>w/2)radius=w/2;
    if(radius>h/2)radius=h/2;
    int y0=y<0?0:y, y1=(y+h)>surface->h?surface->h:(y+h);
    int x0=x<0?0:x, x1=(x+w)>surface->w?surface->w:(x+w);
    int r_out2=radius*radius;
    int r_in=radius>0?radius-1:0;
    int r_in2=r_in*r_in;
    for(int py=y0;py<y1;py++){
        uint32_t *line=(uint32_t*)((uint8_t*)surface->pixels+py*surface->pitch);
        int ry=py-y;
        int cy=-1;
        if(ry<radius)cy=radius-1-ry;
        else if(ry>=h-radius)cy=ry-(h-radius);
        if(ry==0 || ry==h-1){
            for(int px=x0;px<x1;px++){
                int rx=px-x;
                int cx=-1;
                if(rx<radius)cx=radius-1-rx;
                else if(rx>=w-radius)cx=rx-(w-radius);
                if(cx<0 || cx*cx+(cy>=0?cy*cy:0)<=r_out2)blend_px(&line[px],rgb,alpha);
            }
        }else if(cy<0){
            if(x>=0 && x<surface->w)blend_px(&line[x],rgb,alpha);
            if(x+w-1>=0 && x+w-1<surface->w)blend_px(&line[x+w-1],rgb,alpha);
        }else{
            int cy2=cy*cy;
            for(int px=x0;px<x1;px++){
                int rx=px-x;
                int cx=-1;
                if(rx<radius)cx=radius-1-rx;
                else if(rx>=w-radius)cx=rx-(w-radius);
                if(cx<0){
                    continue;
                }
                int d2=cx*cx+cy2;
                if(d2<=r_out2 && (d2>r_in2 || rx==0 || rx==w-1)){
                    blend_px(&line[px],rgb,alpha);
                }
            }
        }
    }
}

void circle_fill(int cx,int cy,int r,uint32_t rgb,int alpha) {
    if(!surface || r<=0 || alpha<=0)return;
    if(alpha>255)alpha=255;
    int r2=r*r;
    int y0=cy-r<0?0:cy-r, y1=cy+r+1>surface->h?surface->h:cy+r+1;
    int x0=cx-r<0?0:cx-r, x1=cx+r+1>surface->w?surface->w:cx+r+1;
    for(int py=y0;py<y1;py++){
        uint32_t *line=(uint32_t*)((uint8_t*)surface->pixels+py*surface->pitch);
        int dy=py-cy, dy2=dy*dy;
        for(int px=x0;px<x1;px++){
            int dx=px-cx;
            if(dx*dx+dy2<=r2)blend_px(&line[px],rgb,alpha);
        }
    }
}

static void fill_tri(float x0,float y0,float x1,float y1,float x2,float y2,uint32_t rgb) {
    if(!surface)return;
    float miny=y0<y1?(y0<y2?y0:y2):(y1<y2?y1:y2);
    float maxy=y0>y1?(y0>y2?y0:y2):(y1>y2?y1:y2);
    float minx=x0<x1?(x0<x2?x0:x2):(x1<x2?x1:x2);
    float maxx=x0>x1?(x0>x2?x0:x2):(x1>x2?x1:x2);
    int iy0=(int)miny; if(iy0<0)iy0=0;
    int iy1=(int)maxy+1; if(iy1>surface->h)iy1=surface->h;
    int ix0=(int)minx; if(ix0<0)ix0=0;
    int ix1=(int)maxx+1; if(ix1>surface->w)ix1=surface->w;
    float area=(x1-x0)*(y2-y0)-(y1-y0)*(x2-x0);
    if(area==0.0f)return;
    float sign=area>0.0f?1.0f:-1.0f;
    for(int py=iy0;py<iy1;py++){
        uint32_t *line=(uint32_t*)((uint8_t*)surface->pixels+py*surface->pitch);
        float fy=py+0.5f;
        for(int px=ix0;px<ix1;px++){
            float fx=px+0.5f;
            float e0=((x1-x0)*(fy-y0)-(y1-y0)*(fx-x0))*sign;
            float e1=((x2-x1)*(fy-y1)-(y2-y1)*(fx-x1))*sign;
            float e2=((x0-x2)*(fy-y2)-(y0-y2)*(fx-x2))*sign;
            if(e0>=0.0f && e1>=0.0f && e2>=0.0f)line[px]=0xff000000u|(rgb&0xffffffu);
        }
    }
}

void crown_logo(int x,int y,int size,uint32_t rgb) {
    if(size<8)return;
    float s=(float)size;
    float bx=(float)x, by=(float)y;
    /* Crown body matching Crownsoid mint mark in preview.png / legacy SVG. */
    float lx=bx+s*0.14f, rx=bx+s*0.86f, bot=by+s*0.72f;
    float mid_y=by+s*0.50f;
    fill_tri(bx+s*0.06f,by+s*0.26f, lx,bot, bx+s*0.36f,mid_y, rgb);
    fill_tri(bx+s*0.50f,by+s*0.12f, bx+s*0.27f,bot, bx+s*0.73f,bot, rgb);
    fill_tri(bx+s*0.94f,by+s*0.26f, bx+s*0.64f,mid_y, rx,bot, rgb);
    rrect(x+(int)(s*0.14f),y+(int)(s*0.48f),(int)(s*0.72f),(int)(s*0.25f),2,rgb,255);
    rrect(x+(int)(s*0.16f),y+(int)(s*0.79f),(int)(s*0.68f),(int)(s*0.10f),2,rgb,255);
}

int text_width(int size,int bold,const uint32_t *str,int count) {
    if(!str || count<=0)return 0;
    stbtt_fontinfo *f=&font[bold?1:0];
    float scale=stbtt_ScaleForPixelHeight(f,(float)size);
    float total=0.0f;
    for(int i=0;i<count;i++){
        int advance=0,bearing=0;
        stbtt_GetCodepointHMetrics(f,(int)str[i],&advance,&bearing);
        total+=(float)(int)(advance*scale+0.5f);
    }
    return (int)total;
}

int init_fonts(const unsigned char *regular,const unsigned char *bold) {
    return stbtt_InitFont(font,regular,0) && stbtt_InitFont(font+1,bold,0);
}

void text_run(int x,int y,int size,int bold,int max_width,uint32_t rgb,const uint32_t *str,int count){
    stbtt_fontinfo *f=&font[bold];
    float scale=stbtt_ScaleForPixelHeight(f,size);
    int asc,desc,gap;
    stbtt_GetFontVMetrics(f,&asc,&desc,&gap);
    int baseline=y+(int)(asc*scale),limit=x+max_width;
    for(int i=0;i<count;i++){
        int advance,bearing,w,h,x0,y0;
        stbtt_GetCodepointHMetrics(f,str[i],&advance,&bearing);
        if(x+(int)(advance*scale)>limit)break;
        unsigned char *bitmap=stbtt_GetCodepointBitmap(f,scale,scale,str[i],&w,&h,&x0,&y0);
        if(bitmap){
            for(int row=0;row<h;row++){
                int dy=baseline+y0+row;
                if(dy<0 || dy>=surface->h)continue;
                uint32_t *line=(uint32_t*)((uint8_t*)surface->pixels+dy*surface->pitch);
                for(int col=0;col<w;col++){
                    int dx=x+x0+col;
                    if(dx<0 || dx>=surface->w)continue;
                    uint32_t a=bitmap[row*w+col],bg=line[dx];
                    if(!a)continue;
                    uint32_t rb=(((rgb&0xff00ff)*a+(bg&0xff00ff)*(255-a))>>8)&0xff00ff;
                    uint32_t g=(((rgb&0x00ff00)*a+(bg&0x00ff00)*(255-a))>>8)&0x00ff00;
                    line[dx]=0xff000000|rb|g;
                }
            }
            stbtt_FreeBitmap(bitmap,NULL);
        }
        x+=(int)(advance*scale+0.5f);
    }
}

extern void ps4_hwdec_frame_done(void);
extern void ps4_hwdec_poll_submit(void);
void present(void){ps4_hwdec_frame_done();SDL_UpdateWindowSurface(window);}
#include "net_ps4.c"
#include "hid_ps4.c"
#include "covers_ps4.c"
#include "media.c"
int event(void){
    ps4_hwdec_poll_submit();
    SDL_Event ev;
    while(SDL_PollEvent(&ev)){
        if(ev.type==SDL_QUIT)return 100;
        if(ev.type==SDL_JOYBUTTONDOWN)return ev.jbutton.button;
        if(ev.type==SDL_KEYDOWN){
            switch(ev.key.keysym.sym){
                case SDLK_RETURN:return 0;
                case SDLK_ESCAPE:return 1;
                case SDLK_UP:return 13;
                case SDLK_DOWN:return 14;
                case SDLK_LEFT:return 15;
                case SDLK_RIGHT:return 16;
                case SDLK_r:return 3;
                case SDLK_BACKSPACE:return 2;
                case SDLK_TAB:return 4;
                case SDLK_F10:return 200;
            }
        }
        // The PS4 SDL driver also emits buttons 13..16 for the same D-pad press.
        if(ev.type==SDL_JOYHATMOTION && (!pad || SDL_JoystickNumButtons(pad)<17)){
            switch(ev.jhat.value){
                case SDL_HAT_UP:return 13; case SDL_HAT_DOWN:return 14;
                case SDL_HAT_LEFT:return 15; case SDL_HAT_RIGHT:return 16;
            }
        }
    }
    if(pad && !SDL_JoystickGetAttached(pad)){SDL_JoystickClose(pad);pad=NULL;}
    if(!pad && SDL_NumJoysticks()>0)pad=SDL_JoystickOpen(0);
    if(pad && !player && SDL_AtomicGet(&ui_stick_nav)!=0){
        static uint32_t next;
        int x=SDL_JoystickGetAxis(pad,0), y=SDL_JoystickGetAxis(pad,1);
        int d=x<-25000?15:x>25000?16:y<-25000?13:y>25000?14:-1;
        uint32_t now=SDL_GetTicks();
        if(d>=0 && (d!=previous_axis || (int32_t)(now-next)>=0)){
            next=now+(d==previous_axis?135:340);
            previous_axis=d;
            return d;
        }
        previous_axis=d;
    }
    if(!player){
        int hk=hid_menu_event();
        if(hk>=0)return hk;
    }
    return -1;
}

int main(int argc,char **argv){
    if(SDL_Init(SDL_INIT_VIDEO|SDL_INIT_JOYSTICK|SDL_INIT_TIMER)!=0)return 1;
    window=SDL_CreateWindow("Crownsoid",SDL_WINDOWPOS_UNDEFINED,SDL_WINDOWPOS_UNDEFINED,1920,1080,0);
    if(!window || !(surface=SDL_GetWindowSurface(window)) || surface->format->BytesPerPixel!=4)return 2;
    renderer=SDL_CreateSoftwareRenderer(surface);
    if(!renderer)return 3;
    rng=sceSysmoduleLoadModule(ORBIS_SYSMODULE_RANDOM);
    ps4_crypto_init();
    sceSysmoduleLoadModuleInternal(ORBIS_SYSMODULE_INTERNAL_SAVE_DATA);
    sceUserServiceInitialize(NULL);
    sceUserServiceGetInitialUser(&uid);
    storage_guard=SDL_CreateMutex();
    SDL_AtomicSet(&ui_stick_nav,1);
    hid_init();
    network_init();
    cover_init();
    int rc=crown_main();
    if(player){play_stop(0);while(!play_poll()){ps4_hwdec_poll_submit();pause_ms(10);}}
    SDL_AtomicSet(&job.stop,1);
    if(job.thread){SDL_WaitThread(job.thread,NULL);job.thread=NULL;}
    cover_shutdown();
    hid_shutdown();
    if(http>=0)sceHttpTerm(http);
    if(ssl>=0)sceSslTerm(ssl);
    if(net_pool>=0)sceNetPoolDestroy(net_pool);
    sceSystemServiceLoadExec("exit",NULL);
    return rc;
}
