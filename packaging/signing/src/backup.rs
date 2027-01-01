//! The passphrase around the signing key: the vault on this PC and the portable copy.
use super::*;
use aes_gcm::{
    Aes256Gcm, KeyInit, Nonce,
    aead::{Aead, Payload},
};
use argon2::{Algorithm, Argon2, Params, Version};
use std::io::{ErrorKind, Read};

const MAGIC: &[u8; 8] = b"DOCKKEY1";
pub(super) const PUBLIC: &str = include_str!("../update.pub");
const HEADER: usize = 8 + 16 + 12;
const TRIES: usize = 3;

fn cipher(password: &[u8], salt: &[u8]) -> Result<Aes256Gcm> {
    let mut key = Zeroizing::new([0u8; 32]);
    let params = Params::new(65536, 3, 4, Some(32)).map_err(|_| "Invalid KDF parameters")?;
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into(password, salt, &mut *key)
        .map_err(|_| "Key derivation failed")?;
    Ok(Aes256Gcm::new((&*key).into()))
}

fn seal(raw: &[u8], password: &[u8]) -> Result<Vec<u8>> {
    let mut out = vec![0u8; HEADER];
    out[..8].copy_from_slice(MAGIC);
    getrandom::fill(&mut out[8..]).map_err(|_| "Random generation failed")?;
    let encrypted = cipher(password, &out[8..24])?
        .encrypt(
            Nonce::from_slice(&out[24..]),
            Payload {
                msg: raw,
                aad: &out,
            },
        )
        .map_err(|_| "Encryption failed")?;
    out.extend(encrypted);
    Ok(out)
}

fn open(data: &[u8], password: &[u8]) -> Result<Zeroizing<Vec<u8>>> {
    if !(HEADER + 16..=4096).contains(&data.len()) || !data.starts_with(MAGIC) {
        return Err("Invalid key file format".into());
    }
    let plain = cipher(password, &data[8..24])?
        .decrypt(
            Nonce::from_slice(&data[24..HEADER]),
            Payload {
                msg: &data[HEADER..],
                aad: &data[..HEADER],
            },
        )
        .map_err(|_| "Incorrect passphrase or damaged file")?;
    Ok(Zeroizing::new(plain))
}

// Sign a fresh challenge with the recovered key. Never sign an update here.
fn prove(raw: &[u8], public: &str) -> Result<()> {
    let secret = SecretKey::from_bytes(raw)?;
    let key = minisign_verify::PublicKey::decode(public)?;
    let mut challenge = [0u8; 32];
    getrandom::fill(&mut challenge).map_err(|_| "Challenge generation failed")?;
    let sig = minisign::sign(
        None,
        &secret,
        &challenge[..],
        Some("Key recovery check"),
        None,
    )?;
    key.verify(
        &challenge,
        &minisign_verify::Signature::decode(&sig.to_string())?,
        false,
    )?;
    Ok(())
}

fn read_small(path: &Path) -> Result<Vec<u8>> {
    let mut data = vec![];
    File::open(path)?.take(8193).read_to_end(&mut data)?;
    Ok(data)
}

fn read_backup(path: &Path, password: &[u8], public: &str) -> Result<Zeroizing<Vec<u8>>> {
    let raw = open(&read_small(path)?, password)?;
    prove(&raw, public)?;
    Ok(raw)
}

/// What the vault file holds once Windows has unwrapped it for this account.
fn unwrap(vault: &Path) -> Result<Zeroizing<Vec<u8>>> {
    let mut data = match read_small(vault) {
        Ok(data) => data,
        Err(e) => {
            return Err(format!("Cannot read the signing key at {}: {e}", vault.display()).into());
        }
    };
    dpapi(&mut data, false)
}

/// A vault from before the passphrase holds the bare key. A current one holds it sealed.
fn locked(inner: &[u8]) -> bool {
    inner.starts_with(MAGIC)
}

/// The key as the vault keeps it: sealed with the passphrase, then wrapped for this account.
pub(super) fn wrap(raw: &[u8], password: &[u8]) -> Result<Zeroizing<Vec<u8>>> {
    dpapi(&mut seal(raw, password)?, true)
}

