# version.py <file> <a.b.c.d> <description> [product]: writes who made a program, what it is and its version, as Windows shows them (VERSIONINFO).
import ctypes as C, os, struct, sys
file, version, what, product = sys.argv[1], sys.argv[2], sys.argv[3], (sys.argv[4] if len(sys.argv) > 4 else 'Welcome to LilyFrame')
MAKER, RIGHTS = 'Alexandre Taillet', 'Copyright (c) 2026 Alexandre Taillet and contributing authors'
pad = lambda b: b + b'\0' * (-len(b) % 4)
def block(key, value=b'', text=False, inside=b''):
    size = len(value) // 2 if text else len(value)
    body = pad(b'\0' * 6 + (key + '\0').encode('utf-16-le'))[6:] + (pad(value) if inside or not text else value) + inside
    return struct.pack('<HHH', 6 + len(body), size, int(text or not value)) + body
n = [int(x) for x in version.split('.')]; ms, ls = n[0] << 16 | n[1], n[2] << 16 | n[3]
fixed = struct.pack('<13I', 0xFEEF04BD, 0x10000, ms, ls, ms, ls, 0x3F, 0, 0x40004, 2 if file.lower().endswith('.dll') else 1, 0, 0, 0)
said = {'CompanyName': MAKER, 'FileDescription': what, 'FileVersion': version, 'InternalName': os.path.basename(file), 'LegalCopyright': RIGHTS, 'OriginalFilename': os.path.basename(file), 'ProductName': product, 'ProductVersion': version}
strings = b''.join(pad(block(k, (v + '\0').encode('utf-16-le'), True)) for k, v in said.items())
data = block('VS_VERSION_INFO', fixed, inside=block('StringFileInfo', inside=block('040904B0', inside=strings)) + block('VarFileInfo', inside=block('Translation', struct.pack('<HH', 0x409, 0x4B0))))
k = C.WinDLL('kernel32', use_last_error=True); k.BeginUpdateResourceW.restype = C.c_void_p
k.UpdateResourceW.argtypes = [C.c_void_p, C.c_void_p, C.c_void_p, C.c_ushort, C.c_char_p, C.c_uint]; k.EndUpdateResourceW.argtypes = [C.c_void_p, C.c_int]
h = k.BeginUpdateResourceW(file, False)
if not h or not k.UpdateResourceW(h, 16, 1, 0x409, data, len(data)) or not k.EndUpdateResourceW(h, 0): sys.exit(f'{file}: {C.WinError(C.get_last_error())}')
