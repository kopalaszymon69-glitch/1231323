"""Generuje ikonę programu (res/icon.ico): ciemny kwadrat z zielonym znakiem zachęty >_ i kropelkami deszczu."""
import sys
from PIL import Image, ImageDraw

def draw(size):
    s = size
    im = Image.new("RGBA", (s * 4, s * 4), (0, 0, 0, 0))
    d = ImageDraw.Draw(im)
    S = s * 4
    r = S * 0.18
    d.rounded_rectangle([0, 0, S - 1, S - 1], radius=r, fill=(8, 14, 10, 255), outline=(46, 230, 107, 255), width=max(4, S // 24))
    # deszcz w tle
    for i, (x, h) in enumerate([(0.22, 0.35), (0.42, 0.22), (0.62, 0.42), (0.80, 0.28)]):
        x0 = S * x
        d.rectangle([x0, S * 0.12, x0 + S * 0.06, S * (0.12 + h)], fill=(20, 90, 45, 255))
    lw = max(4, int(S * 0.11))
    # znak >
    d.line([(S * 0.20, S * 0.40), (S * 0.42, S * 0.58), (S * 0.20, S * 0.76)], fill=(124, 255, 160, 255), width=lw, joint="curve")
    # podkreślnik _
    d.rectangle([S * 0.50, S * 0.70, S * 0.82, S * 0.70 + lw], fill=(124, 255, 160, 255))
    return im.resize((s, s), Image.LANCZOS)

sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256]
imgs = [draw(s) for s in sizes]
imgs[-1].save(sys.argv[1], format="ICO", sizes=[(s, s) for s in sizes], append_images=imgs[:-1])
imgs[-1].save(sys.argv[2])
