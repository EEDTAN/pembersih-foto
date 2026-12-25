"""Ikon aplikasi (ikon.ico): dua foto bertumpuk, yang di belakang dicoret."""
import os
from PIL import Image, ImageDraw

S = 512
img = Image.new("RGBA", (S, S))
d = ImageDraw.Draw(img)
d.rounded_rectangle((0, 0, S - 1, S - 1), 116, fill="#5B21D6")
d.rounded_rectangle((196, 92, 420, 316), 34, fill="#A98BF5")
d.rounded_rectangle((92, 180, 332, 420), 38, fill="white")
d.ellipse((132, 220, 182, 270), fill="#FFC24B")
d.polygon([(122, 386), (196, 290), (238, 340), (264, 312), (306, 386)], fill="#5B21D6")
d.ellipse((290, 290, 450, 450), fill="#E11D48", outline="#5B21D6", width=14)
d.line((336, 370, 404, 370), fill="white", width=24)
img.save(os.path.join(os.path.dirname(__file__), "..", "ikon.ico"), sizes=[(n, n) for n in (16, 24, 32, 48, 64, 128, 256)])
