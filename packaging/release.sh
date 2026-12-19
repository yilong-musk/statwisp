#!/bin/bash
set -euo pipefail
shopt -s dotglob nullglob
cd "$(dirname "$0")/.."

fail() {
    echo "$1" >&2
    exit 1
}

signing_key=${STATWISP_UPDATE_PRIVATE_KEY:-}
unset STATWISP_UPDATE_PRIVATE_KEY
version=$(cargo pkgid --locked -p statwisp)
version=${version##*#}
number='(0|[1-9][0-9]*)'
pattern="^$number\.$number\.$number(-(alpha|beta|rc)\.$number)?$"
[[ $version =~ $pattern ]] || fail "Unsupported release version: $version"
if [[ $version == *-* ]]; then
    sequence=${version##*.}
    [[ $sequence =~ ^[1-9][0-9]{0,2}$ && $sequence -le 255 ]] ||
        fail "Apple pre-release numbers must be between 1 and 255"
fi

tag="v$version"
prefix="StatWisp-$version"
linux=()
macos=("$prefix-cli-macos-arm64.tar.gz")
windows=("$prefix-cli-windows-x86_64.zip")
for edition in cli lite full; do
    linux+=("$prefix-$edition-linux-x86_64.deb" "$prefix-$edition-linux-x86_64.tar.gz")
    if [[ $edition != cli ]]; then
        macos+=("$prefix-$edition-macos-arm64.dmg")
        windows+=("$prefix-$edition-windows-x86_64-setup.exe" "$prefix-$edition-windows-x86_64.zip")
    fi
done
packages=("${linux[@]}" "${macos[@]}" "${windows[@]}")

check_files() {
    local directory=$1 name
    shift
    local files=("$directory"/*)
    (( ${#files[@]} == $# )) || fail "Unexpected file count in $directory"
    for name in "$@"; do
        [[ -f "$directory/$name" && -s "$directory/$name" && ! -L "$directory/$name" ]] ||
            fail "Missing or invalid file: $directory/$name"
    done
}

manifest() {
    local file size digest separator=""
    printf '{"version":"%s","packages":[' "$version"
    for file in "${packages[@]}"; do
        size=$(wc -c < "$file")
        size=$((size))
        (( size > 0 && size <= 134217728 )) || fail "Unsupported update size for $file"
        digest=$(sha256sum "$file")
        printf '%s{"file":"%s","size":%s,"sha256":"%s"}' "$separator" "$file" "$size" "${digest%% *}"
        separator=,
    done
    printf ']}\n'
}

verify_signature() {
    [[ ${STATWISP_UPDATE_PUBLIC_KEY:-} =~ ^[a-f0-9]{64}$ ]] || fail "Missing or invalid update public key"
    local public
    public=$(mktemp)
    printf '302a300506032b6570032100%s' "$STATWISP_UPDATE_PUBLIC_KEY" | xxd -r -p > "$public"
    openssl pkeyutl -verify -pubin -inkey "$public" -keyform DER -rawin -in update.json -sigfile update.json.sig
    rm -f "$public"
}

sign() {
    [[ -n $signing_key ]] || fail "Missing Ed25519 signing key"
    check_files dist "${packages[@]}" SHA256SUMS update.json
    cd dist
    manifest | cmp - update.json || fail "Update manifest does not match packages"
    openssl pkeyutl -sign -rawin -inkey <(printf '%s\n' "$signing_key") -in update.json -out update.json.sig
    verify_signature
}

assemble() {
    check_files incoming/package-linux "${linux[@]}"
    check_files incoming/package-macos "${macos[@]}"
    check_files incoming/package-windows "${windows[@]}"
    mkdir dist
    cp incoming/package-{linux,macos,windows}/* dist/
    (cd dist && sha256sum "${packages[@]}" > SHA256SUMS && manifest > update.json)
}

api() {
    gh api "repos/$GITHUB_REPOSITORY/$1" "${@:2}"
}

check_target() {
    local run
    [[ $GITHUB_REF == refs/heads/main ]] || fail "Select main to create a draft"
    api branches/main | jq -e --arg sha "$GITHUB_SHA" '.commit.sha == $sha' >/dev/null ||
        fail "Cannot confirm main is still at $GITHUB_SHA"
    run=$(api "actions/workflows/ci.yml/runs?branch=main&event=push&head_sha=$GITHUB_SHA" |
        jq -er '.workflow_runs[0] | select(.conclusion == "success") | .id') ||
        fail "No successful push CI for $GITHUB_SHA"
    api "actions/runs/$run/jobs" | jq -e '
        [.jobs[] | select(.conclusion == "success") | .name] as $passed |
        ["check (ubuntu-24.04)", "check (macos-latest)", "check (windows-latest)"] - $passed == []
    ' >/dev/null || fail "Missing successful CI jobs for $GITHUB_SHA"
    api 'tags?per_page=100' --paginate | jq -se --arg tag "$tag" 'all(.[][]; .name != $tag)' >/dev/null ||
        fail "Cannot confirm tag availability: $tag"
    api 'releases?per_page=100' --paginate | jq -se --arg tag "$tag" 'all(.[][]; .tag_name != $tag)' >/dev/null ||
        fail "Cannot confirm release availability: $tag"
}

draft() {
    local id url expected prerelease=false
    local files=("${packages[@]}" SHA256SUMS update.json update.json.sig)
    local flags=(--draft --target "$GITHUB_SHA" --title "StatWisp $version" --generate-notes)
    check_files dist "${files[@]}"
    cd dist
    sha256sum "${packages[@]}" | cmp - SHA256SUMS || fail "Package checksums do not match"
    manifest | cmp - update.json || fail "Update manifest does not match packages"
    verify_signature
    expected=$(sha256sum "${files[@]}" | jq -Rn '
        [inputs | split("  ") | {name: .[1], digest: ("sha256:" + .[0])}]')
    check_target
    if [[ $version == *-* ]]; then
        prerelease=true
        flags+=(--prerelease --latest=false)
    fi
    gh release create "$tag" "${flags[@]}" --notes-file - "${files[@]}" <<NOTES
Built from $GITHUB_SHA. Verify downloads with SHA256SUMS and GitHub artifact attestations.

Choose CLI for terminal monitoring and configuration, Lite for desktop widgets or Full for the Rune window.
Lite and Full both include the CLI. Choose an edition manually when upgrading from a release without edition names.

Windows x64 ships unsigned ZIPs and per-user installers for Lite and Full.
Linux x86-64 ships Ubuntu 24.04 DEBs and tar.gz archives with system library dependencies.
Apple silicon ships a CLI tar.gz and ad hoc signed DMGs without Developer ID or notarization.
NOTES
    id=$(api 'releases?per_page=100' --paginate | jq -ser --arg tag "$tag" '
        [.[][] | select(.tag_name == $tag)] | select(length == 1) | .[0].id') ||
        fail "Cannot identify draft for $tag"
    url=$(api "releases/$id" | jq -er --arg sha "$GITHUB_SHA" --argjson prerelease "$prerelease" \
        --argjson expected "$expected" '
        select(.draft and .target_commitish == $sha and .prerelease == $prerelease) |
        select((.assets | map({name, digest}) | sort_by(.name)) == ($expected | sort_by(.name))) |
        .html_url') || fail "Draft metadata or uploaded checksums differ. Do not publish $tag"
    echo "[Review the verified $tag draft]($url)" >> "$GITHUB_STEP_SUMMARY"
}

case ${1:-} in
    version) echo "$version" ;;
    preflight) check_target ;;
    assemble) assemble ;;
    sign) sign ;;
    draft) draft ;;
    *) fail "Usage: $0 {version|preflight|assemble|sign|draft}" ;;
esac
