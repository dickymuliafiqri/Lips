"""Regenerates the Android adaptive-icon assets from the Lips icon:
- ic_launcher_foreground.png: the smile mark, transparent, scaled to 66% of
  the 108dp canvas (inside the 72dp safe zone).
- ic_launcher.png / ic_launcher_round.png: full-bleed composite (cream
  background + mark) for launchers that ignore the adaptive icon.
- values/ic_launcher_background.xml: cream background colour.
"""
import pathlib
from PIL import Image

root = pathlib.Path(r"C:\Users\Dicky Mulia Fiqri\Downloads\Code\Lips\src-tauri\icons\android")
fg = Image.open(r"C:\Users\Dicky Mulia Fiqri\Downloads\Code\Lips\src-tauri\icons\lips-anime-icon-foreground.png").convert("RGBA")
bg = Image.open(r"C:\Users\Dicky Mulia Fiqri\Downloads\Code\Lips\src-tauri\icons\lips-anime-icon.png").convert("RGBA")

# Legacy launcher icon sizes (mdpi .. xxxhdpi), 48dp base.
legacy = {"mdpi": 48, "hdpi": 72, "xhdpi": 96, "xxhdpi": 144, "xxxhdpi": 192}
for density, size in legacy.items():
    out_dir = root / f"mipmap-{density}"
    out_dir.mkdir(parents=True, exist_ok=True)

    # Legacy square + round icons: the full artwork, downscaled.
    square = bg.resize((size, size), Image.LANCZOS)
    square.save(out_dir / "ic_launcher.png")
    round_icon = square.copy()
    mask = Image.new("L", (size, size), 0)
    from PIL import ImageDraw
    ImageDraw.Draw(mask).ellipse((0, 0, size - 1, size - 1), fill=255)
    round_icon.putalpha(mask)
    round_icon.save(out_dir / "ic_launcher_round.png")

    # Adaptive foreground: 108dp canvas, mark at 66% centred.
    canvas = int(round(size * 108 / 48))
    mark = fg.resize((int(canvas * 0.66), int(canvas * 0.66)), Image.LANCZOS)
    layer = Image.new("RGBA", (canvas, canvas), (0, 0, 0, 0))
    offset = (canvas - mark.width) // 2
    layer.paste(mark, (offset, offset), mark)
    layer.save(out_dir / "ic_launcher_foreground.png")
    print(f"{density}: legacy {size}px, foreground canvas {canvas}px")

values = root / "values"
values.mkdir(parents=True, exist_ok=True)
(values / "ic_launcher_background.xml").write_text(
    '<?xml version="1.0" encoding="utf-8"?>\n'
    "<resources>\n"
    '  <color name="ic_launcher_background">#F8E9DC</color>\n'
    "</resources>\n",
    encoding="utf-8",
)
print("background colour set to #F8E9DC")
