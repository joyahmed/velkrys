#!/usr/bin/env bash
# Takes the bundled libwayland libraries out of an AppImage, in place (public issue #1).
# linuxdeploy copies usr/lib/libwayland-* from the build box (Ubuntu 22.04), but Mesa comes from
# the user's system. On Arch the old libwayland and the new Mesa clash and the window stays blank
# ("Could not create default EGL display: EGL_BAD_PARAMETER"). Without the copies the app uses
# the system's own libwayland, which every desktop with Mesa or GTK already has.
#
# Nothing is downloaded: the AppImage's own runtime (the bytes before the squashfs) is kept and
# only the squashfs is made again, with the same compression. Then the new image is listed and
# must equal the old list minus those libraries (path, mode, size, date), or this fails and
# leaves the file as it was. The AppImage is never executed.
# An updater signature (.sig) or a checksum made before this is wrong after it: make them after.
#
#   bash scripts/linux-appimage-strip-wayland.sh Velkrys_0.1.4_amd64.AppImage
# Needs: readelf (binutils), unsquashfs + mksquashfs (squashfs-tools).
set -euo pipefail

img="${1:?usage: linux-appimage-strip-wayland.sh <file.AppImage>}"
libs='/libwayland-[^/]*$'

# The squashfs starts right after the runtime ELF (same sum as linux-appimage-check.sh).
offset=$(readelf -hW "$img" | awk -F: '
  /Start of section headers/ { off = $2 + 0 }
  /Size of section headers/ { size = $2 + 0 }
  /Number of section headers/ { n = $2 + 0 }
  END { print off + size * n }')

# A folder's size is the size of its name table, so it shrinks with the libraries: left out.
list() {
  unsquashfs -o "$offset" -lls "$1" | grep -E '^[-dlcbps][-rwxsStT]{9} ' |
    awk '/^d/ { $3 = "-" } { print }'
}

before="$(list "$img")"
if ! grep -E "$libs" <<<"$before"; then
  echo "ok: no libwayland in $img, nothing to do"
  exit 0
fi

work="$(mktemp -d)"
new="$img.new"
trap 'rm -rf "$work" "$new"' EXIT

info="$(unsquashfs -o "$offset" -s "$img")"
comp="$(awk '/^Compression / { print $2 }' <<<"$info")"
block="$(awk '/^Block size / { print $3 }' <<<"$info")"
# umask 0: unsquashfs masks file modes with it. mktemp made $work private (0700).
(umask 0 && unsquashfs -q -n -o "$offset" -d "$work/root" "$img" >/dev/null)
# "... name" = that name in any folder.
mksquashfs "$work/root" "$work/fs" -root-owned -noappend -no-progress -quiet \
  -comp "$comp" -b "$block" -mkfs-time 0 -wildcards -e '... libwayland-*'

cp -p "$img" "$new" # keeps the file mode
head -c "$offset" "$img" >"$new"
# The runtime carries an MD5 of the old image; blank it (= "none") so it is not a wrong one.
read -r md5at md5len < <(readelf -SW "$img" | sed 's/^ *\[ *[0-9]*\] *//' |
  awk '$1 == ".digest_md5" { print $4, $5 }') || true
if [[ -n "${md5at:-}" ]]; then
  dd if=/dev/zero of="$new" bs=1 seek=$((16#$md5at)) count=$((16#$md5len)) conv=notrunc status=none
fi
cat "$work/fs" >>"$new"

after="$(list "$new")"
if grep -E "$libs" <<<"$after"; then
  echo "FAIL: libwayland is still in the repacked AppImage"
  exit 1
fi
if ! diff <(grep -vE "$libs" <<<"$before") <(echo "$after"); then
  echo "FAIL: the repack changed more than the libwayland libraries"
  exit 1
fi
mv "$new" "$img"
echo "ok: $(wc -l <<<"$before") entries before, $(wc -l <<<"$after") after, the rest is unchanged"
