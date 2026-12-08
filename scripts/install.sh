#!/bin/sh
set -eu
fail() { printf '%s\n' "$*" >&2; exit 1; }
archive= checksums= bin_dir="${HOME:?HOME must be set}/.local/bin" force=no
while [ "$#" -gt 0 ]; do
    case "$1" in
        --archive|--checksums|--bin-dir)
            [ "$#" -ge 2 ] || fail "Missing value for $1"
            case "$1" in
                --archive) archive=$2 ;;
                --checksums) checksums=$2 ;;
                --bin-dir) bin_dir=$2 ;;
            esac
            shift 2 ;;
        --force) force=yes; shift ;;
        *) fail "Unknown argument: $1" ;;
    esac
done
[ -f "$archive" ] && [ -f "$checksums" ] || fail 'Provide --archive and --checksums local files.'
case "$bin_dir" in
    /*) ;;
    *) fail '--bin-dir must be absolute.' ;;
esac
case "$bin_dir/" in
    /|//*|*/../*|*/./*) fail 'Unsafe install directory.' ;;
esac
name=$(basename -- "$archive")
case "$name" in
    *[!A-Za-z0-9._-]*) fail 'Unsupported archive filename.' ;;
esac
expected=$(awk -v name="$name" '
    length($1) == 64 && $1 !~ /[^a-fA-F0-9]/ && $0 == $1 "  " name { count++; hash=$1 }
    END { if (count != 1) exit 1; print tolower(hash) }
' "$checksums") || fail 'Expected exactly one SHA256 entry for this archive.'
if command -v sha256sum >/dev/null 2>&1; then
    actual=$(sha256sum -- "$archive")
elif command -v shasum >/dev/null 2>&1; then
    actual=$(shasum -a 256 -- "$archive")
else
    fail 'Install sha256sum or shasum first.'
fi
actual=${actual%% *}
[ "$actual" = "$expected" ] || fail 'Archive SHA256 mismatch.'
[ "$(tar -tzf "$archive")" = cdf ] || fail 'Archive must contain only cdf at its root.'
listing=$(tar -tvzf "$archive") || fail 'Cannot inspect archive.'
case "$listing" in
    -*) ;;
    *) fail 'Archive payload must be a regular file.' ;;
esac
cursor=${bin_dir%/}
while [ -n "$cursor" ]; do
    [ ! -L "$cursor" ] || fail "Install path contains a link: $cursor"
    if [ -e "$cursor" ]; then
        [ -d "$cursor" ] || fail "Install path contains a non-directory: $cursor"
    fi
    cursor=${cursor%/*}
done
binary="${bin_dir%/}/cdf"
[ ! -L "$binary" ] || fail 'Refusing to replace a link.'
if [ -e "$binary" ]; then
    [ -f "$binary" ] || fail 'Refusing to replace a non-file.'
    [ "$force" = yes ] || fail 'cdf already exists; use --force to replace it.'
fi
mkdir -p -- "$bin_dir"
stage="${bin_dir%/}/.cdf-install-$$"
(umask 077; mkdir -- "$stage") || fail 'Cannot create private staging directory.'
trap 'rm -rf -- "$stage"' EXIT HUP INT TERM
tar -xzOf "$archive" cdf > "$stage/cdf"
[ -s "$stage/cdf" ] || fail 'Archive payload is empty.'
chmod 755 "$stage/cdf"
mv -f -- "$stage/cdf" "$binary"
printf 'Installed: %s\n' "$binary"
printf '%s\n' 'No PATH or profile changes were made; shell wrappers embed the installed executable path.' \
    'Review the installed binary with: init bash (or zsh/fish), then opt in yourself.'
