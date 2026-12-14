"""Rebuild the authored street atlases without modifying building meshes.

blender -b --factory-startup -P scripts/blender/build_streets.py
"""

from pathlib import Path
import sys

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))
from build_metro_kit import make_road
import cclib

if __name__ == "__main__":
    root = Path(cclib.ASSETS)
    for folder, theme in (
        ("buildings/modern_metro", "metro"),
        ("tracks/beijing_axis", "courtyard"),
        ("tracks/chongqing_8d", "viaduct"),
    ):
        make_road(str(root / folder / "road.png"), theme)
