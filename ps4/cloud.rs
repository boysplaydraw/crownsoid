use super::*;
use core::sync::atomic::{AtomicU32, Ordering};

// Share the account API cooldown across UI navigation, QR login and streaming jobs.
pub const LIMITED: &str = "HTTP 429 • İstek sınırı. Beş dakika bekleyip tekrar dene.";
const BACKOFF_MS: u32 = 300_000;
pub struct Cooldown(AtomicU32);
pub static API_LIMIT: Cooldown = Cooldown(AtomicU32::new(0));
impl Cooldown {
    pub fn start(&self, now:u32) {
        self.0.store(now.wrapping_add(BACKOFF_MS).max(1), Ordering::Relaxed);
    }
    pub fn active(&self, now:u32) -> bool {
        let end = self.0.load(Ordering::Relaxed);
        if end == 0 { return false; }
        if (1..=BACKOFF_MS+1).contains(&end.wrapping_sub(now)) { return true; }
        let _ = self.0.compare_exchange(end,0,Ordering::Relaxed,Ordering::Relaxed);
        false
    }
}

pub fn retry_stream(error: &str) -> bool {
    !["HTTP 4", "WS 1008", "reddetti"].iter().any(|s|error.contains(s))
}
pub const ACTIVE:&str="/api/v1/streaming/user/active-sessions";
pub const LIVE:&str="/api/v1/streaming/user/last-session/live";
pub const CHECK:&str="Açık oyun doğrulanamadı. Yeni oturum başlatılmadı.";
pub const CHANGED:&str="Açık oyun değişti. Kütüphaneyi yenileyip tekrar dene.";
pub const MULTIPLE:&str="Birden fazla açık oyun var. Boosteroid üzerinden kontrol et.";
pub type R<T>=Result<T,&'static str>;
#[derive(Clone,Debug,PartialEq,Default)]
pub struct Active{pub app:u64,pub sid:String,pub name:String}
fn valid(s:&str)->bool{
    !s.is_empty()&&s.len()<=512&&s.bytes().all(|b|b.is_ascii_alphanumeric()||b"._-".contains(&b))
}
fn state(v:&Value)->String{field(v,&["status","sessionStatus","state","stage"]).to_ascii_uppercase()}
pub fn ended(s:&str)->bool{matches!(s,"END"|"ENDED"|"FINISHED"|"TERMINATED"|"TIMEOUT"|"EXPIRED"|"FAILED"|"ERROR"|"CANCELLED"|"CANCELED"|"CLOSED"|"STOPPED"|"INACTIVE"|"OFFLINE"|"DEALLOCATED")}
fn queued(s:&str)->bool{matches!(s,"EN"|"QUEUE"|"QUEUED"|"WAIT"|"WAITING"|"PENDING"|"INIT"|"INITIALIZING"|"STARTING"|"CREATING"|"NEW")}
fn app(v:&Value)->u64{
    let id=num(v,&["appId","applicationId","gameId","app_id","application_id"]);
    if id!=0{return id}
    ["application","app","game"].iter().map(|k|num(&v[*k],&["appId","applicationId","id"])).find(|n|*n!=0).unwrap_or(0)
}
fn sid(v:&Value)->String{
    for k in ["sessionId","sessionID","sid","session_id"]{
        if let Some(x)=v.get(k){
            if let Some(n)=x.as_u64(){return n.to_string()}
            if let Some(s)=x.as_str(){
                let t=s.trim();
                if !t.is_empty(){return t.into()}
            }
        }
    }
    let raw=field(v,&["queryString","query","sessionQuery","streamingUrl","redirectUrl","url"]);
    if !raw.is_empty(){
        let q=raw.split_once('?').map_or(raw,|x|x.1);
        for (k,s) in q.split('&').filter_map(|p|p.split_once('=')){
            if k.eq_ignore_ascii_case("sessionId")||k=="session"{
                let t=s.trim();
                if !t.is_empty(){return t.into()}
            }
        }
    }
    String::new()
}
pub fn merge(a:&mut Option<Active>,b:Active)->R<()>{
    if let Some(a)=a{
        if a.sid!=b.sid||a.app!=0&&b.app!=0&&a.app!=b.app{return Err(MULTIPLE)}
        if a.app==0{a.app=b.app}
        if a.name.is_empty(){a.name=b.name}
    }else{*a=Some(b)}
    Ok(())
}
pub fn active(v:&Value)->R<Option<Active>>{
    fn collect(v:&Value,parent:u64,name:&str,out:&mut Option<Active>,depth:u8)->R<()>{
        if depth==0{return Err(CHECK)}
        if v.is_null(){return Ok(())}
        if let Some(list)=v.as_array(){for item in list{collect(item,parent,name,out,depth-1)?}return Ok(())}
        if !v.is_object(){return Err(CHECK)}
        let status=state(v);
        if ended(&status)||queued(&status){return Ok(())}
        let mut game=app(v);if game==0{game=parent}
        let mut title=field(v,&["appName","applicationName","gameName"]);
        for key in ["application","app","game"]{if title.is_empty(){title=field(&v[key],&["name","title"])}}
        if title.is_empty(){title=name}
        let id=sid(v);
        if !id.is_empty(){
            if !valid(&id){return Err(CHECK)}
            return merge(out,Active{app:game,sid:id,name:title.chars().take(120).collect()})
        }
        if let Some(o)=v.as_object(){if o.is_empty(){return Ok(())}}
        for k in ["data","activeSessions","sessions","session","activeSession","lastSession","items","results","live"]{
            if let Some(child)=v.get(k){collect(child,game,title,out,depth-1)?}
        }
        Ok(())
    }
    let mut out=None;collect(v,0,"",&mut out,9)?;Ok(out)
}
pub fn app_id(v:&Value)->u64{app(v)}
pub fn current_raw(mut call:impl FnMut(&str)->R<(i32,Value)>)->R<Option<Active>>{
    let mut found=None;
    let mut available=false;
    let mut active_missing=false;
    for path in [ACTIVE,LIVE]{
        let (code,v)=call(path)?;
        match code{
            204=>available=true,
            401=>return Err(DENIED),
            404=>{
                if path==ACTIVE{active_missing=true;}
                else{available|=active_missing;}
            }
            200..=299=>{
                available=true;
                if !v.is_null(){
                    match active(&v){
                        Ok(Some(a))=>merge(&mut found,a)?,
                        Ok(None)=>{}
                        Err(MULTIPLE)=>return Err(MULTIPLE),
                        Err(_)=>{}
                    }
                }
            }
            _=>continue
        }
    }
    if !available{return Err(CHECK)}
    Ok(found)
}
pub fn current(call:impl FnMut(&str)->R<(i32,Value)>)->R<Option<Active>>{
    let found=current_raw(call)?;
    if found.as_ref().is_some_and(|a|a.app==0){return Err(CHECK)}
    Ok(found)
}
pub fn is_details_closed(code:i32,v:&Value)->bool{
    if matches!(code,400|404|410|422){return true}
    if code==200{
        let d=data(v);
        if d.is_null() || d.as_object().is_some_and(|o|o.is_empty()){return true}
        if ended(&state(d)){return true}
    }
    false
}
// A new allocation can be visible in the queue before its address is published.
// This grace period applies only when opening, never to a stop confirmation.
pub fn address_pending(code:i32,v:&Value,elapsed_ms:u32)->bool{
    if elapsed_ms>=12_000 || ended(&state(v)) || ended(&state(data(v))) {return false}
    code==404 || (code==200 && (data(v).is_null() || data(v).as_object().is_some_and(|o|o.is_empty())))
}

