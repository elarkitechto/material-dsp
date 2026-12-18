"""Assign one patch number per distinct packaged source tree."""
from datetime import date
from hashlib import sha256
from pathlib import Path
import re
import sys

root = Path(__file__).resolve().parent
manifest = root / "Cargo.toml"
lock = root / "Cargo.lock"
stamp = root / "release.txt"


def fingerprint():
    digest = sha256()
    files = [root / name for name in ("build.rs", "build-macos.sh", "build-windows.ps1",
                                      "Cargo.toml", "Cargo.lock", "LICENSE", "GPL-3.0.txt")]
    for folder in ("src", "native"):
        files.extend(p for p in (root / folder).rglob("*")
                     if p.is_file() and not p.name.startswith(".") and p.name != "Thumbs.db")
    for path in sorted(files, key=lambda p: p.relative_to(root).as_posix()):
        data = path.read_bytes()
        if path.suffix in {".rs", ".cpp", ".mm", ".h", ".txt", ".toml", ".lock", ".ps1", ".sh", ".svg"} or path.name == "LICENSE":
            data = data.replace(b"\r\n", b"\n")
        digest.update(path.relative_to(root).as_posix().encode() + b"\0" + sha256(data).digest())
    return digest.hexdigest()


def prepare(check):
    cargo = manifest.read_text("utf8")
    packages = lock.read_text("utf8")
    version = re.search(r'^version = "(\d+\.\d+\.\d+)"', cargo, re.M)[1]
    entry = f'name = "marfil-player"\nversion = "{version}"'
    if packages.count(entry) != 1:
        sys.exit("Marfil version mismatch in Cargo.lock")
    previous, day, digest = stamp.read_text("utf8").split()
    if previous != version:
        sys.exit("Cargo version differs from release.txt")
    if fingerprint() != digest:
        if check:
            sys.exit("Marfil sources changed. Run python version.py and commit the version files.")
        series, patch = version.rsplit(".", 1)
        next_version = f"{series}.{int(patch) + 1}"
        manifest.write_bytes(cargo.replace(f'version = "{version}"', f'version = "{next_version}"', 1).encode())
        lock.write_bytes(packages.replace(entry, entry.replace(version, next_version)).encode())
        version = next_version
        stamp.write_bytes(f"{version} {date.today()} {fingerprint()}\n".encode())
    print(version)


if __name__ == "__main__":
    prepare("--check" in sys.argv)
