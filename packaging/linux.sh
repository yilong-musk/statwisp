#!/bin/bash
set -euo pipefail

cd "$(dirname "$0")/.."
version=$(./packaging/release.sh version)
[[ $(dpkg --print-architecture) == amd64 ]]
output="$PWD/target/dist"
mkdir -p "$output"
stage=$(mktemp -d "$output/.statwisp.XXXXXXXX")
trap 'rm -rf "$stage"' EXIT
mkdir "$stage/debian" "$stage/portable"
touch "$stage/debian/control"
cargo build --locked --release --no-default-features --features cli --bin statwisp-cli --target-dir target

for edition in cli lite full; do
    name="StatWisp-$version-$edition-linux-x86_64"
    root="$stage/$name"
    bin="$root/usr/bin"
    install -Dm755 target/release/statwisp-cli "$bin/statwisp-cli"
    package=statwisp-cli
    description="Command-line system monitor and configuration tool"
    extra="Conflicts: statwisp"
    if [[ $edition != cli ]]; then
        package=statwisp
        description="StatWisp $edition desktop monitor with overlay and tray controls"
        extra=$'Conflicts: statwisp-cli\nRecommends: packagekit'
        if [[ $edition == full ]]; then
            cargo build --locked --release --manifest-path crates/statwisp-rune/Cargo.toml --target-dir target
            install -m755 target/release/statwisp-rune "$bin/"
            cargo build --locked --release --features full --bin statwisp --target-dir target
        else
            cargo build --locked --release --bin statwisp --target-dir target
        fi
        install -m755 target/release/statwisp "$bin/"
        install -Dm644 packaging/statwisp.desktop "$root/usr/share/applications/statwisp.desktop"
        install -Dm644 packaging/statwisp.svg "$root/usr/share/icons/hicolor/scalable/apps/statwisp.svg"
        desktop-file-validate "$root/usr/share/applications/statwisp.desktop"
    fi
    strip --strip-unneeded "$bin"/*
    doc="$root/usr/share/doc/$package"
    install -Dm644 LICENSE "$doc/copyright"
    printf '\nSinge (singe-core, singe-loader, singe-nvml, singe-nvml-sys)\nCopyright 2026 Tin Rabzelj\n' >> "$doc/copyright"
    cat /usr/share/common-licenses/Apache-2.0 >> "$doc/copyright"
    if [[ $edition == full ]]; then
        install -m644 crates/statwisp-rune/RUNE-* "$doc/"
    fi
    tar -C "$stage" -czf "$stage/$name.tar.gz" "$name"
    tar -C "$stage/portable" -xzf "$stage/$name.tar.gz"
    portable="$stage/portable/$name/usr/bin"
    [[ $("$portable/statwisp-cli" --version) == "StatWisp $version" ]]
    if [[ $edition != cli ]]; then
        [[ $("$portable/statwisp" --version) == "StatWisp $version" ]]
        [[ $("$portable/statwisp" --edition) == "$edition" ]]
    fi

    mkdir "$root/DEBIAN"
    deps=$(cd "$stage" && dpkg-shlibdeps -O "$bin"/*)
    [[ $deps == shlibs:Depends=* ]]
    deps=${deps#shlibs:Depends=}
    if [[ $edition != cli ]]; then
        deps+=", curl, libwayland-client0, libxkbcommon0, libxkbcommon-x11-0, libx11-6, libx11-xcb1, libxcursor1, libxi6, libxrandr2, libxcb1"
    fi
    if [[ $edition == full ]]; then
        deps+=", libvulkan1"
    fi
    cat > "$root/DEBIAN/control" <<CONTROL
Package: $package
Version: ${version/-/\~}
Architecture: amd64
Maintainer: StatWisp maintainers <32200313+yilong-musk@users.noreply.github.com>
Section: utils
Priority: optional
Depends: $deps
$extra
Homepage: https://github.com/yilong-musk/statwisp
Description: $description
CONTROL
    dpkg-deb --root-owner-group --build "$root" "$stage/$name.deb"
    dpkg-deb --info "$stage/$name.deb"
    dpkg-deb --extract "$stage/$name.deb" "$stage/installed-$edition"
    diff -r "$portable" "$stage/installed-$edition/usr/bin"
    mv "$stage/$name.tar.gz" "$stage/$name.deb" "$output/"
done
