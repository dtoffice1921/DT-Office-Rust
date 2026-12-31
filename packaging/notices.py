"""Collect redistributed notices for the host-target desktop dependency tree."""
from pathlib import Path
from subprocess import check_output
import json
import sys

target = next(s.split(": ")[1] for s in check_output(
    ["rustc", "-vV"], text=True).splitlines() if s.startswith("host:"))
cargo = ["--locked", "--offline", "--manifest-path", "rust/Cargo.toml"]
data = json.loads(check_output(["cargo", "metadata", *cargo, "--format-version", "1",
                               "--filter-platform", target]))
tree = check_output(["cargo", "tree", *cargo, "-p", "dt-office", "--prefix", "none",
                     "--edges", "normal", "--target", target], text=True)
names = {tuple(s.split()[:2]) for s in tree.splitlines()}
index = []
texts = {}
for pkg in data["packages"]:
    name = pkg["name"]
    version = "v" + pkg["version"]
    if (name, version) not in names or not pkg["source"]:
        continue
    title = f'{name} {version}  {pkg["license"] or ""}  https://crates.io/crates/{name}/{pkg["version"]}'
    index.append(title)
    root = Path(pkg["manifest_path"]).parent
    files = [p for p in root.iterdir() if p.name.lower().startswith(
        ("license", "copying", "copyright", "notice", "licence")) and p.is_file()]
    if name == "epaint_default_fonts":
        files.extend((root / "fonts").glob("*.txt"))
    for f in sorted(files):
        text = f.read_text(encoding="utf-8", errors="replace").strip()
        texts.setdefault(text, []).append(f"{name} {version} / {f.name}")
with Path(sys.argv[1]).open("w",encoding="utf-8") as out:
    print("DT Office — dependency information and included notices", *index, sep="\n", file=out)
    for text, sources in texts.items():
        print("\n", *sources, "", text, sep="\n", file=out)