const NO_PASSPHRASE: &str = "This key has no passphrase yet. Run `lock <copy file>` once.";

/// Opens the vault with the passphrase and proves the key by signing a fresh challenge.
pub(super) fn unlock(vault: &Path, password: &[u8], public: &str) -> Result<Zeroizing<Vec<u8>>> {
    let inner = unwrap(vault)?;
    if !locked(&inner) {
        return Err(NO_PASSPHRASE.into());
    }
    let raw = open(&inner, password)?;
    prove(&raw, public)?;
    Ok(raw)
}

fn beside(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    name.into()
}

/// One-time step for a vault from before the passphrase. Seals the key with `password`, writes a
/// portable copy to `copy`, and replaces the vault only after both files opened again with a
/// passphrase typed afresh. Until then the vault stays exactly as it was.
pub(super) fn lock(
    vault: &Path,
    copy: &Path,
    public: &str,
    password: &[u8],
    mut retype: impl FnMut() -> Result<Zeroizing<String>>,
) -> Result<()> {
    let raw = unwrap(vault)?;
    if locked(&raw) {
        return Err("This key already has a passphrase".into());
    }
    prove(&raw, public)?;
    if copy.try_exists()? {
        return Err("The copy already exists. Choose another filename.".into());
    }
    let next = beside(vault, ".new");
    match fs::remove_file(&next) {
        Err(e) if e.kind() != ErrorKind::NotFound => return Err(e.into()),
        _ => {}
    }
    create(copy, &seal(&raw, password)?)?;
    let mut replace = || -> Result<()> {
        create(&next, &wrap(&raw, password)?)?;
        let mut tries = 0;
        loop {
            let typed = retype()?;
            let both = unlock(&next, typed.as_bytes(), public)
                .and_then(|_| read_backup(copy, typed.as_bytes(), public));
            match both {
                Ok(_) => break,
                Err(e) => println!("That did not open the key: {e}"),
            }
            tries += 1;
            if tries == TRIES {
                return Err("The passphrase was not confirmed. The key is unchanged.".into());
            }
        }
        Ok(fs::rename(&next, vault)?)
    };
    let result = replace();
    if result.is_err() {
        let _ = fs::remove_file(&next);
        // The copy goes only while the vault is known to still hold the key.
        if unwrap(vault).is_ok_and(|kept| !locked(&kept) && prove(&kept, public).is_ok()) {
            let _ = fs::remove_file(copy);
        }
    }
    result
}

/// Puts the key from a portable copy into an empty vault, under the copy's passphrase.
pub(super) fn restore(vault: &Path, copy: &Path, public: &str, password: &[u8]) -> Result<()> {
    if vault.try_exists()? {
        return Err("Refusing to overwrite an existing Windows key".into());
    }
    let raw = read_backup(copy, password, public)?;
    fs::create_dir_all(vault.parent().ok_or("Missing key directory")?)?;
    create(vault, &wrap(&raw, password)?)?;
    // A vault that fails its check was written just now, and the copy still holds the key.
    if let Err(e) = unlock(vault, password, public) {
        let _ = fs::remove_file(vault);
        return Err(e);
    }
    Ok(())
}

fn prompt(label: &str) -> Result<Zeroizing<String>> {
    Ok(Zeroizing::new(rpassword::prompt_password(label)?))
}

/// Asks for a new passphrase twice.
pub(super) fn choose() -> Result<Zeroizing<String>> {
    loop {
        let first = prompt("New signing passphrase (12+ characters): ")?;
        if first.trim().chars().count() < 12 {
            println!("Use at least 12 characters.");
            continue;
        }
        let second = prompt("Type it again: ")?;
        if first == second {
            return Ok(second);
        }
        println!("The two did not match. Try again.");
    }
}

