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

cargo build --release --locked --bin statwisp --target-dir target
binary=target/release/statwisp
lipo "$binary" -verify_arch "$arch"
app="$stage/image/StatWisp.app"
contents="$app/Contents"
resources="$contents/Resources"
icons="$stage/StatWisp.iconset"
mkdir -p "$contents/MacOS" "$resources" "$icons"
install -m 755 "$binary" "$contents/MacOS/StatWisp"
install -m 644 LICENSE "$resources/LICENSE"

sips -s format png packaging/statwisp.svg --out "$stage/icon.png" >/dev/null
for size in 16 32 128 256 512; do
    sips -Z "$size" "$stage/icon.png" --out "$icons/icon_${size}x${size}.png" >/dev/null
    sips -Z "$((size * 2))" "$stage/icon.png" --out "$icons/icon_${size}x${size}@2x.png" >/dev/null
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

codesign --force --sign - "$app"
codesign --verify --strict --verbose "$app"
"$contents/MacOS/StatWisp" --help
ln -s /Applications "$stage/image/Applications"
dmg="StatWisp-$version-macos-$arch.dmg"
hdiutil create -quiet -volname StatWisp -srcfolder "$stage/image" -format UDZO "$stage/$dmg"
hdiutil verify -quiet "$stage/$dmg"
(
    mount="$stage/mounted"
    mkdir "$mount"
    hdiutil attach -quiet -readonly -nobrowse -mountpoint "$mount" "$stage/$dmg"
    trap 'hdiutil detach -quiet "$mount"' EXIT
    codesign --verify --strict "$mount/StatWisp.app"
    binary="$mount/StatWisp.app/Contents/MacOS/StatWisp"
    "$binary" --help
    [[ $("$binary" --version) == "StatWisp $version" ]]
)

if [[ -e "$output/StatWisp.app" ]]; then
    mv "$output/StatWisp.app" "$stage/previous.app"
fi
mv "$app" "$output/"
mv "$stage/$dmg" "$output/"
cd "$output"
shasum -a 256 "$dmg" | tee "$dmg.sha256"
