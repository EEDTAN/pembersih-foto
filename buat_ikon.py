"""Gambar ikon aplikasi (ikon.ico): kotak ungu bulat dengan dua kepala orang."""
from PIL import Image, ImageDraw

S = 512
img = Image.new("RGBA", (S, S))
grad = Image.new("RGBA", (S, S))
g = ImageDraw.Draw(grad)
for y in range(S):
    t = y / S
    g.line((0, y, S, y), fill=(int(91 + (46 - 91) * t), int(33 + (11 - 33) * t), int(214 + (122 - 214) * t)))
mask = Image.new("L", (S, S))
ImageDraw.Draw(mask).rounded_rectangle((0, 0, S - 1, S - 1), 120, fill=255)
img.paste(grad, mask=mask)
d = ImageDraw.Draw(img)
# orang belakang (ungu muda) dan depan (putih)
d.ellipse((250, 120, 380, 250), fill="#C9B8FF")
d.rounded_rectangle((220, 270, 410, 420), 90, fill="#C9B8FF")
d.ellipse((120, 160, 270, 310), fill="white")
d.rounded_rectangle((85, 330, 305, 470), 100, fill="white")
img.save("ikon.ico", sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)])
img.save("ikon.png")
