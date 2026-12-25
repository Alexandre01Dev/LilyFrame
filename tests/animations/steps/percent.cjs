module.exports = async ({ run, sleep, say }) => {
  const read = `return JSON.stringify([...document.querySelectorAll('i')].map(e=>{const b=e.getBoundingClientRect(),c=getComputedStyle(e);return [e.id,+b.x.toFixed(2),+b.width.toFixed(2),c.width,c.marginLeft,c.paddingLeft,c.left]}))`;
  await sleep(800); say('REST ' + await run(read));
  say('JS ' + await run(`const a=js.animate([{width:'0%'},{width:'50%'}],{duration:10000}),b=js2.animate([{marginLeft:'0%'},{marginLeft:'50%'}],{duration:10000});a.pause();b.pause();a.currentTime=b.currentTime=3000;` + read));
  await sleep(500); say('JS later ' + await run(read));
};