/// Asks for the signing passphrase and returns the key and the passphrase that opened it.
fn ask_with(vault: &Path) -> Result<(Zeroizing<Vec<u8>>, Zeroizing<String>)> {
    // Nothing is asked for a key that is missing or cannot take a passphrase.
    if !locked(&unwrap(vault)?) {
        return Err(NO_PASSPHRASE.into());
    }
    for _ in 0..TRIES {
        let password = prompt("Signing passphrase: ")?;
        match unlock(vault, password.as_bytes(), PUBLIC) {
            Ok(raw) => return Ok((raw, password)),
            Err(e) => println!("{e}"),
        }
    }
    Err("The passphrase was not accepted".into())
}

/// Asks for the signing passphrase and returns the key.
pub(super) fn ask(vault: &Path) -> Result<Zeroizing<Vec<u8>>> {
    Ok(ask_with(vault)?.0)
}

pub(super) fn run(action: &str, path: &Path, vault: &Path) -> Result<()> {
    println!(
        "Not Another Dock signing key | {action} | {}",
        path.display()
    );
    println!("Type here and press Enter. Passphrase characters stay hidden.");
    match action {
        "lock" => {
            // Checked before any typing, and again inside.
            if locked(&unwrap(vault)?) {
                return Err("This key already has a passphrase".into());
            }
            println!("Signing will ask for this passphrase every time. It cannot be recovered,");
            println!("so keep it in a password manager or on paper before going on.");
            let password = choose()?;
            println!("Once more, to check the saved files:");
            lock(vault, path, PUBLIC, password.as_bytes(), || {
                prompt("Signing passphrase: ")
            })?;
            println!(
                "Done. The key now needs the passphrase, and a copy is at {}.",
                path.display()
            );
            println!("Keep that copy away from this PC, for example on a USB stick.");
        }
        "backup" => {
            if path.try_exists()? {
                return Err("The copy already exists. Choose another filename.".into());
            }
            let (raw, password) = ask_with(vault)?;
            create(path, &seal(&raw, password.as_bytes())?)?;
            drop(raw);
            // A copy that fails its check was written just now, so it does not stay.
            if let Err(e) = read_backup(path, password.as_bytes(), PUBLIC) {
                let _ = fs::remove_file(path);
                return Err(e);
            }
            println!("Saved and verified. The copy opens with the signing passphrase.");
        }
        _ => {
            if action == "restore" && vault.try_exists()? {
                return Err("Refusing to overwrite an existing Windows key".into());
            }
            for _ in 0..TRIES {
                let password = prompt("Passphrase of this copy: ")?;
                let done = if action == "restore" {
                    restore(vault, path, PUBLIC, password.as_bytes())
                } else {
                    read_backup(path, password.as_bytes(), PUBLIC).map(drop)
                };
                match done {
                    Ok(()) if action == "restore" => {
                        println!(
                            "Restored under this Windows account. Signing asks for this passphrase."
                        );
                        return Ok(());
                    }
                    Ok(()) => {
                        println!(
                            "Verified by signing a fresh challenge against the embedded public key."
                        );
                        return Ok(());
                    }
                    Err(e) => println!("Verification failed: {e}"),
                }
                if action == "restore" && vault.try_exists()? {
                    return Err("The restored key did not pass its check".into());
                }
            }
            return Err("Verification did not complete".into());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const PASS: &[u8] = b"test passphrase";

    /// A throwaway key, its public text, and an empty folder for its files.
    fn throwaway(name: &str) -> (Zeroizing<Vec<u8>>, String, PathBuf) {
        let pair = KeyPair::generate_unencrypted_keypair(KeyAlgorithm::Ed25519).unwrap();
        let dir = env::temp_dir().join(format!("dock-sign-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        (
            Zeroizing::new(pair.sk.to_bytes()),
            pair.pk.to_box().unwrap().into_string(),
            dir,
        )
    }

    fn typed(text: &'static [u8]) -> impl FnMut() -> Result<Zeroizing<String>> {
        move || Ok(Zeroizing::new(String::from_utf8(text.to_vec())?))
    }

    #[test]
    fn authenticated_backup_roundtrip() {
        let data = seal(b"test only", PASS).unwrap();
        assert_eq!(&**open(&data, PASS).unwrap(), b"test only");
        assert!(open(&data, b"wrong").is_err());
        assert!(open(&data[..12], PASS).is_err());
        for pos in [0, 9, 25, HEADER, data.len() - 1] {
            let mut changed = data.clone();
            changed[pos] ^= 1;
            assert!(open(&changed, PASS).is_err());
        }
        let other = KeyPair::generate_unencrypted_keypair(KeyAlgorithm::Ed25519).unwrap();
        assert!(prove(&other.sk.to_bytes(), PUBLIC).is_err());
    }

    #[test]
    fn lock_adds_the_passphrase_and_keeps_a_copy() {
        let (raw, public, dir) = throwaway("lock");
        let (vault, copy) = (dir.join("update.key.dpapi"), dir.join("copy.dockkey"));
        create(&vault, &dpapi(&mut raw.to_vec(), true).unwrap()).unwrap();
        assert!(unlock(&vault, PASS, &public).is_err());

        lock(&vault, &copy, &public, PASS, typed(PASS)).unwrap();
        assert!(locked(&unwrap(&vault).unwrap()));
        assert_eq!(unlock(&vault, PASS, &public).unwrap(), raw);
        assert!(unlock(&vault, b"another passphrase", &public).is_err());
        assert_eq!(read_backup(&copy, PASS, &public).unwrap(), raw);
        assert!(!beside(&vault, ".new").exists());

        // A second run changes nothing.
        let other = dir.join("other.dockkey");
        assert!(
            lock(
                &vault,
                &other,
                &public,
                b"another passphrase",
                typed(b"another passphrase")
            )
            .is_err()
        );
        assert!(!other.exists());
        assert_eq!(unlock(&vault, PASS, &public).unwrap(), raw);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn lock_leaves_the_key_alone_unless_confirmed() {
        let (raw, public, dir) = throwaway("unconfirmed");
        let (vault, copy) = (dir.join("update.key.dpapi"), dir.join("copy.dockkey"));
        let before = dpapi(&mut raw.to_vec(), true).unwrap();
        create(&vault, &before).unwrap();

        // A leftover from an interrupted run does not get in the way, and is not trusted.
        create(&beside(&vault, ".new"), b"leftover").unwrap();
        assert!(lock(&vault, &copy, &public, PASS, typed(b"a different one")).is_err());
        assert_eq!(fs::read(&vault).unwrap(), *before);
        assert!(!copy.exists() && !beside(&vault, ".new").exists());

        // An existing file is never taken as the copy, and never removed.
        create(&copy, b"something else").unwrap();
        assert!(lock(&vault, &copy, &public, PASS, typed(PASS)).is_err());
        assert_eq!(fs::read(&vault).unwrap(), *before);
        assert_eq!(fs::read(&copy).unwrap(), b"something else");

        // A key that does not match the public key is refused before anything is written.
        let (_, stranger, spare) = throwaway("stranger");
        fs::remove_dir_all(spare).unwrap();
        let fresh = dir.join("fresh.dockkey");
        assert!(lock(&vault, &fresh, &stranger, PASS, typed(PASS)).is_err());
        assert!(!fresh.exists());
        assert_eq!(fs::read(&vault).unwrap(), *before);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn restore_fills_an_empty_vault_only() {
        let (raw, public, dir) = throwaway("restore");
        let (vault, copy) = (
            dir.join("vault").join("update.key.dpapi"),
            dir.join("copy.dockkey"),
        );
        create(&copy, &seal(&raw, PASS).unwrap()).unwrap();

        assert!(restore(&vault, &copy, &public, b"another passphrase").is_err());
        assert!(!vault.exists());
        restore(&vault, &copy, &public, PASS).unwrap();
        assert_eq!(unlock(&vault, PASS, &public).unwrap(), raw);

        let kept = fs::read(&vault).unwrap();
        assert!(restore(&vault, &copy, &public, PASS).is_err());
        assert_eq!(fs::read(&vault).unwrap(), kept);
        fs::remove_dir_all(dir).unwrap();
    }
}
