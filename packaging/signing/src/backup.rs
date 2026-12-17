use super::*;
use aes_gcm::{
    Aes256Gcm, KeyInit, Nonce,
    aead::{Aead, Payload},
};
use argon2::{Algorithm, Argon2, Params, Version};
use std::io::Read;

const MAGIC: &[u8; 8] = b"DOCKKEY1";
const PUBLIC: &str = include_str!("../update.pub");
const HEADER: usize = 8 + 16 + 12;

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
        return Err("Invalid backup format".into());
    }
    let plain = cipher(password, &data[8..24])?
        .decrypt(
            Nonce::from_slice(&data[24..HEADER]),
            Payload {
                msg: &data[HEADER..],
                aad: &data[..HEADER],
            },
        )
        .map_err(|_| "Incorrect password or damaged backup")?;
    Ok(Zeroizing::new(plain))
}

// Sign a fresh challenge with the recovered key. Never sign an update here.
fn prove(raw: &[u8]) -> Result<()> {
    let secret = SecretKey::from_bytes(raw)?;
    let key = minisign_verify::PublicKey::decode(PUBLIC)?;
    let mut challenge = [0u8; 32];
    getrandom::fill(&mut challenge).map_err(|_| "Challenge generation failed")?;
    let sig = minisign::sign(
        None,
        &secret,
        &challenge[..],
        Some("Backup recovery check"),
        None,
    )?;
    key.verify(
        &challenge,
        &minisign_verify::Signature::decode(&sig.to_string())?,
        false,
    )?;
    Ok(())
}

fn read_backup(path: &Path, password: &[u8]) -> Result<Zeroizing<Vec<u8>>> {
    let mut data = vec![];
    File::open(path)?.take(4097).read_to_end(&mut data)?;
    let raw = open(&data, password)?;
    prove(&raw)?;
    Ok(raw)
}

fn prompt(label: &str) -> Result<Zeroizing<String>> {
    Ok(Zeroizing::new(rpassword::prompt_password(label)?))
}

pub(super) fn run(action: &str, path: &Path, vault: &Path) -> Result<()> {
    println!("Harbor Dock signing key | {action} | {}", path.display());
    println!("Type locally and press Enter. Password characters are hidden.");
    if action == "backup" {
        if path.try_exists()? {
            return Err("Backup already exists. Choose another filename.".into());
        }
        let password = loop {
            let first = prompt("New backup passphrase (12+ characters): ")?;
            if first.trim().chars().count() < 12 {
                println!("Use at least 12 characters.");
                continue;
            }
            let second = prompt("Confirm passphrase: ")?;
            if first == second {
                break second;
            }
            println!("Passphrases did not match. Try again.");
        };
        let raw = dpapi(&mut fs::read(vault)?, false)?;
        prove(&raw)?;
        create(path, &seal(&raw, password.as_bytes())?)?;
        drop(raw);
        drop(password);
        println!("Encrypted file saved. Verify it with a fresh password entry.");
    } else if action == "restore" && vault.try_exists()? {
        return Err("Refusing to overwrite an existing Windows key".into());
    }
    for _ in 0..3 {
        let password = prompt("Backup passphrase to verify: ")?;
        let mut raw = match read_backup(path, password.as_bytes()) {
            Ok(raw) => raw,
            Err(e) => {
                println!("Verification failed: {e}");
                continue;
            }
        };
        let mut protected = dpapi(&mut raw, true)?;
        drop(raw);
        prove(&dpapi(&mut protected, false)?)?;
        if action == "restore" {
            fs::create_dir_all(vault.parent().ok_or("Missing key directory")?)?;
            create(vault, &protected)?;
            prove(&dpapi(&mut fs::read(vault)?, false)?)?;
            println!("Restored the signing key under this Windows account.");
        }
        println!("Verified by signing a fresh challenge against the embedded public key.");
        return Ok(());
    }
    Err("Backup verification did not complete".into())
}

#[test]
fn authenticated_backup_roundtrip() {
    let data = seal(b"test only", b"test passphrase").unwrap();
    assert_eq!(&**open(&data, b"test passphrase").unwrap(), b"test only");
    assert!(open(&data, b"wrong").is_err());
    assert!(open(&data[..12], b"test passphrase").is_err());
    for pos in [0, 9, 25, HEADER, data.len() - 1] {
        let mut changed = data.clone();
        changed[pos] ^= 1;
        assert!(open(&changed, b"test passphrase").is_err());
    }
    let other = KeyPair::generate_unencrypted_keypair(KeyAlgorithm::Ed25519).unwrap();
    assert!(prove(&other.sk.to_bytes()).is_err());
}
