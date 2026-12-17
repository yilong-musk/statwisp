"""Assemble native packages and prepare an unpublished GitHub release."""

import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tomllib


def require(condition, message):
    if not condition:
        raise SystemExit(message)


def version():
    manifest = tomllib.loads(Path("Cargo.toml").read_text())
    value = manifest["workspace"]["package"]["version"]
    number = r"(?:0|[1-9][0-9]*)"
    pattern = rf"{number}\.{number}\.{number}(?:-(?:alpha|beta|rc)\.{number})?"
    require(re.fullmatch(pattern, value), f"Unsupported release version: {value}")
    if "-" in value:
        require(1 <= int(value.rsplit(".", 1)[1]) <= 255, "Apple pre-release numbers must be between 1 and 255")
    return value


def assets(value):
    prefix = f"StatWisp-{value}"
    return {
        "linux": {f"{prefix}-linux-x86_64.deb", f"{prefix}-linux-x86_64.tar.gz"},
        "macos": {f"{prefix}-macos-arm64.dmg"},
        "windows": {f"{prefix}-windows-x86_64-setup.exe", f"{prefix}-windows-x86_64.zip"},
    }


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def assemble(value):
    output = Path("dist")
    output.mkdir()
    for platform, names in assets(value).items():
        folder = Path("incoming") / f"package-{platform}"
        require({file.name for file in folder.iterdir()} == names, f"Unexpected {platform} package set")
        for name in names:
            source = folder / name
            require(source.is_file() and source.stat().st_size > 0, f"Invalid package: {name}")
            shutil.copyfile(source, output / name)
    lines = [f"{digest(file)}  {file.name}\n" for file in sorted(output.iterdir())]
    (output / "SHA256SUMS").write_text("".join(lines))


def api(path, query=None):
    args = ["gh", "api", f"repos/{os.environ['GITHUB_REPOSITORY']}/{path}"]
    if query:
        args.extend(["--paginate", "--jq", query])
    result = subprocess.check_output(args, text=True)
    return result.splitlines() if query else json.loads(result)


def check_target(tag):
    sha = os.environ["GITHUB_SHA"]
    require(os.environ["GITHUB_REF"] == "refs/heads/main", "Select main to create a draft")
    require(api("branches/main")["commit"]["sha"] == sha, "main moved; start a new run")
    runs = api(f"actions/workflows/ci.yml/runs?branch=main&event=push&head_sha={sha}")
    latest = next(iter(runs["workflow_runs"]), None)
    require(latest and latest["conclusion"] == "success", f"No successful push CI for {sha}")
    jobs = api(f"actions/runs/{latest['id']}/jobs")["jobs"]
    passed = {job["name"] for job in jobs if job["conclusion"] == "success"}
    required = {"check (ubuntu-24.04)", "check (macos-latest)", "check (windows-latest)"}
    require(required <= passed, f"Missing successful CI jobs: {required - passed}")
    require(tag not in api("tags?per_page=100", ".[].name"), f"Tag already exists: {tag}")
    require(tag not in api("releases?per_page=100", ".[].tag_name"), f"Release already exists: {tag}")


def draft(value):
    tag = f"v{value}"
    expected = set().union(*assets(value).values()) | {"SHA256SUMS"}
    files = sorted(Path("dist").iterdir())
    require({file.name for file in files} == expected, "Unexpected release files")
    subprocess.run(["sha256sum", "--check", "--strict", "SHA256SUMS"], cwd="dist", check=True)
    check_target(tag)
    sha = os.environ["GITHUB_SHA"]
    notes = (
        f"Built from {sha}. Verify downloads with SHA256SUMS and GitHub artifact attestations.\n\n"
        "Windows x64: per-user installer or portable ZIP, unsigned.\n"
        "Linux x86-64: Ubuntu 24.04 DEB or tar.gz with system libraries.\n"
        "Apple silicon: ad hoc signed DMG, without Developer ID or notarization."
    )
    args = ["gh", "release", "create", tag, "--draft", "--target", sha,
            "--title", f"StatWisp {value}", "--generate-notes", "--notes", notes]
    if "-" in value:
        args.extend(["--prerelease", "--latest=false"])
    subprocess.run([*args, *files], check=True)
    releases = api("releases?per_page=100", f'.[] | select(.tag_name == "{tag}") | .id')
    require(len(releases) == 1, f"Cannot identify draft for {tag}")
    release = api(f"releases/{releases[0]}")
    require(release["draft"] and release["target_commitish"] == sha, "Unexpected release target")
    require(release["prerelease"] == ("-" in value), "Unexpected pre-release flag")
    uploaded = {item["name"]: item["digest"] for item in release["assets"]}
    require(uploaded == {file.name: f"sha256:{digest(file)}" for file in files},
            "Uploaded assets do not match local files; do not publish this draft")
    with open(os.environ["GITHUB_STEP_SUMMARY"], "a") as summary:
        print(f"[Review the verified {tag} draft]({release['html_url']})", file=summary)


if __name__ == "__main__":
    action = sys.argv[1]
    value = version()
    if action == "version":
        print(value)
    elif action == "preflight":
        check_target(f"v{value}")
    elif action == "assemble":
        assemble(value)
    elif action == "draft":
        draft(value)
    else:
        raise SystemExit(f"Unknown action: {action}")
