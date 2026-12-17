# Signing standalone updates

The updater requires an Ed25519 Minisign signature over the complete executable, including the embedded version. It checks the signed comment, the SHA-256 digest from GitHub and the file version during staging and again on the locked file before launch. The optional Authenticode pin adds a separate check. The Store handles MSIX updates.

## Publish a release

1. Review the source, dependencies and signing tool on a trusted Windows machine. Build a **new** version locally from the reviewed revision. Avoid signing a binary downloaded from an untrusted workflow. Apply any Authenticode signature first.
2. With dependencies cached, run the following from the project root on the maintainer's Windows account. For a clean toolchain, fetch dependencies first with `cargo fetch --locked` and `cargo fetch --locked --manifest-path packaging/signing/Cargo.toml`. Windows GNU builds use the Rust `llvm-tools-preview` component if installed.

   ```powershell
   .\packaging\sign-release.ps1 -Installer .\target\release\not-another-dock.exe
   ```

3. Check that the script succeeds, including the updater verification test. Use the two files printed under `target/signed/<version>/<sha256>/`. The script does not publish anything.
4. Create a draft GitHub release with the matching version tag. Attach **both** `NotAnotherDock.exe` and `NotAnotherDock.exe.minisig`. Compare the uploaded digests with the local output before publishing. Immutable releases lock assets and tags on publication. Correct mistakes with a new version.

## Key custody and migration

The public key is [update.pub](update.pub). Its Minisign key ID is `678D899D45A2C409`. Never accept a replacement key from an update feed. The private key is protected with current-user Windows DPAPI under `%LOCALAPPDATA%\HarborDock-Signing\update.key.dpapi`. Keep it out of GitHub, CI, support logs and release assets. Processes running as the maintainer can use this key. Protect the account and review any code executed there.

Use a separate, tested portable backup for Windows reinstalls. Copying the DPAPI file to another account is insufficient. Never run `init` to fix a lost key. A planned rotation requires a transition release signed by the old key and embedding the new public key. If the key is lost or compromised, distribute a trusted replacement through an independent channel.

The first installation is the trust boundary. Previously published standalone clients through v1.4.6 cannot enforce Minisign. Users should obtain the first protected build through a verified channel. Earlier unsigned staged downloads are rejected by protected builds.

## Portable backup and recovery

Build the tool with `cargo build --locked --release --manifest-path packaging/signing/Cargo.toml` from a trusted checkout containing the original public key. Use the LLVM dlltool configuration from the signing script on Windows GNU if needed. With a USB mounted at E, run these commands in a local console, substituting the actual drive and filename.

```powershell
$signer = '.\packaging\signing\target\release\dock-sign.exe'
& $signer backup 'E:\HarborDock-Recovery\signing.dockkey'
& $signer verify 'E:\HarborDock-Recovery\signing.dockkey'
```

After reinstalling Windows, verify the backup again. Run the following only if the original vault is absent.

```powershell
& $signer restore 'E:\HarborDock-Recovery\signing.dockkey'
```

Enter the passphrase only at the hidden console prompt. Keep it in a separate password manager. Verification decrypts the file, signs a random challenge and checks the signature against the compiled public key. Restore also wraps the recovered key with Windows DPAPI for the new account and tests the saved vault. It refuses to overwrite an existing key.

The portable format uses an authenticated 36-byte header containing ASCII `DOCKKEY1`, a 16-byte random salt and a 12-byte random nonce. Argon2id v1.3 with 65536 KiB, three passes and four lanes derives 32 bytes from the UTF-8 passphrase. AES-256-GCM encrypts the raw Minisign secret key with the header as associated data and appends the 16-byte tag. No plaintext key file is written.
