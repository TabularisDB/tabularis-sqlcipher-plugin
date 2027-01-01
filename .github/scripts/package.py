"""Package the native SQLCipher driver and smoke-test the extracted ZIP."""

import argparse
import json
import os
from pathlib import Path
import re
import stat
import subprocess
from tempfile import TemporaryDirectory
from zipfile import ZIP_DEFLATED, ZipFile


def ui_files(manifest):
    slots = [
        extension
        for extension in manifest.get("ui_extensions", [])
        if extension["slot"] == "connection-modal.extra_fields"
    ]
    if len(slots) != 1 or slots[0].get("driver", manifest["id"]) != "sqlcipher":
        raise SystemExit("Expected one SQLCipher connection-modal.extra_fields extension")
    module = slots[0]["module"]
    if not re.fullmatch(r"ui/dist/[\w.-]+\.js", module):
        raise SystemExit(f"Expected a connection UI module under ui/dist/, got {module}")
    if not Path(module).is_file() or not Path(module).read_bytes().strip():
        raise SystemExit(f"Missing or empty connection UI module: {module}")
    locales = sorted(Path("ui/locales").glob("*.json"))
    if not locales:
        raise SystemExit("Missing ui/locales/*.json")
    files = {module: Path(module)}
    for locale in locales:
        json.loads(locale.read_bytes())
        files[f"locales/{locale.name}"] = locale
    return files


def package(binary_dir, archive_path, files):
    binary = "sqlcipher-plugin.exe" if os.name == "nt" else "sqlcipher-plugin"
    files[binary] = binary_dir / binary
    files[".tabularium"] = Path(".tabularium")
    with ZipFile(archive_path, "w", ZIP_DEFLATED) as archive:
        for name, source in files.items():
            archive.write(source, name)

    with TemporaryDirectory() as tmp, ZipFile(archive_path) as archive:
        if sorted(archive.namelist()) != sorted(files):
            raise SystemExit(f"Unexpected archive entries: {archive.namelist()}")
        archive.extractall(tmp)
        for name, source in files.items():
            if (Path(tmp) / name).read_bytes() != source.read_bytes():
                raise SystemExit(f"Packaged {name} differs from {source}")

        executable = Path(tmp) / binary
        if os.name != "nt":
            # zipfile.extractall does not restore Unix file permissions.
            mode = archive.getinfo(binary).external_attr >> 16
            if not mode & stat.S_IXUSR:
                raise SystemExit("ZIP is missing the executable bit")
            executable.chmod(stat.S_IMODE(mode))
        response = subprocess.run(
            [executable],
            cwd=tmp,
            check=True,
            timeout=30,
            text=True,
            input='{"jsonrpc":"2.0","id":1,"method":"initialize"}\n',
            stdout=subprocess.PIPE,
        )
        if json.loads(response.stdout) != {"jsonrpc": "2.0", "id": 1, "result": None}:
            raise SystemExit("Unexpected initialize response from the packaged driver")
    print(f"Verified {archive_path} containing {', '.join(files)}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check-ui", action="store_true")
    parser.add_argument("binary_dir", type=Path, nargs="?")
    parser.add_argument("archive", type=Path, nargs="?")
    args = parser.parse_args()
    manifest = json.loads(Path(".tabularium").read_bytes())
    if manifest["executable"] != "sqlcipher-plugin":
        raise SystemExit("Expected .tabularium executable to be sqlcipher-plugin")
    files = ui_files(manifest)
    if not args.check_ui:
        if not args.binary_dir or not args.archive:
            parser.error("Provide the binary directory and ZIP path")
        package(args.binary_dir, args.archive, files)
