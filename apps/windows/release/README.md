# Piu offline distribution

Run `npm ci --legacy-peer-deps` and `npm run build` in `apps/windows/ui` before compiling the host. Use both Windows x64 release executables from the same build. Place the x64 WebView2Loader.dll from webview2-com-sys 0.39.1 next to the executables. Include UI dependency notices. The target PC needs the WebView2 Runtime for the React interface. Packaging
checks the PE architecture, validates the browser extension ID against the native host manifest, and bundles the host, service, extension, license and guides. Supply a notices file with `-ThirdPartyNotices` for bundled dependencies. The external
resource collector stays outside the application.

The Windows service embeds QuickJS via `rquickjs`. Include the QuickJS and rquickjs license notices with the Rust dependency notices. The standard x64 MSVC build uses bundled bindings. Cross-compiling for `x86_64-pc-windows-gnullvm` also requires libclang, the LLVM MinGW headers and bindgen arguments targeting `x86_64-w64-mingw32`. Set `CFLAGS_x86_64_pc_windows_gnullvm="-ffile-prefix-map=$PWD=."` at the repository root when building with Clang to omit local paths from QuickJS diagnostics.

## Create an internal development archive

Run from the repository root in PowerShell. Supply a three-part development
build number, for example 0.1.18. The command refuses to overwrite an archive.

```powershell
$inputs = @{
    BinaryDirectory = (Resolve-Path .\target\x86_64-pc-windows-gnullvm\release).Path
    OutputDirectory = (Join-Path $PWD 'target\windows-bundle')
    ThirdPartyNotices = (Resolve-Path .\apps\windows\release\THIRD-PARTY.txt).Path
    Version = '0.1.18'
}
.\apps\windows\release\package.ps1 @inputs -Development
```

Extract to an empty folder outside the installation and enter it. For local
development builds only, run the following commands. A development package
checks consistency and provides no publisher authentication.

```powershell
.\install.ps1 -Development -Action Verify
.\install.ps1 -Development
```

## Sign and install a release

On Windows use a trusted code-signing certificate with a private key in the
current user's personal certificate store. Set the approved release version
and binary paths in the same input map. Supply the publisher thumbprint
through a trusted channel. The packager signs both copied executables and the
installer, which embeds the SHA-256 digest of the manifest. It uses no online
timestamp service. Signature validity depends on certificate lifetime and the
target's trust and revocation policy.

```powershell
$publisher = Read-Host 'Trusted signing certificate thumbprint'
.\apps\windows\release\package.ps1 @inputs -CertificateThumbprint $publisher
```

Transfer the archive and independently verify its SHA-256 digest. Extract
to an empty directory on the destination. In 64-bit Windows PowerShell 5.1
or later, enter that directory and check the installer before executing it.
Provision certificate trust and required revocation information offline.

```powershell
$publisher = Read-Host 'Trusted signing certificate thumbprint'
$signature = Get-AuthenticodeSignature -LiteralPath .\install.ps1
if ($signature.Status -ne 'Valid' -or $signature.SignerCertificate.Thumbprint -ne $publisher) {
    throw 'Untrusted installer'
}
.\install.ps1 -TrustedThumbprint $publisher -Action Verify
.\install.ps1 -TrustedThumbprint $publisher
```

## Double-click installer

Build with `build-setup.ps1 -Payload <extracted-archive> -OutputDirectory <output> -Target x86_64-pc-windows-gnullvm` and the pinned Rust toolchain. The installer embeds the Piu icon and a Common Controls v6 manifest using the Windows SDK resource compiler on MSVC or x86_64-w64-mingw32-windres on the cross build. The unsigned development installer checks the embedded payload and installs it for the current user without running a script. It accepts same-version repairs and rejects downgrades. Installation diagnostics go to `%LOCALAPPDATA%\AtdWin-install.log`. Shortcut or registry failures are reported separately. The PowerShell path below still handles managed deployments, uninstallation and rollback.

