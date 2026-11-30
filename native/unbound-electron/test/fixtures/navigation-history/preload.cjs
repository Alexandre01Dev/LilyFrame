// The page says it ran, and where it is (test/navigation-history.test.cjs).
const { ipcRenderer } = require('electron');
window.addEventListener('DOMContentLoaded', () => ipcRenderer.send('seen', { href: location.href, title: document.title }));
