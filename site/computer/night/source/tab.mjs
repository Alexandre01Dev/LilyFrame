// One page of the hidden Chrome (9333), for the tools of this folder.
export async function tab({ width, height, dots = 1 }) {
  const made = await (await fetch('http://127.0.0.1:9333/json/new?about:blank', { method: 'PUT' })).json(), ws = new WebSocket(made.webSocketDebuggerUrl); await new Promise(r => ws.onopen = r)
  let id = 0; const wait = new Map(); ws.onmessage = e => { const m = JSON.parse(e.data); wait.get(m.id)?.(m); wait.delete(m.id) }
  const say = (method, params = {}) => new Promise(r => { wait.set(++id, r); ws.send(JSON.stringify({ id, method, params })) }), end = () => fetch('http://127.0.0.1:9333/json/close/' + made.id)
  for (const s of ['SIGTERM', 'SIGINT']) process.on(s, () => end().finally(() => process.exit(1)))
  await say('Emulation.setFocusEmulationEnabled', { enabled: true }); await say('Page.enable'); await say('Page.setWebLifecycleState', { state: 'active' }); await say('Network.enable'); await say('Network.setCacheDisabled', { cacheDisabled: true }); await say('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: dots, mobile: false })
  return {
    say, size: (width, height, dots = 1) => say('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: dots, mobile: false }),
    async open(url, ms) { await say('Page.navigate', { url }); await new Promise(r => setTimeout(r, ms)) },
    async run(code) { const { result, error } = await say('Runtime.evaluate', { expression: `(async()=>{${code}})()`, awaitPromise: true, returnByValue: true }); if (error || result.exceptionDetails) { console.log(error ?? result.exceptionDetails.exception?.description); await end(); process.exit(1) } return result.result.value },
    async close() { await end(); process.exit(0) },
  }
}
