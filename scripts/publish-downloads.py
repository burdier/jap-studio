"""Mirror verified stable release assets without rolling another platform back."""
import json
import os
from pathlib import Path
import re
import subprocess

TYPES = {
    "jap-studio-x86_64.flatpak": "application/vnd.flatpak",
    "JapStudio-Linux-x86_64.tar.xz": "application/x-xz",
    "JapStudio-Windows-x64.zip": "application/zip",
    "JapStudio-macOS-AppleSilicon.zip": "application/zip",
}


def stable(tag):
    if re.fullmatch(r"v(?:0|[1-9]\d*)\.(?:0|[1-9]\d*)\.(?:0|[1-9]\d*)", tag):
        return tuple(map(int, tag[1:].split(".")))


def newest(releases):
    versions = {}
    for release in releases:
        version = stable(release["tag_name"])
        if version is None or release["draft"] or release["prerelease"]:
            continue
        for asset in release["assets"]:
            name = asset["name"]
            if name in TYPES and asset["state"] == "uploaded" and asset["size"] > 0:
                versions[name] = max(versions.get(name, ()), version)
    return versions


def publish(tag, folder, releases, put):
    version = stable(tag)
    if version is None:
        return
    latest = newest(releases)
    packages = [name for name in TYPES if (folder / name).is_file()]
    if not packages or any(name not in latest for name in packages):
        raise ValueError("Missing stable packages in the GitHub release feed")
    for name in packages:
        archive = name.replace("jap-studio-x86", f"jap-studio-{tag[1:]}-x86")
        put(f"{tag}/{archive}", folder / name, TYPES[name])
    for name in packages:
        if latest[name] == version:
            put(f"latest/{name}", folder / name, TYPES[name])


def upload(key, path, mime):
    subprocess.run([
        "npx", "--yes", "wrangler@4", "r2", "object", "put",
        f"{os.environ['R2_BUCKET']}/{key}", "--file", str(path),
        "--content-type", mime, "--remote",
    ], check=True)


if __name__ == "__main__":
    pages = json.loads(subprocess.check_output([
        "gh", "api", "--paginate", "--slurp",
        f"repos/{os.environ['GITHUB_REPOSITORY']}/releases?per_page=100",
    ]))
    publish(os.environ["TAG_NAME"], Path("release-assets"),
            [release for page in pages for release in page], upload)
