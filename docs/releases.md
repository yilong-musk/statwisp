# Releasing StatWisp

The [Release workflow](../.github/workflows/release.yml) builds 14 packages from one commit. A maintainer reviews the draft and publishes it on GitHub. Ordinary merges, tag pushes and pull requests never publish a release.

## Packages

Each filename starts with `StatWisp-<version>-<edition>-` where the edition is `cli`, `lite` or `full`. CLI ships a single executable and license files. Lite adds the resident host. Full also includes the Rune client. Use one edition per installation. Extract portable packages into separate directories. The Linux desktop DEBs both use the package name `statwisp` and conflict with `statwisp-cli` because they include the same tool.

Desktop updates match the running edition in the signed manifest and replace its companion binaries. Install the first edition-specific release manually when upgrading from the old naming scheme. Use the same manual process to switch editions or update a standalone CLI.

| Target | Downloads | Verification on the native runner |
| --- | --- | --- |
| Windows x64 | Three ZIPs and two per-user installers | Verify the ZIP marker, install to a custom path with spaces and Unicode characters, reject a mismatched path, upgrade through the helper, verify registration and version, then uninstall |
| macOS Apple silicon | CLI tar.gz and two DMGs | Check the architecture, verify the disk image, mount it read-only, verify the app signature and check help and the exact version inside the mounted DMG |
| Ubuntu 24.04 x86-64 | Three DEBs and three tar.gz archives | Compare the extracted binaries, validate the desktop entry and version, install the DEB, run the [desktop recovery test](delivery.md#linux-status-host-test) against the installed executable, then purge it |

Each rehearsal and draft checks the locked dependency graph against RustSec with cargo-deny. Vulnerabilities, unsound dependencies and yanked versions block the run. Review the audit job for unmaintained dependencies, which produce warnings.

The [release profile](../Cargo.toml) optimizes for size with `opt-level = "s"`, fat LTO, one code generation unit and stripped symbols. A panic in any release thread aborts the process without running destructors. Check the packaged executable as well as the test suite, since the Rust test harness still unwinds.

The [Windows packaging script](../packaging/windows.ps1) downloads NSIS 3.13 and checks the archive's SHA-256 digest before extracting it. Run `./packaging/windows.ps1 -TestInstall` under a Windows user with no existing StatWisp installation. The [installer](../packaging/windows.nsi) uses solid LZMA compression and installs for the current user. Quit StatWisp before a manual upgrade. The in-app update helper waits for the running process to exit, verifies the registered location and version, then passes `/S /UPDATE /D=<original directory>` to NSIS. In update mode the installer aborts on missing or mismatched registration. The helper checks the registration and executable version before restarting. An upgrade reuses the registered installation directory and installs the NSIS uninstaller for the complete file set.

The Windows files are unsigned. The Mac app has an ad hoc signature and has not been notarized. The OS may block these downloads. GitHub attestations identify the build source and do not provide platform signing. Include these limitations in the release notes.

On Ubuntu, install the DEB with `sudo apt install ./StatWisp-<version>-<edition>-linux-x86_64.deb` after substituting the version and edition. The desktop archive runs from its extracted `usr/bin/statwisp` and needs the same system libraries as the DEB, including Pango, Cairo and the desktop client libraries. Extract the Windows ZIP and launch `statwisp.exe` or run `statwisp-cli.exe` in a terminal.

## Configure update signing

Generate one Ed25519 key pair with OpenSSL 3 on a trusted machine outside the checkout. Run the following commands in a new private directory and keep an encrypted backup of the private key. The last command prints the 64 lowercase hexadecimal characters of the public key.

```sh
umask 077
openssl genpkey -algorithm ED25519 -out statwisp-update.pem
openssl pkey -in statwisp-update.pem -pubout -outform DER | tail -c 32 | xxd -p -c 64
```

In GitHub Actions settings, set the repository variable `STATWISP_UPDATE_PUBLIC_KEY` to that hex value and the secret `STATWISP_UPDATE_PRIVATE_KEY` to the full PEM contents including both boundary lines. Restrict access to release workflows and the secret. Keep both values stable across releases. Changing the key requires a migration for clients that trust the old key.

The package jobs embed only the public key. For a local build, export the same public variable before running Cargo. Builds without a public key offer manual updates. Users of builds that predate the updater must install a signed-update-capable release manually once.

The verify job assembles `update.json` with the version, five filenames, byte lengths and SHA-256 digests. Only the draft signing step receives the private key. It regenerates the manifest, signs its exact bytes and verifies the detached 64-byte `update.json.sig` before attestation. Draft creation fails on missing keys, mismatched keys or modified packages. These signatures are independent of OS code signing.

## Prepare a candidate

1. Update `workspace.package.version` in [Cargo.toml](../Cargo.toml) in a PR. Use three numeric components, optionally followed by `-alpha.N`, `-beta.N` or `-rc.N`. For example, `0.1.0-beta.1` becomes the pre-release `v0.1.0-beta.1`. Run `cargo check --workspace`, review the workspace version changes in `Cargo.lock` and commit both files. Debian uses `~` before the pre-release suffix to preserve upgrade order. Use pre-release numbers from 1 to 255. On macOS, the short version stays numeric and the build version distinguishes previews with a stage suffix such as `0.1.0a1`, `0.1.0b1` or `0.1.0fc1`.
2. To rehearse, run **Actions → Release → Run workflow** with draft creation unchecked. Select the candidate branch. PRs changing the release workflow or packaging files also rehearse automatically. The combined **StatWisp** artifact contains 14 packages, `SHA256SUMS` and an unsigned `update.json` for 14 days. A rehearsal has no release permissions.
3. Check the [desktop behavior](platforms.md) and [resource measurements](delivery.md#resource-measurement) on clean systems. Test launch, configuration retention on upgrade and removal. Linux uses a simulated tray and Xvfb. The Windows and macOS checks exit before opening a desktop window.
4. Merge the candidate and wait for the **CI** push run on that exact `main` commit to pass on all three platforms.

## Create and publish

Run **Actions → Release → Run workflow** on **main** and check **Create a draft release**. The workflow uses GitHub's built-in token. No personal access token or pre-existing tag is needed. It checks the commit, CI jobs and availability of the version before building and again before creating the draft. It builds from scratch with the locked dependencies, verifies the set of filenames and checksums, and attests all 17 files. Only the final draft job has write permissions.

Open the verified draft link in the successful job summary. Confirm its target commit, tag, pre-release setting, 17 files and generated notes. Add user-visible changes, known issues and upgrade guidance. Check the final packages before selecting **Publish release**. Keep previews marked as pre-releases. The workflow never overwrites an existing release or tag.

## Verify a download

Download a package and `SHA256SUMS` from the same release. On Linux, run `sha256sum --check --ignore-missing SHA256SUMS` in that directory and confirm the expected filename passes. On macOS compare `shasum -a 256 <file>` with the matching entry. On Windows use `Get-FileHash <file> -Algorithm SHA256`. With a recent GitHub CLI, verify the package provenance as well.

```sh
gh attestation verify <file> --repo yilong-musk/statwisp --signer-workflow yilong-musk/statwisp/.github/workflows/release.yml
```

## Check in-app upgrades

Use disposable installations of the previous version and a newer signed stable release. Test all five desktop package layouts in both Lite and Full. Verify the version, launch arguments, settings, placement and single-instance behavior after restart. Test cancellation, an invalid signature, a corrupted package and a read-only destination. Check Windows custom installation paths, macOS launches outside the mounted DMG, and both accepting and declining PackageKit authorization on Ubuntu. Check that rejecting an update leaves the running version available.

## Recovery

- If a runner fails before the draft is created, rerun the failed jobs while the artifacts are available. If `main` advances, start a fresh run on the new commit.
- If upload or digest verification fails, leave the draft unpublished. Inspect the release files and tag first. Discard only an incomplete, unpublished draft for the intended version before retrying. An existing tag blocks reuse.
- For an already published defect, publish a corrected version with a new tag. Document the affected versions and recovery steps. Keep earlier checksums and provenance intact.
