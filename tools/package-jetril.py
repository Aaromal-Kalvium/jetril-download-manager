"""Package a clean checkout after the locked x64 release build. Requires Python 3.11+ and NSIS 3."""
import argparse
import hashlib
import json
import mmap
import re
from pathlib import Path
import shutil
import subprocess
import zipfile

root = Path(__file__).resolve().parents[1]


def git(*args):
    return subprocess.check_output(["git", *args], cwd=root).decode().strip()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("exe", type=Path)
    parser.add_argument("destination", type=Path)
    parser.add_argument("--compiler", default="makensis.exe")
    args = parser.parse_args()
    if git("status", "--porcelain"):
        parser.error("Commit the source changes before packaging")
    version = (root / "tools/preview-version.txt").read_text().strip()
    if not version.isdecimal():
        parser.error("Invalid preview number")
    # Catch accidentally packaging a cached executable from another commit.
    # This checks build markers only. It does not authenticate the binary.
    with args.exe.open("rb") as stream, mmap.mmap(stream.fileno(), 0, access=mmap.ACCESS_READ) as image:
        if image.find(git("rev-parse", "--short", "HEAD").encode("ascii")) < 0:
            parser.error("Rebuild the desktop executable from the current commit")
        if image.find(f" Preview {version}\0".encode("utf-16-le")) < 0:
            parser.error("Windows product version is missing or does not match the preview")
    extension = "extension/jetril-grabber"
    manifest = json.loads((root / extension / "manifest.json").read_text(encoding="utf-8"))
    ext_version = manifest["version"]
    if not re.fullmatch(r"[0-9]+(?:[.][0-9]+){1,3}", ext_version):
        parser.error("Invalid extension version")
    out = args.destination.resolve()
    out.mkdir(parents=True, exist_ok=False)
    prefix = f"Jetril-Preview-{version}"
    app = out / "Jetril"
    (app / "data").mkdir(parents=True)
    shutil.copyfile(args.exe, app / "Jetril.exe")
    for name in ["LICENSE", "NOTICE.md", "ATTRIBUTION.md"]:
        shutil.copyfile(root / name, app / name)
    notices = [*root.glob("notices/*.txt"), *root.glob("crates/app/*-OFL.txt"),
               *root.glob("crates/app/assets/**/LICENSE"), root / "crates/geo/data/LICENSE-flag-icons",
               root / "crates/geo/data/SOURCE.txt", root / "DEPENDENCIES.tsv", root / "NOTICE-REVIEW.md"]
    with (app / "THIRD-PARTY.txt").open("w", encoding="utf-8") as stream:
        for path in sorted(notices):
            print(path.relative_to(root).as_posix(), path.read_text(encoding="utf-8-sig"),
                  sep="\n\n", end="\n\n", file=stream)
    (app / "START-HERE.txt").write_text(
        f"Jetril Download Manager | Preview {version} | Windows x64\nSource {git('rev-parse', 'HEAD')}\n\n"
        "Run Jetril.exe. Paste a direct link or one URL per line to review a batch.\n"
        "For portable use, extract the whole ZIP to a writable folder. Keep the data folder beside the EXE.\n"
        "Exit from the tray before replacing files. Back up the data folder before upgrades.\n"
        "The installed app uses a roaming profile. Uninstalling preserves downloads and profile data.\n"
        "Bonding requires compatible servers and can consume metered data. Check adapter settings first.\n"
        "This test release has no publicly trusted Windows signature. Verify hashes before use.\n"
        "https://github.com/Aaromal-Kalvium/jetril-download-manager/releases\n", encoding="utf-8")
    with zipfile.ZipFile(out / f"{prefix}-Windows-x64-Portable.zip", "x", zipfile.ZIP_DEFLATED) as archive:
        for path in sorted(app.iterdir()):
            archive.write(path, path.relative_to(out))
    # Only Setup registers a native host. Portable installs stay registry-free.
    shutil.copyfile(args.exe.with_name("jetril-bridge.exe"), app / "jetril-bridge.exe")
    shutil.copyfile(root / "tools/org.jetril.grabber.json", app / "org.jetril.grabber.json")
    subprocess.run([args.compiler, "/V2", f"/DPREVIEW={version}", f"/DOUTDIR={out}",
                    str(root / "tools/jetril-setup.nsi")], check=True)
    git("archive", "--format=zip", f"--prefix={prefix}/", f"--output={out / (prefix + '-Source.zip')}", "HEAD")
    extension_zip = out / f"Jetril-Link-Grabber-{ext_version}.zip"
    git("archive", "--format=zip", f"--output={extension_zip}", f"HEAD:{extension}")
    with zipfile.ZipFile(extension_zip) as package:
        if package.testzip() or json.loads(package.read("manifest.json")) != manifest:
            raise ValueError("Packaged extension does not match the checkout")
    with (out / "SHA256SUMS.txt").open("w", encoding="ascii", newline="\n") as checksums:
        for path in sorted(out.glob("Jetril-*")):
            with path.open("rb") as stream:
                print(hashlib.file_digest(stream, "sha256").hexdigest(), path.name, sep="  ", file=checksums)


if __name__ == "__main__":
    main()
