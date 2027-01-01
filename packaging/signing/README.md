# Signing standalone updates

The updater requires an Ed25519 Minisign signature over the complete executable, including the embedded version. It checks the signed comment, the SHA-256 digest from GitHub and the file version during staging and again on the locked file before launch. The optional Authenticode pin adds a separate check. The Store handles MSIX updates.

## Publish a release

1. Review the source, dependencies and signing tool on a trusted Windows machine. Build a **new** version locally from the reviewed revision. Avoid signing a binary downloaded from an untrusted workflow. Apply any Authenticode signature first.
2. With dependencies cached, run the following from the project root on the maintainer's Windows account. For a clean toolchain, fetch dependencies first with `cargo fetch --locked` and `cargo fetch --locked --manifest-path packaging/signing/Cargo.toml`. Windows GNU builds use the Rust `llvm-tools-preview` component if installed.

   ```powershell
   .\packaging\sign-release.ps1 -Installer .\target\release\not-another-dock.exe
   ```

3. A console window opens and shows the file, its size and its SHA-256. Compare them with what the script printed, then type the signing passphrase there. Closing the window cancels. Nothing is signed without the passphrase, and it is never taken from the command line, a file or an environment variable.
4. Check that the script succeeds, including the updater verification test. Use the two files printed under `target/signed/<version>/<sha256>/`. The script does not publish anything.
5. Create a draft GitHub release with the matching version tag. Attach **both** `NotAnotherDock.exe` and `NotAnotherDock.exe.minisig`. Compare the uploaded digests with the local output before publishing. Immutable releases lock assets and tags on publication. Correct mistakes with a new version.

## Key custody and migration

The public key is [update.pub](update.pub). Its Minisign key ID is `678D899D45A2C409`. Never accept a replacement key from an update feed. The private key is sealed with the signing passphrase and then wrapped with current-user Windows DPAPI under `%LOCALAPPDATA%\HarborDock-Signing\update.key.dpapi`. Signing needs the Windows account and the passphrase, typed by the maintainer for each file. Keep the key out of GitHub, CI, support logs and release assets. Protect the account and review any code executed there.

The passphrase cannot be recovered. Keep it in a password manager or on paper, apart from the PC. Without it the key cannot sign, and no copy of the key can be opened.

Keep a tested portable copy away from the PC for Windows reinstalls. Copying the DPAPI file to another account is insufficient. Never run `init` to fix a lost key. A planned rotation requires a transition release signed by the old key and embedding the new public key. If the key is lost or compromised, distribute a trusted replacement through an independent channel.

The first installation is the trust boundary. Previously published standalone clients through v1.4.6 cannot enforce Minisign. Users should obtain the first protected build through a verified channel. Earlier unsigned staged downloads are rejected by protected builds.

### Adding the passphrase to an existing key

A key created before the passphrase is changed over once. With a USB mounted at E, run the following from the project root and type in the window that opens.

```powershell
.\packaging\signing\run.ps1 lock 'E:\HarborDock-Recovery\signing.dockkey'
```

The tool asks for a new passphrase of at least 12 characters twice, writes the portable copy to the given file, and asks for the passphrase once more to open both the new vault and the copy. Only then does it replace the vault. If anything fails before that, the vault is left as it was and the copy is removed. Earlier portable copies keep their own passphrase.

## Portable copy and recovery

The scripts build the tool from this checkout, which must contain the original public key. Run these from the project root in a local session, substituting the actual drive and filename.

```powershell
.\packaging\signing\run.ps1 backup 'E:\HarborDock-Recovery\signing.dockkey'
.\packaging\signing\run.ps1 verify 'E:\HarborDock-Recovery\signing.dockkey'
```

`backup` asks for the signing passphrase and writes a copy that opens with the same passphrase. After reinstalling Windows, verify the copy again. Run the following only if the original vault is absent.

```powershell
.\packaging\signing\run.ps1 restore 'E:\HarborDock-Recovery\signing.dockkey'
```

Enter the passphrase only at the hidden console prompt. Verification decrypts the file, signs a random challenge and checks the signature against the compiled public key. Restore also seals the recovered key under the copy's passphrase, wraps it with Windows DPAPI for the new account and tests the saved vault. It refuses to overwrite an existing key.

The portable format uses an authenticated 36-byte header containing ASCII `DOCKKEY1`, a 16-byte random salt and a 12-byte random nonce. Argon2id v1.3 with 65536 KiB, three passes and four lanes derives 32 bytes from the UTF-8 passphrase. AES-256-GCM encrypts the raw Minisign secret key with the header as associated data and appends the 16-byte tag. The vault holds the same format inside the DPAPI wrapping. No plaintext key file is written.
