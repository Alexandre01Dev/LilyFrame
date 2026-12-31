# window.py <program.exe> <folder of lily-<size>.png> <app.manifest>: gives a program its icon and its manifest, and makes it one of windows, that opens no console.
import ctypes as C, os, struct, sys
file, icons, manifest = sys.argv[1:4]
k = C.WinDLL('kernel32', use_last_error=True); k.BeginUpdateResourceW.restype = C.c_void_p
k.UpdateResourceW.argtypes = [C.c_void_p, C.c_void_p, C.c_void_p, C.c_ushort, C.c_char_p, C.c_uint]; k.EndUpdateResourceW.argtypes = [C.c_void_p, C.c_int]
pictures = [(n, open(os.path.join(icons, f'lily-{n}.png'), 'rb').read()) for n in (16, 32, 48, 64, 128, 256)]
group = struct.pack('<HHH', 0, 1, len(pictures)) + b''.join(struct.pack('<BBBBHHIH', n % 256, n % 256, 0, 0, 1, 32, len(p), i + 1) for i, (n, p) in enumerate(pictures))
h = k.BeginUpdateResourceW(file, False)
put = lambda kind, name, data: k.UpdateResourceW(h, kind, name, 0x409, data, len(data))
# (3 a picture, 14 the icon they make, 24 the manifest)
if not h or not all([put(3, i + 1, p) for i, (n, p) in enumerate(pictures)] + [put(14, 1, group), put(24, 1, open(manifest, 'rb').read())]) or not k.EndUpdateResourceW(h, 0): sys.exit(f'{file}: {C.WinError(C.get_last_error())}')
with open(file, 'r+b') as f:
    f.seek(0x3C); at = struct.unpack('<I', f.read(4))[0]; f.seek(at); head = f.read(94)
    if head[:4] != b'PE\0\0' or head[92:94] != struct.pack('<H', 3): sys.exit(f'{file}: not a console program')
    f.seek(at + 92); f.write(struct.pack('<H', 2))
