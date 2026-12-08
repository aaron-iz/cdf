#!/bin/sh
set -eu
fail() { printf '%s\n' "$*" >&2; exit 1; }
binary= target= output=
while [ "$#" -gt 0 ]; do
    [ "$#" -ge 2 ] || fail "Missing value for $1"
    case "$1" in
        --binary) binary=$2 ;;
        --target) target=$2 ;;
        --output) output=$2 ;;
        *) fail "Unknown argument: $1" ;;
    esac
    shift 2
done
case "$target" in
    x86_64-unknown-linux-musl) arch=amd64 ;;
    aarch64-unknown-linux-musl) arch=arm64 ;;
    *) fail 'Only Linux musl targets are supported.' ;;
esac
[ -f "$binary" ] && [ ! -L "$binary" ] || fail '--binary must be a regular file.'
[ -n "$output" ] || fail '--output is required.'
command -v dpkg-deb >/dev/null 2>&1 || fail 'dpkg-deb is required.'
root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
mkdir -p -- "$output"
output=$(CDPATH= cd -- "$output" && pwd)
deb="$output/cdf_2.0.0_$arch.deb"
[ ! -e "$deb" ] || fail "Output already exists: $deb"
stage="$output/.deb-stage-$$"
(umask 022; mkdir -- "$stage") || fail 'Cannot create staging directory.'
trap 'rm -rf -- "$stage"' EXIT HUP INT TERM
mkdir -p "$stage/DEBIAN" "$stage/usr/bin"
sed "s/@@ARCH@@/$arch/g" "$root/packaging/debian/control.in" > "$stage/DEBIAN/control"
cp -- "$binary" "$stage/usr/bin/cdf"
chmod 755 "$stage" "$stage/DEBIAN" "$stage/usr" "$stage/usr/bin" "$stage/usr/bin/cdf"
chmod 644 "$stage/DEBIAN/control"
dpkg-deb --root-owner-group --build "$stage" "$deb"
(cd "$output" && sha256sum "$(basename "$deb")") > "$deb.sha256"
printf '%s\n' "$deb"
