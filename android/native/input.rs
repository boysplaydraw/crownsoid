//! JNI input translation shared between phone, tablet and TV.
//! Pure integer mapping, no allocator, platform headers or runtime calls.
#![cfg_attr(freestanding, feature(no_core,lang_items))]
#![cfg_attr(freestanding, no_core)]
#![allow(internal_features, non_snake_case)]
#[cfg(freestanding)] #[lang="sized"] pub trait Sized {}
#[cfg(freestanding)] #[lang="copy"] pub trait Copy {}
#[cfg(freestanding)] impl Copy for i32{}
#[cfg(freestanding)] #[lang="freeze"] pub unsafe trait Freeze {}

#[no_mangle]
pub extern "C" fn Java_dev_crownsoid_Input_keyboard(_: *mut u8, _: *mut u8, key:i32)->i32{
    // Android KeyEvent to the virtual key codes used on the streaming channel.
    match key {
        7=>48,8=>49,9=>50,10=>51,11=>52,12=>53,13=>54,14=>55,15=>56,16=>57,
        19=>38,20=>40,21=>37,22=>39,23|66|160=>13,
        29=>65,30=>66,31=>67,32=>68,33=>69,34=>70,35=>71,36=>72,37=>73,38=>74,
        39=>75,40=>76,41=>77,42=>78,43=>79,44=>80,45=>81,46=>82,47=>83,48=>84,
        49=>85,50=>86,51=>87,52=>88,53=>89,54=>90,
        55=>188,56=>190,57=>164,58=>165,59=>160,60=>161,61=>9,62=>32,67=>8,
        68=>192,69=>189,70=>187,71=>219,72=>221,73=>220,74=>186,75=>222,76=>191,
        92=>33,93=>34,111=>27,112=>46,113=>162,114=>163,115=>20,116=>145,
        117=>91,118=>92,120=>44,121=>19,122=>36,123=>35,124=>45,
        131=>112,132=>113,133=>114,134=>115,135=>116,136=>117,137=>118,138=>119,
        139=>120,140=>121,141=>122,142=>123,143=>144,144=>96,145=>97,146=>98,
        147=>99,148=>100,149=>101,150=>102,151=>103,152=>104,153=>105,154=>111,
        155=>106,156=>109,157=>107,158=>110,_=>0
    }
}
#[no_mangle]
pub extern "C" fn Java_dev_crownsoid_Input_pad(_: *mut u8,_: *mut u8,key:i32)->i32{
    // One-based so unknown buttons cannot trigger A. 11/12 are analog triggers.
    match key {
        96=>1,97=>2,99=>3,100=>4,102=>5,103=>6,109=>7,108=>8,106=>9,107=>10,
        104=>11,105=>12,19=>13,22=>14,20=>15,21=>16,_=>0
    }
}
#[cfg(test)]
#[test]
fn android_controls(){
    let p=std::ptr::null_mut();
    let key=|k|Java_dev_crownsoid_Input_keyboard(p,p,k);
    let button=|k|Java_dev_crownsoid_Input_pad(p,p,k);
    assert_eq!([key(19),key(20),key(21),key(22),key(23)],[38,40,37,39,13]);
    for i in 0..26 {assert_eq!(key(29+i),65+i);}
    assert_eq!([button(96),button(97),button(109),button(108),button(4)],[1,2,7,8,0]);
    assert_eq!(key(4),0);
}

