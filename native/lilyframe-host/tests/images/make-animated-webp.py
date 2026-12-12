# Makes the animated WebP fixtures decode.rs's tests read (Pillow's libwebp encoder):
#   uv run --no-project --with pillow python make-animated-webp.py native/lilyframe-host/tests/images
import sys, struct
from PIL import Image
out = sys.argv[1]
# Lossless, alpha: an 8x8 canvas, a 2x2 square moving along the diagonal over a transparent background, then a
# half-transparent full frame. Frames are what the canvas must show (the encoder picks rects, blending and disposal).
frames = []
for i in range(3):
    im = Image.new('RGBA', (8, 8), (0, 0, 0, 0))
    for y in range(2):
        for x in range(2):
            im.putpixel((2 * i + x, 2 * i + y), (255, 0, 0, 255))
    frames.append(im)
frames.append(Image.new('RGBA', (8, 8), (0, 0, 255, 128)))
frames[0].save(out + '/animated-lossless.webp', save_all=True, append_images=frames[1:], duration=[50, 5, 120, 70], loop=3, lossless=True)
# Lossy with alpha (ALPH chunks): 16x16, a white canvas then a green square half transparent on a white one.
lossy = [Image.new('RGBA', (16, 16), (255, 255, 255, 255)), Image.new('RGBA', (16, 16), (0, 0, 0, 0))]
for y in range(4, 12):
    for x in range(4, 12):
        lossy[1].putpixel((x, y), (0, 200, 0, 128))
lossy[0].save(out + '/animated-lossy.webp', save_all=True, append_images=lossy[1:], duration=[100, 100], loop=0, lossless=False, quality=90)
