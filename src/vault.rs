use super::{Result, Session, INVALID};
const SAVE_ERR: &str = "Oturum güvenli kaydedilemedi. Kapatınca tekrar giriş gerekir.";
const READ_ERR: &str = "Kayıtlı oturum açılamadı. QR ile giriş yap.";
const DELETE_ERR: &str = "Kayıtlı oturum silinemedi. Tekrar çıkış yapmayı dene.";

fn encode(session: &Session) -> String {
    json::stringify(json::object! {
        "access_token":session.authorization.as_str(),
        "authorization_data":session.auth_data.as_deref(),
        "refresh_token":session.refresh.as_deref()
    })
}
pub(super) fn save(session: &Session) -> Result<()> {
    platform::put(encode(session).as_bytes()).map_err(|_| SAVE_ERR)?;
    if load().ok().flatten().as_ref() != Some(session) {
        return Err(SAVE_ERR);
    }
    Ok(())
}
pub(super) fn load() -> Result<Option<Session>> {
    let Some(bytes) = platform::get().map_err(|_| READ_ERR)? else {
        return Ok(None);
    };
    let text = std::str::from_utf8(&bytes).map_err(|_| INVALID)?;
    Session::parse(text, None).map(Some).map_err(|_| READ_ERR)
}
pub(super) fn clear() -> Result<()> {
    platform::clear_resume().map_err(|_| DELETE_ERR)?;
    platform::remove().map_err(|_| DELETE_ERR)
}
pub(super) use platform::{clear_resume, remember, resume};

