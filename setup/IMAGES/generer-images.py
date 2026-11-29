# Images de l'assistant d'installation de PANIC (Inno Setup).
# Usage :  py generer-images.py <panic.ico> <dossier de sortie> <version>
#   ex. :  py generer-images.py ..\SOURCE\panic.ico . 1.4.0
# Necessite Python 3 et Pillow (py -m pip install pillow).
import sys, os
from PIL import Image, ImageDraw, ImageFont
ico, out = sys.argv[1], sys.argv[2]
VERSION = sys.argv[3] if len(sys.argv) > 3 else "1.0.0"
os.makedirs(out, exist_ok=True)
src = Image.open(ico); src.size = (256, 256); logo = src.convert('RGBA')
def font(*names):
    for n in names:
        if os.path.exists(n):
            return n
    raise SystemExit('police introuvable : ' + names[0])
BOLD = font('/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf', r'C:\Windows\Fonts\segoeuib.ttf', r'C:\Windows\Fonts\arialbd.ttf')
REG = font('/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf', r'C:\Windows\Fonts\segoeui.ttf', r'C:\Windows\Fonts\arial.ttf')

def hazard(d, y, w, h, k):
    d.rectangle([0, y, w, y + h], fill=(245, 196, 0))
    step = int(22 * k); x = -h
    while x < w + h:
        d.polygon([(x, y + h), (x + step // 2, y + h), (x + step // 2 + h, y), (x + h, y)], fill=(25, 25, 25))
        x += step

def big(w, h):
    k = w / 164
    im = Image.new('RGB', (w, h))
    d = ImageDraw.Draw(im)
    for yy in range(h):  # degrade sombre
        t = yy / h
        c = tuple(int(a + (b - a) * t) for a, b in zip((46, 51, 61), (20, 22, 27)))
        d.line([(0, yy), (w, yy)], fill=c)
    band = max(4, int(7 * k))
    hazard(d, 0, w, band, k); hazard(d, h - band, w, band, k)
    # halo rouge derriere le logo
    halo = Image.new('RGBA', (w, h), (0, 0, 0, 0)); hd = ImageDraw.Draw(halo)
    cx, cy, r = w // 2, int(h * 0.25), int(w * 0.40)
    for i in range(r, 0, -2):
        a = int(70 * (1 - i / r) ** 1.5)
        hd.ellipse([cx - i, cy - i, cx + i, cy + i], fill=(220, 40, 30, a))
    im.paste(halo, (0, 0), halo)
    size = int(w * 0.56)
    lg = logo.resize((size, size), Image.LANCZOS)
    im.paste(lg, (cx - size // 2, cy - size // 2), lg)
    f1 = ImageFont.truetype(BOLD, int(28 * k)); f2 = ImageFont.truetype(REG, max(9, int(10.5 * k)))
    def ctext(t, f, y, fill):
        tw = d.textlength(t, font=f); d.text(((w - tw) / 2, y), t, font=f, fill=fill)
    y = int(h * 0.42)
    ctext('PANIC', f1, y, (255, 255, 255))
    ctext('Arrêt et redémarrage', f2, y + int(37 * k), (200, 206, 216))
    ctext("d'urgence", f2, y + int(51 * k), (200, 206, 216))
    ctext('Windows 10 · 11', f2, y + int(70 * k), (150, 158, 170))
    # Mentions, sous le logo, en bas de l'image.
    lines = ['© S.BAILLEUL', 'Freeware ergonomique', 'pour votre Windows',
             'octobre 2026 · version ' + VERSION]
    fs = 8.6 * k
    while True:
        f3 = ImageFont.truetype(REG, max(8, int(fs)))
        if max(d.textlength(t, font=f3) for t in lines) <= w - 12 * k or fs <= 8:
            break
        fs -= 0.3
    step = int(13 * k)
    y3 = h - band - len(lines) * step - int(7 * k)
    d.line([(int(w * 0.2), y3 - int(6 * k)), (int(w * 0.8), y3 - int(6 * k))], fill=(90, 96, 108), width=max(1, int(k)))
    for i, t in enumerate(lines):
        ctext(t, f3 if i else ImageFont.truetype(BOLD, max(8, int(fs))), y3 + i * step,
              (235, 200, 90) if i == 0 else (175, 182, 194))
    return im

def small(w, h):
    im = Image.new('RGB', (w, h), (255, 255, 255))
    s = int(min(w, h) * 0.92)
    lg = logo.resize((s, s), Image.LANCZOS)
    im.paste(lg, ((w - s) // 2, (h - s) // 2), lg)
    return im

BIG = [(164, 314), (192, 386), (246, 459), (273, 556), (328, 604), (355, 700), (410, 797)]
SMALL = [(55, 55), (64, 68), (83, 80), (92, 97), (110, 106), (119, 123), (138, 140)]
for w, h in BIG:
    big(w, h).save(os.path.join(out, f'assistant-{w}x{h}.bmp'))
for w, h in SMALL:
    small(w, h).save(os.path.join(out, f'logo-{w}x{h}.bmp'))
print('ok')
