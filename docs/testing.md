# Testing the Rust rewrite

## Test-first implementation record

The initial `tests/cli.rs` suite ran against an empty Rust entry point: all seven
tests failed. Storage and CLI implementation followed; those tests then passed.
The initial management UI tests failed to compile because the application state
and actions did not exist. Implementing the state machine and rendering made
those tests pass. Further adversarial tests and regression fixes extend this
baseline. Distribution scripts have their own test-first checks.

Run the reproducible local checks:

```text
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --all-targets
cargo build --locked --release
```

The repository pins Rust 1.93.0 for reproducibility. This does not change the
machine's global Rust default. `Cargo.lock` is committed.
Unix shell integration tests require Bash, Zsh, and Fish. CI installs missing
shells before running the suite.

## Coverage

| Area | Checks |
| --- | --- |
| CLI | Full add/list/edit/remove/move/reorder/navigation workflows; stdout/stderr separation; global flags; environment precedence; nonterminal failures; help and version |
| Data | Original JSON arrays, UTF-8 BOM, single-object legacy data, malformed schema/JSON, preservation after rejected operations, nested config directories, concurrent writers, stale-manager protection |
| Indices | Zero, out-of-range and maximum integer boundaries; insertion positions; every permutation through seven entries; forward/backward moves |
| Paths | Relative paths, missing directories, files instead of directories, Unicode, spaces, quotes, shell metacharacters, control-character rejection |
| UI | Synthetic key events against the same state machine used by the terminal; filtered indices; editing; confirmation; browsing; reordering; Unicode and tiny-terminal rendering |
| Shell integration | Generated PowerShell and Unix wrappers, directory selection versus ordinary command output, failures, literal paths, environment restoration |
| Distribution | Offline installation in temporary locations, checksums, upgrade/uninstall behavior, archive generation and package metadata |

Two MAI Flash subagents independently exercise CLI/shell behavior and management
UI workflows after the tool becomes testable. Their focused regression tests
remain in the suite rather than relying only on a review report.

The UI tester reproduced a discard-confirmation bug: Ctrl+C followed by `n`
lost the active form. A saved prior-mode state fixes it, and its regression test
now passes. An additional red/green regression ensures that the manager can
rename an offline favorite, matching the CLI.

Local Windows verification passed 59 Rust tests, strict Clippy, release
compilation, and the offline distribution suite (8 passed; Debian test skipped
locally because `dpkg-deb` is unavailable). Both Rust 1.85 and the pinned 1.93
passed compilation checks. All code and Rust tests also compiled for Windows
ARM64, macOS x64/ARM64, and Linux musl x64/ARM64. The x64 Windows release executable
was approximately 1.2 MB; startup measurements through PowerShell are
environment-dependent rather than a cross-platform performance guarantee.

On Unix, the actual interactive program is also exercised through a pseudoterminal:

```sh
python3 tests/terminal_smoke.py target/debug/cdf
```

These tests add/save a favorite, navigate through the picker, cancel with Ctrl+C,
discard a draft, resize the terminal, filter by name, and verify terminal
attributes are restored after exit. They use isolated temporary files.

## Sustained-input rendering regression

MAI Code traced progressive sluggishness to rendering once for every queued
terminal input event. Repeated navigation accumulated slow output work faster
than it could be displayed, so later input appeared increasingly delayed.
The event loop now processes bounded batches of at most 256 events before
redrawing, with a 16ms elapsed-time budget so continuous input cannot starve
the screen. Save, quit, and navigation actions stop the batch immediately.
Drain polling uses a positive timeout because Crossterm 0.28's Unix reader
does not reliably expose already-parsed events with a zero-duration poll.

Deterministic tests cover 601 queued events completing in three redraw cycles
and terminal actions leaving subsequent events unconsumed. Tests also cover
the batch boundary and continuous-input redraw deadlines. The Unix terminal
suite sends 200 Down/Up pairs followed by move-and-save commands and checks
the exact persisted result. Its driver uses nonblocking I/O, drains output,
and handles short writes. Arrow input is paced in complete CSI sequences:
Crossterm 0.28 can mishandle an artificial unpaced >1KB CSI burst split across
its fixed-size Unix read buffer.

In an initial local Windows WinPTY comparison, the same navigation/move/save
sequence took 11.204 seconds before batching and 0.073 seconds afterward, with
terminal output falling from 14,443 to 234 bytes. Both runs saved identical
favorites. These are measurements of this reproduction on one machine, not
cross-platform latency guarantees.

Windows x64 CI also runs actual terminal tests through WinPTY:

```powershell
python -m pip install -r tests\requirements-windows.txt
python tests\windows_terminal_smoke.py target\debug\cdf.exe
```

They exercise the sustained navigation/move/save sequence and relocated native
shell hooks under both Windows PowerShell 5.1 and PowerShell 7. The hooks run
with an empty PATH, proving that neither Node nor Cargo is needed. Tests cover
both picker and indexed directory changes, quoted installation paths, and
byte-for-byte preservation of the favorites file. A red/green regression also
covers ordinary current-directory paths and directory enumeration after entering
bracketed directories: the native PowerShell hook converts Windows verbatim
drive/UNC paths to ordinary shell paths before changing directory. Tests do not
rely on Windows PowerShell 5.1's broken relative `-LiteralPath` file lookups in
bracketed directories, which also fail without cdf.
The obsolete runtime and its launcher tests are removed; existing installations
must replace their old profile hook as documented in the README.

## Platform evidence and limits

Native Windows execution, target compilation checks, and remote CI execution
are different evidence. A successful cross-target `cargo check` validates
platform-specific compilation but **does not** prove the executable runs on
that platform. CI is responsible for native Windows/macOS/Linux runs and
building the platform archives. Consult the branch's Actions runs for their
actual results; merely having a workflow is not a successful CI run.

Automated terminal snapshots and key-event tests cannot guarantee appearance
in every terminal emulator, font, color scheme, or accessibility configuration.
No tests use the user's actual favorites, install directory, or shell profile.
No package-manager definitions are published by the build pipeline.
