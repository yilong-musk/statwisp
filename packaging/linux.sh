#!/bin/bash
set -euo pipefail

cd "$(dirname "$0")/.."
version=$(cargo pkgid --locked -p statwisp)
version=${version##*#}
[[ $(dpkg --print-architecture) == amd64 ]]
output="$PWD/target/dist"
mkdir -p "$output"
stage=$(mktemp -d "$output/.statwisp.XXXXXXXX")
trap 'rm -rf "$stage"' EXIT
cargo build --locked --release --bin statwisp --target-dir target

name="StatWisp-$version-linux-x86_64"
root="$stage/$name"
install -Dm755 target/release/statwisp "$root/usr/bin/statwisp"
strip --strip-unneeded "$root/usr/bin/statwisp"
install -Dm644 LICENSE "$root/usr/share/doc/statwisp/copyright"
printf '\nSinge (singe-core, singe-loader, singe-nvml, singe-nvml-sys)\nCopyright 2026 Tin Rabzelj\n' >> "$root/usr/share/doc/statwisp/copyright"
cat /usr/share/common-licenses/Apache-2.0 >> "$root/usr/share/doc/statwisp/copyright"
install -Dm644 packaging/statwisp.desktop "$root/usr/share/applications/statwisp.desktop"
install -Dm644 packaging/statwisp.svg "$root/usr/share/icons/hicolor/scalable/apps/statwisp.svg"
desktop-file-validate "$root/usr/share/applications/statwisp.desktop"
tar -C "$stage" -czf "$stage/$name.tar.gz" "$name"
mkdir "$stage/portable"
tar -C "$stage/portable" -xzf "$stage/$name.tar.gz"
portable="$stage/portable/$name/usr/bin/statwisp"
"$portable" --help
[[ $("$portable" --version) == "StatWisp $version" ]]

mkdir "$root/DEBIAN" "$stage/debian"
touch "$stage/debian/control"
deps=$(cd "$stage" && dpkg-shlibdeps -O "$root/usr/bin/statwisp")
[[ $deps == shlibs:Depends=* ]]
cat > "$root/DEBIAN/control" <<CONTROL
Package: statwisp
Version: ${version/-/\~}
Architecture: amd64
Maintainer: StatWisp maintainers <32200313+yilong-musk@users.noreply.github.com>
Section: utils
Priority: optional
Depends: curl, ${deps#shlibs:Depends=}, libwayland-client0, libxkbcommon0, libxkbcommon-x11-0, libx11-6, libx11-xcb1, libxcursor1, libxi6, libxrandr2, libxcb1
Recommends: packagekit
Homepage: https://github.com/yilong-musk/statwisp
Description: Desktop system monitor with a floating overlay and tray controls
CONTROL
dpkg-deb --root-owner-group --build "$root" "$stage/$name.deb"
dpkg-deb --info "$stage/$name.deb"
dpkg-deb --extract "$stage/$name.deb" "$stage/installed"
cmp "$portable" "$stage/installed/usr/bin/statwisp"
mv "$stage/$name.tar.gz" "$stage/$name.deb" "$output/"
