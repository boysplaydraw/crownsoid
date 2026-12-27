#![cfg_attr(not(test),no_std)]
extern crate alloc;
mod rtc;
mod cloud;
use cloud::{Active,active};
use alloc::{string::{String,ToString},vec,vec::Vec,format};
use serde_json::{Value,json};
use qrcodegen::{QrCode,QrCodeEcc};

#[cfg(not(test))]
mod runtime {
    use core::alloc::{GlobalAlloc,Layout};
    struct Heap;
    extern "C" {
        fn malloc(size:usize)->*mut u8;
        fn free(p:*mut u8);
        fn posix_memalign(p:*mut *mut u8,align:usize,size:usize)->i32;
        fn abort()->!;
    }
    unsafe impl GlobalAlloc for Heap {
        unsafe fn alloc(&self,l:Layout)->*mut u8{
            if l.align()<=16{return malloc(l.size());}
            let mut p=core::ptr::null_mut();
            if posix_memalign(&mut p,l.align(),l.size())==0 {p} else {core::ptr::null_mut()}
        }
        unsafe fn dealloc(&self,p:*mut u8,_:Layout){free(p)}
    }
    #[global_allocator] static ALLOC:Heap=Heap;
    #[panic_handler] fn panic(_: &core::panic::PanicInfo)->!{unsafe{abort()}}
}
const APPS:&str="/api/v1/boostore/applications";
const QR:&str="https://cloud.boosteroid.com/api/v1/auth/login/qr-code/validate?auth-code=";
const TABS:[&str;5]=["Library","My Library","Install","Ayarlar","Hesap"];
const SETTINGS_TABS:[&str;4]=["Yayın","Arayüz","Hata Bildir","Hakkında"];
const SORT_NAMES:[&str;3]=["Varsayılan","A-Z","Z-A"];
const LIMIT:usize=50;
const LIFE:u32=300_000;
const DENIED:&str="Oturum doğrulanamadı. Hesap sekmesinden tekrar giriş yap.";
const ISSUES_QR_URL:&str="https://github.com/boysplaydraw/crownsoid/issues/new";
fn field<'a>(v:&'a Value,keys:&[&str])->&'a str{
    keys.iter().filter_map(|k|v.get(*k)?.as_str()).map(str::trim).find(|s|!s.is_empty()).unwrap_or("")
}
fn num(v:&Value,keys:&[&str])->u64{
    keys.iter().filter_map(|k|{let x=v.get(*k)?;x.as_u64().or_else(||x.as_str()?.parse().ok())}).find(|id|*id>0).unwrap_or(0)
}
fn data(v:&Value)->&Value{v.get("data").unwrap_or(v)}
fn rows(v:&Value,depth:u8)->Option<&[Value]>{
    if depth==0{return None}
    if let Some(a)=v.as_array(){return Some(a)}
    ["data","applications","items","games","results","collections"].iter().find_map(|key|rows(v.get(*key)?,depth-1))
}
fn collection(v:&Value,tab:usize)->Option<u64>{
    let mut fallback=None;
    for item in rows(v,6)? {
        let name=field(item,&["name","title","collectionName","slug"]).to_ascii_lowercase()
            .replace('&',"and").replace([' ','-','_'],"");
        let id=num(item,&["id","collectionId","value"]);
        if id==0{continue}
        if tab==0 && name=="library" || tab==2 && name=="installandplay"{return Some(id)}
        if tab==2 && matches!(name.as_str(),"installplay"|"install"){fallback=Some(id)}
    }
    fallback
}
fn uuid(mut b:[u8;16])->String{
    b[6]=(b[6]&15)|64;
    b[8]=(b[8]&63)|128;
    let s=format!("{:032x}",u128::from_be_bytes(b));
    format!("{}-{}-{}-{}-{}",&s[..8],&s[8..12],&s[12..16],&s[16..20],&s[20..])
}
fn qr(code:&str)->Option<QrCode>{
    QrCode::encode_text(&format!("{QR}{code}"),QrCodeEcc::Medium).ok()
}
fn qr_url(url:&str)->Option<QrCode>{
    QrCode::encode_text(url,QrCodeEcc::Medium).ok()
}
#[derive(Clone)]
struct Session {
    auth:String,extra:String,refresh:String,
    res:u8,fps:u8,mbps:u8,hwdec:u8,hud:u8,auto_update:u8,
    kb_lang:u8,deadzone:u8,rumble:u8,diag_log:u8,ui_stick:u8,
    favorites:Vec<u64>,
    last:Option<Active>,
}
impl Session{
    fn clear_auth(&mut self){
        self.auth.clear();
        self.extra.clear();
        self.refresh.clear();
        self.last=None;
    }
}
impl Default for Session{
    fn default()->Self{
        Self{
            auth:String::new(),extra:String::new(),refresh:String::new(),
            res:0,fps:0,mbps:15,hwdec:1,hud:0,auto_update:1,
            kb_lang:0,deadzone:1,rumble:1,diag_log:1,ui_stick:1,
            favorites:Vec::new(),
            last:None,
        }
    }
}
fn res_name(r:u8)->&'static str{if r==1{"1920x1080"}else{"1280x720 (Önerilen)"}}
fn fps_name(f:u8)->&'static str{if f==1{"30 FPS"}else{"60 FPS"}}
fn dec_name(hwdec:u8)->&'static str{if hwdec==1{"Donanım (Videodec2 • Varsayılan)"}else{"Yazılım (OpenH264 + SSE2)"}}
fn mouse_stick_delta(axis:u8)->i32{
    let n=(axis as i32-128) as f32/127.0;
    if n==0.0{return 0}
    let mag=n.abs();
    let curved=mag*0.35+mag*mag*0.65;
    let step=((curved*18.0+0.5) as i32).max(1);
    if n<0.0{-step}else{step}
}
fn hud_name(hud:u8)->&'static str{match hud{1=>"Ayrıntılı",2=>"Tek satır",_=>"Kapalı"}}
fn kb_lang_name(lang:u8)->&'static str{match lang{1=>"Türkçe Q (1055)",2=>"Deutsch (1031)",_=>"EN-US (1033)"}}
fn kb_lang_code(lang:u8)->&'static str{match lang{1=>"tr",2=>"de",_=>"en"}}
fn kb_lang_win(lang:u8)->u32{match lang{1=>1055,2=>1031,_=>1033}}
fn deadzone_name(dz:u8)->&'static str{match dz{0=>"Dar (8)",2=>"Geniş (22)",3=>"Çok Geniş (34)",_=>"Normal (14)"}}
fn deadzone_radius(dz:u8)->i32{match dz{0=>8,2=>22,3=>34,_=>14}}
fn toggle_favorite(favs:&mut Vec<u64>,id:u64)->bool{
    if id==0{return false}
    if let Some(pos)=favs.iter().position(|&x|x==id){
        favs.remove(pos);
        false
    }else{
        if favs.len()>=64{favs.remove(0);}
        favs.push(id);
        true
    }
}
fn scale_motor(v:&Value)->Option<u8>{
    if let Some(f)=v.as_f64(){
        let x=if f<=1.0 && f>=0.0{f*255.0}else{f};
        Some(x.clamp(0.0,255.0) as u8)
    }else if let Some(u)=v.as_u64(){
        Some(u.min(255) as u8)
    }else{None}
}
fn parse_rumble_cmd(v:&Value)->Option<(u8,u8)>{
    let act=v.get("action")?.as_str()?.to_ascii_lowercase();
    if !matches!(act.as_str(),"vibrate"|"vibration"|"rumble"|"forcefeedback"){return None}
    let src=v.get("data").filter(|x|x.is_object()).unwrap_or(v);
    let lg=["largeMotor","strongMagnitude","leftMotor","strong","large"]
        .iter().find_map(|k|src.get(*k).and_then(scale_motor)).unwrap_or(0);
    let sm=["smallMotor","weakMagnitude","rightMotor","weak","small"]
        .iter().find_map(|k|src.get(*k).and_then(scale_motor)).unwrap_or(0);
    Some((lg,sm))
}
fn sanitize_diag_line(input:&str)->String{
    let mut out=input.to_string();
    let mut pos=0;
    while let Some(idx)=out[pos..].to_ascii_lowercase().find("bearer "){
        let after=pos+idx+"bearer ".len();
        let start=out.len()-out[after..].trim_start().len();
        let end=out[start..].find(|c:char|c.is_whitespace()||matches!(c,','|';'|'"'|'\''|'&'|')')).map(|o|start+o).unwrap_or(out.len());
        out.replace_range(start..end,"***");
        pos=start+3;
    }
    for key in ["token=","signature=","sig=","sessionId=","session_id=","sid=","auth-code=","password=","credential="]{
        let mut from=0;
        while let Some(rel)=out[from..].to_ascii_lowercase().find(&key.to_ascii_lowercase()){
            let start=from+rel+key.len();
            let end=out[start..].find(|c:char|c.is_whitespace()||matches!(c,'&'|','|';'|'"'|'\''|')')).map(|o|start+o).unwrap_or(out.len());
            out.replace_range(start..end,"***");
            from=start+3;
            if from>=out.len(){break}
        }
    }
    out.chars().take(120).collect()
}
fn valid_mbps(m:u8)->u8{match m{10|15|25|35=>m,_=>15}}
fn next_mbps(m:u8)->u8{match m{10=>15,15=>25,25=>35,_=>10}}
fn prev_mbps(m:u8)->u8{match m{10=>35,15=>10,25=>15,_=>25}}
fn normalized(s:&str)->String{
    s.chars().map(|c|match c{
        'İ'|'ı'=>'i','ş'|'Ş'=>'s','ğ'|'Ğ'=>'g','ü'|'Ü'=>'u','ö'|'Ö'=>'o','ç'|'Ç'=>'c',x=>x
    }).filter(|c|c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}
fn matches_search(title:&str,q:&str)->bool{
    let t=normalized(title);
    if t.contains(q){return true}
    let short:String=title.split(|c:char|!c.is_alphanumeric()).filter_map(|s|s.chars().next()).collect();
    normalized(&short).contains(q)
}
fn expired(status:i32,v:&Value)->bool{
    status==401 || [v,data(v)].iter().any(|x|field(x,&["message","error"]).trim_end_matches('.').eq_ignore_ascii_case("unauthenticated"))
}
fn header(s:&str)->bool{s.len()<16384 && s.bytes().all(|b|(32..=126).contains(&b))}
fn session(value:&Value,old:&Session)->Option<Session>{
    parse_session(value,old,true)
}
fn parse_session(value:&Value,old:&Session,wire:bool)->Option<Session>{
    let d=data(value);
    let token=field(d,&["access_token"]);
    if token.is_empty() || !header(token){return None}
    let mut bytes=Vec::new();
    let mut i=0;
    while i<token.len(){
        if wire && token.as_bytes()[i]==b'%' {
            bytes.push(u8::from_str_radix(token.get(i+1..i+3)?,16).ok()?);i+=3;
        } else { bytes.push(token.as_bytes()[i]);i+=1; }
    }
    let raw=String::from_utf8(bytes).ok()?;
    if !header(&raw){return None}
    let raw=raw.trim();
    if raw.is_empty() || raw.eq_ignore_ascii_case("bearer"){return None}
    let auth=if raw.len()>7 && raw[..6].eq_ignore_ascii_case("bearer") && matches!(raw.as_bytes()[6],32|43){
        format!("Bearer {}",raw[7..].trim())
    }else if raw.split('.').count()==3{format!("Bearer {raw}")}else{raw.into()};
    let mut extra=field(d,&["user_data","authorization_data","boosteroid_auth"]);
    if extra.is_empty(){extra=field(&d["user_data"],&["boosteroid_auth","boosteroidAuth","authorization_data","authorizationData"])}
    if extra.is_empty(){extra=&old.extra}
    let mut refresh=field(d,&["refresh_token"]);
    if refresh.is_empty(){refresh=&old.refresh}
    if !header(extra) || !header(&auth) || !header(refresh){return None}
    Some(Session{auth,extra:extra.into(),refresh:refresh.into(),..old.clone()})
}
impl Session{
    fn encoded(&self)->Vec<u8>{
        json!({"access_token":self.auth,"authorization_data":self.extra,"refresh_token":self.refresh,
               "res":self.res,"fps":self.fps,"mbps":valid_mbps(self.mbps),"hwdec":self.hwdec,"hud":self.hud.min(2),
               "auto_update":self.auto_update,"kb_lang":self.kb_lang.min(2),"deadzone":self.deadzone.min(3),
               "rumble":if self.rumble==0{0}else{1},"diag_log":if self.diag_log==0{0}else{1},
               "ui_stick":if self.ui_stick==0{0}else{1},
               "favorites":self.favorites,
               "last":self.last.as_ref().map(|a|json!({"appId":a.app,"sessionId":a.sid,"appName":a.name}))}).to_string().into_bytes()
    }
    fn local(v:&Value)->Option<Self>{
        let mut s=if field(data(v),&["access_token"]).is_empty(){
            if !v.is_object(){return None}
            Self::default()
        }else{
            parse_session(v,&Self::default(),false)?
        };
        s.res=if num(v,&["res"])==1{1}else{0};
        s.fps=if num(v,&["fps"])==1{1}else{0};
        s.mbps=valid_mbps(num(v,&["mbps"]) as u8);
        // Default to hardware decoder (Videodec2 = 1) unless explicitly saved as software (0).
        s.hwdec=match v.get("hwdec").and_then(Value::as_u64){Some(0)=>0,_=>1};
        s.hud=match v.get("hud").and_then(Value::as_u64){Some(1)=>1,Some(2)=>2,_=>0};
        s.auto_update=match v.get("auto_update").and_then(Value::as_u64){Some(0)=>0,_=>1};
        s.kb_lang=match v.get("kb_lang").and_then(Value::as_u64){Some(1)=>1,Some(2)=>2,_=>0};
        s.deadzone=match v.get("deadzone").and_then(Value::as_u64){Some(0)=>0,Some(2)=>2,Some(3)=>3,_=>1};
        s.rumble=match v.get("rumble").and_then(Value::as_u64){Some(0)=>0,_=>1};
        s.diag_log=match v.get("diag_log").and_then(Value::as_u64){Some(0)=>0,_=>1};
        s.ui_stick=match v.get("ui_stick").and_then(Value::as_u64){Some(0)=>0,_=>1};
        if let Some(arr)=v.get("favorites").and_then(Value::as_array){
            for item in arr.iter().take(64){
                if let Some(id)=item.as_u64().filter(|&x|x>0){
                    if !s.favorites.contains(&id){s.favorites.push(id);}
                }
            }
        }
        if !s.auth.is_empty(){s.last=active(&v["last"]).ok().flatten();}
        Some(s)
    }
}
fn mouse_wheel_delta(up:bool)->i32{if up{-1}else{1}}
fn char_to_vk_shift(ch:char,shift_on:bool)->Option<(u8,bool)>{
    match ch{
        'A'..='Z'=>Some((ch as u8,shift_on)),
        '0'..='9'=>Some((ch as u8,false)),
        'Ç'=>Some((b'C',shift_on)),
        'Ğ'=>Some((b'G',shift_on)),
        'İ'=>Some((b'I',shift_on)),
        'Ö'=>Some((b'O',shift_on)),
        'Ş'=>Some((b'S',shift_on)),
        'Ü'=>Some((b'U',shift_on)),
        '!'=>Some((b'1',true)),'@'=>Some((b'2',true)),'#'=>Some((b'3',true)),
        '$'=>Some((b'4',true)),'%'=>Some((b'5',true)),'^'=>Some((b'6',true)),
        '&'=>Some((b'7',true)),'*'=>Some((b'8',true)),'('=>Some((b'9',true)),')'=>Some((b'0',true)),
        '-'=>Some((189,false)),'_'=>Some((189,true)),'='=>Some((187,false)),'+'=>Some((187,true)),
        '['=>Some((219,false)),'{'=>Some((219,true)),']'=>Some((221,false)),'}'=>Some((221,true)),
        ';'=>Some((186,false)),':'=>Some((186,true)),'\''=>Some((222,false)),'"'=>Some((222,true)),
        ','=>Some((188,false)),'<'=>Some((188,true)),'.'=>Some((190,false)),'>'=>Some((190,true)),
        '/'=>Some((191,false)),'?'=>Some((191,true)),'\\'=>Some((220,false)),'|'=>Some((220,true)),
        '`'=>Some((192,false)),'~'=>Some((192,true)),
        ' '=>Some((32,false)),
        _=>None,
    }
}
fn valid_cover_url(raw:&str)->Option<String>{
    let s=raw.trim();
    if s.is_empty() || s.len()>=2048{return None}
    let url=if s.starts_with("//"){
        format!("https:{s}")
    }else if s.starts_with('/'){
        format!("https://cloud.boosteroid.com{s}")
    }else{
        s.to_string()
    };
    let rest=url.strip_prefix("https://")?;
    let slash=rest.find('/')?;
    let (host,path)=rest.split_at(slash);
    if host.is_empty() || !host.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'.'||b==b'-'){
        return None;
    }
    if path.is_empty() || path.chars().any(|c|c.is_control()||c.is_whitespace()){
        return None;
    }
    Some(url)
}
fn is_webp_url(url:&str)->bool{
    let base=url.split(['?','#']).next().unwrap_or(url);
    let len=base.len();
    len>=5 && base[len-5..].eq_ignore_ascii_case(".webp")
}
fn collect_cover_urls(v:&Value,depth:u8,fallback:&mut Option<String>)->Option<String>{
    if depth>3{return None}
    if let Some(s)=v.as_str(){
        if let Some(url)=valid_cover_url(s){
            if !is_webp_url(&url){return Some(url)}
            if fallback.is_none(){*fallback=Some(url);}
        }
        return None;
    }
    if let Some(arr)=v.as_array(){
        for item in arr.iter().take(16){
            if let Some(url)=collect_cover_urls(item,depth+1,fallback){return Some(url)}
        }
        return None;
    }
    if let Some(obj)=v.as_object(){
        for k in ["url","src","imageUrl","cover","poster","medium","large","original","image","path"]{
            if let Some(child)=obj.get(k){
                if let Some(url)=collect_cover_urls(child,depth+1,fallback){return Some(url)}
            }
        }
    }
    None
}
fn find_cover_url(v:&Value)->String{
    let mut fallback=None;
    for k in ["cover","coverUrl","cover_url","poster","posterUrl","poster_url",
        "image","imageUrl","image_url","thumbnail","banner","backgroundImage","background",
        "media","images","assets","icon","logo"]{
        if let Some(child)=v.get(k){
            if let Some(url)=collect_cover_urls(child,0,&mut fallback){return url}
        }
    }
    fallback.unwrap_or_default()
}
const STORE_KEYS_PS4: &[&str] = &[
    "store","stores","storeName","store_name","storeTitle","store_title",
    "gameStore","game_store","gameStores","game_stores","applicationStore","application_store",
    "launcher","launchers","launcherName","launcher_name","platform","platforms",
    "platformName","platform_name","gamePlatform","game_platform","distribution","distributions",
    "provider","providers","retailer","retailers","drm","client","clients","vendor","marketplace",
];
const STORE_HINT_KEYS_PS4: &[&str] = &[
    "storeIcon","store_icon","launcherIcon","launcher_icon","platformIcon","platform_icon",
    "icons","badges","tags","labels",
];
fn match_known_store_exact(raw:&str)->Option<&'static str>{
    let norm:String=raw.trim().to_ascii_lowercase().replace(['_','-']," ")
        .split_whitespace().collect::<Vec<_>>().join(" ");
    match norm.as_str(){
        "steam"=>Some("Steam"),
        "epic"|"epic games"|"epic games store"|"epicgames"|"egs"=>Some("Epic Games"),
        "rockstar"|"rockstar games"|"rockstar launcher"|"rockstar games launcher"
            |"rockstar social club"|"social club"|"rgl"=>Some("Rockstar Games Launcher"),
        "ubisoft"|"ubisoft connect"|"ubisoft+"|"ubisoft plus"|"uplay"=>Some("Ubisoft Connect"),
        "ea"|"ea app"|"ea play"|"eaapp"|"electronic arts"|"origin"=>Some("EA App"),
        "xbox"|"xbox app"|"xbox game pass"|"xbox live"|"microsoft"|"microsoft store"
            |"ms store"|"windows store"=>Some("Xbox"),
        "battle.net"|"battlenet"|"battle net"|"blizzard"|"blizzard battle.net"=>Some("Battle.net"),
        "wargaming"|"wargaming.net"|"wgc"=>Some("Wargaming"),
        "riot"|"riot games"|"riot client"=>Some("Riot Games"),
        "gog"|"gog.com"|"gog galaxy"=>Some("GOG"),
        "standalone"=>Some("Standalone"),
        _=>None,
    }
}
fn has_ascii_word(haystack:&str,needle:&str)->bool{
    let hb=haystack.as_bytes();let nb=needle.as_bytes();
    if nb.is_empty() || hb.len()<nb.len(){return false}
    let mut i=0;
    while i+nb.len()<=hb.len(){
        if &hb[i..i+nb.len()]==nb{
            let left=i==0 || !hb[i-1].is_ascii_alphanumeric();
            let right=i+nb.len()==hb.len() || !hb[i+nb.len()].is_ascii_alphanumeric();
            if left && right{return true}
        }
        i+=1;
    }
    false
}
fn match_known_store_token(raw:&str)->Option<&'static str>{
    if let Some(exact)=match_known_store_exact(raw){return Some(exact)}
    let low=raw.trim().to_ascii_lowercase();
    if low.is_empty(){return None}
    for (pat,canon) in [
        ("rockstar","Rockstar Games Launcher"),("social club","Rockstar Games Launcher"),
        ("ubisoft","Ubisoft Connect"),("uplay","Ubisoft Connect"),
        ("battle.net","Battle.net"),("battlenet","Battle.net"),("blizzard","Battle.net"),
        ("wargaming","Wargaming"),("epicgames","Epic Games"),("epic games","Epic Games"),
        ("epic","Epic Games"),("steam","Steam"),
        ("ea-app","EA App"),("ea_app","EA App"),("eaapp","EA App"),("ea app","EA App"),
        ("ea play","EA App"),("origin","EA App"),
        ("microsoft store","Xbox"),("ms-store","Xbox"),("xbox","Xbox"),
        ("riot","Riot Games"),("gog","GOG"),
    ]{
        if has_ascii_word(&low,pat){return Some(canon)}
    }
    None
}
fn canonical_store(raw:&str)->String{
    let cleaned:String=raw.split_whitespace().collect::<Vec<_>>().join(" ");
    if cleaned.is_empty(){return String::new()}
    if let Some(c)=match_known_store_exact(&cleaned){return String::from(c)}
    let low=cleaned.to_ascii_lowercase();
    if low.starts_with("http://") || low.starts_with("https://") || low.starts_with("//"){
        return match_known_store_token(&low).map(String::from).unwrap_or_default();
    }
    if cleaned.bytes().all(|b|b.is_ascii_digit()){return String::new()}
    cleaned
}
fn push_unique_store(out:&mut Vec<String>,candidate:String){
    if !candidate.is_empty() && !out.iter().any(|old|old.eq_ignore_ascii_case(&candidate)){
        out.push(candidate);
    }
}
fn split_stores(raw:&str)->Vec<String>{
    let mut out=Vec::new();
    for part in raw.split([',',';','|']){
        for piece in part.split(" / "){
            push_unique_store(&mut out,canonical_store(piece));
        }
    }
    out
}
fn collect_explicit_stores_ps4(v:&Value,out:&mut Vec<String>,depth:u8){
    if depth>2 || out.len()>=12{return}
    if let Some(s)=v.as_str(){
        for item in split_stores(s){push_unique_store(out,item);}
        return;
    }
    if let Some(arr)=v.as_array(){
        for item in arr.iter().take(16){collect_explicit_stores_ps4(item,out,depth+1);}
        return;
    }
    if let Some(obj)=v.as_object(){
        let mut found=false;
        for k in ["name","title","displayName","label","storeName","platformName","launcherName","slug","code","key"]{
            if let Some(s)=obj.get(k).and_then(Value::as_str){
                let items=split_stores(s);
                if !items.is_empty(){
                    found=true;
                    for item in items{push_unique_store(out,item);}
                    break;
                }
            }
        }
        if !found{
            for k in ["icon","logo","image","url"]{
                if let Some(s)=obj.get(k).and_then(Value::as_str){
                    if let Some(known)=match_known_store_token(s){
                        push_unique_store(out,String::from(known));
                        break;
                    }
                }
            }
        }
    }
}
fn collect_hint_stores_ps4(v:&Value,out:&mut Vec<String>,depth:u8){
    if depth>2 || out.len()>=8{return}
    if let Some(s)=v.as_str(){
        if let Some(known)=match_known_store_token(s){push_unique_store(out,String::from(known));}
        return;
    }
    if let Some(arr)=v.as_array(){
        for item in arr.iter().take(16){collect_hint_stores_ps4(item,out,depth+1);}
        return;
    }
    if let Some(obj)=v.as_object(){
        for k in ["name","title","slug","icon","logo","image","url","label"]{
            if let Some(child)=obj.get(k){collect_hint_stores_ps4(child,out,depth+1);}
        }
    }
}
fn stores_from_title_or_slug_ps4(title:&str,d:&Value,g:&Value,out:&mut Vec<String>){
    for (open,close) in [('(',')'),('[',']')]{
        let mut rest=title;
        while let Some(i)=rest.find(open){
            let after=&rest[i+1..];
            let Some(j)=after.find(close) else {break};
            let inner=&after[..j];
            if let Some(known)=match_known_store_exact(inner).or_else(||match_known_store_token(inner)){
                push_unique_store(out,String::from(known));
            }
            rest=&after[j+1..];
        }
    }
    for sep in [" - "," | "]{
        if let Some((_,tail))=title.rsplit_once(sep){
            if let Some(known)=match_known_store_exact(tail){
                push_unique_store(out,String::from(known));
            }
        }
    }
    if !out.is_empty(){return}
    for src in [g,d]{
        if let Some(slug)=src.get("slug").and_then(Value::as_str){
            let low=slug.to_ascii_lowercase();
            for (tok,canon) in [
                ("rockstar","Rockstar Games Launcher"),("ubisoft","Ubisoft Connect"),
                ("uplay","Ubisoft Connect"),("battlenet","Battle.net"),("battle-net","Battle.net"),
                ("blizzard","Battle.net"),("wargaming","Wargaming"),("epic","Epic Games"),
                ("steam","Steam"),("xbox","Xbox"),("origin","EA App"),
                ("ea-app","EA App"),("ea_app","EA App"),("riot","Riot Games"),("gog","GOG"),
            ]{
                if has_ascii_word(&low,tok){push_unique_store(out,String::from(canon));}
            }
            if !out.is_empty(){break}
        }
    }
}
fn extract_game_stores(d:&Value,g:&Value,title:&str)->String{
    let mut out=Vec::new();
    for src in [g,d]{
        for k in STORE_KEYS_PS4{
            if let Some(child)=src.get(*k){collect_explicit_stores_ps4(child,&mut out,0);}
        }
    }
    if out.is_empty(){
        for src in [g,d]{
            for k in STORE_HINT_KEYS_PS4{
                if let Some(child)=src.get(*k){collect_hint_stores_ps4(child,&mut out,0);}
            }
        }
    }
    if out.is_empty(){
        stores_from_title_or_slug_ps4(title,d,g,&mut out);
    }
    out.join(", ").chars().take(100).collect()
}
#[derive(Clone,Default)]
struct Game {id:u64,title:String,store:String,description:String,cover:String}
fn game(v:&Value)->Option<Game>{
    let d=data(v);
    let g=["application","game","app","item","entry"].iter().filter_map(|k|d.get(*k)).find(|x|x.is_object()).unwrap_or(d);
    let id=num(g,&["appId","applicationId","application_id","app_id","id","gameId"]);
    let title=field(g,&["name","title","displayName"]);
    if id==0 || title.is_empty(){return None}
    let store=extract_game_stores(d,g,title);
    let description=field(g,&["description","summary","shortDescription"]);
    let mut cover=find_cover_url(g);
    if cover.is_empty() && !core::ptr::eq(d,g){cover=find_cover_url(d);}
    if cover.is_empty() && !core::ptr::eq(v,d){cover=find_cover_url(v);}
    Some(Game{id,title:title.chars().take(150).collect(),store,
        description:description.chars().take(900).collect(),cover})
}
#[derive(Clone,Debug,PartialEq)]
struct PingResult {label:String,host:String,avg_ms:u32,jitter_ms:u32}
fn quality_for_ms(ms:u32)->&'static str{
    if ms<30{"Mükemmel"}else if ms<=60{"İyi"}else if ms<=100{"Orta"}else{"Yüksek gecikme"}
}
fn is_boosteroid_host_ps4(raw:&str)->bool{
    let h=raw.trim().to_ascii_lowercase();
    if h.is_empty() || h.len()>253 || !h.ends_with(".boosteroid.com") || h.starts_with('.') || h.contains(".."){
        return false;
    }
    h.split('.').all(|part| !part.is_empty() && !part.starts_with('-') && !part.ends_with('-')
        && part.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b==b'-'))
}
fn parse_gateways_ps4(v:&Value)->Vec<(String,String)>{
    fn extract_host(raw:&str)->Option<String>{
        let mut s=raw.trim();
        for p in ["https://","http://","wss://","ws://"]{
            if s.len()>=p.len() && s[..p.len()].eq_ignore_ascii_case(p){s=&s[p.len()..];break;}
        }
        let auth=s.split(['/','?','#']).next()?;
        if auth.is_empty() || auth.contains('@'){return None}
        let host=auth.split(':').next()?.to_ascii_lowercase();
        is_boosteroid_host_ps4(&host).then_some(host)
    }
    fn walk(val:&Value,out:&mut Vec<(String,String)>,depth:u8){
        if depth==0 || out.len()>=4{return}
        if let Some(arr)=val.as_array(){
            for item in arr{walk(item,out,depth-1);}
            return;
        }
        if let Some(s)=val.as_str(){
            if let Some(h)=extract_host(s){
                if !out.iter().any(|(_,eh)|eh==&h){
                    let lbl=h.strip_suffix(".boosteroid.com").unwrap_or(&h).into();
                    out.push((lbl,h));
                }
            }
            return;
        }
        if let Some(obj)=val.as_object(){
            for k in ["url","address","host","hostname","domain","gateway","gw"]{
                if let Some(s)=obj.get(k).and_then(Value::as_str){
                    if let Some(h)=extract_host(s){
                        if !out.iter().any(|(_,eh)|eh==&h){
                            let lbl=field(val,&["name","location","city","region","country"]);
                            let label=if lbl.is_empty(){h.strip_suffix(".boosteroid.com").unwrap_or(&h).into()}else{lbl.chars().take(28).collect()};
                            out.push((label,h));
                        }
                        break;
                    }
                }
            }
            for k in ["data","gateways","items","results","gateway","gw"]{
                if let Some(child)=obj.get(k){
                    if child.is_array() || child.is_object(){walk(child,out,depth-1);}
                }
            }
        }
    }
    let mut out=Vec::new();
    walk(v,&mut out,6);
    if out.is_empty(){
        out.push((String::from("Boosteroid Bulut"),String::from("cloud.boosteroid.com")));
    }
    out
}
const PS4_RELEASE_VER:&str="0.1.21";
#[derive(Clone,Debug,PartialEq)]
struct UpdateInfo {tag:String,url:String,notes:Vec<String>}
#[derive(Clone,Debug,PartialEq)]
struct ChangelogEntry {tag:String,lines:Vec<String>}
fn strip_md_links(s:&str)->String{
    let mut out=String::with_capacity(s.len());
    let mut rest=s;
    while let Some(open)=rest.find('['){
        out.push_str(&rest[..open]);
        let after_open=&rest[open+1..];
        if let Some(mid)=after_open.find("]("){
            let after_mid=&after_open[mid+2..];
            if let Some(close)=after_mid.find(')'){
                out.push_str(&after_open[..mid]);
                rest=&after_mid[close+1..];
                continue;
            }
        }
        out.push('[');
        rest=after_open;
    }
    out.push_str(rest);
    out
}
fn clean_changelog_lines(body:&str,max_lines:usize)->Vec<String>{
    let mut out=Vec::new();
    let mut in_fence=false;
    for raw in body.lines(){
        if out.len()>=max_lines{break}
        let mut t=raw.trim();
        if t.starts_with("```"){in_fence=!in_fence;continue}
        if in_fence || t.is_empty() || t.starts_with("<!--"){continue}
        if t.len()>=3 && t.bytes().all(|b|matches!(b,b'-'|b'*'|b'_')){continue}
        let mut is_heading=false;
        while let Some(rest)=t.strip_prefix('#'){is_heading=true;t=rest.trim_start();}
        if is_heading && t.is_empty(){continue}
        let mut bullet=false;
        for prefix in ["- ","* ","+ ","• "]{
            if let Some(rest)=t.strip_prefix(prefix){t=rest.trim_start();bullet=true;break}
        }
        let unlinked=strip_md_links(t);
        let cleaned=unlinked.replace("**","").replace("__","").replace('`',"");
        let trimmed=cleaned.trim();
        if trimmed.is_empty(){continue}
        let prefixed=if bullet || !is_heading{format!("• {trimmed}")}else{String::from(trimmed)};
        let count=prefixed.chars().count();
        let line=if count>118{
            let mut s:String=prefixed.chars().take(115).collect();
            s.push_str("...");
            s
        }else{prefixed};
        out.push(line);
    }
    out
}
fn parse_ver_triplet(raw:&str)->Option<(u32,u32,u32)>{
    let t=raw.trim();
    let s=t.strip_prefix('v').or_else(||t.strip_prefix('V')).unwrap_or(t);
    if s.contains('-'){return None}
    let mut parts=s.split('.');
    let major=parts.next()?.parse::<u32>().ok()?;
    let minor=parts.next()?.parse::<u32>().ok()?;
    let patch=match parts.next(){Some(p)=>p.parse::<u32>().ok()?,None=>0};
    if parts.next().is_some(){return None}
    Some((major,minor,patch))
}
fn is_newer_ps4(current:&str,candidate:&str)->bool{
    match (parse_ver_triplet(current),parse_ver_triplet(candidate)){
        (Some(c),Some(n))=>n>c,
        _=>false,
    }
}
fn parse_ps4_update(v:&Value,current:&str)->Option<UpdateInfo>{
    let list=v.as_array()?;
    let mut best:Option<((u32,u32,u32),UpdateInfo)>=None;
    for entry in list{
        if entry.get("draft").and_then(Value::as_bool)==Some(true)
            || entry.get("prerelease").and_then(Value::as_bool)==Some(true){continue}
        let tag=field(entry,&["tag_name"]);
        let Some(ver)=parse_ver_triplet(tag) else {continue};
        if !is_newer_ps4(current,tag){continue}
        let has_pkg=entry.get("assets").and_then(Value::as_array).is_some_and(|assets|{
            assets.iter().any(|a|field(a,&["name"]).to_ascii_lowercase().ends_with(".pkg"))
        });
        if !has_pkg{continue}
        let url=field(entry,&["html_url"]);
        if !url.starts_with("https://github.com/boysplaydraw/crownsoid"){continue}
        if best.as_ref().is_none_or(|(bv,_)|ver>*bv){
            let notes=clean_changelog_lines(field(entry,&["body"]),6);
            best=Some((ver,UpdateInfo{tag:tag.into(),url:url.into(),notes}));
        }
    }
    best.map(|(_,info)|info)
}
fn parse_ps4_changelog(v:&Value,max_releases:usize)->Vec<ChangelogEntry>{
    let Some(list)=v.as_array() else {return Vec::new()};
    let mut entries:Vec<((u32,u32,u32),ChangelogEntry)>=Vec::new();
    for entry in list{
        if entry.get("draft").and_then(Value::as_bool)==Some(true)
            || entry.get("prerelease").and_then(Value::as_bool)==Some(true){continue}
        let tag=field(entry,&["tag_name"]);
        let Some(ver)=parse_ver_triplet(tag) else {continue};
        let lines=clean_changelog_lines(field(entry,&["body"]),6);
        if lines.is_empty(){continue}
        entries.push((ver,ChangelogEntry{tag:tag.into(),lines}));
    }
    entries.sort_by(|a,b|b.0.cmp(&a.0));
    entries.into_iter().take(max_releases).map(|(_,e)|e).collect()
}
const PROFILE_PATHS:[&str;5]=[
    "/api/v1/user",
    "/api/v1/user/profile",
    "/api/v1/users/profile",
    "/api/v1/auth/user",
    "/api/v1/auth/me",
];
const SUB_PATHS:[&str;5]=[
    "/api/v1/payments/subscriptions/active",
    "/api/v1/payments/subscriptions",
    "/api/v1/billing/subscriptions",
    "/api/v1/user/subscription",
    "/api/v1/subscriptions/current",
];
#[derive(Clone,Debug,Default,PartialEq,Eq)]
struct Profile {
    loaded:bool,
    display_name:String,
    email:String,
    country:String,
    avatar_url:String,
    subscription_active:Option<bool>,
    subscription_plan:String,
    subscription_status:String,
    subscription_until:String,
}
fn base64url_decode_ps4(input:&str)->Option<Vec<u8>>{
    let mut out=Vec::with_capacity(input.len()*3/4);
    let mut buf=0u32;
    let mut bits=0u32;
    for b in input.bytes(){
        let val=match b{
            b'A'..=b'Z'=>b-b'A',
            b'a'..=b'z'=>b-b'a'+26,
            b'0'..=b'9'=>b-b'0'+52,
            b'-'|b'+'=>62,
            b'_'|b'/'=>63,
            b'='=>break,
            _=>return None,
        } as u32;
        buf=(buf<<6)|val;
        bits+=6;
        if bits>=8{
            bits-=8;
            out.push(((buf>>bits)&0xff) as u8);
        }
    }
    Some(out)
}
fn unix_to_dmy_ps4(raw:i64)->Option<String>{
    if raw<=0{return None}
    let secs=if raw>100_000_000_000{raw/1000}else{raw};
    if !(946_684_800..=4_102_444_800).contains(&secs){return None}
    let z=secs/86_400+719_468;
    let era=if z>=0{z}else{z-146_096}/146_097;
    let doe=z-era*146_097;
    let yoe=(doe-doe/1460+doe/36524-doe/146_096)/365;
    let mut y=yoe+era*400;
    let doy=doe-(365*yoe+yoe/4-yoe/100);
    let mp=(5*doy+2)/153;
    let d=doy-(153*mp+2)/5+1;
    let m=if mp<10{mp+3}else{mp-9};
    if m<=2{y+=1;}
    Some(format!("{d:02}.{m:02}.{y:04}"))
}
fn format_date_ps4(v:&Value)->Option<String>{
    if let Some(s)=v.as_str(){
        let t=s.trim();
        let b=t.as_bytes();
        if b.len()>=10 && b[4]==b'-' && b[7]==b'-'
            && b[..4].iter().all(u8::is_ascii_digit)
            && b[5..7].iter().all(u8::is_ascii_digit)
            && b[8..10].iter().all(u8::is_ascii_digit){
            return Some(format!("{}.{}.{}",&t[8..10],&t[5..7],&t[..4]));
        }
        if let Ok(n)=t.parse::<i64>(){
            return unix_to_dmy_ps4(n);
        }
        return None;
    }
    v.as_i64().and_then(unix_to_dmy_ps4)
}
fn clean_profile_text_ps4(v:&Value,max:usize)->Option<String>{
    let s=v.as_str()?.trim();
    if s.is_empty() || s.chars().any(char::is_control){return None}
    Some(s.chars().take(max).collect())
}
fn parse_sub_status_ps4(v:&Value)->Option<(bool,&'static str)>{
    let s=v.as_str()?.trim().to_ascii_uppercase();
    match s.as_str(){
        "ACTIVE"|"STATUS_ACTIVE"|"PAID"|"VALID"|"ENABLED"|"SUBSCRIBED"|"SUCCEEDED"=>Some((true,"Aktif")),
        "TRIAL"|"TRIALING"|"STATUS_TRIAL"=>Some((true,"Deneme")),
        "CANCELLED"|"CANCELED"|"STATUS_CANCELLED"|"STATUS_CANCELED"=>Some((false,"İptal Edildi")),
        "EXPIRED"|"ENDED"|"OVERDUE"|"STATUS_EXPIRED"=>Some((false,"Süresi Doldu")),
        "INACTIVE"|"NONE"|"FREE"|"UNPAID"|"PAST_DUE"|"SUSPENDED"|"DISABLED"=>Some((false,"Abonelik Yok")),
        _=>None,
    }
}
fn pick_best_subscription_ps4(profile:&mut Profile,arr:&[Value]){
    let mut active_cand:Option<&Value>=None;
    let mut fallback_cand:Option<&Value>=None;
    for item in arr.iter().take(16){
        if !item.is_object(){continue}
        if fallback_cand.is_none(){fallback_cand=Some(item);}
        let is_act=["isActive","is_active","active"].iter()
            .find_map(|k|item.get(*k).and_then(Value::as_bool))
            .or_else(||["status","state","statusCode","status_code"].iter()
                .find_map(|k|item.get(*k).and_then(parse_sub_status_ps4).map(|(a,_)|a)))
            .unwrap_or(false);
        if is_act{active_cand=Some(item);break}
    }
    if let Some(best)=active_cand.or(fallback_cand){
        profile.merge_subscription_obj(best);
    }
}
impl Profile {
    fn from_jwt(authorization:&str)->Self{
        let mut p=Self::default();
        let token=authorization.strip_prefix("Bearer ")
            .or_else(||authorization.strip_prefix("bearer "))
            .unwrap_or(authorization).trim();
        let mut parts=token.split('.');
        let (_,Some(payload),Some(_))=(parts.next(),parts.next(),parts.next()) else {return p};
        let Some(bytes)=base64url_decode_ps4(payload) else {return p};
        if let Ok(v)=serde_json::from_slice::<Value>(&bytes){
            p.merge_json(&v);
        }
        p
    }
    fn merge_subscription_obj(&mut self,obj:&Value){
        if !obj.is_object(){return}
        if self.subscription_plan.is_empty(){
            for k in ["planName","plan_name","planTitle","plan_title","tariffName","tariff_name",
                      "tariffTitle","tariff_title","subscriptionName","subscription_name",
                      "subscriptionType","subscription_type","packageName","package_name",
                      "productName","product_name","tier"]{
                if let Some(s)=obj.get(k).and_then(|x|clean_profile_text_ps4(x,64)){
                    self.subscription_plan=s;break;
                }
            }
            if self.subscription_plan.is_empty(){
                for nested in ["billingPlan","billing_plan","billingTariff","billing_tariff","plan","tariff","package","product"]{
                    let Some(sub)=obj.get(nested) else {continue};
                    if sub.is_object(){
                        for k in ["title","name","displayName","label","description","slug"]{
                            if let Some(s)=sub.get(k).and_then(|x|clean_profile_text_ps4(x,64)){
                                self.subscription_plan=s;break;
                            }
                        }
                    }else if let Some(s)=clean_profile_text_ps4(sub,64){
                        self.subscription_plan=s;
                    }
                    if !self.subscription_plan.is_empty(){break}
                }
            }
        }
        if self.subscription_active.is_none(){
            for k in ["isActive","is_active","active","hasSubscription","has_subscription",
                      "hasActiveSubscription","has_active_subscription","isSubscribed","is_subscribed","subscribed"]{
                if let Some(flag)=obj.get(k).and_then(Value::as_bool){
                    self.subscription_active=Some(flag);
                    if self.subscription_status.is_empty(){
                        self.subscription_status=String::from(if flag{"Aktif"}else{"Abonelik Yok"});
                    }
                    break;
                }
            }
        }
        for k in ["status","state","statusCode","status_code","subscriptionStatus","subscription_status"]{
            if let Some((active,label))=obj.get(k).and_then(parse_sub_status_ps4){
                if self.subscription_active.is_none(){self.subscription_active=Some(active);}
                if self.subscription_status.is_empty()
                    || matches!(self.subscription_status.as_str(),"Aktif"|"Abonelik Yok"){
                    self.subscription_status=String::from(label);
                }
                break;
            }
        }
        if self.subscription_until.is_empty(){
            for k in ["nextPaymentDatetime","next_payment_datetime","canceledDatetime","canceled_datetime",
                      "expiresAt","expires_at","expirationDate","expiration_date","expireDate","expire_date",
                      "endDate","end_date","dateEnd","date_end","subscriptionEnd","subscription_end",
                      "validUntil","valid_until","activeUntil","active_until","paidUntil","paid_until",
                      "nextBillingDate","next_billing_date","renewalDate","renewal_date",
                      "periodEnd","period_end","expiredAt","expired_at"]{
                if let Some(d)=obj.get(k).and_then(format_date_ps4){
                    self.subscription_until=d;break;
                }
            }
        }
    }
    fn merge_json(&mut self,root:&Value){
        let mut nodes=vec![root];
        let unwrapped=data(root);
        if !core::ptr::eq(unwrapped,root){nodes.push(unwrapped);}
        for key in ["user","profile","account","user_data","userData"]{
            if let Some(c)=root.get(key).filter(|x|x.is_object()){nodes.push(c);}
            if let Some(c)=unwrapped.get(key).filter(|x|x.is_object()){nodes.push(c);}
        }
        for obj in &nodes{
            if self.display_name.is_empty(){
                for k in ["displayName","display_name","fullName","full_name","name",
                          "nickname","username","preferred_username"]{
                    if let Some(s)=obj.get(k).and_then(|x|clean_profile_text_ps4(x,64)){
                        self.display_name=s;break;
                    }
                }
                if self.display_name.is_empty(){
                    let first=obj.get("firstName").and_then(|x|clean_profile_text_ps4(x,32))
                        .or_else(||obj.get("first_name").and_then(|x|clean_profile_text_ps4(x,32)));
                    let last=obj.get("lastName").and_then(|x|clean_profile_text_ps4(x,32))
                        .or_else(||obj.get("last_name").and_then(|x|clean_profile_text_ps4(x,32)));
                    let full=[first,last].into_iter().flatten().collect::<Vec<_>>().join(" ");
                    if !full.is_empty(){self.display_name=full;}
                }
            }
            if self.email.is_empty(){
                for k in ["email","mail","userEmail","user_email"]{
                    if let Some(s)=obj.get(k).and_then(|x|clean_profile_text_ps4(x,80)){
                        if s.contains('@'){self.email=s;break;}
                    }
                }
            }
            if self.country.is_empty(){
                for k in ["countryName","country_name","country","countryCode","country_code","region","locale"]{
                    if let Some(s)=obj.get(k).and_then(|x|clean_profile_text_ps4(x,40)){
                        self.country=s;break;
                    }
                }
            }
            if self.avatar_url.is_empty(){
                let mut fb=None;
                for k in ["avatar","avatarUrl","avatar_url","photo","photoUrl","photo_url",
                          "picture","pictureUrl","picture_url","profileImage","profile_image",
                          "profilePicture","profile_picture","image","imageUrl","image_url"]{
                    if let Some(child)=obj.get(k){
                        if let Some(url)=collect_cover_urls(child,0,&mut fb){
                            self.avatar_url=url;break;
                        }
                    }
                }
                if self.avatar_url.is_empty(){
                    if let Some(url)=fb{self.avatar_url=url;}
                }
            }
            self.merge_subscription_obj(obj);
            for sub_key in ["activeSubscription","active_subscription","currentSubscription",
                            "current_subscription","subscription","membership","billing"]{
                if let Some(sub)=obj.get(sub_key).filter(|x|x.is_object()){
                    self.merge_subscription_obj(sub);
                }
            }
            for arr_key in ["subscriptions","items","results"]{
                if let Some(arr)=obj.get(arr_key).and_then(Value::as_array){
                    pick_best_subscription_ps4(self,arr);
                }
            }
        }
        if let Some(arr)=unwrapped.as_array(){pick_best_subscription_ps4(self,arr);}
        else if let Some(arr)=root.as_array(){pick_best_subscription_ps4(self,arr);}
    }
}
#[derive(Clone,Copy,PartialEq,Debug)]
enum Request {Login,Collections,Page(u64),Info(u64),Renew,Active,Live,VerifyLive,UpdateCheck,Gateways,PingTest,Profile(usize),Subscription(usize)}
fn pending(status:i32,body:&Value)->bool{
    matches!(status,202|204) || (status==401 && num(body,&["error_code"])==940199 && num(body,&["error_number"])==10000119)
}
fn route(r:Request,page:usize,code:&str,s:&Session)->(String,String,bool){
    match r{
        Request::Active=>(cloud::ACTIVE.into(),String::new(),true),
        Request::Live=>(cloud::LIVE.into(),String::new(),true),
        Request::VerifyLive=>(format!("/api/v1/streaming/session/details?sessionId={code}"),String::from("null"),true),
        Request::Login=>("/api/v1/auth/login/qr-code/sync".into(),json!({"auth-code":code,"clientId":6}).to_string(),false),
        Request::Renew=>("/api/v1/auth/refresh-token".into(),json!({"refresh_token":s.refresh}).to_string(),false),
        Request::Collections=>(format!("{APPS}/collections"),String::new(),true),
        Request::Info(id)=>(format!("{APPS}/{id}"),String::new(),true),
        Request::Page(0)=>(format!("{APPS}/installed?page={page}&paginate={LIMIT}"),String::new(),true),
        Request::Page(id)=>(format!("{APPS}?collection={id}&page={page}&paginate={LIMIT}"),String::new(),true),
        Request::Gateways=>(String::from("/api/v1/streaming/gateways"),String::new(),true),
        Request::Profile(i)=>(String::from(PROFILE_PATHS[i.min(PROFILE_PATHS.len()-1)]),String::new(),true),
        Request::Subscription(i)=>(String::from(SUB_PATHS[i.min(SUB_PATHS.len()-1)]),String::new(),true),
        Request::UpdateCheck|Request::PingTest=>(String::new(),String::new(),false),
    }
}

