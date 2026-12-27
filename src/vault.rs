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
#[cfg(any(test, target_os = "linux"))]
mod fallback_crypto {
    use crate::update::Sha256;

    const MAGIC: &[u8; 5] = b"CRWN1";
    const NONCE_LEN: usize = 16;
    const TAG_LEN: usize = 32;

    fn sha256(data: &[u8]) -> [u8; 32] {
        let mut h = Sha256::new();
        h.update(data);
        h.finish_bytes()
    }

    fn hmac_sha256(key: &[u8; 32], parts: &[&[u8]]) -> [u8; 32] {
        let mut ipad = [0x36u8; 64];
        let mut opad = [0x5cu8; 64];
        for i in 0..32 {
            ipad[i] ^= key[i];
            opad[i] ^= key[i];
        }
        let mut inner = Sha256::new();
        inner.update(&ipad);
        for p in parts {
            inner.update(p);
        }
        let inner_hash = inner.finish_bytes();
        let mut outer = Sha256::new();
        outer.update(&opad);
        outer.update(&inner_hash);
        outer.finish_bytes()
    }

    pub(super) fn derive_key(machine_id: &[u8], home: &[u8], user: &[u8]) -> [u8; 32] {
        let mut h = Sha256::new();
        h.update(b"crownsoid-linux-vault-v1\0");
        h.update(&(machine_id.len() as u32).to_be_bytes());
        h.update(machine_id);
        h.update(&(home.len() as u32).to_be_bytes());
        h.update(home);
        h.update(&(user.len() as u32).to_be_bytes());
        h.update(user);
        h.finish_bytes()
    }

    fn xor_keystream(enc_key: &[u8; 32], nonce: &[u8; NONCE_LEN], data: &mut [u8]) {
        for (block_idx, chunk) in data.chunks_mut(32).enumerate() {
            let mut h = Sha256::new();
            h.update(enc_key);
            h.update(nonce);
            h.update(&(block_idx as u64).to_be_bytes());
            let ks = h.finish_bytes();
            for (b, k) in chunk.iter_mut().zip(ks.iter()) {
                *b ^= *k;
            }
        }
    }

    fn ct_eq(a: &[u8], b: &[u8]) -> bool {
        if a.len() != b.len() {
            return false;
        }
        let mut diff = 0u8;
        for (x, y) in a.iter().zip(b.iter()) {
            diff |= x ^ y;
        }
        diff == 0
    }

    pub(super) fn seal(key: &[u8; 32], nonce: [u8; NONCE_LEN], plaintext: &[u8]) -> Vec<u8> {
        let enc_key = sha256(&[&key[..], b"enc"].concat());
        let mac_key = sha256(&[&key[..], b"mac"].concat());
        let mut ct = plaintext.to_vec();
        xor_keystream(&enc_key, &nonce, &mut ct);
        let tag = hmac_sha256(&mac_key, &[MAGIC, &nonce, &ct]);
        let mut out = Vec::with_capacity(MAGIC.len() + NONCE_LEN + ct.len() + TAG_LEN);
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&nonce);
        out.extend_from_slice(&ct);
        out.extend_from_slice(&tag);
        out
    }

    pub(super) fn unseal(key: &[u8; 32], blob: &[u8]) -> Option<Vec<u8>> {
        let min_len = MAGIC.len() + NONCE_LEN + TAG_LEN;
        if blob.len() < min_len || blob.len() > 1024 * 1024 + min_len || &blob[..5] != MAGIC {
            return None;
        }
        let nonce: [u8; NONCE_LEN] = blob[5..5 + NONCE_LEN].try_into().ok()?;
        let ct_end = blob.len() - TAG_LEN;
        let ct = &blob[5 + NONCE_LEN..ct_end];
        let tag = &blob[ct_end..];
        let enc_key = sha256(&[&key[..], b"enc"].concat());
        let mac_key = sha256(&[&key[..], b"mac"].concat());
        let expected = hmac_sha256(&mac_key, &[MAGIC, &nonce, ct]);
        if !ct_eq(tag, &expected) {
            return None;
        }
        let mut pt = ct.to_vec();
        xor_keystream(&enc_key, &nonce, &mut pt);
        Some(pt)
    }
}

