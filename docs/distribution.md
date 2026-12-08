# cdf 2.0.0 distribution

The Rust Cargo package and executable are both `cdf`, version **2.0.0**.
The executable is the entire runtime payload: no Node.js, configuration seed,
shell files, or other runtime assets are distributed. Configuration is created
by the application as needed (`CDF_CONFIG` / `--config` can override its path).
`cdf --version` prints `cdf 2.0.0`. `cdf init powershell|bash|zsh|fish` prints
integration that embeds the executable's current absolute path.

## Workflows: build, never publish

`.github/workflows/ci.yml` runs Cargo tests, a native build, CLI smoke checks,
and isolated distribution tests on push and pull request. Native Linux runners
install zsh/fish for shell-wrapper tests. After the native build, both Linux and
macOS run `python3 tests/terminal_smoke.py target/debug/cdf` for stdlib-PTY
functional tests; these Unix tests are configured here, not locally executed.
Both architectures
are native, not cross-compiled or emulated:

| Platform | x64 runner / Rust target | arm64 runner / Rust target |
| --- | --- | --- |
| Windows | `windows-latest` / `x86_64-pc-windows-msvc` | `windows-11-arm` / `aarch64-pc-windows-msvc` |
| macOS | `macos-15-intel` / `x86_64-apple-darwin` | `macos-15` / `aarch64-apple-darwin` |
| Linux | `ubuntu-24.04` / `x86_64-unknown-linux-musl` | `ubuntu-24.04-arm` / `aarch64-unknown-linux-musl` |

CI's ordinary Linux build/tests use the host GNU target. The
**Build distribution artifacts (no publishing)** workflow runs on manual dispatch
and pushes to `rewrite/**` branches. It additionally installs
native `musl-tools`, builds the Linux musl targets, and runs release-target
tests and the resulting binary on the matching architecture. It fails instead
of silently substituting glibc if musl is not buildable. Other platforms use
their native targets. Windows artifact builds use
`RUSTFLAGS="-C target-feature=+crt-static"` to avoid a separately installed MSVC
CRT. macOS still uses OS-provided system libraries. All builds require the
committed `Cargo.lock`.
Both workflows explicitly select Rust 1.93.0, matching `rust-toolchain.toml`.

The artifact workflow uploads:

- `cdf-2.0.0-<rust-target>.zip` on Windows, containing only `cdf.exe`;
- `cdf-2.0.0-<rust-target>.tar.gz` elsewhere, containing only `cdf`;
- Linux `cdf_2.0.0_amd64.deb` and `cdf_2.0.0_arm64.deb`;
- a `<filename>.sha256` sidecar per archive/package, and combined `SHA256SUMS`.

The combined artifact `cdf-2.0.0-all-artifacts` includes all eight packages and
their verified hashes. Each checksum line is `SHA256`, two spaces, basename.
Actions artifact bundles are an outer transport ZIP: download and unpack that
bundle before using an installer with the inner platform archive.