pub fn conflicting_live(active_reply:&(i32,Value),live_reply:&(i32,Value))->Option<Active>{
    if active_reply.0!=200 || live_reply.0!=200{return None}
    let current=active(&active_reply.1).ok()??;
    let last=active(&live_reply.1).ok()??;
    (current.sid!=last.sid).then_some(last)
}
pub fn confirmed_ended(code:i32,v:&Value)->bool{
    matches!(code,404|410) || (code==200 && (ended(&state(v)) || ended(&state(data(v)))))
}
#[derive(Debug,PartialEq)]
pub enum Action{Resume,Switch,New}
pub fn decide(found:Option<&Active>,app:u64,resume_only:Option<&Active>)->R<Action>{
    if let Some(expected)=resume_only{
        return if found.is_some_and(|a|a.sid==expected.sid&&a.app==expected.app&&a.app==app){
            Ok(Action::Resume)
        }else{
            Err(CHANGED)
        };
    }
    match found{
        Some(a) if a.app==app=>Ok(Action::Resume),
        Some(_)=>Ok(Action::Switch),
        None=>Ok(Action::New)
    }
}
// A launch can only replace the game identified on the button the user pressed.
pub fn launch_action(found:Option<&Active>, app:u64, resume:Option<&Active>, shown:Option<&Active>)->R<Action>{
    let action=decide(found,app,resume)?;
    if action==Action::Switch && !found.zip(shown).is_some_and(|(a,b)|a.sid==b.sid && a.app==b.app){
        return Err(CHANGED)
    }
    Ok(action)
}
pub fn gateway(v:&Value,depth:u8)->Option<String>{
    if depth==0{return None}
    if let Some(s)=v.as_str(){
        let addr=s.strip_prefix("wss://").or_else(||s.strip_prefix("https://")).unwrap_or(s).split('/').next()?.to_ascii_lowercase();
        let host=addr.split(':').next()?;
        if !host.ends_with(".boosteroid.com")||host=="cloud.boosteroid.com"||host.len()>253||
           host.split('.').any(|s|s.is_empty()||!s.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'-'))||
           addr.split_once(':').is_some_and(|(_,p)|p.parse::<u16>().unwrap_or(0)==0){return None}
        return Some(addr)
    }
    if let Some(a)=v.as_array(){return a.iter().find_map(|s|gateway(s,depth-1))}
    ["gateways","gateway","gw","host","address","url","data","items"].iter().find_map(|k|gateway(v.get(*k)?,depth-1))
}
#[derive(Default)]
pub struct Ticket{pub id:String,pub token:String,pub query:String,pub host:String}
impl Ticket{
    pub fn into_ready(mut self)->Option<Self>{
        if self.id.is_empty() || self.host.is_empty() || self.query.is_empty(){return None}
        let matched=self.query.split('&').filter_map(|x|x.split_once('='))
            .any(|(key,value)|(key.eq_ignore_ascii_case("sessionId") || key=="session") && value==self.id);
        if !matched{return None}
        self.token.clear();
        Some(self)
    }
    pub fn read(&mut self,v:&Value,want:u64,trusted:bool,allocated:bool,depth:u8){
        if depth==0{return}
        if let Some(a)=v.as_array(){for item in a{self.read(item,want,trusted,allocated,depth-1)}return}
        let Some(obj)=v.as_object() else{return};
        let game=app(v);let status=state(v);
        if game!=0&&game!=want||ended(&status){return}
        let trusted=trusted||game==want;
        if trusted{
            let raw=field(v,&["queryString","query","sessionQuery","streamingUrl","redirectUrl","url"]);
            let q=raw.split_once('?').map_or(raw,|x|x.1);
            let mut id=sid(v);
            for (k,s) in q.split('&').filter_map(|p|p.split_once('=')){
                if k.eq_ignore_ascii_case("sessionId")||k=="session"{
                    if !id.is_empty()&&s!=id{return}
                    id=s.into()
                }
            }
            if !id.is_empty()&&(!valid(&id)||!self.id.is_empty()&&self.id!=id){return}
            let token=field(v,&["sessionToken","token"]);
            if (8..16384).contains(&token.len()){self.token=token.into()}
            if allocated||!queued(&status){
                if !id.is_empty(){self.id=id}
                if q.len()<=16384&&q.bytes().all(|b|b.is_ascii_graphic())&&!q.contains("://")&&!q.contains('#')&&
                    (q.contains('&')||q.contains("token=")||q.matches('.').count()==2){self.query=q.into()}
                for k in ["gateways","gateway","gw"]{if let Some(host)=gateway(&v[k],5){self.host=host;break}}
            }
        }
        for (k,x) in obj{if !matches!(k.as_str(),"gateways"|"gateway"|"gw"|"user"|"application"|"app"|"game"){
            self.read(x,want,trusted,allocated,depth-1)
        }}
    }
    pub fn encoded(&self)->String{json!({"host":self.host,"id":self.id,"query":self.query}).to_string()}
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn rate_limit_expires_across_tick_wrap(){
        let limit=Cooldown(AtomicU32::new(0));
        let now=u32::MAX-100;
        assert!(!limit.active(now));
        limit.start(now);
        assert!(limit.active(now));
        assert!(limit.active(now.wrapping_add(BACKOFF_MS-1)));
        assert!(!limit.active(now.wrapping_add(BACKOFF_MS)));
        assert!(!retry_stream(LIMITED));
        assert!(!retry_stream("Kontrol kanalı kapandı (WS 1008)."));
        assert!(retry_stream("Ağ geçidine ulaşılamadı (kod -15)."));
    }
    #[test]fn never_switch_an_unseen_session(){
        let shown=Active{app:1,sid:"old".into(),name:String::new()};
        let new=Active{sid:"new".into(),..shown.clone()};
        assert_eq!(launch_action(Some(&new),2,None,Some(&shown)),Err(CHANGED));
        assert_eq!(launch_action(Some(&new),2,None,None),Err(CHANGED));
        assert_eq!(launch_action(Some(&shown),2,None,Some(&shown)),Ok(Action::Switch));
        assert_eq!(launch_action(Some(&new),1,None,None),Ok(Action::Resume));
    }
    #[test]fn opening_waits_for_publication_but_not_termination(){
        for (code,v) in [(200,json!({"data":null})),(200,json!({"data":{}})),(404,Value::Null)] {
            assert!(address_pending(code,&v,0));
            assert!(!address_pending(code,&v,12_000));
            assert!(is_details_closed(code,&v));
        }
        assert!(!address_pending(200,&json!({"status":"ENDED","data":null}),0));
        assert!(!address_pending(403,&Value::Null,0));
        assert!(!address_pending(410,&Value::Null,0));
    }
    #[test]fn stale_live_needs_explicit_confirmation(){
        let a=(200,playing());
        let l=(200,json!({"data":{"sessionId":"previous","appId":23}}));
        assert!(conflicting_live(&a,&a).is_none());
        assert_eq!(conflicting_live(&a,&l).unwrap().sid,"previous");
        assert!(!confirmed_ended(200,&json!({"data":null})));
        assert!(!confirmed_ended(403,&Value::Null));
        assert!(confirmed_ended(410,&Value::Null));
        assert!(confirmed_ended(200,&json!({"data":{"state":"FINISHED"}})));
    }
    fn playing()->Value{json!({"data":{"sessions":[{"application":{"id":12,"name":"Test"},"sessionId":"abc"}]}})}
    #[test]fn resume_and_switch(){
        let a=current(|_|Ok((200,playing()))).unwrap().unwrap();
        assert_eq!(a.name,"Test");assert_eq!(a.app,12);
        // Normal library launch (resume_only = None) always resumes same game, switches different game, or starts new.
        assert_eq!(decide(Some(&a),12,None),Ok(Action::Resume));
        assert_eq!(decide(Some(&a),33,None),Ok(Action::Switch));
        assert_eq!(decide(None,33,None),Ok(Action::New));
        // Explicit resume (resume_only = Some(&a)) enforces exact matching active session.
        assert_eq!(decide(Some(&a),12,Some(&a)),Ok(Action::Resume));
        assert!(decide(Some(&a),33,Some(&a)).is_err());
        assert!(decide(None,12,Some(&a)).is_err());
        // is_details_closed helper checks closed HTTP codes and JSON states.
        assert!(is_details_closed(404,&Value::Null));
        assert!(is_details_closed(410,&Value::Null));
        assert!(is_details_closed(400,&Value::Null));
        assert!(is_details_closed(422,&Value::Null));
        assert!(is_details_closed(200,&json!({"data":null})));
        assert!(is_details_closed(200,&json!({"data":{}})));
        assert!(is_details_closed(200,&json!({"data":{"status":"ENDED","sessionId":"abc"}})));
        assert!(!is_details_closed(200,&json!({"data":{"status":"RUNNING","sessionId":"abc"}})));
    }
    #[test]fn ambiguous_or_unavailable(){
        assert!(current(|_|Ok((500,Value::Null))).is_err());
        assert_eq!(current(|_|Ok((200,Value::Null))),Ok(None));
        assert_eq!(current(|_|Ok((200,json!({"message":"none"})))),Ok(None));
        assert!(current(|p|Ok((if p==ACTIVE{404}else{500},Value::Null))).is_err());
        assert!(current(|_|Ok((200,json!({"sessionId":"abc"})))).is_err());
        assert!(current(|p|Ok((200,if p==ACTIVE{playing()}else{json!({"sessionId":"new","appId":12})}))).is_err());
        assert_eq!(current(|_|Ok((204,Value::Null))),Ok(None));
        assert_eq!(active(&json!({})),Ok(None));
        assert_eq!(active(&json!({"status":"ENDED","sessionId":"abc","appId":12})),Ok(None));
        assert_eq!(active(&json!({"status":"STOPPED","sessionId":"abc","appId":12})),Ok(None));
        assert_eq!(current(|p|Ok((if p==ACTIVE{200}else{403},if p==ACTIVE{json!([])}else{Value::Null}))),Ok(None));
        assert_eq!(current(|p|Ok((if p==ACTIVE{403}else{200},if p==ACTIVE{Value::Null}else{json!([])}))),Ok(None));
        assert_eq!(current(|_|Ok((404,Value::Null))),Ok(None));
        assert_eq!(current(|p|Ok((200,if p==ACTIVE{json!({"data":[]})}else{json!({"error_code":340001})}))),Ok(None));
        assert_eq!(current(|p|Ok((if p==ACTIVE{200}else{204},if p==ACTIVE{json!({"data":null})}else{Value::Null}))),Ok(None));
        let q=active(&json!({"appId":42,"queryString":"?sessionId=fromq&sig=x"})).unwrap().unwrap();
        assert_eq!((q.app,q.sid.as_str()),(42,"fromq"));
    }
    #[test]fn only_reuse_complete_start_response(){
        let mut t=Ticket::default();
        t.read(&json!({"data":{"sessionId":"abc","queryString":"?sessionId=abc&signature=test","gateway":"edge.boosteroid.com"}}),12,true,true,8);
        let mut ready=t.into_ready().unwrap();
        assert_eq!(ready.host,"edge.boosteroid.com");
        ready.id="different".into();
        assert!(ready.into_ready().is_none());
        assert!(Ticket{id:"abc".into(),..Default::default()}.into_ready().is_none());
    }
    #[test]fn guarded_ticket(){
        let mut t=Ticket{id:"abc".into(),..Default::default()};
        for v in [json!({"appId":99,"query":"token=test"}),json!({"sessionId":"def","query":"token=test"}),
                  json!({"sessionId":"abc","query":"sessionId=def&token=test"}),json!({"status":"closed","query":"token=test"})]{
            t.read(&v,12,true,true,8);assert!(t.query.is_empty())
        }
        t.read(&json!({"sessionId":"abc","appId":12,"query":"token=x","gateway":"wss://gw.boosteroid.com:443/x"}),12,true,true,8);
        assert_eq!(t.query,"token=x");assert_eq!(t.host,"gw.boosteroid.com:443");
        for s in ["evil.test","gw.boosteroid.com@evil.test","cloud.boosteroid.com","x.boosteroid.com:0"]{assert!(gateway(&json!(s),5).is_none())}
    }
    #[test]fn queue(){
        let mut t=Ticket::default();
        t.read(&json!({"data":{"appId":12,"status":"WAIT","sessionId":"unused","sessionToken":"secretqueue"}}),12,false,false,8);
        assert!(t.id.is_empty());assert_eq!(t.token,"secretqueue");assert!(!t.encoded().contains("secretqueue"))
    }
}
