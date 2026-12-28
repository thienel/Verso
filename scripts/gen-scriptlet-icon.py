#!/usr/bin/env python3
"""Generate Verso's monochrome library cover.

The Kindle cover is embedded in dist/kindle/documents/Verso.sh; the Kobo one is
dist/kobo/Verso.png, the picture KFMon watches in the Kobo library. Both use the
bundled Literata SemiBold font. Use --redesign --embed for the Kindle app,
--installer --embed for the distinct installer header, --kobo for the Kobo
cover, or --png PATH to write a standalone PNG for inspection.
"""
import argparse
import base64
import io
from pathlib import Path
from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parent.parent
FONT_PATH = ROOT / "assets" / "fonts" / "Literata-SemiBold.ttf"
SCRIPTLET = ROOT / "dist" / "kindle" / "documents" / "Verso.sh"
INSTALLER = ROOT / "dist" / "kindle" / "installer.sh.in"
KOBO_ICON = ROOT / "dist" / "kobo" / "Verso.png"
WIDTH, HEIGHT = 390, 600


def installer_cover() -> Image.Image:
    # Keep the action legible at thumbnail size and away from corner badges.
    img = Image.new("L", (WIDTH, HEIGHT), 255)
    draw = ImageDraw.Draw(img)
    draw.rectangle((0, 0, WIDTH, 362), fill=0)
    mid = WIDTH // 2
    for points in [
        [(mid, 84), (mid, 190)],
        [(mid - 45, 148), (mid, 193), (mid + 45, 148)],
        [(mid - 83, 193), (mid - 83, 226), (mid + 83, 226), (mid + 83, 193)],
    ]:
        draw.line(points, fill=255, width=17, joint="curve")
        for point in points:
            x, y = point
            draw.ellipse((x - 8, y - 8, x + 8, y + 8), fill=255)
    action = ImageFont.truetype(str(FONT_PATH.with_name("Inter-SemiBold.ttf")), 64)
    draw.text((mid, 294), "INSTALL", fill=255, font=action, anchor="mm")
    draw.text((mid, 436), "Verso", fill=0, font=ImageFont.truetype(str(FONT_PATH), 78), anchor="mm")
    draw.text((mid, 506), "Redesign", fill=0, font=ImageFont.truetype(str(FONT_PATH), 39), anchor="mm")
    # Sixteen shades keep the inline PNG small for the Library header.
    return img.point([round(i / 17) * 17 for i in range(256)])


def app_cover(redesign: bool) -> Image.Image:
    img = Image.new("L", (WIDTH, HEIGHT), 255)
    draw = ImageDraw.Draw(img)
    font = ImageFont.truetype(str(FONT_PATH), 88)
    text = "Verso"
    bbox = draw.textbbox((0, 0), text, font=font)
    tw, th = bbox[2] - bbox[0], bbox[3] - bbox[1]
    # Place the wordmark at optical center (42% down), clear of Amazon's corner badges.
    x = (WIDTH - tw) / 2 - bbox[0]
    y = HEIGHT * 0.42 - th / 2 - bbox[1]
    draw.text((x, y), text, fill=0, font=font)
    if redesign:
        subtitle = ImageFont.truetype(str(FONT_PATH), 39)
        label = "Redesign"
        box = draw.textbbox((0, 0), label, font=subtitle)
        draw.text(((WIDTH - (box[2] - box[0])) / 2 - box[0], HEIGHT * 0.42 + th / 2 + 23 - box[1]), label, fill=0, font=subtitle)
    rule_w = 76
    rule_y = int(HEIGHT * 0.42 + th / 2 + (86 if redesign else 26))
    draw.rectangle([(WIDTH - rule_w) // 2, rule_y, (WIDTH + rule_w) // 2, rule_y + 2], fill=96)
    return img


def render_png(redesign: bool = False, installer: bool = False) -> bytes:
    img = installer_cover() if installer else app_cover(redesign)
    buf = io.BytesIO()
    img.save(buf, format="PNG", optimize=True)
    return buf.getvalue()


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--png", type=Path, help="Write the rendered PNG to this path.")
    ap.add_argument("--embed", type=Path, nargs="?", const=True,
                    help="Update the selected Kindle header or a given scriptlet.")
    ap.add_argument("--kobo", action="store_true", help=f"Write the Kobo library icon ({KOBO_ICON}).")
    variant = ap.add_mutually_exclusive_group()
    variant.add_argument("--installer", action="store_true", help="Render the Kindle installer cover.")
    variant.add_argument("--redesign", action="store_true", help="Add the fork label to the Kindle cover.")
    args = ap.parse_args()
    if args.installer and args.kobo:
        ap.error("--installer is for Kindle only")
    if args.embed is True:
        args.embed = INSTALLER if args.installer else SCRIPTLET
    png = render_png(args.redesign, args.installer)
    if args.png:
        args.png.write_bytes(png)
    if args.kobo:
        KOBO_ICON.write_bytes(png)
    if args.embed:
        b64 = base64.b64encode(png).decode("ascii")
        icon_line = f"# Icon: data:image/png;base64,{b64}"
        lines = args.embed.read_text(encoding="utf-8").splitlines()
        for i, line in enumerate(lines[:6]):
            if line.startswith("# Icon: "):
                lines[i] = icon_line
                break
        else:
            raise SystemExit(f"No '# Icon: ' header in first 6 lines of {args.embed}")
        args.embed.write_text("\n".join(lines) + "\n", encoding="utf-8")
    if not args.png and not args.embed and not args.kobo:
        print(f"data:image/png;base64,{base64.b64encode(png).decode('ascii')}")


if __name__ == "__main__":
    main()
