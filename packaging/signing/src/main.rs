//! Maintainer-only tool. No network or remote signing interface. Signing needs the passphrase,
//! typed at the console for each file.
mod backup;
use minisign::{KeyAlgorithm, KeyPair, PublicKey, PublicKeyBox, SecretKey};
use std::{
    env,
    fs::{self, File},
    io::Write,
    path::{Path, PathBuf},
    process::ExitCode,
};
use windows::Win32::{
    Foundation::{HLOCAL, LocalFree},
    Security::Cryptography::*,
};
use zeroize::{Zeroize, Zeroizing};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const PURPOSE: &str = "Not Another Dock Windows update";

fn dpapi(bytes: &mut [u8], protect: bool) -> Result<Zeroizing<Vec<u8>>> {
    let input = CRYPT_INTEGER_BLOB {
        cbData: bytes.len().try_into()?,
        pbData: bytes.as_mut_ptr(),
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    // DPAPI allocates the output using LocalAlloc. The default scope is this user.
    unsafe {
        if protect {
            CryptProtectData(
                &input,
                None,
                None,
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )?;
        } else {
            CryptUnprotectData(
                &input,
                None,
                None,
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )?;
        }
        if output.pbData.is_null() {
            return Err("Empty DPAPI output".into());
        }
        let data = std::slice::from_raw_parts_mut(output.pbData, output.cbData as usize);
        let copy = Zeroizing::new(data.to_vec());
        data.zeroize();
        let _ = LocalFree(HLOCAL(output.pbData.cast()));
        Ok(copy)
    }
}

fn create(path: &Path, data: &[u8]) -> Result<()> {
    let mut file = File::create_new(path)?;
    // A file that could not be written in full was made just now, so it goes again.
    if let Err(e) = file.write_all(data).and_then(|()| file.sync_all()) {
        drop(file);
        let _ = fs::remove_file(path);
        return Err(e.into());
    }
    Ok(())
}

/// The digest as Windows' own tools print it, so it can be compared by eye.
fn sha256(data: &[u8]) -> Result<String> {
    let mut digest = [0u8; 32];
    unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, data, &mut digest) }.ok()?;
    Ok(digest.iter().map(|b| format!("{b:02X}")).collect())
}

/// Signs the bytes and checks the result with the verifier the dock uses.
fn sign(raw: &[u8], public: &str, data: &[u8]) -> Result<String> {
    let secret = SecretKey::from_bytes(raw)?;
    let key = PublicKeyBox::from_string(public)?.into_public_key()?;
    if PublicKey::from_secret_key(&secret)? != key {
        return Err("Unexpected signing key".into());
    }
    let sig = minisign::sign(Some(&key), &secret, data, Some(PURPOSE), None)?.to_string();
    minisign_verify::PublicKey::decode(public)?.verify(
        data,
        &minisign_verify::Signature::decode(&sig)?,
        false,
    )?;
    Ok(sig)
}

fn run(action: Option<&str>, mut args: env::ArgsOs) -> Result<()> {
    let dir = PathBuf::from(env::var_os("LOCALAPPDATA").ok_or("Missing LOCALAPPDATA")?)
        .join("HarborDock-Signing");
    let vault = dir.join("update.key.dpapi");
    let public = Path::new(env!("CARGO_MANIFEST_DIR")).join("update.pub");
    match action {
        Some(action @ ("lock" | "backup" | "restore" | "verify")) => {
            let path = PathBuf::from(args.next().ok_or("Missing key copy file path")?);
            if args.next().is_some() {
                return Err("Use the local passphrase prompt only".into());
            }
            backup::run(action, &path, &vault)?;
        }
        Some("init") => {
            if public.try_exists()? || vault.try_exists()? {
                return Err("Existing key found. Refusing rotation.".into());
            }
            fs::create_dir_all(&dir)?;
            let pair = KeyPair::generate_unencrypted_keypair(KeyAlgorithm::Ed25519)?;
            let raw = Zeroizing::new(pair.sk.to_bytes());
            let text = pair.pk.to_box()?.into_string();
            let password = backup::choose()?;
            create(&vault, &backup::wrap(&raw, password.as_bytes())?)?;
            backup::unlock(&vault, password.as_bytes(), &text)?;
            create(&public, text.as_bytes())?;
            println!("Created the passphrase-protected key and the public verification file.");
        }
        Some("sign") => {
            let path = PathBuf::from(args.next().ok_or("Missing installer path")?);
            if args.next().is_some() {
                return Err("Use the local passphrase prompt only".into());
            }
            let mut output = path.clone().into_os_string();
            output.push(".minisig");
            if Path::new(&output).try_exists()? {
                return Err("A signature for this file already exists".into());
            }
            // Read once, so the file shown is the file signed.
            let data = fs::read(&path)?;
            println!("Not Another Dock update signing");
            println!("File:    {}", path.display());
            println!("Size:    {} bytes", data.len());
            println!("SHA-256: {}", sha256(&data)?);
            println!("Type the signing passphrase to sign this file. Close this window to cancel.");
            let raw = backup::ask(&vault)?;
            let sig = sign(&raw, backup::PUBLIC, &data)?;
            drop(raw);
            create(Path::new(&output), sig.as_bytes())?;
            println!("Signed and verified {output:?}");
        }
        _ => {
            return Err(
                "Expected sign <installer>, lock/backup/verify/restore <file>, or init".into(),
            );
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    let mut args = env::args_os();
    args.next();
    let action = args.next();
    let action = action.as_deref().and_then(|s| s.to_str());
    let result = run(action, args);
    if let Err(e) = &result {
        eprintln!("Error: {e}");
    }
    // In a window of its own, stay open long enough to be read. A finished signature closes it.
    if env::var_os("DOCK_SIGN_PAUSE").is_some() && (result.is_err() || action != Some("sign")) {
        eprintln!("Press Enter to close this window.");
        let _ = std::io::stdin().read_line(&mut String::new());
    }
    if result.is_ok() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

#[test]
fn signs_only_with_the_matching_key() {
    let pair = KeyPair::generate_unencrypted_keypair(KeyAlgorithm::Ed25519).unwrap();
    let public = pair.pk.to_box().unwrap().into_string();
    let sig = sign(&pair.sk.to_bytes(), &public, b"installer").unwrap();
    let key = minisign_verify::PublicKey::decode(&public).unwrap();
    let parsed = minisign_verify::Signature::decode(&sig).unwrap();
    assert!(key.verify(b"installer", &parsed, false).is_ok());
    assert!(key.verify(b"another file", &parsed, false).is_err());
    assert!(sign(&pair.sk.to_bytes(), backup::PUBLIC, b"installer").is_err());
    assert_eq!(
        sha256(b"abc").unwrap(),
        "BA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD"
    );
}