#[cfg(not(test))]
mod console;
#[cfg(test)]
mod tests {
    use super::*;
    #[test]fn search(){
        assert!(matches_search("Red Dead Redemption 2","rdr2"));
        assert!(matches_search("Marvel's Spider-Man 2","spiderman2"));
        assert!(matches_search("Işık İÇİN","isikicin"));
        assert!(!matches_search("Monster Hunter Rise","rdr2"));
    }
    #[test]fn settings(){
        let v=json!({"access_token":"abc","res":1,"fps":1,"mbps":25});
        let s=Session::local(&v).unwrap();
        assert_eq!(s.res,1);assert_eq!(s.fps,1);assert_eq!(s.mbps,25);
        let next=session(&json!({"access_token":"def"}),&s).unwrap();
        assert_eq!(next.res,1);assert_eq!(next.fps,1);assert_eq!(next.mbps,25);
        assert_eq!(next_mbps(10),15);assert_eq!(next_mbps(35),10);
        assert!(expired(200,&json!({"message":"Unauthenticated."})));
        assert!(!expired(403,&json!({"message":"Forbidden"})));
    }
    #[test] fn auth(){
        let template=Session::default();
        let s=session(&json!({"data":{"access_token":"Bearer%20abc","refresh_token":"refresh","user_data":{"authorization_data":"extra"}}}),&template).unwrap();
        assert_eq!(s.auth,"Bearer abc");
        let stored:Value=serde_json::from_slice(&s.encoded()).unwrap();
        let next=session(&json!({"access_token":"a.b.c"}),&session(&stored,&template).unwrap()).unwrap();
        assert_eq!(next.auth,"Bearer a.b.c"); assert_eq!(next.extra,"extra"); assert_eq!(next.refresh,"refresh");
        for bad in ["", "Bearer","a%0d%0aInjected","%ff","%0"] {assert!(session(&json!({"access_token":bad}),&s).is_none())}
    }
    #[test] fn tabs(){
        let value=json!({"data":{"collections":[{"name":"Install","id":6},{"name":"Library","id":2},{"name":"Install & Play","collectionId":"17"}]}});
        assert_eq!(collection(&value,0),Some(2));assert_eq!(collection(&value,2),Some(17));
        assert_eq!(collection(&json!([{"name":"Library","id":2}]),2),None);
        let g=game(&json!({"application":{"id":"52","title":"Hello","store":"Store"}})).unwrap();
        assert_eq!((g.id,g.title.as_str(),g.store.as_str()),(52,"Hello","Store"));
    }
    #[test] fn provenance(){
        let s=Session::default();
        assert!(!route(Request::Login,1,"example",&s).2);
        assert!(!route(Request::Renew,1,"",&s).2);
        assert_eq!(route(Request::Page(0),2,"",&s).0,"/api/v1/boostore/applications/installed?page=2&paginate=50");
        assert_eq!(route(Request::Page(5),3,"",&s).0,"/api/v1/boostore/applications?collection=5&page=3&paginate=50");
        assert_eq!(route(Request::Info(8),1,"",&s).0,"/api/v1/boostore/applications/8");
        assert_eq!(route(Request::VerifyLive,1,"sid-123",&s).0,"/api/v1/streaming/session/details?sessionId=sid-123");
        assert!(route(Request::Collections,1,"",&s).2);
    }
    #[test] fn pairing(){
        let code=uuid([0;16]);
        assert_eq!(code,"00000000-0000-4000-8000-000000000000");
        assert!(qr(&code).unwrap().size()>20);
        assert!(pending(401,&json!({"error_code":940199,"error_number":10000119})));
        assert!(!pending(401,&Value::Null));assert!(pending(204,&Value::Null));
    }
    #[test] fn saved_auth_is_not_url_decoded_twice(){
        let s=session(&json!({"access_token":"Bearer%20tok%25xy","refresh_token":"rf","authorization_data":"ex"}),&Session::default()).unwrap();
        let v:Value=serde_json::from_slice(&s.encoded()).unwrap();
        let restored=Session::local(&v).unwrap();
        assert_eq!(restored.auth,"Bearer tok%xy");
        assert_eq!(restored.refresh,"rf");
        assert_eq!(restored.extra,"ex");
    }
    #[test] fn local_roundtrip(){
        let s=Session{auth:"Bearer tok".into(),extra:"ex".into(),refresh:"rf".into(),
            res:1,fps:0,mbps:35,hwdec:0,hud:1,auto_update:1,
            kb_lang:1,deadzone:2,rumble:0,diag_log:1,ui_stick:0,favorites:vec![7,42],
            last:Some(Active{app:77,sid:"sid-77".into(),name:"Game".into()})};
        let v:Value=serde_json::from_slice(&s.encoded()).unwrap();
        let restored=Session::local(&v).unwrap();
        assert_eq!(restored.res,1);
        assert_eq!(restored.fps,0);
        assert_eq!(restored.mbps,35);
        assert_eq!(restored.hwdec,0);
        assert_eq!(restored.hud,1);
        assert_eq!(restored.last.as_ref().map(|a|(a.app,a.sid.as_str(),a.name.as_str())),Some((77,"sid-77","Game")));
        assert_eq!(Session::default().hwdec,1);
        assert_eq!(Session::local(&json!({"access_token":"abc"})).unwrap().hwdec,1);
        assert_eq!(Session::local(&json!({"access_token":"abc","hwdec":0})).unwrap().hwdec,0);
        let hw=Session::local(&json!({"access_token":"abc","hwdec":1})).unwrap();
        assert_eq!(hw.hwdec,1);
        assert_eq!(prev_mbps(10),35);assert_eq!(prev_mbps(25),15);
    }
    #[test] fn mouse_stick_curve_is_smooth_and_symmetric(){
        assert_eq!(mouse_stick_delta(128),0);
        assert!(mouse_stick_delta(160)>0 && mouse_stick_delta(255)>mouse_stick_delta(160));
        assert_eq!(mouse_stick_delta(255),18);
        assert_eq!(mouse_stick_delta(1),-18);
        assert_eq!(mouse_stick_delta(128-32),-mouse_stick_delta(128+32));
    }
    #[test] fn opennow_ps4_prefs_and_favorites_roundtrip(){
        let old=Session::local(&json!({"access_token":"abc"})).unwrap();
        assert_eq!((old.kb_lang,old.deadzone,old.rumble,old.diag_log,old.hud,old.ui_stick),(0,1,1,1,0,1));
        assert!(old.favorites.is_empty());
        let mut s=Session{auth:"Bearer x".into(),kb_lang:1,deadzone:3,rumble:0,hud:2,diag_log:0,ui_stick:0,..Session::default()};
        assert!(toggle_favorite(&mut s.favorites,101));
        assert!(toggle_favorite(&mut s.favorites,202));
        assert!(!toggle_favorite(&mut s.favorites,101));
        let v:Value=serde_json::from_slice(&s.encoded()).unwrap();
        let r=Session::local(&v).unwrap();
        assert_eq!((r.kb_lang,r.deadzone,r.rumble,r.hud,r.diag_log,r.ui_stick),(1,3,0,2,0,0));
        assert_eq!(r.favorites,vec![202]);
        assert_eq!(kb_lang_win(r.kb_lang),1055);
        assert_eq!(kb_lang_code(r.kb_lang),"tr");
        assert_eq!(deadzone_radius(r.deadzone),34);
        assert_eq!(deadzone_name(r.deadzone),"Çok Geniş (34)");
    }
    #[test] fn rumble_parser_and_diag_sanitizer(){
        assert_eq!(parse_rumble_cmd(&json!({"type":"controller","action":"vibrate","strongMagnitude":0.5,"weakMagnitude":1.0})),Some((127,255)));
        assert_eq!(parse_rumble_cmd(&json!({"type":"controller","action":"rumble","data":{"largeMotor":180,"smallMotor":64}})),Some((180,64)));
        assert_eq!(parse_rumble_cmd(&json!({"type":"controller","action":"connected"})),None);
        let safe=sanitize_diag_line("Authorization: Bearer secret123 ?token=abc&sig=xyz&sessionId=sid99");
        assert!(!safe.contains("secret123") && !safe.contains("abc") && !safe.contains("xyz") && !safe.contains("sid99"));
        assert!(safe.contains("***"));
    }
    #[test] fn cover_url_extraction_and_validation(){
        assert_eq!(find_cover_url(&json!({"cover":"https://cdn.example.com/a.jpg"})),"https://cdn.example.com/a.jpg");
        assert_eq!(find_cover_url(&json!({"cover":"//cdn.example.com/b.png"})),"https://cdn.example.com/b.png");
        assert_eq!(find_cover_url(&json!({"poster":"/images/c.jpg"})),"https://cloud.boosteroid.com/images/c.jpg");
        assert_eq!(find_cover_url(&json!({"images":[{"url":"https://cdn.example.com/d.webp"},{"url":"https://cdn.example.com/e.png"}]})),"https://cdn.example.com/e.png");
        assert_eq!(find_cover_url(&json!({"media":{"cover":{"large":"https://cdn.example.com/f.jpg"}}})),"https://cdn.example.com/f.jpg");
        assert_eq!(find_cover_url(&json!({"cover":"http://insecure.example.com/x.jpg"})),"");
        assert_eq!(find_cover_url(&json!({"cover":"https://cdn.example.com/bad url.jpg"})),"");
        assert_eq!(find_cover_url(&json!({"cover":"https://cdn.example.com/only.webp?v=1"})),"https://cdn.example.com/only.webp?v=1");
        let g=game(&json!({"id":99,"name":"Test","coverUrl":"https://cdn.example.com/99.jpg"})).unwrap();
        assert_eq!(g.cover,"https://cdn.example.com/99.jpg");
        let outer=game(&json!({"coverUrl":"https://cdn.example.com/outer.jpg","application":{"id":100,"name":"Outer"}})).unwrap();
        assert_eq!(outer.cover,"https://cdn.example.com/outer.jpg");
    }
    #[test] fn virtual_keyboard_vk_and_wheel_delta(){
        assert_eq!(char_to_vk_shift('A',false),Some((b'A',false)));
        assert_eq!(char_to_vk_shift('A',true),Some((b'A',true)));
        assert_eq!(char_to_vk_shift('7',true),Some((b'7',false)));
        assert_eq!(char_to_vk_shift('@',false),Some((b'2',true)));
        assert_eq!(char_to_vk_shift('_',false),Some((189,true)));
        assert_eq!(char_to_vk_shift('-',false),Some((189,false)));
        assert_eq!(char_to_vk_shift('.',false),Some((190,false)));
        assert_eq!(char_to_vk_shift('?',false),Some((191,true)));
        assert_eq!(char_to_vk_shift('Ş',true),Some((b'S',true)));
        assert_eq!(mouse_wheel_delta(true),-1);
        assert_eq!(mouse_wheel_delta(false),1);
    }
    #[test] fn changelog_cleaning_and_release_parsing(){
        let body="## Yenilikler\n- **Canlı** changelog [detay](https://github.com/boysplaydraw/crownsoid)\n* `terminating` sinyali düzeltildi\n---\n```\nignored code\n```\n<!-- hidden -->\n+ Sol analog ölü bölge Çok Geniş (34)\n";
        let lines=clean_changelog_lines(body,6);
        assert_eq!(lines[0],"Yenilikler");
        assert_eq!(lines[1],"• Canlı changelog detay");
        assert_eq!(lines[2],"• terminating sinyali düzeltildi");
        assert_eq!(lines[3],"• Sol analog ölü bölge Çok Geniş (34)");
        assert_eq!(lines.len(),4);

        let long=format!("- {}","ş".repeat(140));
        let truncated=clean_changelog_lines(&long,2);
        assert_eq!(truncated[0].chars().count(),118);
        assert!(truncated[0].ends_with("..."));

        let api=json!([
            {"tag_name":"v0.1.16","draft":false,"prerelease":false,"html_url":"https://github.com/boysplaydraw/crownsoid/releases/tag/v0.1.16","body":"- Performans paneli","assets":[{"name":"PS4.pkg"}]},
            {"tag_name":"v0.1.19-draft","draft":true,"prerelease":false,"html_url":"https://github.com/boysplaydraw/crownsoid/releases/tag/v0.1.19","body":"- Taslak","assets":[{"name":"PS4.pkg"}]},
            {"tag_name":"v0.1.18","draft":false,"prerelease":false,"html_url":"https://github.com/boysplaydraw/crownsoid/releases/tag/v0.1.18","body":"- **Yeni** oturum kapatma","assets":[{"name":"PS4.pkg"}]}
        ]);
        let upd=parse_ps4_update(&api,"0.1.17").unwrap();
        assert_eq!(upd.tag,"v0.1.18");
        assert_eq!(upd.notes,vec!["• Yeni oturum kapatma"]);
        let log=parse_ps4_changelog(&api,2);
        assert_eq!(log.len(),2);
        assert_eq!(log[0].tag,"v0.1.18");
        assert_eq!(log[1].tag,"v0.1.16");
    }
    #[test] fn store_extraction_multi_and_no_invented_stores(){
        let multi=game(&json!({"id":1,"name":"RDR 2","stores":[{"name":"steam"},{"name":"Rockstar"}]})).unwrap();
        assert_eq!(multi.store,"Steam, Rockstar Games Launcher");
        assert_eq!(split_stores(&multi.store),vec!["Steam","Rockstar Games Launcher"]);
        let launcher=game(&json!({"id":2,"name":"FC 25","launcher":{"slug":"ea-app"}})).unwrap();
        assert_eq!(launcher.store,"EA App");
        let icon=game(&json!({"id":3,"name":"Fortnite","storeIcon":"https://cdn.example.com/epic-games.svg"})).unwrap();
        assert_eq!(icon.store,"Epic Games");
        let title_fb=game(&json!({"id":4,"name":"GTA V (Rockstar)","genres":["Action"]})).unwrap();
        assert_eq!(title_fb.store,"Rockstar Games Launcher");
        let outer=game(&json!({"store":"uplay","application":{"id":5,"name":"AC"}})).unwrap();
        assert_eq!(outer.store,"Ubisoft Connect");
        let none=game(&json!({"id":6,"name":"Unknown","genres":["RPG"]})).unwrap();
        assert!(none.store.is_empty());
    }
    #[test] fn profile_and_subscription_parsing_ps4(){
        let mut p=Profile::default();
        p.merge_json(&json!({"data":{
            "displayName":"Ada Lovelace",
            "email":"ada@example.com",
            "countryCode":"TR",
            "subscription":{"planName":"Ultra","isActive":true,"status":"ACTIVE","expiresAt":"2027-01-15T12:00:00Z"}
        }}));
        assert_eq!(p.display_name,"Ada Lovelace");
        assert_eq!(p.email,"ada@example.com");
        assert_eq!(p.country,"TR");
        assert_eq!(p.subscription_active,Some(true));
        assert_eq!(p.subscription_status,"Aktif");
        assert_eq!(p.subscription_plan,"Ultra");
        assert_eq!(p.subscription_until,"15.01.2027");

        let mut exp=Profile::default();
        exp.merge_json(&json!({"isActive":false,"status":"EXPIRED"}));
        assert_eq!(exp.subscription_active,Some(false));
        assert_eq!(exp.subscription_status,"Süresi Doldu");

        let mut arr=Profile::default();
        arr.merge_json(&json!({"subscriptions":[
            {"planName":"Old","isActive":false,"status":"EXPIRED"},
            {"plan":{"name":"Standard"},"status":"ACTIVE","expiresAt":"2026-12-31T00:00:00Z"}
        ]}));
        assert_eq!(arr.subscription_active,Some(true));
        assert_eq!(arr.subscription_plan,"Standard");
        assert_eq!(arr.subscription_until,"31.12.2026");

        let jwt=Profile::from_jwt("Bearer aaa.eyJuYW1lIjoiSldUIFVzZXIiLCJlbWFpbCI6Imp3dEBleGFtcGxlLmNvbSIsImNvdW50cnkiOiJERSJ9.ccc");
        assert_eq!(jwt.display_name,"JWT User");
        assert_eq!(jwt.email,"jwt@example.com");
        assert_eq!(jwt.country,"DE");

        let mut real=Profile::default();
        real.merge_json(&json!([{
            "isActive":true,
            "statusCode":"STATUS_ACTIVE",
            "nextPaymentDatetime":"2027-01-25 14:30:00",
            "billingPlan":{"title":"Ultra"},
            "billingTariff":{"title":"Ultra Monthly"}
        }]));
        assert_eq!(real.subscription_active,Some(true));
        assert_eq!(real.subscription_status,"Aktif");
        assert_eq!(real.subscription_plan,"Ultra");
        assert_eq!(real.subscription_until,"25.01.2027");
    }
    #[test] fn diag_masks_every_bearer(){
        assert_eq!(sanitize_diag_line("Bearer *** bEaReR  two Bearer three"),"Bearer *** bEaReR  *** Bearer ***");
    }
    #[test] fn signed_out_record_cannot_resume(){
        let s=Session::local(&json!({"access_token":"","last":{"sessionId":"old","appId":9}})).unwrap();
        assert!(s.auth.is_empty() && s.last.is_none());
    }
    #[test] fn clear_auth_preserves_preferences(){
        let mut s=Session{
            auth:"Bearer tok".into(),
            extra:"ext".into(),
            refresh:"ref".into(),
            res:1,fps:1,mbps:25,hwdec:0,hud:2,auto_update:0,
            kb_lang:1,deadzone:3,rumble:0,diag_log:0,ui_stick:0,
            favorites:vec![11,22],
            last:Some(Active{app:99,sid:"sid-99".into(),name:"Game".into()}),
        };
        s.clear_auth();
        assert!(s.auth.is_empty() && s.extra.is_empty() && s.refresh.is_empty() && s.last.is_none());
        assert_eq!((s.res,s.fps,s.mbps,s.hwdec,s.hud,s.auto_update),(1,1,25,0,2,0));
        assert_eq!((s.kb_lang,s.deadzone,s.rumble,s.diag_log,s.ui_stick),(1,3,0,0,0));
        assert_eq!(s.favorites,vec![11,22]);
        let stored:Value=serde_json::from_slice(&s.encoded()).unwrap();
        let restored=Session::local(&stored).unwrap();
        assert!(restored.auth.is_empty());
        assert_eq!((restored.res,restored.fps,restored.mbps,restored.hwdec,restored.hud,restored.auto_update),(1,1,25,0,2,0));
        assert_eq!(restored.favorites,vec![11,22]);
    }
}
