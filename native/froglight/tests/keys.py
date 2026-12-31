"""The keyboard in a page of native code, as a browser has it: Enter and Space click a button, Enter a link, Tab passes what
does not show and what is disabled, the page hears where the focus goes.

keys.py <froglight, its engine beside it or in it> <the page, built>
The page: `frog build --lib ui/app.fletx --shared` in tests/keys (its folder `dist`). No window is shown."""
import subprocess
import sys
import tempfile

# (what is done, what the page says of it)
STEPS = [
    (['--key', 'Tab'], ['focus one']),
    (['--key', 'Enter'], ['click one']),
    (['--key', 'Space'], ['click one']),
    (['--key', 'cmd+Enter'], []),
    (['--key', 'Tab'], ['blur one', 'focus link']),
    (['--key', 'Space'], []),
    (['--key', 'Enter'], ['click link']),
    (['--key', 'Tab'], ['focus kept']),
    (['--key', 'Enter', '--key', 'Space'], []),
    (['--key', 'Tab'], ['blur kept', 'focus legend']),
    (['--key', 'Enter'], ['click legend']),
    (['--key', 'Tab'], ['blur legend', 'focus last']),
    (['--key', 'Tab'], ['blur last', 'focus one']),
    (['--key', 'shift+Tab'], ['blur one', 'focus last']),
]


def said(froglight, page, steps):
    with tempfile.TemporaryDirectory() as out:
        run = subprocess.run([froglight, '--site', page, '--page', 'app.html', '--grant', 'froglet-native', '--app', '--hidden', '--size', '500x400',
                              '--wait', '500', *steps, '--wait', '200', '--capture', out + '/x.bmp'], capture_output=True, text=True, timeout=90)
    assert run.returncode == 0, run.stdout[-2000:] + run.stderr[-2000:]
    return [line.split('message said ', 1)[1] for line in run.stdout.splitlines() if 'message said ' in line]


def main():
    froglight, page = sys.argv[1:]
    done, heard = [], []
    for what, answer in STEPS:
        done += [*what, '--wait', '80']
        heard += answer
    assert (got := said(froglight, page, done)) == heard, f'\n{got}\nnot\n{heard}'
    # The pointer: nothing clicks a disabled button, nor what is around it.
    got = said(froglight, page, ['--click', '25,60', '--wait', '80', '--click', '300,60'])
    assert got == ['click around'], got
    # A field: left by the logic's blur(), then by a press on a button; nothing has the focus while it hears so.
    field, one = ['--click', '375,165', '--wait', '120'], ['--click', '20,98', '--wait', '120']
    got = said(froglight, page, [*field, '--type-text', 'x', '--key', 'Escape', '--wait', '120', *field, *one, *field])
    left = 'blur field, nothing has it'
    assert got == ['focus field', left, 'focus field', left, 'focus one', 'click one', 'blur one', 'focus field'], got
    print('keys: ok')


main()
