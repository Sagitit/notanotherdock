# Microsoft Store package

Build on Windows x64 with the Rust Windows GNU toolchain and Microsoft's [MakeAppx tool](https://learn.microsoft.com/en-us/windows/msix/package/create-app-package-with-makeappx-tool). Use the identity name, publisher distinguished name, and publisher display name from **Product identity** in [Partner Center](https://partner.microsoft.com/dashboard). The app display name must match a name reserved for the product.

```powershell
./packaging/msix/build.ps1 -IdentityName '<Package identity name>' -Publisher '<Publisher>' -PublisherDisplayName '<Publisher display name>' -AppDisplayName '<Reserved app name>' -MakeAppx '<Path to x64 MakeAppx.exe>'
```

The script builds and writes an unsigned x64 MSIX under `target/msix`. Microsoft signs packages distributed through the Store; a separate code-signing certificate is not needed for that submission. An unsigned package is not ready for normal local installation: local sideloading requires an appropriately signed package and a certificate trusted by the test device. Do not distribute a package signed with a development certificate outside the Store. See [Microsoft's signing guidance](https://learn.microsoft.com/en-us/windows/msix/package/signing-package-overview).

## Private Store testing

1. Complete Partner Center developer account verification and reserve the app name. Copy the identity name, publisher, publisher display name, and reserved app name exactly from Partner Center.
2. Build the package with those values. Check the version is higher than any previously submitted package version. Run the [Windows App Certification Kit](https://learn.microsoft.com/en-us/windows/apps/develop/overview/windows-app-certification-kit) against an installed test package and review its report; a successful MakeAppx run alone does not establish certification readiness.
3. Prepare the listing, privacy policy, support information, age rating, and current screenshots. Check restricted capability declarations and reviewer notes.
4. In Pricing and availability, select **Private audience** and add a known user group containing the testers' Microsoft account email addresses. Submit for certification and publish only when ready. Testers need the private listing link and must sign in with those accounts.

Microsoft states that a product initially submitted with a public audience cannot later switch to a private audience. See [visibility options](https://learn.microsoft.com/en-us/windows/apps/publish/publish-your-app/msix/visibility-options) and the [Store readiness checklist](https://learn.microsoft.com/en-us/windows/apps/publish/store-readiness-checklist).

The standalone installer's Minisign update signature is separate from Windows Authenticode signing. Neither substitutes for the other. Sign and verify the final standalone installer through the chosen Authenticode provider before creating its Minisign update signature; signing changes the installer bytes.

For packaging validation before obtaining Partner Center identity values, run `./packaging/msix/build-fixture.ps1 -MakeAppx '<Path to x64 MakeAppx.exe>'`. Its fictional identity and unsigned output are **not suitable for submission or normal installation**. Build again with the actual identity for submission.

For a certificate in the Windows `My` store, `./packaging/authenticode.ps1 -Installer '<installer.exe>' -Thumbprint '<40 hex characters>' -SignTool '<Path to x64 SignTool.exe>'` runs preflight only. Add `-StoreLocation LocalMachine` for that store. The preflight checks certificate validity, code-signing usage, a private-key association, chain validation, and product metadata; it does not prove the signing provider will permit use of the key. For an authorized signing operation, add `-Sign -Output '<new signed installer.exe>' -TimestampUrl '<provider HTTPS RFC 3161 URL>'`. This writes a new copy and checks its Windows signature, signer, and timestamp. If signing or verification fails, discard the unverified output. Provider-specific hardware or cloud signing setups may require their own tools.

## Store listing and review

**Not Another Dock** is a customizable Windows 11 dock. Pin and launch apps, switch between open windows, preview windows, and access everyday controls from Quick Settings. Customize the dock's appearance, animations, and auto-hide behavior. Optional widgets include currently playing media, device battery levels, weather, and resource usage.

- Price **Free**. The app has no account requirement or in-app purchases.
- [Privacy policy](https://github.com/Sagitit/notanotherdock/blob/main/PRIVACY.md) and [support](https://github.com/Sagitit/notanotherdock/issues).
- Test by launching Not Another Dock from Start, pinning an app, opening Settings, and opening Quick Settings from the dock. The brightness slider and HDR controls depend on the hardware.
- The `runFullTrust` capability runs the existing Rust Win32 executable at standard user privilege. It uses Windows desktop APIs to observe and switch open windows, display previews, manage its dock, and provide desktop controls. Windows installs and updates the package. Starting on sign-in is optional and managed under Windows Startup apps.
- Upload at least one current PNG screenshot of the app when preparing the desktop listing.
