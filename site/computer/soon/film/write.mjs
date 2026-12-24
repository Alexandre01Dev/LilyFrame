// Writes en.html and fr.html from film.js, after a change in it: node write.mjs
import { writeFileSync } from 'node:fs'
import { main, words } from './film.js'

const title = { en: 'Saturday’s invitation', fr: 'L’invitation de samedi' }
for (const lang of ['en', 'fr']) writeFileSync(new URL(lang + '.html', import.meta.url), `<!doctype html>
<html lang="${lang}">
<meta charset="utf-8">
<meta name="viewport" content="width=device-width">
<title>${title[lang]}</title>
<link rel="stylesheet" href="film.css">

<main style="background: ${words[lang].cloth}">${main(words[lang])}
</main>
`)
