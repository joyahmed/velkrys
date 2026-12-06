# velkrys-bin (Arch Linux, AUR)

Arch package for Velkrys. It repackages the official `.deb` from the GitHub release, so the
binary is the same one the `.deb` installs. Libraries (WebKitGTK 4.1, GTK 3) come from Arch, not
from a bundle, which is why it works where the AppImage does not.

## Install from this folder (before or without the AUR)

```sh
git clone https://github.com/joyahmed/velkrys.git
cd velkrys/packaging/aur/velkrys-bin
makepkg -si
```

Once it is on the AUR: `yay -S velkrys-bin` (or `paru -S velkrys-bin`).

## New release

```sh
bash packaging/aur/velkrys-bin/bump.sh 0.1.5   # pkgver, pkgrel=1, both sha256 sums
```

`bump.sh` reads the `.deb` sum from the release's `SHA256SUMS`. On Arch, check before pushing:

```sh
makepkg --printsrcinfo > .SRCINFO && makepkg -si && namcap PKGBUILD *.pkg.tar.zst
```

## Publish to the AUR (maintainer, once)

1. Make an account at https://aur.archlinux.org/register and add an SSH public key under
   My Account.
2. `git clone ssh://aur@aur.archlinux.org/velkrys-bin.git` (an empty repo the first time).
3. Copy `PKGBUILD` and `.SRCINFO` into it (only those two), then
   `git add PKGBUILD .SRCINFO && git commit -m "velkrys-bin 0.1.4-1" && git push`.

Each later release: `bump.sh`, regenerate `.SRCINFO`, copy both files, commit, push.
