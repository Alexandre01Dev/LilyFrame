// The test one can change, from its own folder. Without it, the page keeps its text and its tables.
const here = document.querySelector('.driver-here')
try { const { driver } = await import('../driver/driver.js'); driver(here, { lang: document.documentElement.lang, example: 'form', examples: ['form', 'words', 'list'] }) }
catch (fault) { console.warn('the driver is not there', fault); const part = document.querySelector('#here'); part.nextElementSibling.remove(); here.parentElement.remove(); part.remove() }
