// Deliberately local. A missing network connection must never look like a rendering bug.
const art = '<svg width="144" height="72" viewBox="0 0 144 72" xmlns="http://www.w3.org/2000/svg"><rect width="144" height="72" fill="#cee7eb"/><circle cx="102" cy="21" r="13" fill="#fbbe46"/><path fill="#317b74" d="M0 56L42 15L88 58L114 36L144 68V72H0Z"/><path fill="#214457" d="M0 48L42 63L77 43L144 67V72H0Z"/></svg>'
const picture = 'data:image/svg+xml,' + encodeURIComponent(art)
const sortOptions = '<option>Name</option><optgroup label="Usage"><option disabled>CPU load</option><option>Players online</option><option selected>Uptime</option></optgroup>'
const field = (type, options) => `<input class="field" aria-label="Test ${type}" type="${type}" ${options}>`
const control = (options, title) => `<label class="choice"><input type="checkbox" ${options}>${title}</label>`
const suites = [
  ['Fields', [
    ['Text', field('text', 'value="Survival"')],
    ['Search', field('search', 'placeholder="Search services"')],
    ['Password', field('password', 'value="sample" autocomplete="off"')],
    ['Email', field('email', 'value="ops@example.org"')],
    ['Phone', field('tel', 'value="+32 2 000 00 00"')],
    ['URL', field('url', 'value="https://example.org"')],
    ['Number', field('number', 'min="1" max="65535" value="25565"')],
    ['Multiline', '<textarea class="field" rows="2" aria-label="Notes">Lobby\nReady for players</textarea>'],
    ['Read-only', field('text', 'readonly value="Workshop"')],
    ['Disabled', field('text', 'disabled value="Inherited from network"')],
    ['Required · invalid', field('email', 'required value="missing-domain"')],
    ['Placeholder · opacity', '<textarea class="field" aria-label="Description" placeholder="Add a description"></textarea>']
  ]],
  ['Choices', [
    ['Checkbox · inherited', control('checked', 'Join the lobby')],
    ['Checkbox · accent', control('checked class="mint"', 'Read activity logs')],
    ['Checkbox · light accent', control('checked class="gold"', 'Manage services')],
    ['Checkbox · unchecked', control('', 'Export data')],
    ['Checkbox · disabled', control('checked disabled', 'Inherited permissions')],
    ['Checkbox · mixed', control('id="mixed"', 'Some nodes')],
    ['Appearance none · check', control('checked class="check"', 'Publish changes')],
    ['Appearance none · switch', control('checked class="switch" role="switch"', 'Notify on disconnect')],
    ['Radio group', '<div class="row"><label class="choice"><input type="radio" name="scope" checked>Local</label><label class="choice"><input type="radio" name="scope">All nodes</label></div>'],
    ['Select · optgroup', `<select class="field" aria-label="Sort by">${sortOptions}</select>`],
    ['Select · multiple', '<select class="field multi" multiple size="3" aria-label="Worlds"><option selected>Spawn</option><option>Lobby</option><option selected>Survival</option></select>'],
    ['Datalist', field('text', 'list="regions" placeholder="Choose region"') + '<datalist id="regions"><option>Paris</option><option>London</option></datalist>']
  ]],
  ['Native', [
    ['Date', field('date', 'value="2026-03-08"')],
    ['Time', field('time', 'value="17:45"')],
    ['Local date and time', field('datetime-local', 'value="2026-03-08T17:45"')],
    ['Week', field('week', 'value="2026-W10"')],
    ['Month', field('month', 'value="2026-03"')],
    ['Color', field('color', 'value="#3964c5"')],
    ['File', field('file', 'accept="image/*"')],
    ['Range and output', '<div class="row"><input type="range" id="volume" value="64" aria-label="Volume"><output for="volume" id="reading">64</output></div>'],
    ['Progress', '<progress value="62" max="100" aria-label="Installed">62%</progress>'],
    ['Meter', '<meter min="0" max="10" value="7" aria-label="Load">7 / 10</meter>'],
    ['Image input', `<input type="image" src="${picture}" alt="Choose mountains">`],
    ['Hidden value in a form', '<form><input type="hidden" name="owner" value="demo"><label>World <input type="text" value="Spawn" class="short"></label></form>']
  ]],
  ['Actions', [
    ['Primary action', '<button class="action">Create service</button>'],
    ['Secondary action', '<button class="action outline">Review changes</button>'],
    ['Disabled action', '<button class="action" disabled>Start service</button>'],
    ['Input button', '<input class="action" type="button" value="Recheck">'],
    ['Submit and reset', '<form class="row" id="trial"><input class="action" type="submit" value="Save"><input class="action outline" type="reset" value="Reset"><output id="saved"></output></form>'],
    ['Label · explicit association', '<div class="row"><label for="zone">Zone</label><input id="zone" class="short" value="West"></div>'],
    ['Fieldset and legend', '<fieldset><legend>Access</legend>' + control('checked', 'Allow guests') + '</fieldset>'],
    ['Details · collapsed', '<details><summary>Server logs</summary>Ready for connections</details>'],
    ['Details · expanded', '<details open><summary>Backups</summary>Last saved at 17:45</details>'],
    ['Open dialog', '<dialog open aria-label="Status">Server is ready.</dialog>'],
    ['Popover', '<button class="action" type="button" popovertarget="info">Show details</button><div id="info" popover>Local preview</div>'],
    ['Editable text', '<div contenteditable="true" class="editable" role="textbox" aria-label="Title">Edit this title</div>']
  ]],
  ['Type', [
    ['Heading scale', '<div class="headings"><h1>H1</h1><h2>H2</h2><h3>H3</h3><h4>H4</h4><h5>H5</h5><h6>H6</h6></div>'],
    ['Inline emphasis', '<p><strong>Strong</strong>, <em>emphasis</em>, <b>bold</b>, <i>italic</i><br><u>underlined</u> and <s>outdated</s></p>'],
    ['Highlight and edits', '<p><mark>Selected</mark> <del>old</del> <ins>updated</ins> <small>note</small></p>'],
    ['Inline code', '<p><code>status</code> <kbd>Ctrl</kbd> + <kbd>K</kbd> <samp>ready</samp> <var>n</var></p>'],
    ['Preformatted text', '<pre><code>network\\main\n  lobby     42ms</code></pre>'],
    ['Quotation', '<blockquote><q>Ready to join</q><br><cite>Operator log</cite></blockquote>'],
    ['Subscript and superscript', '<p>H<sub>2</sub>O · x<sup>2</sup> + y<sup>2</sup></p>'],
    ['Links and abbreviations', '<p><a href="#examples">Examples</a> · <abbr title="Central processing unit">CPU</abbr> <dfn>load</dfn></p>'],
    ['Bidirectional text', '<p><bdi>العربية</bdi> · <bdo dir="rtl">12345</bdo> · שלום</p>'],
    ['Ruby annotation', '<ruby>東京<rp>(</rp><rt>Tokyo</rt><rp>)</rp></ruby>'],
    ['Time and data', '<p><time datetime="17:45">17:45</time> · <data value="12">12 players</data></p>'],
    ['Clipping and ellipsis', '<p class="truncate">Longest proposed service name in this network</p>']
  ]],
  ['Structure', [
    ['Table · header and footer', '<table><caption>Lobby</caption><colgroup><col><col></colgroup><thead><tr><th>World</th><th>Online</th></tr></thead><tbody><tr><td>Central</td><td>12</td></tr></tbody><tfoot><tr><td>Total</td><td>12</td></tr></tfoot></table>'],
    ['Table · spans', '<table><tbody><tr><th colspan="2">Regions</th></tr><tr><td rowspan="2">Europe</td><td>West</td></tr><tr><td>North</td></tr></tbody></table>'],
    ['Ordered list', '<ol start="3"><li>Review plan</li><li>Start server</li></ol>'],
    ['Unordered list', '<ul><li>Lobby</li><li>Arena</li></ul>'],
    ['Definition list', '<dl><dt>Node</dt><dd>Local</dd><dt>State</dt><dd>Online</dd></dl>'],
    ['Menu', '<menu class="row"><li><button class="action">Start</button></li><li><button class="action outline">Inspect</button></li></menu>'],
    ['Article', '<article><header><strong>Workshop</strong></header><section>Ready to play</section><footer>12 online</footer></article>'],
    ['Aside and divider', '<aside>Service logs<hr>Connected</aside>'],
    ['Address', '<address>Network team<br><a href="mailto:ops@example.org">ops@example.org</a></address>'],
    ['Line breaks', '<p class="wrap">services/<wbr>survival/<wbr>primary<br>Ready</p>'],
    ['Template clone', '<template id="badge"><strong>Mirrored service</strong></template><div id="copy"></div>'],
    ['Scoped navigation', '<nav class="row" aria-label="Pages"><a href="#examples">First</a><a href="#examples">Next</a></nav>']
  ]],
  ['Media', [
    ['Inline SVG', art],
    ['Image · data URI', `<img alt="Mountain" src="${picture}">`],
    ['Picture and source', `<picture><source type="image/svg+xml" srcset="${picture}"><img alt="Valley" src="${picture}"></picture>`],
    ['Figure and caption', `<figure><img alt="Skyline" src="${picture}"><figcaption>North ridge</figcaption></figure>`],
    ['Canvas 2D', '<canvas width="144" height="72">Canvas not available</canvas>'],
    ['Video poster', `<video width="144" height="72" muted poster="${picture}"></video>`],
    ['Audio controls', '<audio controls preload="none" aria-label="No audio selected"></audio>'],
    ['Embedded document', '<iframe title="Local frame" srcdoc="<p style=\'color:#305fb9\'>Local content</p>"></iframe>'],
    ['Object · fallback', `<object width="144" height="72" type="image/svg+xml" data="${picture}">Mountain view</object>`],
    ['Image · cover', `<img class="cover" alt="Crop" src="${picture}">`],
    ['SVG stroke', '<svg width="180" height="64" viewBox="0 0 180 64"><path d="M5 48 Q35 5 80 38 T174 10" stroke="currentColor" fill="none" stroke-width="5" stroke-linecap="round"/></svg>'],
    ['CSS background image', `<div class="backdrop" style="background-image:url(${picture})"></div>`]
  ]],
  ['More', [
    ['Search landmark', '<search><label>Region <input type="search" class="short" value="West"></label></search>'],
    ['Heading group', '<hgroup><h3>Network</h3><p>Workshop</p></hgroup>'],
    ['CSS writing mode', '<div class="vertical">Network</div>'],
    ['Map and area', `<img src="${picture}" alt="Mountain" usemap="#trail"><map name="trail"><area shape="rect" coords="0,0,144,72" href="#examples" alt="Trail"></map>`],
    ['Embedded image', `<embed type="image/svg+xml" width="144" height="72" src="${picture}">`],
    ['MathML', '<math><msqrt><mi>x</mi><mo>+</mo><mn>9</mn></msqrt><mo>=</mo><mn>4</mn></math>'],
    ['Image fallback', '<img alt="Mountain unavailable" width="200" height="40">'],
    ['CSS columns', '<div class="columns">West<br>North<br>South<br>East</div>'],
    ['Responsive container', '<div class="box-query"><span>Compact view</span></div>'],
    ['Multiline clamp', '<div class="clamped">First line<br>Second line<br>Third line</div>'],
    ['Native button with icon', '<button class="action row"><svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true"><path stroke="currentColor" stroke-width="2" d="M2 8H14M8 2V14"/></svg>Add node</button>'],
    ['Nested group · disabled', '<fieldset disabled><legend>Locked</legend>' + control('checked', 'Join automatically') + '</fieldset>']
  ]],
  ['Layout', [
    ['Grid · fractions', '<div class="grid"><span>1</span><span>2</span><span>3</span></div>'],
    ['Flex · alignment', '<div class="row spread"><strong>West</strong><small>17 ms</small><span>Online</span></div>'],
    ['Grid · spanning', '<div class="grid span"><span>Overview</span><span>Log</span><span>CPU</span><span>RAM</span><span>Disk</span></div>'],
    ['Flex · wrap', '<div class="row tags"><span>Lobby</span><span>Arena</span><span>Creative</span></div>'],
    ['Auto margins', '<div class="block centered">Centered</div>'],
    ['Absolute positioning', '<div class="block pin">World <span>3</span></div>'],
    ['Overflow · scroll', '<div class="scroll">North<br>West<br>East<br>South<br>Central</div>'],
    ['Float and text flow', '<p><span class="float">A</span>Connections arrive on two different nodes across the network.</p>'],
    ['Aspect ratio', '<div class="block ratio">16 / 9</div>'],
    ['Logical properties', '<div class="block logical" dir="rtl">Right to left</div>'],
    ['Calc and clamp', '<div class="block calc">Scaled</div>'],
    ['Nested variables', '<div class="block theme"><span>Local theme</span></div>']
  ]],
  ['Paint', [
    ['Corner radii', '<div class="block corners">Asymmetric</div>'],
    ['Border sides', '<div class="block sides">Four edges</div>'],
    ['Outline offset', '<div class="block ring">Focus ring</div>'],
    ['Layered shadow', '<div class="block shadow">Elevation</div>'],
    ['Inset shadow', '<div class="block inset">Inset</div>'],
    ['Linear gradient', '<div class="block linear"></div>'],
    ['Radial gradient', '<div class="block radial"></div>'],
    ['Clip path', '<div class="block clip"></div>'],
    ['Transform', '<div class="block tilt">Rotated</div>'],
    ['Generated content', '<div class="block pseudo">Connected</div>'],
    ['Opacity', '<div class="block translucent">50 percent</div>'],
    ['Filter', '<div class="block filter">Desaturated</div>']
  ]]
]

