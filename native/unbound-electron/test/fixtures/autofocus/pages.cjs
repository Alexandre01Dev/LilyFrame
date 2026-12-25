'use strict';
// Pages with `autofocus`: the body of each, then what a script does once it is loaded. (The name of one that begins with
// a `#`: its address ends with it.)
exports.cases = {
  'one': ['<input id=a><input id=b autofocus value=text>'],
  'two': ['<input id=a autofocus><input id=b autofocus>'],
  'a hidden one first': ['<input id=a autofocus style="display:none"><input id=b autofocus>'],
  'a disabled one first': ['<input id=a autofocus disabled><input id=b autofocus>'],
  'a hidden one alone, shown at load': ['<input id=a autofocus style="display:none">', 'a.style.display = ""'],
  'a div with a tabindex': ['<div id=a tabindex=0 autofocus>x</div>'],
  'a div that takes none': ['<div id=a autofocus>x</div><input id=b autofocus>'],
  'a button': ['<button id=a autofocus>x</button>'],
  'a text area': ['<textarea id=a autofocus>text</textarea>'],
  'an editing host': ['<div id=a contenteditable autofocus>text</div>'],
  'focused by a script before': ['<input id=a><input id=b autofocus><script>a.focus()</' + 'script>'],
  'focused and blurred by a script before': ['<input id=a><input id=b autofocus><script>a.focus(); a.blur()</' + 'script>'],
  'put in at load': ['<p id=a>x</p>', 'const i = document.createElement("input"); i.id = "b"; i.autofocus = true; document.body.append(i)'],
  'put in by innerHTML at load': ['<p id=a>x</p>', 'document.body.insertAdjacentHTML("beforeend", "<input id=b autofocus>")'],
  'put in later': ['<p id=a>x</p>', 'setTimeout(() => document.body.insertAdjacentHTML("beforeend", "<input id=b autofocus>"), 200)'],
  'put in after one was focused': ['<input id=a autofocus>', 'setTimeout(() => document.body.insertAdjacentHTML("beforeend", "<input id=b autofocus>"), 200)'],
  'put in after one lost it': ['<input id=a autofocus>', 'setTimeout(() => { a.blur(); document.body.insertAdjacentHTML("beforeend", "<input id=b autofocus>"); }, 200)'],
  'two put in, the second of the page first': ['<p>x</p>', 'const put = (id, where) => document.body.insertAdjacentHTML(where, `<input id=${id} autofocus>`); put("b", "beforeend"); put("a", "afterbegin")'],
  'the attribute set at load': ['<input id=a>', 'a.autofocus = true'],
  'taken out before': ['<input id=a autofocus><input id=b autofocus><script>a.remove()</' + 'script>'],
  'in a shadow tree': ['<div id=a></div><script>a.attachShadow({ mode: "open" }).innerHTML = "<input id=s autofocus>"</' + 'script>'],
  'in a closed dialog': ['<dialog id=a><input id=s autofocus></dialog><input id=b autofocus>'],
  'in an open dialog': ['<dialog id=a open><input id=s autofocus></dialog>'],
  'far down': ['<div style="height:3000px"></div><input id=b autofocus>'],
  '#there an address with a target': ['<p id=there>x</p><input id=b autofocus>'],
  '#none an address with no target': ['<p id=there>x</p><input id=b autofocus>'],
  'in an iframe of about:srcdoc': ['<input id=a><iframe id=f srcdoc="<input id=x autofocus>"></iframe>'],
  'in an iframe, the page has its own': ['<iframe id=f srcdoc="<input id=x autofocus>"></iframe><input id=b autofocus>'],
  'a style sheet that comes late': ['<link rel=stylesheet href=/late.css><input id=b autofocus>'],
};

const http = require('node:http');

const page = ([body, onceLoaded]) => `<!doctype html><meta charset=utf-8><body><script>
  const heard = [];
  for (const type of ['focus', 'focusin', 'blur'])
    document.addEventListener(type, (e) => heard.push(type + ' ' + (e.target.id || e.target.localName || 'document')), true);
</script>${body}<script>
  addEventListener('load', () => { ${onceLoaded || ''} });
  setTimeout(() => {
    const e = document.activeElement;
    const said = [e.id || e.localName, e.matches(':focus-visible') && 'visible', e.selectionStart === undefined ? '' : e.selectionStart + ',' + e.selectionEnd,
      scrollY > 0 && 'scrolled', heard.join(', ')];
    fetch('/said', { method: 'POST', body: said.filter(Boolean).join(' | ') });
  }, 700);
</script>`;

// Goes through them, `go` taking the window to an address: what each says once it is shown (the element that has the
// focus, whether it shows it, its selection, whether the page scrolled to it, the events heard).
exports.answers = async (go) => {
  let heard = () => {};
  const server = http.createServer((request, response) => {
    const { pathname, searchParams } = new URL(request.url, 'http://here');
    if (pathname === '/said') {
      let text = '';
      request.on('data', (chunk) => { text += chunk; });
      request.on('end', () => { response.end(); heard(text); });
    } else if (pathname === '/late.css') {
      setTimeout(() => response.setHeader('content-type', 'text/css').end('p {}'), 300);
    } else {
      response.setHeader('content-type', 'text/html').end(page(exports.cases[searchParams.get('case')]));
    }
  });
  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
  const answers = {};
  for (const name of Object.keys(exports.cases)) {
    const said = new Promise((resolve) => { heard = resolve; setTimeout(resolve, 5000, 'nothing said'); });
    await go(`http://127.0.0.1:${server.address().port}/?case=${encodeURIComponent(name)}${name.startsWith('#') ? name.split(' ')[0] : ''}`);
    answers[name] = await said;
  }
  server.close();
  return answers;
};
