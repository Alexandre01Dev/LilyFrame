# zip.py <folder> <the page it was made of> <file.zip> <most MB>: refuses a file that names a user's folder, or one this was built in (this repository, the temporary one, those of BUILT_IN), in one byte a letter
# or in two, then packs the folder and says what it weighs.
import hashlib, os, sys, tempfile, zipfile
folder, page, out, most = sys.argv[1], sys.argv[2], sys.argv[3], int(sys.argv[4])
files = lambda top: sorted(os.path.join(d, f) for d, _, names in os.walk(top) for f in names)
me = os.path.basename(os.path.expanduser('~')).lower(); bad = [r'c:\users', 'c:/users', '/c/users', *([rf'\{me}' + '\\', f'/{me}/'] if len(me) > 2 else [])]
# (A folder at the root of a disk says nothing of anyone, and its name may be anywhere.)
here = os.path.abspath(os.path.join(os.path.dirname(os.path.abspath(__file__)), *[os.pardir] * 4)); built = [here, tempfile.gettempdir(), *filter(None, os.environ.get('BUILT_IN', '').split(os.pathsep))]
bad += [way for top in {os.path.abspath(b).lower().rstrip('\\') for b in built} if len(top) > 6 for way in (top, top.replace('\\', '/'), '/' + top[0] + top[2:].replace('\\', '/'))]
told = [f for f in files(folder) + files(page) for data in [open(f, 'rb').read().lower()] if any(b.encode(code) in data for b in bad for code in ('utf-8', 'utf-16-le'))]
if told: sys.exit('zip.py: a folder of this machine is named in ' + ', '.join(told))
weight = sum(map(os.path.getsize, files(folder)))
if weight > most * 1000000: sys.exit(f'zip.py: {weight} bytes: more than {most} MB')
if os.path.exists(out): os.remove(out)
with zipfile.ZipFile(out, 'w', zipfile.ZIP_DEFLATED, compresslevel=9) as z:
    for f in files(folder):
        one = zipfile.ZipInfo(os.path.join(os.path.basename(folder), os.path.relpath(f, folder)).replace(os.sep, '/'), (2026, 12, 31, 0, 0, 0)); one.compress_type = zipfile.ZIP_DEFLATED
        z.writestr(one, open(f, 'rb').read(), compresslevel=9)
print(f'{folder}: {weight} bytes ({os.path.getsize(out)} zipped), signed by no one'); print(hashlib.sha256(open(out, 'rb').read()).hexdigest() + '  ' + os.path.basename(out))
