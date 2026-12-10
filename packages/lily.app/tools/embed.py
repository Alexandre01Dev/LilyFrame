# Writes app/hoststyle.flet from app/host.moss: the generator appends these styles to every app's theme.moss.
# Run from the package folder after editing host.moss: py tools/embed.py
import os

here = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
source = os.path.join(here, 'app', 'host.moss')
target = os.path.join(here, 'app', 'hoststyle.flet')

def literal(line):
    out = line.replace('\\', '\\\\').replace('"', '\\"').replace('$', '\\$')
    return '"' + out + '\\n"'

with open(source, encoding='utf-8') as f:
    lines = f.read().replace('\r\n', '\n').split('\n')
while lines and lines[-1] == '':
    lines.pop()

out = [
    '/// lily.app.hoststyle — host.moss as text, for the generator: written by tools/embed.py, do not edit.',
    '',
    '/// The styles of the shell and the windows, written after the app\'s tokens in its theme.moss.',
    'export fun hostStyles(): String {',
    '    List<String> lines = [',
]
for i, line in enumerate(lines):
    out.append('        ' + literal(line) + (',' if i < len(lines) - 1 else ''))
out += [
    '    ];',
    '    String text = "";',
    '    for (line in lines) {',
    '        text = text + line;',
    '    }',
    '    return text;',
    '}',
    '',
]
with open(target, 'w', encoding='utf-8', newline='\n') as f:
    f.write('\n'.join(out))
print('wrote', target, len(lines), 'lines')
