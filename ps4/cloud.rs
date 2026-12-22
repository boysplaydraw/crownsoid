use super::*;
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