const categories = document.getElementById('categories')
const examples = document.getElementById('examples')
function show(index) {
  const cases = suites[index][1]
  document.getElementById('count').textContent = 'Group ' + (index + 1) + ' of ' + suites.length + ' · ' + cases.length + ' examples'
  const buttons = categories.querySelectorAll('button')
  for (let i = 0; i < buttons.length; i++) buttons[i].setAttribute('aria-pressed', String(i === index))
  examples.innerHTML = cases.map(([name, html]) =>
    `<section class="sample"><h2>${name}</h2><div class="example">${html}</div></section>`
  ).join('')
  const mixed = document.getElementById('mixed')
  if (mixed) mixed.indeterminate = true
  const volume = document.getElementById('volume')
  if (volume) volume.oninput = () => { document.getElementById('reading').textContent = volume.value }
  const trial = document.getElementById('trial')
  if (trial) {
    trial.onsubmit = event => {
      event.preventDefault()
      document.getElementById('saved').textContent = 'Saved'
    }
    trial.onreset = () => { document.getElementById('saved').textContent = '' }
  }
  const badge = document.getElementById('badge')
  if (badge && badge.content) document.getElementById('copy').appendChild(badge.content.cloneNode(true))
  const canvas = examples.querySelector('canvas')
  if (canvas && canvas.getContext) {
    const context = canvas.getContext('2d')
    if (context) {
      context.fillStyle = '#317b74'
      context.fillRect(0, 0, 144, 72)
      context.fillStyle = '#fbbe46'
      context.fillRect(76, 16, 40, 40)
    }
  }
}
suites.forEach(([name], index) => {
  const button = document.createElement('button')
  button.textContent = name
  button.addEventListener('click', () => show(index))
  categories.appendChild(button)
})
show(0)
