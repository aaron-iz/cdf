#!/bin/sh
set -eu
command -v dpkg-deb >/dev/null 2>&1 || exit 77
root=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
work="$root/scripts/tests/.deb-test-$$"
trap 'rm -rf "$work"' EXIT HUP INT TERM
mkdir -p "$work"
printf '#!/bin/sh\nprintf "cdf 2.0.0\\n"\n' > "$work/cdf"
chmod 755 "$work/cdf"
for pair in 'x86_64-unknown-linux-musl amd64' 'aarch64-unknown-linux-musl arm64'; do
    set -- $pair
    sh "$root/scripts/build-deb.sh" --binary "$work/cdf" --target "$1" --output "$work/out"
    deb="$work/out/cdf_2.0.0_$2.deb"
    test "$(dpkg-deb -f "$deb" Package)" = cdf
    test "$(dpkg-deb -f "$deb" Version)" = 2.0.0
    test "$(dpkg-deb -f "$deb" Architecture)" = "$2"
    test -z "$(dpkg-deb -f "$deb" Depends)"
    dpkg-deb -x "$deb" "$work/extracted"
    cmp "$work/cdf" "$work/extracted/usr/bin/cdf"
    test -x "$work/extracted/usr/bin/cdf"
    test "$(find "$work/extracted" -type f | wc -l)" -eq 1
    test -f "$deb.sha256"
done
if sh "$root/scripts/build-deb.sh" --binary "$work/cdf" --target x86_64-apple-darwin --output "$work/out"; then
    echo 'Non-Linux target incorrectly accepted' >&2
    exit 1
fi
