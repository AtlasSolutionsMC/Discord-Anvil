"""Package the locked Windows release without copying the working tree."""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import zipfile

ROOT = Path(__file__).resolve().parents[1]
TARGET = "x86_64-pc-windows-gnu"


def cargo(*args):
    return subprocess.check_output(
        ["cargo", f"+stable-{TARGET}", *args, "--locked"], cwd=ROOT, text=True, encoding="utf-8"
    )


def notices(packages):
    tree = cargo("tree", "--target", TARGET, "--edges", "normal", "--prefix", "none")
    used = {tuple(line.split()[:2]) for line in tree.splitlines()}
    lines = ["Third-party components", "", "Discord and its marks belong to Discord Inc.",
             "The Discord glyph on client cards is from Simple Icons.", ""]
    texts = {}
    for package in packages:
        name, version = package["name"], package["version"]
        if name == "anvil" or (name, "v" + version) not in used:
            continue
        label = f"{name} {version}"
        lines.extend([f"{label}  |  {package['license']}",
                      f"https://crates.io/crates/{name}/{version}", ""])
        folder = Path(package["manifest_path"]).parent
        files = [f for f in folder.iterdir() if f.is_file() and
                 f.name.lower().startswith(("licens", "licenc", "copying", "notice"))]
        if name == "epaint_default_fonts":
            files.extend((folder / "fonts").glob("*.txt"))
        for file in sorted(files):
            text = file.read_text(encoding="utf-8-sig").strip()
            texts.setdefault(text, []).append(label + " / " + file.name)

    lines.extend(["License texts and notices supplied by dependencies", ""])
    for text, labels in texts.items():
        lines.extend(["-" * 72, *labels, "", text, ""])
    return "\n".join(lines).encode("utf-8")


def main():
    data = json.loads(cargo("metadata", "--format-version", "1", "--filter-platform", TARGET))
    version = next(p["version"] for p in data["packages"] if p["id"] == data["resolve"]["root"])
    exe = Path(data["target_directory"]) / TARGET / "release" / "anvil.exe"
    if subprocess.check_output([exe, "--version"], text=True).strip() != f"anvil {version}":
        raise SystemExit("Build the current release before packaging.")
    binary = exe.read_bytes()
    guide = (ROOT / "docs/QUICKSTART.txt").read_bytes()
    if version.encode() not in guide:
        raise SystemExit("Update the quick start for this version.")
    for path in (ROOT, Path(os.environ["USERPROFILE"])):
        if str(path).lower().encode() in binary.lower():
            raise SystemExit("The executable contains a local build path. Check path remapping.")
    out = ROOT / "dist"
    out.mkdir(exist_ok=True)
    archive = out / f"Anvil-{version}-windows-x64.zip"
    files = {"anvil.exe": binary, "QUICKSTART.txt": guide,
             "THIRD-PARTY-NOTICES.txt": notices(data["packages"])}
    with zipfile.ZipFile(archive, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as bundle:
        for name, content in files.items():
            bundle.writestr(name, content)
    sums = f"{hashlib.sha256(archive.read_bytes()).hexdigest()}  {archive.name}\n"
    sums += f"{hashlib.sha256(binary).hexdigest()}  anvil.exe\n"
    (out / "SHA256SUMS.txt").write_text(sums, encoding="ascii")
    print(sums)


if __name__ == "__main__":
    main()
