"""Packs the renders of laptops.py for the app: python art/pack.py <folder of the renders>"""
import json, pathlib, sys
from PIL import Image, ImageChops, ImageFilter

source, out = pathlib.Path(sys.argv[1]), pathlib.Path(__file__).parent.parent / "assets" / "laptops"
out.mkdir(parents=True, exist_ok=True)
for file in sorted(source.glob("*.json")):
    name, places = file.stem, json.loads(file.read_text())
    Image.open(source / f"{name}.png").save(out / f"{name}.webp", quality=88, alpha_quality=95, method=6)
    light = Image.open(source / f"{name}-light.png").convert("L")
    # A soft glow around what is lit, as an eye or a camera sees it.
    glow = light.filter(ImageFilter.GaussianBlur(9)).point(lambda v: v * 0.5)
    ImageChops.add(light, glow).convert("RGB").save(out / f"{name}-light.webp", quality=82, method=6)
    line = lambda part: "[" + ", ".join("(" + ", ".join(f"{v:.3f}" if v % 1 else f"{v:.1f}" for v in row) + ")" for row in part) + "]"
    print(name, "keys:", line(places["keys"]), "bar:", line(places["bar"]) if places["bar"] else None)
print(sum(f.stat().st_size for f in out.iterdir()) // 1024, "KB")
