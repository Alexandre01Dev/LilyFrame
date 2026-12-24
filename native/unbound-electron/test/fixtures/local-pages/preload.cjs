'use strict';
require('electron').contextBridge.exposeInMainWorld('given', { by: 'the preload' });