The workflow has only `contents: read`; it never creates GitHub releases,
pushes tags, publishes Cargo crates, submits winget manifests, or updates a
Homebrew tap/APT repository. Artifacts expire after 14 days. Dispatch it from
Actions after the workflow is available on the default branch. Runner capacity,
ARM runner access, dependency downloads, and GitHub Actions availability remain
external requirements. Runner labels are listed in GitHub's
[hosted runner reference](https://docs.github.com/en/actions/reference/runners/github-hosted-runners).

## Local archives and per-user installation

Get the correct architecture's archive and checksum file from a trusted source.
Installers are local/offline: they do not download or execute the payload,
request elevation, edit profiles, or change PATH. SHA256 detects corruption but
is not a signature; an attacker controlling both files can replace both.

### Windows (PowerShell 7+)

From a repository checkout, with the downloaded files in the current directory:

```powershell
pwsh -NoProfile -File .\scripts\install.ps1 `
  -Archive .\cdf-2.0.0-x86_64-pc-windows-msvc.zip `
  -ChecksumFile .\SHA256SUMS
```

Default destination: the user's LocalApplicationData `Programs\cdf\bin`.
Override with an absolute `-InstallDirectory 'C:\Users\you\Tools\cdf bin'`.
An existing regular `cdf.exe` is replaced only with `-Force`. ZIPs must contain
exactly one nonempty root entry named `cdf.exe`; links and extra entries fail.
No archive entry is extracted by its supplied pathname.

Review the emitted integration before opting in:

```powershell
$cdf = Join-Path $env:LOCALAPPDATA 'Programs\cdf\bin\cdf.exe'
& $cdf --version
& $cdf init powershell
# Only after reviewing:
& $cdf init powershell | Out-String | Invoke-Expression
```

To persist it, add the final command to the desired PowerShell profile yourself,
using the installed path rather than relying on `$cdf` being defined next time.

When upgrading, replace the old `cdf` function rather than leaving it alongside
the new hook. For the default installation, use this complete profile line:

```powershell
& "$env:LOCALAPPDATA\Programs\cdf\bin\cdf.exe" init powershell | Out-String | Invoke-Expression
```

Reload the profile or restart PowerShell. No repository checkout, Node, or Rust
toolchain is needed to run the installed binary. The installer never rewrites
`%APPDATA%\cdf\favorites.json`; back up that file before upgrading, then use
`cdf list` to verify the retained data. The executable's directory can optionally
be added to your user PATH for direct invocation from other shells.

### Linux/macOS (POSIX sh)

Requires `sh`, `tar`, and either `sha256sum` or macOS's `shasum`.
Use the matching target from the table:

```sh
sh scripts/install.sh \
  --archive ./cdf-2.0.0-x86_64-unknown-linux-musl.tar.gz \
  --checksums ./SHA256SUMS
```

Default destination: `$HOME/.local/bin/cdf`. Override with
`--bin-dir "$HOME/Tools/cdf bin"`. Existing regular binaries require `--force`.
The installer checks that the tar contains only a nonempty regular `cdf` entry;
it streams that entry into private staging instead of extracting archive paths.
It rejects links, traversal entries, and extra entries.

Review first; then load integration explicitly in the corresponding shell:

```sh
"$HOME/.local/bin/cdf" --version
"$HOME/.local/bin/cdf" init bash   # inspect before evaluating
# Bash:
eval "$("$HOME/.local/bin/cdf" init bash)"
# Zsh:
eval "$("$HOME/.local/bin/cdf" init zsh)"
```

In fish, inspect `"$HOME/.local/bin/cdf" init fish`, then opt in with:

```fish
"$HOME/.local/bin/cdf" init fish | source
```

Add your chosen command to your own profile/config only if desired. Neither
installer does this. PATH changes are unnecessary for these wrappers because
the integration embeds the executable path. Moving/removing the binary requires
regenerating/removing integration. Uninstall by deleting the installed binary
and your own optional profile command; configuration is not deleted.

Both installers reject filesystem roots, relative install paths, and linked
destination directories/ancestors. Parent directories must be trusted and not
modified concurrently; these are user installers, not a sandbox against another
process racing filesystem changes. Custom destinations should be user-owned;
do not run these installers with administrator/root privileges.

## Building archives locally

Use the matching native host and installed Rust toolchain. For example:

```powershell
$env:RUSTFLAGS = '-C target-feature=+crt-static'
cargo build --locked --release --target x86_64-pc-windows-msvc
.\scripts\smoke.ps1 -BinaryPath .\target\x86_64-pc-windows-msvc\release\cdf.exe
.\scripts\package.ps1 `
  -BinaryPath .\target\x86_64-pc-windows-msvc\release\cdf.exe `
  -Target x86_64-pc-windows-msvc -OutputDirectory .\dist
```

`package.ps1` requires PowerShell 7 and, for tarballs, `tar`. Unix hosts also use
`chmod`. It accepts only the six named targets and version 2.0.0. It packages a
supplied binary without inferring/validating its architecture; the workflow's
target-specific build and native smoke run establish that pairing. Existing
output archives are refused. Do not mix old and new builds in one output folder.
Windows binaries and macOS binaries are currently unsigned; no Authenticode,
Apple Developer ID signing/notarization, or signed checksum mechanism is set up.
OS security/quarantine checks may therefore require review; installers do not
disable or bypass them.

## Unpublished winget / Homebrew templates

`packaging/winget/*.in` is a multi-file portable ZIP manifest;
`packaging/homebrew/cdf.rb.in` is a binary formula. They have the real version
2.0.0 but deliberately unresolved checksum/URL tokens, not fabricated hashes or
claims that downloads already exist. **The `.in` files cannot be submitted or
installed as-is.** winget's `License: NOASSERTION` explicitly leaves licensing
unresolved; an authorized maintainer must supply the actual license and review
package identity, publisher metadata, and current repository requirements before
any future submission. The formula likewise does not assert an unknown license.

To prepare concrete unpublished manifests, place all six real platform archives
and `SHA256SUMS` together. Supply the actual intended HTTPS download directory:

```powershell
.\scripts\render-manifests.ps1 -Checksums .\dist\SHA256SUMS `
  -BaseUrl $actualDownloadDirectory -OutputDirectory .\dist\manifests
```

The renderer refuses missing/duplicate/malformed checksums, obvious placeholder
hashes, non-HTTPS/unsafe URLs, missing archives, or hashes that differ from the
actual archive bytes. It writes a formula and three manifests, with real hashes,
and performs no uploads or submissions. It does not check remote URL availability
or validate publisher ownership, winget schemas, or Homebrew policy. Before
publication, host the exact checked files, validate URLs and licensing, run
`winget validate` and the Homebrew formula tests on appropriate machines, and
review all metadata. No tap, community package, or registry entry is created here.

## Debian package and manual install

On Linux with `dpkg-deb` and `sha256sum`, after building a matching musl binary:

```sh
sh scripts/build-deb.sh \
  --binary target/x86_64-unknown-linux-musl/release/cdf \
  --target x86_64-unknown-linux-musl --output dist
```

The builder also accepts `aarch64-unknown-linux-musl` (Debian `arm64`). It creates
a root-owned `/usr/bin/cdf` with mode 0755, no runtime assets, maintainer scripts,
or declared runtime package dependencies. The builder does not inspect executable
architecture/static linkage; supply the matching workflow-built musl binary.
The `.deb` has a SHA256 sidecar. Inspect/verify before an intentional system install:

```sh
cd dist
sha256sum -c cdf_2.0.0_amd64.deb.sha256
dpkg-deb --info cdf_2.0.0_amd64.deb
dpkg-deb --contents cdf_2.0.0_amd64.deb
sudo dpkg -i ./cdf_2.0.0_amd64.deb
```

This manual `dpkg` route is system-wide and deliberately separate from the
nonprivileged archive installer. It never modifies shell profiles. Inspect
`/usr/bin/cdf init <shell>` and opt in yourself. Remove with `sudo dpkg -r cdf`;
remove any manually added integration yourself. No APT repository is configured.

## Verification actually performed

Local validation was on **Windows x64**, using PowerShell 7, Node's built-in
test runner, and Git for Windows Bash/tar:

- Tests were written first; the initial run failed with implementation scripts
  absent. A subsequent regression first failed for stale manifest checksums,
  then passed after archive-byte verification was added.
- `cargo +1.93.0 build --locked` and
  `cargo +1.93.0 build --locked --release` succeeded. The existing global stable
  toolchain was not changed.
- A Windows release build with static CRT also passed:
  `$env:RUSTFLAGS = '-C target-feature=+crt-static'; cargo +1.93.0 build --locked --release --target x86_64-pc-windows-msvc`.
  The resulting executable passed the CLI smoke and real-installation tests.
- PowerShell AST parsing, `sh -n` for all three shell scripts, Node syntax
  checking, and `git diff --check` passed.
- `scripts/smoke.ps1` passed against both debug and release executables: exact
  `cdf 2.0.0` and nonempty output for all four `init` shells. It does **not**
  evaluate or establish correctness of shell integration.
- `$env:CDF_TEST_BINARY = 'target\x86_64-pc-windows-msvc\release\cdf.exe'; node --test scripts\tests\distribution.test.cjs`
  passed **8 tests, with 1 explicit skip** (`dpkg-deb` unavailable). Coverage:
  ZIP/tar payload and SHA sidecars; paths with spaces; duplicate/wrong checksums;
  overwrite refusal/explicit replacement; checksum tampering; extra ZIP entries;
  symlink tar payload; traversal tar payload; linked destination ancestors;
  relative Windows destination rejection; unchanged profile sentinels; manifest
  checksum/URL rendering and stale-archive rejection; packaging, installation,
  relocation, and smoke checks of the actual native executable.
- Test HOME/USERPROFILE/LOCALAPPDATA/XDG config, CDF config, and temporary
  directories point into a disposable `scripts/tests/.work-*` tree. It is
  removed afterward; no real user profile is targeted. Most archive cases use
  fixture payloads, not cross-platform executables.

**Not performed locally:** native macOS/Linux/ARM builds or execution, musl static
linkage verification, Debian build/extraction/install, GitHub workflow execution,
winget validation/install, Homebrew validation/install, signing/notarization,
remote download checks, or any publication. Linux CI includes
`scripts/tests/deb.test.sh`, which checks amd64/arm64 metadata, dependencies,
ownership-independent extraction, exact single-file payload, executable mode,
and unsupported-target rejection without installing a package. Those Linux
assertions and all six runner jobs still need a successful CI run; their presence
is not evidence that they have run.
