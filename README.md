# cdf - change directory favorites

A small, native Rust executable for Windows, macOS, and Linux. Pick a favorite
directory, search your list, or manage it in a keyboard-driven terminal UI.
No Node.js, PowerShell GUI, browser, or background service is required.

## Get started

Build and install from source with Rust 1.85 or newer:

```text
cargo install --path . --locked
cdf add projects ~/projects
cdf --manage
```

Binary archives, offline installation scripts, unpublished Homebrew/WinGet
definitions, and Linux packaging are described in [distribution](docs/distribution.md).
Nothing is automatically published to a package registry or release.

### Enable changing your shell's directory

An executable cannot change its parent shell's working directory. Evaluate the
generated wrapper once, then add the same line to your shell profile if desired.
The wrapper embeds the executable's absolute path; regenerate it after moving
the executable.

| Shell | Initialize |
| --- | --- |
| PowerShell 5.1+ / PowerShell 7+ | `cdf init powershell \| Out-String \| Invoke-Expression` |
| Bash | `eval "$(cdf init bash)"` |
| Zsh | `eval "$(cdf init zsh)"` |
| Fish | `cdf init fish \| source` |

After initialization, `cdf`, `cdf 2`, and `cdf path 2` change the current directory.
Without initialization they print only the selected directory to stdout. Picker
and manager rendering always uses stderr, so selection output stays scriptable.
Cancellation never changes the directory. All other commands retain their normal
stdout, stderr, and exit status through the wrapper.

## Commands

Indices are **1-based** and refer to the current saved order.

```text
cdf                              # Searchable arrow-key picker
cdf 2                            # Navigate directly to favorite 2
cdf path 2                       # Same selection, explicit command
cdf --manage                     # Terminal manager (also: cdf manage)
cdf list                         # Index, name, and directory
cdf list --json                   # Machine-readable JSON array
cdf add work ~/work               # Append a favorite
cdf add work ~/work --index 2     # Insert at position 2
cdf edit 2 --name office          # Rename, even if directory is offline
cdf edit 2 --path ~/new-work      # Change directory
cdf remove 2                     # Remove a favorite, never its directory
cdf move 4 2                     # Move index 4 to final position 2
cdf reorder 3 1 2                # Supply every current index exactly once
cdf config                       # Show favorites file location
cdf --config ./favorites.json list
cdf init powershell              # Print shell integration
cdf --help
```

Use shell quoting for spaces and special characters. New directories must exist;
relative paths and `~` are resolved to absolute paths when added. Names are trimmed,
nonempty, and case-sensitively unique. Duplicate directory paths are allowed.
Existing favorites pointing to disconnected or deleted directories remain
editable and removable, but cannot be selected for navigation.

### Terminal manager

The manager edits a **draft**. Changes are persisted only with `s` (save and close);
quitting a modified draft asks for confirmation. Every saved-data action has a CLI
equivalent above; CLI mutations save immediately.

| Key | Action |
| --- | --- |
| Up/Down, j/k, Home/End, PageUp/PageDown | Select a favorite |
| `/`, Enter | Enter a name/path search, then accept the filter |
| Escape | Clear filter, cancel a dialog, or quit |
| `a` / `e` | Add / edit a favorite |
| Tab, Ctrl+U | Switch name/path field, clear current field |
| Ctrl+B | Browse directories from an add/edit form |
| Enter, Backspace, Space in browser | Open subdirectory, go to parent, choose current directory |
| `d` / Delete | Remove selected favorite after confirmation |
| `K` / `J` | Move favorite up / down in the complete list |
| `m` | Move favorite to a typed 1-based index |
| `s` | Save and close |
| `q` / Ctrl+C | Quit, confirming unsaved changes |

Search results retain their original indices. Reordering clears the filter to
show the new complete order. In the picker, Enter navigates; it never edits data.
Both interactive interfaces require a terminal on stdin and stderr; use explicit
CLI commands in scripts or redirected sessions.

## Data and compatibility

| Platform | Default file |
| --- | --- |
| Windows | `%APPDATA%\cdf\favorites.json` |
| macOS | `~/Library/Application Support/cdf/favorites.json` |
| Linux | `$XDG_CONFIG_HOME/cdf/favorites.json`, or `~/.config/cdf/favorites.json` |

Override with `CDF_CONFIG` or `--config FILE` (the option takes precedence).
The format remains a JSON array of `{"name":"...","path":"..."}` objects.
The rewrite reads the original UTF-8 BOM and the single-object JSON accidentally
written by the old PowerShell manager. No migration is needed on Windows.
On another platform, copy the file and update Windows-specific directory paths.

Malformed files cause an actionable error and are never silently reset.
Writes use same-directory temporary files, atomic replacement, and an exclusive
lock to avoid partial writes or lost concurrent CLI updates. The manager refuses
to overwrite changes saved by another process while its draft was open.
Back up important favorites as usual; filesystem durability and locking depend
on the underlying filesystem, particularly network shares.

When upgrading from the old version, install the native archive and replace the
old `cdf` function in your shell profile with the appropriate initialization
command above. On Windows, the default offline installation uses:

```powershell
& "$env:LOCALAPPDATA\Programs\cdf\bin\cdf.exe" init powershell | Out-String | Invoke-Expression
```

Restart your shell or reload its profile after making that change. The old
Node launcher and Windows Forms manager are no longer included. Installation
does not modify your favorites; back up the JSON file before upgrading.
`cmd.exe` users can invoke the binary but must use PowerShell or another
supported shell for the directory-changing wrapper.

## Development

```text
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --all-targets
cargo build --locked --release
```

Tests isolate their data from your real favorites and profiles. They cover
legacy storage, error preservation, index boundaries and permutations, concurrent
updates, CLI workflows, terminal state transitions/rendering, and shell integration.
CI runs native tests on all supported operating systems and builds x64/ARM64
archives. See [testing](docs/testing.md) for the TDD record and validation scope.
