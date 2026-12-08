pkgbase=magicbookartd-git
pkgname=('magicbookartd-git' 'magicbookartd-dkms-git')
_pkgname=magicbookartd
pkgver=r6.g086c36f
pkgrel=1
pkgdesc='HONOR MagicBook Art touchpad slider daemon and NFC tools'
arch=('x86_64')
url='https://github.com/ZhuRuoLing/magicbookartd'
# No license has been declared by this project yet.
license=()
makedepends=('cargo' 'git' 'gettext' 'make')
options=('!lto' '!debug')
source=("$_pkgname::git+$url.git#branch=main")
sha256sums=('SKIP')

if [[ -f "$startdir/src/main.rs" ]]; then
  if [[ $SRCDEST == "$startdir" ]]; then
    SRCDEST="$startdir/.makepkg/sources"
    mkdir -p "$SRCDEST"
  fi
  [[ $BUILDDIR != "$startdir" ]] || BUILDDIR="$startdir/.makepkg/build"
fi

pkgver() {
  cd "$srcdir/$_pkgname"
  local revision_count commit
  revision_count=$(git rev-list --count HEAD)
  commit=$(git rev-parse --short=7 HEAD)
  printf 'r%s.g%s\n' "$revision_count" "$commit"
}

prepare() {
  cd "$srcdir/$_pkgname"
  # Arch packages install executables in /usr/bin, not /usr/local/bin.
  sed -i 's|/usr/local/bin/magicbookartd|/usr/bin/magicbookartd|' systemd/magicbookartd.service
  cargo fetch --locked
}

build() {
  cd "$srcdir/$_pkgname"
  export CARGO_TARGET_DIR="$srcdir/cargo-target"
  cargo build --frozen --release
  make -C po
}

check() {
  cd "$srcdir/$_pkgname"
  export CARGO_TARGET_DIR="$srcdir/cargo-target"
  cargo test --frozen --release
}

package_magicbookartd-git() {
  depends=('glibc' 'gcc-libs')
  optdepends=('systemd: run the daemon as a system service'
              'libnotify: display camera notifications in the desktop session'
              'magicbookartd-dkms: optional MagicBook Art kernel drivers')
  provides=("$_pkgname")
  conflicts=("$_pkgname")
  backup=('etc/magicbookartd.toml')

  cd "$srcdir/$_pkgname"
  install -Dm755 "$srcdir/cargo-target/release/magicbookartd" "$pkgdir/usr/bin/magicbookartd"
  install -Dm644 config/magicbookartd.toml "$pkgdir/etc/magicbookartd.toml"
  install -Dm644 systemd/magicbookartd.service "$pkgdir/usr/lib/systemd/system/magicbookartd.service"
  install -Dm644 systemd/magicbookartd-camera-notify.desktop "$pkgdir/etc/xdg/autostart/magicbookartd-camera-notify.desktop"
  make -C po install PREFIX=/usr DESTDIR="$pkgdir"
  install -Dm644 README.md "$pkgdir/usr/share/doc/$_pkgname/README.md"
}

package_magicbookartd-dkms-git() {
  pkgdesc='HONOR MagicBook Art kernel drivers (DKMS)'
  depends=('dkms' 'pahole')
  optdepends=('linux-headers: build the module for the stock Arch kernel'
              'upower: expose the keyboard backlight to desktop environments')
  provides=('magicbookartd-dkms')
  conflicts=('magicbookartd-dkms')

  cd "$srcdir/$_pkgname/dkms"
  local dest="$pkgdir/usr/src/$_pkgname-$pkgver"
  install -Dm644 -t "$dest" Makefile honor_kbd_backlight.c honor_boot_logo.c magicbookartd_boot_logo.h
  sed "s/@PKGVER@/$pkgver/g" dkms.conf.in > "$dest/dkms.conf"
}
