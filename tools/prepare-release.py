"""Package the unpacked browser extension for the official download page."""
from pathlib import Path
from zipfile import ZIP_DEFLATED, ZipFile

root = Path(__file__).resolve().parents[1]
release = root / "release"
release.mkdir(exist_ok=True)

extension = root / "browser-extension"
with ZipFile(release / "LDM-Fast-Extension.zip", "w", ZIP_DEFLATED) as archive:
    for path in sorted(extension.rglob("*")):
        if path.is_file() and not any(part.startswith(".") for part in path.relative_to(extension).parts):
            if path.suffix in {".js", ".html", ".css", ".png", ".json"}:
                archive.write(path, path.relative_to(extension))
print("LDM-Fast-Extension.zip")
