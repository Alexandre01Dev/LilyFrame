// The test one can change, from its own folder. Without it, the page keeps its text and its tables.
const here = document.querySelector('.driver-here')
try {
  const [{ driver }, { EXAMPLES }] = await Promise.all([import('../../driver/driver.js'), import('../../driver/strings.js')])
  const ours = ['form', 'words', 'list'].filter(name => name in EXAMPLES) // none of these names: then the driver shows its own
  driver(here, { lang: document.documentElement.lang, ...(ours.length && { example: ours[0], examples: ours }) })
}
catch (fault) { console.warn('the driver is not there', fault); const part = document.querySelector('#here'); part.nextElementSibling.remove(); here.parentElement.remove(); part.remove() }
