#!/usr/bin/env bash
# Point PKGBUILD and .SRCINFO at a new Velkrys release: pkgver, pkgrel=1, both sha256 sums.
# The .deb sum comes from the release's own SHA256SUMS; the LICENSE sum is hashed after download.
# Needs only bash, curl, sed, sha256sum (works off Arch). On Arch, prefer to re-check with
# `makepkg --printsrcinfo > .SRCINFO` and a `makepkg -si` before pushing to the AUR.
#
#   bash packaging/aur/velkrys-bin/bump.sh 0.1.5
set -euo pipefail

ver="${1:?usage: bump.sh <version, e.g. 0.1.5>}"
here="$(cd "$(dirname "$0")" && pwd)"
base="https://github.com/joyahmed/velkrys/releases/download/v${ver}"

sums="$(curl -fsSL "${base}/SHA256SUMS")"
deb_sum="$(awk -v f="Velkrys_${ver}_amd64.deb" '$2 == f || $2 == "*"f { print $1 }' <<<"$sums")"
[[ "$deb_sum" =~ ^[0-9a-f]{64}$ ]] || { echo "no sum for Velkrys_${ver}_amd64.deb in SHA256SUMS" >&2; exit 1; }

lic_sum="$(curl -fsSL "https://raw.githubusercontent.com/joyahmed/velkrys/v${ver}/LICENSE" | sha256sum | cut -d' ' -f1)"

old="$(sed -n 's/^pkgver=//p' "$here/PKGBUILD")"
old_deb="$(sed -n "s/^sha256sums_x86_64=('\(.*\)')/\1/p" "$here/PKGBUILD")"
old_lic="$(sed -n "s/^sha256sums=('\(.*\)')/\1/p" "$here/PKGBUILD")"

sed -i -e "s/^pkgver=.*/pkgver=${ver}/" -e "s/^pkgrel=.*/pkgrel=1/" \
  -e "s/${old_deb}/${deb_sum}/" -e "s/${old_lic}/${lic_sum}/" "$here/PKGBUILD"
sed -i -e "s/\(pkgver = \).*/\1${ver}/" -e "s/\(pkgrel = \).*/\11/" \
  -e "s/${old//./\\.}/${ver}/g" \
  -e "s/${old_deb}/${deb_sum}/" -e "s/${old_lic}/${lic_sum}/" "$here/.SRCINFO"

echo "velkrys-bin ${old} -> ${ver}"
echo "  deb     ${deb_sum}"
echo "  LICENSE ${lic_sum}"
