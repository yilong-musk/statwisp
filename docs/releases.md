# Releasing StatWisp

The [Release workflow](../.github/workflows/release.yml) builds five native packages from one commit. A maintainer reviews the draft and publishes it on GitHub. Ordinary merges, tag pushes and pull requests never publish a release.

## Packages

| Target | Downloads | Verification on the native runner |
| --- | --- | --- |
| Windows x64 | Per-user installer and portable ZIP | Extract the ZIP, install to a temporary directory, check help and the exact version in both executables, then uninstall |
| macOS Apple silicon | DMG | Check the architecture, verify the disk image, mount it read-only, verify the app signature and check help and the exact version inside the mounted DMG |
| Ubuntu 24.04 x86-64 | DEB and tar.gz | Compare the extracted binaries, validate the desktop entry and version, install the DEB, run the [desktop recovery test](delivery.md#linux-status-host-test) against the installed executable, then purge it |

Each rehearsal and draft checks the locked dependency graph against RustSec with cargo-deny. Vulnerabilities, unsound dependencies and yanked versions block the run. Review the audit job for unmaintained dependencies, which produce warnings.

The [release profile](../Cargo.toml) optimizes for size with `opt-level = "s"`, fat LTO, one code generation unit and stripped symbols. A panic in any release thread aborts the process without running destructors. Check the packaged executable as well as the test suite, since the Rust test harness still unwinds.

The [Windows packaging script](../packaging/windows.ps1) downloads NSIS 3.13 and checks the archive's SHA-256 digest before extracting it. Run `./packaging/windows.ps1 -TestInstall` under a Windows user with no existing StatWisp installation. The [installer](../packaging/windows.nsi) uses solid LZMA compression and installs for the current user. Quit StatWisp before upgrading. An upgrade reuses the registered installation directory and keeps a working Inno Setup uninstaller for the original files. Fresh installations use the NSIS uninstaller. Revisit the upgrade path if the installed file list changes.

The Windows files are unsigned. The Mac app has an ad hoc signature and has not been notarized. The OS may block these downloads. GitHub attestations identify the build source and do not provide platform signing. Include these limitations in the release notes.

On Ubuntu, install the DEB with `sudo apt install ./StatWisp-<version>-linux-x86_64.deb` after substituting the version. The archive runs from its extracted `usr/bin/statwisp` and needs the same system libraries as the DEB, including Pango, Cairo and the desktop client libraries. Use the ZIP on Windows by extracting it and launching `statwisp.exe`.

## Prepare a candidate

1. Update `workspace.package.version` in [Cargo.toml](../Cargo.toml) in a PR. Use three numeric components, optionally followed by `-alpha.N`, `-beta.N` or `-rc.N`. For example, `0.1.0-beta.1` becomes the pre-release `v0.1.0-beta.1`. Run `cargo check --workspace`, review the workspace version changes in `Cargo.lock` and commit both files. Debian uses `~` before the pre-release suffix to preserve upgrade order. Use pre-release numbers from 1 to 255. On macOS, the short version stays numeric and the build version distinguishes previews with a stage suffix such as `0.1.0a1`, `0.1.0b1` or `0.1.0fc1`.
2. To rehearse, run **Actions → Release → Run workflow** with draft creation unchecked. Select the candidate branch. PRs changing the release workflow or packaging files also rehearse automatically. The combined **StatWisp** artifact contains five packages and `SHA256SUMS` for 14 days. A rehearsal has no release permissions.
3. Check the [desktop behavior](platforms.md) and [resource measurements](delivery.md#resource-measurement) on clean systems. Test launch, configuration retention on upgrade and removal. Linux uses a simulated tray and Xvfb. The Windows and macOS checks exit before opening a desktop window.
4. Merge the candidate and wait for the **CI** push run on that exact `main` commit to pass on all three platforms.

## Create and publish

Run **Actions → Release → Run workflow** on **main** and check **Create a draft release**. The workflow uses GitHub's built-in token. No personal access token or pre-existing tag is needed. It checks the commit, CI jobs and availability of the version before building and again before creating the draft. It builds from scratch with the locked dependencies, verifies the set of filenames and checksums, and attests the packages and checksum file. Only the final draft job has write permissions.

Open the verified draft link in the successful job summary. Confirm its target commit, tag, pre-release setting, six files and generated notes. Add user-visible changes, known issues and upgrade guidance. Check the final packages before selecting **Publish release**. Keep previews marked as pre-releases. The workflow never overwrites an existing release or tag.

## Verify a download

Download a package and `SHA256SUMS` from the same release. On Linux, run `sha256sum --check --ignore-missing SHA256SUMS` in that directory and confirm the expected filename passes. On macOS compare `shasum -a 256 <file>` with the matching entry. On Windows use `Get-FileHash <file> -Algorithm SHA256`. With a recent GitHub CLI, verify the package provenance as well.

```sh
gh attestation verify <file> --repo yilong-musk/statwisp --signer-workflow yilong-musk/statwisp/.github/workflows/release.yml
```

## Recovery

- If a runner fails before the draft is created, rerun the failed jobs while the artifacts are available. If `main` advances, start a fresh run on the new commit.
- If upload or digest verification fails, leave the draft unpublished. Inspect the release files and tag first. Discard only an incomplete, unpublished draft for the intended version before retrying. An existing tag blocks reuse.
- For an already published defect, publish a corrected version with a new tag. Document the affected versions and recovery steps. Keep earlier checksums and provenance intact.