#[cfg(windows)]
mod platform {
    use std::{
        fs, io,
        path::{Path, PathBuf},
        ptr,
    };
    #[repr(C)]
    struct Blob {
        len: u32,
        data: *mut u8,
    }
    #[link(name = "crypt32")]
    extern "system" {
        fn CryptProtectData(
            input: *const Blob,
            desc: *const u16,
            entropy: *const Blob,
            reserved: *mut u8,
            prompt: *mut u8,
            flags: u32,
            out: *mut Blob,
        ) -> i32;
        fn CryptUnprotectData(
            input: *const Blob,
            desc: *mut *mut u16,
            entropy: *const Blob,
            reserved: *mut u8,
            prompt: *mut u8,
            flags: u32,
            out: *mut Blob,
        ) -> i32;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn LocalFree(p: *mut u8) -> *mut u8;
    }
    fn transform(bytes: &[u8], protect: bool) -> io::Result<Vec<u8>> {
        if bytes.is_empty() || bytes.len() > 1024 * 1024 {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let input = Blob {
            len: bytes.len() as u32,
            data: bytes.as_ptr().cast_mut(),
        };
        let mut out = Blob {
            len: 0,
            data: ptr::null_mut(),
        };
        // User scope, CRYPTPROTECT_UI_FORBIDDEN. DPAPI allocates the result with LocalAlloc.
        unsafe {
            let ok = if protect {
                CryptProtectData(
                    &input,
                    ptr::null(),
                    ptr::null(),
                    ptr::null_mut(),
                    ptr::null_mut(),
                    1,
                    &mut out,
                )
            } else {
                CryptUnprotectData(
                    &input,
                    ptr::null_mut(),
                    ptr::null(),
                    ptr::null_mut(),
                    ptr::null_mut(),
                    1,
                    &mut out,
                )
            };
            if ok == 0 || out.data.is_null() {
                return Err(io::Error::last_os_error());
            }
            let data = std::slice::from_raw_parts(out.data, out.len as usize).to_vec();
            LocalFree(out.data);
            Ok(data)
        }
    }
    fn path() -> io::Result<PathBuf> {
        Ok(
            PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or(io::ErrorKind::NotFound)?)
                .join("Crownsoid")
                .join("boosteroid.dpapi"),
        )
    }
    fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
        let encrypted = transform(bytes, true)?;
        fs::create_dir_all(path.parent().unwrap())?;
        let temp = path.with_extension(format!("{}.tmp", std::process::id()));
        let result = fs::write(&temp, encrypted).and_then(|()| fs::rename(&temp, path));
        if result.is_err() {
            let _ = fs::remove_file(temp);
        }
        result
    }
    pub fn put(bytes: &[u8]) -> io::Result<()> {
        write(&path()?, bytes)
    }
    pub fn remember(game: u64, id: &str) -> io::Result<()> {
        write(
            &path()?.with_file_name("resume.dpapi"),
            format!("{game}\n{id}").as_bytes(),
        )
    }
    pub fn resume() -> Option<(u64, String)> {
        let data = read(&path().ok()?.with_file_name("resume.dpapi")).ok()??;
        let (game, id) = std::str::from_utf8(&data).ok()?.split_once('\n')?;
        Some((game.parse().ok()?, id.to_owned()))
    }
    pub fn clear_resume() -> io::Result<()> {
        match fs::remove_file(path()?.with_file_name("resume.dpapi")) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            other => other,
        }
    }
    pub fn get() -> io::Result<Option<Vec<u8>>> {
        read(&path()?)
    }
    fn read(path: &Path) -> io::Result<Option<Vec<u8>>> {
        if !path.try_exists()? {
            return Ok(None);
        }
        if fs::metadata(&path)?.len() > 1024 * 1024 {
            return Err(io::ErrorKind::InvalidData.into());
        }
        transform(&fs::read(path)?, false).map(Some)
    }
    pub fn remove() -> io::Result<()> {
        match fs::remove_file(path()?) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            result => result,
        }
    }
    #[test]
    #[ignore = "Windows integration test: requires an interactive user profile with DPAPI"]
    fn windows_user_encryption() {
        let secret = b"crownsoid-unit-test-only";
        let mut sealed = transform(secret, true).unwrap();
        assert!(!sealed.windows(secret.len()).any(|v| v == secret));
        assert_eq!(transform(&sealed, false).unwrap(), secret);
        let end = sealed.len() - 1;
        sealed[end] ^= 1;
        assert!(transform(&sealed, false).is_err());
    }
}
#[cfg(target_os = "linux")]
mod platform {
    use std::{
        io::{self, Write},
        process::Stdio,
    };
    fn keyring(
        op: &str,
        service: &str,
        label: &str,
        bytes: Option<&[u8]>,
    ) -> io::Result<Option<Vec<u8>>> {
        let mut cmd = super::super::helper("secret-tool");
        cmd.arg(op);
        if op == "store" {
            cmd.arg(format!("--label={label}"));
        }
        let mut child = cmd
            .args(["application", "crownsoid", "service", service])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        if let Some(value) = bytes {
            child.stdin.take().unwrap().write_all(value)?;
        }
        let out = child.wait_with_output()?;
        if !out.status.success() {
            if op == "lookup" && out.status.code() == Some(1) {
                return Ok(None);
            }
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        Ok(Some(out.stdout))
    }
    pub fn get() -> io::Result<Option<Vec<u8>>> {
        keyring("lookup", "boosteroid", "Crownsoid Boosteroid", None)
    }
    pub fn put(data: &[u8]) -> io::Result<()> {
        keyring("store", "boosteroid", "Crownsoid Boosteroid", Some(data)).map(|_| ())
    }
    pub fn remove() -> io::Result<()> {
        keyring("clear", "boosteroid", "Crownsoid Boosteroid", None).map(|_| ())
    }
    pub fn remember(game: u64, id: &str) -> io::Result<()> {
        let value = format!("{game}\n{id}");
        keyring(
            "store",
            "boosteroid-resume",
            "Crownsoid Boosteroid Resume",
            Some(value.as_bytes()),
        )
        .map(|_| ())
    }
    pub fn resume() -> Option<(u64, String)> {
        let data = keyring(
            "lookup",
            "boosteroid-resume",
            "Crownsoid Boosteroid Resume",
            None,
        )
        .ok()??;
        let (game, id) = std::str::from_utf8(&data).ok()?.split_once('\n')?;
        let trimmed = id.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            return None;
        }
        Some((game.trim().parse().ok()?, trimmed.to_owned()))
    }
    pub fn clear_resume() -> io::Result<()> {
        match keyring(
            "clear",
            "boosteroid-resume",
            "Crownsoid Boosteroid Resume",
            None,
        ) {
            Ok(_) => Ok(()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e),
        }
    }
}
#[cfg(target_os = "macos")]
mod platform {
    use std::{ffi::c_void, ptr};
    type Item = *mut c_void;
    const SERVICE: &[u8] = b"Crownsoid";
    const ACCOUNT: &[u8] = b"Boosteroid";
    const RESUME_ACCOUNT: &[u8] = b"BoosteroidResume";
    #[link(name = "Security", kind = "framework")]
    extern "C" {
        fn SecKeychainFindGenericPassword(
            k: Item,
            sl: u32,
            s: *const u8,
            al: u32,
            a: *const u8,
            len: *mut u32,
            bytes: *mut Item,
            item: *mut Item,
        ) -> i32;
        fn SecKeychainAddGenericPassword(
            k: Item,
            sl: u32,
            s: *const u8,
            al: u32,
            a: *const u8,
            len: u32,
            bytes: *const u8,
            item: *mut Item,
        ) -> i32;
        fn SecKeychainItemModifyAttributesAndData(
            item: Item,
            attr: Item,
            len: u32,
            bytes: *const u8,
        ) -> i32;
        fn SecKeychainItemDelete(item: Item) -> i32;
        fn SecKeychainItemFreeContent(attr: Item, bytes: Item) -> i32;
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFRelease(item: Item);
    }
    struct Entry(Item);
    impl Drop for Entry {
        fn drop(&mut self) {
            unsafe { CFRelease(self.0) }
        }
    }
    fn find(account: &[u8]) -> Result<Option<(Entry, Vec<u8>)>, ()> {
        let mut len = 0;
        let mut bytes = ptr::null_mut();
        let mut item = ptr::null_mut();
        unsafe {
            match SecKeychainFindGenericPassword(
                ptr::null_mut(),
                SERVICE.len() as u32,
                SERVICE.as_ptr(),
                account.len() as u32,
                account.as_ptr(),
                &mut len,
                &mut bytes,
                &mut item,
            ) {
                -25300 => return Ok(None),
                0 => (),
                _ => return Err(()),
            }
            let data = if bytes.is_null() {
                vec![]
            } else {
                std::slice::from_raw_parts(bytes.cast::<u8>(), len as usize).to_vec()
            };
            SecKeychainItemFreeContent(ptr::null_mut(), bytes);
            Ok(Some((Entry(item), data)))
        }
    }
    fn put_item(account: &[u8], data: &[u8]) -> Result<(), ()> {
        let status = unsafe {
            match find(account)? {
                Some((item, _)) => SecKeychainItemModifyAttributesAndData(
                    item.0,
                    ptr::null_mut(),
                    data.len() as u32,
                    data.as_ptr(),
                ),
                None => SecKeychainAddGenericPassword(
                    ptr::null_mut(),
                    SERVICE.len() as u32,
                    SERVICE.as_ptr(),
                    account.len() as u32,
                    account.as_ptr(),
                    data.len() as u32,
                    data.as_ptr(),
                    ptr::null_mut(),
                ),
            }
        };
        if status == 0 {
            Ok(())
        } else {
            Err(())
        }
    }
    fn remove_item(account: &[u8]) -> Result<(), ()> {
        if let Some((item, _)) = find(account)? {
            if unsafe { SecKeychainItemDelete(item.0) } != 0 {
                return Err(());
            }
        }
        Ok(())
    }
    pub fn get() -> Result<Option<Vec<u8>>, ()> {
        Ok(find(ACCOUNT)?.map(|(_, data)| data))
    }
    pub fn put(data: &[u8]) -> Result<(), ()> {
        put_item(ACCOUNT, data)
    }
    pub fn remove() -> Result<(), ()> {
        remove_item(ACCOUNT)
    }
    pub fn remember(game: u64, id: &str) -> Result<(), ()> {
        put_item(RESUME_ACCOUNT, format!("{game}\n{id}").as_bytes())
    }
    pub fn resume() -> Option<(u64, String)> {
        let data = find(RESUME_ACCOUNT).ok()??.1;
        let (game, id) = std::str::from_utf8(&data).ok()?.split_once('\n')?;
        Some((game.parse().ok()?, id.to_owned()))
    }
    pub fn clear_resume() -> Result<(), ()> {
        remove_item(RESUME_ACCOUNT)
    }
}

#[test]
fn session_format_roundtrip() {
    let s = Session::parse(
        r#"{"access_token":"abc.def.ghi","user_data":"abc123","refresh_token":"def456"}"#,
        None,
    )
    .unwrap();
    let restored = Session::parse(&encode(&s), None).unwrap();
    assert_eq!(restored.headers(), s.headers());
    assert_eq!(restored.refresh, s.refresh);
}