#[cfg(target_os = "linux")]
mod platform {
    use super::fallback_crypto;
    use std::{
        fs,
        io::{self, Read, Write},
        os::unix::fs::PermissionsExt,
        path::PathBuf,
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
    fn vault_dir() -> io::Result<PathBuf> {
        let base = if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty())
        {
            PathBuf::from(xdg)
        } else {
            let home = std::env::var_os("HOME")
                .filter(|v| !v.is_empty())
                .ok_or(io::ErrorKind::NotFound)?;
            PathBuf::from(home).join(".config")
        };
        Ok(base.join("Crownsoid"))
    }
    fn vault_path(name: &str) -> io::Result<PathBuf> {
        Ok(vault_dir()?.join(name))
    }
    fn process_uid() -> String {
        if let Ok(status) = fs::read_to_string("/proc/self/status") {
            if let Some(line) = status.lines().find(|l| l.starts_with("Uid:")) {
                if let Some(real_uid) = line.split_whitespace().nth(1) {
                    return real_uid.to_owned();
                }
            }
        }
        std::env::var("USER")
            .or_else(|_| std::env::var("LOGNAME"))
            .unwrap_or_default()
    }
    fn load_or_create_salt() -> io::Result<[u8; 32]> {
        let dir = vault_dir()?;
        let path = dir.join(".vault.key");
        if path.is_file() {
            let bytes = fs::read(&path)?;
            if bytes.len() == 32 {
                let mut salt = [0u8; 32];
                salt.copy_from_slice(&bytes);
                return Ok(salt);
            }
        }
        fs::create_dir_all(&dir)?;
        let _ = fs::set_permissions(&dir, fs::Permissions::from_mode(0o700));
        let mut salt = [0u8; 32];
        fs::File::open("/dev/urandom")?.read_exact(&mut salt)?;
        let temp = dir.join(format!(".vault.key.{}.tmp", std::process::id()));
        let res = (|| -> io::Result<()> {
            let mut f = fs::OpenOptions::new()
                .create(true)
                .truncate(true)
                .write(true)
                .open(&temp)?;
            fs::set_permissions(&temp, fs::Permissions::from_mode(0o600))?;
            f.write_all(&salt)?;
            f.sync_all()?;
            drop(f);
            fs::rename(&temp, &path)?;
            let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o600));
            Ok(())
        })();
        if res.is_err() {
            let _ = fs::remove_file(&temp);
        }
        res.map(|()| salt)
    }
    fn machine_key() -> io::Result<[u8; 32]> {
        let mut machine_id = fs::read_to_string("/etc/machine-id")
            .or_else(|_| fs::read_to_string("/var/lib/dbus/machine-id"))
            .unwrap_or_default();
        if machine_id.trim().is_empty() {
            let salt = load_or_create_salt()?;
            let mut hex = String::with_capacity(64);
            for b in salt {
                use std::fmt::Write;
                let _ = write!(hex, "{b:02x}");
            }
            machine_id = hex;
        }
        let home = std::env::var("HOME").unwrap_or_default();
        let uid = process_uid();
        Ok(fallback_crypto::derive_key(
            machine_id.trim().as_bytes(),
            home.as_bytes(),
            uid.as_bytes(),
        ))
    }
    fn random_nonce() -> io::Result<[u8; 16]> {
        let mut nonce = [0u8; 16];
        fs::File::open("/dev/urandom")?.read_exact(&mut nonce)?;
        Ok(nonce)
    }
    fn file_put(name: &str, data: &[u8]) -> io::Result<()> {
        if data.is_empty() || data.len() > 1024 * 1024 {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let dir = vault_dir()?;
        fs::create_dir_all(&dir)?;
        let _ = fs::set_permissions(&dir, fs::Permissions::from_mode(0o700));
        let path = dir.join(name);
        let temp = dir.join(format!("{name}.{}.tmp", std::process::id()));
        let blob = fallback_crypto::seal(&machine_key()?, random_nonce()?, data);
        let res = (|| -> io::Result<()> {
            let mut f = fs::OpenOptions::new()
                .create(true)
                .truncate(true)
                .write(true)
                .open(&temp)?;
            fs::set_permissions(&temp, fs::Permissions::from_mode(0o600))?;
            f.write_all(&blob)?;
            f.sync_all()?;
            drop(f);
            fs::rename(&temp, &path)?;
            let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o600));
            Ok(())
        })();
        if res.is_err() {
            let _ = fs::remove_file(&temp);
        }
        res
    }
    fn file_get(name: &str) -> io::Result<Option<Vec<u8>>> {
        let path = vault_path(name)?;
        if !path.is_file() {
            return Ok(None);
        }
        if fs::metadata(&path)?.len() > 1024 * 1024 + 64 {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let blob = fs::read(&path)?;
        fallback_crypto::unseal(&machine_key()?, &blob)
            .map(Some)
            .ok_or_else(|| io::ErrorKind::InvalidData.into())
    }
    fn file_remove(name: &str) -> io::Result<()> {
        match fs::remove_file(vault_path(name)?) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            other => other,
        }
    }
    pub fn get() -> io::Result<Option<Vec<u8>>> {
        match keyring("lookup", "boosteroid", "Crownsoid Boosteroid", None) {
            Ok(Some(v)) => Ok(Some(v)),
            _ => file_get("session.vault"),
        }
    }
    pub fn put(data: &[u8]) -> io::Result<()> {
        match keyring("store", "boosteroid", "Crownsoid Boosteroid", Some(data)) {
            Ok(_) => {
                let _ = file_remove("session.vault");
                Ok(())
            }
            Err(_) => file_put("session.vault", data),
        }
    }
    pub fn remove() -> io::Result<()> {
        let _ = keyring("clear", "boosteroid", "Crownsoid Boosteroid", None);
        file_remove("session.vault")
    }
    pub fn remember(game: u64, id: &str) -> io::Result<()> {
        let value = format!("{game}\n{id}");
        match keyring(
            "store",
            "boosteroid-resume",
            "Crownsoid Boosteroid Resume",
            Some(value.as_bytes()),
        ) {
            Ok(_) => {
                let _ = file_remove("resume.vault");
                Ok(())
            }
            Err(_) => file_put("resume.vault", value.as_bytes()),
        }
    }
    pub fn resume() -> Option<(u64, String)> {
        let data = match keyring(
            "lookup",
            "boosteroid-resume",
            "Crownsoid Boosteroid Resume",
            None,
        ) {
            Ok(Some(v)) => v,
            _ => file_get("resume.vault").ok()??,
        };
        let (game, id) = std::str::from_utf8(&data).ok()?.split_once('\n')?;
        let trimmed = id.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            return None;
        }
        Some((game.trim().parse().ok()?, trimmed.to_owned()))
    }
    pub fn clear_resume() -> io::Result<()> {
        let _ = keyring(
            "clear",
            "boosteroid-resume",
            "Crownsoid Boosteroid Resume",
            None,
        );
        file_remove("resume.vault")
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

#[test]
fn linux_vault_crypto_roundtrip_and_tamper_detection() {
    let key = fallback_crypto::derive_key(b"machine-abc", b"/home/tester", b"tester");
    let other_key = fallback_crypto::derive_key(b"machine-xyz", b"/home/tester", b"tester");
    let secret = b"crownsoid-session-payload-test-1234567890";
    let nonce1 = [1u8; 16];
    let nonce2 = [2u8; 16];
    let sealed1 = fallback_crypto::seal(&key, nonce1, secret);
    let sealed2 = fallback_crypto::seal(&key, nonce2, secret);
    assert_ne!(sealed1, sealed2);
    assert!(!sealed1.windows(secret.len()).any(|w| w == secret));
    assert_eq!(fallback_crypto::unseal(&key, &sealed1).as_deref(), Some(&secret[..]));
    assert!(fallback_crypto::unseal(&other_key, &sealed1).is_none());
    let mut tampered = sealed1.clone();
    let mid = tampered.len() / 2;
    tampered[mid] ^= 0x01;
    assert!(fallback_crypto::unseal(&key, &tampered).is_none());
    let mut bad_tag = sealed1;
    let last = bad_tag.len() - 1;
    bad_tag[last] ^= 0x01;
    assert!(fallback_crypto::unseal(&key, &bad_tag).is_none());
}
