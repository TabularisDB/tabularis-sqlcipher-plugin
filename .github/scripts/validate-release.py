"""Check repository versions and, for a release tag, print its changelog notes."""

import argparse
import json
from pathlib import Path
import re
import tomllib

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("--tag")
args = parser.parse_args()

manifest = json.loads(Path(".tabularium").read_bytes())
package = tomllib.loads(Path("Cargo.toml").read_text(encoding="utf-8"))["package"]
lock = tomllib.loads(Path("Cargo.lock").read_text(encoding="utf-8"))
version = package["version"]
if manifest["version"] != version:
    raise SystemExit(f".tabularium version must match Cargo.toml ({version})")
locked = [
    entry["version"]
    for entry in lock["package"]
    if entry["name"] == package["name"] and "source" not in entry
]
if locked != [version]:
    raise SystemExit(f"Cargo.lock must contain {package['name']} version {version}")

if args.tag is not None:
    if args.tag != f"v{version}":
        raise SystemExit(f"Expected tag v{version}, got {args.tag}")
    changelog = Path("CHANGELOG.md").read_text(encoding="utf-8")
    heading = rf"^## \[{re.escape(version)}\](?:[ \t].*)?$"
    sections = re.split(heading, changelog, flags=re.MULTILINE)
    if len(sections) != 2:
        raise SystemExit(f"Expected exactly one '## [{version}]' section in CHANGELOG.md")
    notes = re.split(r"^## ", sections[1], maxsplit=1, flags=re.MULTILINE)[0].strip()
    if not notes:
        raise SystemExit(f"Empty CHANGELOG.md section for {version}")
    print(notes)
