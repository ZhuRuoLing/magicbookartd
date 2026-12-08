pkgname=magicbookartd-git
_pkgname=magicbookartd
pkgver=r4.g0233ff0
pkgrel=1
pkgdesc='HONOR MagicBook Art touchpad slider daemon and NFC tools'
arch=('x86_64')
url='https://github.com/ZhuRuoLing/magicbookartd'
# No license has been declared by this project yet.
license=()
depends=('glibc' 'gcc-libs')
makedepends=('cargo' 'git' 'gettext')
optdepends=('systemd: run the daemon as a system service'
            'libnotify: display camera notifications in the desktop session')
provides=("$_pkgname")
conflicts=("$_pkgname")
backup=('etc/magicbookartd.toml')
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

package() {
  cd "$srcdir/$_pkgname"
  install -Dm755 "$srcdir/cargo-target/release/magicbookartd" "$pkgdir/usr/bin/magicbookartd"
  install -Dm644 config/magicbookartd.toml "$pkgdir/etc/magicbookartd.toml"
  install -Dm644 systemd/magicbookartd.service "$pkgdir/usr/lib/systemd/system/magicbookartd.service"
  install -Dm644 systemd/magicbookartd-camera-notify.desktop "$pkgdir/etc/xdg/autostart/magicbookartd-camera-notify.desktop"
  make -C po install PREFIX=/usr DESTDIR="$pkgdir"
  install -Dm644 README.md "$pkgdir/usr/share/doc/$_pkgname/README.md"
}
