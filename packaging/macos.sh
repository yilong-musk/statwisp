#!/bin/bash
set -euo pipefail

cd "$(dirname "$0")/.."
version=$(cargo pkgid --locked -p statwisp)
version=${version##*#}
build=${version%%-*}
if [[ $version == *-* ]]; then
    case $version in
        *-alpha.*) stage_code=a ;;
        *-beta.*) stage_code=b ;;
        *-rc.*) stage_code="fc" ;;
        *) echo "Unsupported pre-release version: $version" >&2; exit 1 ;;
    esac
    sequence=${version##*.}
    if ! [[ $sequence =~ ^[1-9][0-9]{0,2}$ ]] || (( sequence > 255 )); then
        echo "Apple pre-release numbers must be between 1 and 255" >&2
        exit 1
    fi
    build="$build$stage_code$sequence"
fi
arch=$(uname -m)
output="$PWD/target/dist"
mkdir -p "$output"
stage=$(mktemp -d "$output/.statwisp.XXXXXXXX")
trap 'rm -rf "$stage"' EXIT

cargo build --release --locked --no-default-features --features cli --bin statwisp-cli --target-dir target
cli=target/release/statwisp-cli
lipo "$cli" -verify_arch "$arch"
mkdir "$stage/cli"
install -m755 "$cli" "$stage/cli/"
install -m644 LICENSE "$stage/cli/"
codesign --force --sign - "$stage/cli/statwisp-cli"
codesign --verify --strict "$stage/cli/statwisp-cli"
[[ $("$stage/cli/statwisp-cli" --version) == "StatWisp $version" ]]
tar -C "$stage/cli" -czf "$output/StatWisp-$version-cli-macos-$arch.tar.gz" statwisp-cli LICENSE

for edition in lite full; do
    if [[ $edition == full ]]; then
        cargo build --release --locked --manifest-path crates/statwisp-rune/Cargo.toml --target-dir target
        cargo build --release --locked --bin statwisp --features full --target-dir target
    else
        cargo build --release --locked --bin statwisp --target-dir target
    fi
    stage_dir="$stage/$edition"
    mkdir -p "$stage_dir"
    binary=target/release/statwisp
    lipo "$binary" -verify_arch "$arch"
    app="$stage_dir/image/StatWisp.app"
    contents="$app/Contents"
    resources="$contents/Resources"
    icons="$stage_dir/StatWisp.iconset"
    mkdir -p "$contents/MacOS" "$resources" "$icons"
    install -m 755 "$binary" "$contents/MacOS/StatWisp"
    install -m 644 LICENSE "$resources/LICENSE"

    sips -s format png packaging/statwisp.svg --out "$stage_dir/icon.png" >/dev/null
    for size in 16 32 128 256 512; do
        sips -Z "$size" "$stage_dir/icon.png" --out "$icons/icon_${size}x${size}.png" >/dev/null
        sips -Z "$((size * 2))" "$stage_dir/icon.png" --out "$icons/icon_${size}x${size}@2x.png" >/dev/null
    done
    iconutil -c icns "$icons" -o "$resources/StatWisp.icns"

    plist="$contents/Info.plist"
    plutil -create xml1 "$plist"
    plutil -insert CFBundleIdentifier -string com.github.yilong-musk.statwisp "$plist"
    plutil -insert CFBundleName -string StatWisp "$plist"
    plutil -insert CFBundleExecutable -string StatWisp "$plist"
    plutil -insert CFBundleIconFile -string StatWisp.icns "$plist"
    plutil -insert CFBundlePackageType -string APPL "$plist"
    plutil -insert CFBundleShortVersionString -string "${version%%-*}" "$plist"
    plutil -insert CFBundleVersion -string "$build" "$plist"
    plutil -insert LSApplicationCategoryType -string public.app-category.utilities "$plist"
    plutil -insert LSUIElement -bool true "$plist"
    plutil -insert NSHighResolutionCapable -bool true "$plist"
    plutil -lint "$plist"

    install -m755 "$stage/cli/statwisp-cli" "$contents/MacOS/"
    if [[ $edition == full ]]; then
        install -m755 target/release/statwisp-rune "$contents/MacOS/"
        install -m644 crates/statwisp-rune/RUNE-* "$resources/"
        codesign --force --sign - "$contents/MacOS/statwisp-rune"
    fi
    codesign --force --sign - "$app"
    codesign --verify --strict --verbose "$app"
    "$contents/MacOS/StatWisp" --help
    ln -s /Applications "$stage_dir/image/Applications"
    dmg="StatWisp-$version-$edition-macos-$arch.dmg"
    hdiutil create -quiet -volname StatWisp -srcfolder "$stage_dir/image" -format UDZO "$stage_dir/$dmg"
    hdiutil verify -quiet "$stage_dir/$dmg"
    (
        mount="$stage_dir/mounted"
        mkdir "$mount"
        hdiutil attach -quiet -readonly -nobrowse -mountpoint "$mount" "$stage_dir/$dmg"
        trap 'hdiutil detach -quiet "$mount"' EXIT
        codesign --verify --strict "$mount/StatWisp.app"
        binary="$mount/StatWisp.app/Contents/MacOS/StatWisp"
        [[ $("$binary" --edition) == "$edition" ]]
        [[ $("$mount/StatWisp.app/Contents/MacOS/statwisp-cli" --version) == "StatWisp $version" ]]
        if [[ $edition == full ]]; then
            codesign --verify --strict "$mount/StatWisp.app/Contents/MacOS/statwisp-rune"
        else
            [[ ! -e "$mount/StatWisp.app/Contents/MacOS/statwisp-rune" ]]
        fi
        [[ $("$binary" --version) == "StatWisp $version" ]]
    )

    mkdir -p "$output/$edition"
    if [[ -e "$output/$edition/StatWisp.app" ]]; then
        mv "$output/$edition/StatWisp.app" "$stage_dir/previous.app"
    fi
    mv "$app" "$output/$edition/"
    mv "$stage_dir/$dmg" "$output/"
    (cd "$output" && shasum -a 256 "$dmg" | tee "$dmg.sha256")
done