## Choose the directory and connect a browser

For a new installation, choose **立即安装** to accept the displayed directory.
Choose **更改位置** to pick a parent folder on a fixed local drive. Setup proposes
a `Piu` subfolder unless the folder you selected already has that name.
Review the resulting path before installing. Store the application in a
location only you and trusted administrators can modify.

For a scripted installation, pass the exact installation root. For example,
`./install.ps1 -Development -InstallDirectory 'D:\Apps\Piu'` places the
executables in `D:\Apps\Piu\current`. The default root is
`%LOCALAPPDATA%\Programs\Piu`. Upgrades and repairs reuse the existing
location. To change drives, uninstall first and select the new location
during installation. User settings, Bots, skills and local databases stay in
`%USERPROFILE%\.piu`. The WebView2 profile remains in `%LOCALAPPDATA%\AtdWin`.
Keep the application directory separate from both locations.

Setup registers the native messaging host for Chrome and Edge under the
current user. In `chrome://extensions` or `edge://extensions`, enable Developer
mode, choose **Load unpacked**, and select `current\browser-extension` under
the installed root. Reload the extension after an update. Running the ZIP
directly does not register the browser host. Install with the bundled
PowerShell script or the executable to connect the extension.

## Upgrade, restore or uninstall

After you start a repair or upgrade, `install.exe` asks the installed Piu to quit.
Respond to any pending task or unsaved document prompts in Piu. If the app
stays open, setup pauses after 30 seconds. Once Piu exits, setup stops any
remaining Piu service from this installation and logon, including the native
browser helper. Chrome and Edge stay open. For scripted operations, exit Piu
and disconnect the extension yourself before running PowerShell.

Use the same channel and signer for
upgrades. Install a higher version with the same command. The installer
uses the current user's Start menu and the registered `current` folder under the selected root. It preserves the adjacent
`gateway-policy.json` when replacing binaries. A user-writable installation
cannot enforce organization policy against that user. For managed deployments,
IT must protect the executable directory and enforce OS network restrictions.

Both installers keep the previous app under `snapshots\<id>` in the installation directory.
A same-version repair leaves user data in place and skips the data copy. Its snapshot
contains an `app-only` marker. Use the current script to restore that snapshot only
within the same version. Rolling back to another version requires an upgrade snapshot.

On a version upgrade, `install.exe` counts the files, checks available space, and reports
the backup percentage, file counts and bytes copied. The log records these counters
without listing individual files. Backup skips the host-owned WebView2 profile at the root
of the data directory. Locked user files still stop the upgrade before the application is replaced.

On upgrades both installers save the Piu profile under `%LOCALAPPDATA%\AtdWin-Backups\<id>-piu`
and the local data directory under `%LOCALAPPDATA%\AtdWin-Backups\<id>`.
Use the current script to roll back both directories. A snapshot that predates
the Piu profile leaves `.piu` untouched. Rollback also recognizes the earlier
`snapshots\<id>\data` layout. Keep enough space for a complete copy. Backups contain private data. Store the displayed snapshot ID securely.
A failed directory switch restores the prior app. To undo an installed update,
use the original extracted installer and the chosen ID. A rollback keeps a
snapshot of the displaced app and data. Credential Manager secrets are never
exported. Re-enter any credentials that changed after the snapshot.

```powershell
.\install.ps1 -TrustedThumbprint $publisher -Action Rollback -Snapshot (Read-Host 'Snapshot ID')
.\install.ps1 -TrustedThumbprint $publisher -Action Uninstall
```

Run only the desired action. Development archives require `-Development` in
place of `-TrustedThumbprint $publisher`. Uninstall removes the active payload,
shortcut, native messaging host registrations and matching autostart entry.
Remove the unpacked extension in the browser. Uninstall retains policy, user
data, snapshots and credentials. Use the app's data cleanup before removal if appropriate.
