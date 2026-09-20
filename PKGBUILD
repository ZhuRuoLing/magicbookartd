# Build from the repository root: makepkg -si
# Keep makepkg staging separate from the Rust source directory.
SRCDEST="${startdir}/.makepkg/sources"
BUILDDIR="${startdir}/.makepkg/build"
pkgname=magicbookartd
pkgver=0.1.0
pkgrel=1
pkgdesc='HONOR MagicBook Art touchpad slider daemon and NFC tools'
arch=('x86_64')
url='https://github.com/ZhuRuoLing/magicbookartd'
# No license has been declared by this project yet.
license=()
depends=('glibc' 'gcc-libs')
makedepends=('cargo')
optdepends=('systemd: run the touchpad slider daemon as a system service')
backup=('etc/magicbookartd.toml')
options=('!lto' '!debug')

# Explicit local source list. Captures are fixtures for protocol tests.
_files=(
  Cargo.toml Cargo.lock README.md
  src/main.rs src/daemon.rs src/config.rs src/capture.rs src/nfc.rs
  src/touchpad_device.rs src/touchpad_settings.rs
  src/touchpad_slider/mod.rs src/touchpad_slider/protocol.rs
  tests/cli.rs
  config/magicbookartd.toml systemd/magicbookartd.service
  captures/01-volume.md captures/02-brightness.md captures/03-upward.md
  captures/04-upward-retry.md captures/05-idle-smoke.md
)
# Working-tree build: prepare copies the explicitly listed local files.
source=()
sha256sums=()

prepare() {
  local file
  for file in "${_files[@]}"; do
    install -Dm644 "$startdir/$file" "$srcdir/$pkgname/$file"
  done
  cd "$srcdir/$pkgname"
  # Arch packages install executables in /usr/bin, not /usr/local/bin.
  sed -i 's|/usr/local/bin/magicbookartd|/usr/bin/magicbookartd|' systemd/magicbookartd.service
  cargo fetch --locked
}

build() {
  cd "$srcdir/$pkgname"
  export CARGO_TARGET_DIR="$srcdir/cargo-target"
  cargo build --frozen --release
}

check() {
  cd "$srcdir/$pkgname"
  export CARGO_TARGET_DIR="$srcdir/cargo-target"
  cargo test --frozen --release
}

package() {
  cd "$srcdir/$pkgname"
  install -Dm755 "$srcdir/cargo-target/release/magicbookartd" "$pkgdir/usr/bin/magicbookartd"
  install -Dm644 config/magicbookartd.toml "$pkgdir/etc/magicbookartd.toml"
  install -Dm644 systemd/magicbookartd.service "$pkgdir/usr/lib/systemd/system/magicbookartd.service"
  install -Dm644 README.md "$pkgdir/usr/share/doc/$pkgname/README.md"
}
