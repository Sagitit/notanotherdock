//! Maintainer-only tool. No network or remote signing interface.
mod backup;
use minisign::{KeyAlgorithm, KeyPair, PublicKey, SecretKey};
use std::{
    env,
    fs::{self, File},
    io::Write,
    path::{Path, PathBuf},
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
    file.write_all(data)?;
    file.sync_all()?;
    Ok(())
}

fn main() -> Result<()> {
    let dir = PathBuf::from(env::var_os("LOCALAPPDATA").ok_or("Missing LOCALAPPDATA")?)
        .join("HarborDock-Signing");
    let vault = dir.join("update.key.dpapi");
    let public = Path::new(env!("CARGO_MANIFEST_DIR")).join("update.pub");
    let mut args = env::args_os().skip(1);
    match args.next().as_deref().and_then(|s| s.to_str()) {
        Some(action @ ("backup" | "restore" | "verify")) => {
            let path = PathBuf::from(args.next().ok_or("Missing backup file path")?);
            if args.next().is_some() {
                return Err("Use the local password prompt only".into());
            }
            backup::run(action, &path, &vault)?;
        }
        Some("init") => {
            if public.try_exists()? || vault.try_exists()? {
                return Err("Existing key found. Refusing rotation.".into());
            }
            fs::create_dir_all(&dir)?;
            let pair = KeyPair::generate_unencrypted_keypair(KeyAlgorithm::Ed25519)?;
            let mut raw = Zeroizing::new(pair.sk.to_bytes());
            let mut protected = dpapi(&mut raw, true)?;
            let restored = SecretKey::from_bytes(&dpapi(&mut protected, false)?)?;
            if PublicKey::from_secret_key(&restored)? != pair.pk {
                return Err("Key self-test failed".into());
            }
            create(&vault, &protected)?;
            create(&public, &pair.pk.to_box()?.to_bytes())?;
            println!("Created protected key and public verification file.");
        }
        Some("sign") => {
            let path = PathBuf::from(args.next().ok_or("Missing installer path")?);
            let key = PublicKey::from_file(&public)?;
            let secret = SecretKey::from_bytes(&dpapi(&mut fs::read(vault)?, false)?)?;
            if PublicKey::from_secret_key(&secret)? != key {
                return Err("Unexpected signing key".into());
            }
            let sig = minisign::sign(Some(&key), &secret, File::open(&path)?, Some(PURPOSE), None)?
                .to_string();
            let pk = minisign_verify::PublicKey::from_file(&public)?;
            pk.verify(
                &fs::read(&path)?,
                &minisign_verify::Signature::decode(&sig)?,
                false,
            )?;
            let mut output = path.into_os_string();
            output.push(".minisig");
            create(Path::new(&output), sig.as_bytes())?;
            println!("Signed and verified {output:?}");
        }
        _ => return Err("Expected init, sign <installer>, or backup/verify/restore <file>".into()),
    }
    Ok(())
}
