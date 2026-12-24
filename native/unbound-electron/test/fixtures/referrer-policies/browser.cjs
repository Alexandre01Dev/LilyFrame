'use strict';
// The preload of the windows that send their pages elsewhere themselves, as a browser's does (Unbound's
// tools/browser/live/preload.cjs): the engine says which form goes (`lilyframe:form`), the preload what it sends and where.
const { ipcRenderer } = require('electron');

addEventListener('lilyframe:form', (event) => {
  if (!event.isTrusted) return;
  const { form } = event.detail;
  const noreferrer = /(^|\s)noreferrer(\s|$)/i.test(form.getAttribute('rel') || '');
  ipcRenderer.send('form', { url: form.action, post: form.method === 'post', noreferrer });
}, true);
