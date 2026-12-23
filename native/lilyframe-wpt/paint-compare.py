"""The boxes some WPT pages paint, ours against Chromium's (Python 3 alone, macOS or Linux):

  python3 paint-compare.py --wpt <checkout> --chromium <chrome-headless-shell> --bench <lilyframe-wpt> --folder css/css-anchor-position --filter position-visibility

Chromium runs a page's scripts and gives its screenshot (800 x 600); the document as they left it, scrolled the same, is then
drawn by `lilyframe-wpt paint`. The colours of the boxes alone are compared: text is made transparent in both, pictures,
scroll bars and rounded corners are not judged, nor a page's reference file. A page is the same when at most 20 pixels, or
one in 200 of those painted, differ by more than 40 in a channel. The copy of each document lies beside its page in the
checkout (`zz-<page>`) while it is drawn."""
import argparse, base64, functools, glob, http.server, json, os, queue, struct, subprocess, tempfile, threading, time, zlib
p=argparse.ArgumentParser(); [p.add_argument('--'+a,required=True) for a in ('wpt','chromium','bench','folder')]; p.add_argument('--filter',default='')
opt=p.parse_args(); WPT=os.path.abspath(opt.wpt)+'/'; D=opt.folder.strip('/')+'/'; OUT=tempfile.mkdtemp()

class Page:
    def __init__(self, url, w=800, h=600):
        exe=opt.chromium
        r1,w1=os.pipe(); r2,w2=os.pipe()
        def pre(): os.dup2(r1,13); os.dup2(w2,14); os.dup2(13,3); os.dup2(14,4)
        self.p=subprocess.Popen([exe,'--remote-debugging-pipe',f'--window-size={w},{h}','about:blank'],preexec_fn=pre,close_fds=False,stderr=subprocess.DEVNULL,stdout=subprocess.DEVNULL)
        os.close(r1); os.close(w2); self.w=os.fdopen(w1,'wb',0); self.r=os.fdopen(r2,'rb',0); self.q=queue.Queue(); self.id=0
        threading.Thread(target=self._read,daemon=True).start()
        t=[t for t in self.call('Target.getTargets')['targetInfos'] if t['type']=='page'][0]['targetId']; self.s=None
        self.s=self.call('Target.attachToTarget',targetId=t,flatten=True)['sessionId']
        self.call('Page.enable'); self.call('Page.navigate',url=url); time.sleep(1)
    def _read(self):
        b=b''
        while True:
            c=self.r.read(65536)
            if not c: return
            b+=c
            while b'\0' in b:
                m,b=b.split(b'\0',1); m=json.loads(m)
                if 'id' in m: self.q.put(m)
    def send(self,method,**k):
        self.id+=1; m=dict(id=self.id,method=method,params=k)
        if getattr(self,'s',None): m['sessionId']=self.s
        self.w.write(json.dumps(m).encode()+b'\0'); return self.id
    def call(self,method,**k):
        i=self.send(method,**k)
        while True:
            m=self.q.get(timeout=20)
            if m['id']==i:
                if 'error' in m: raise Exception(m['error'])
                return m['result']
    def js(self,e): return self.call('Runtime.evaluate',expression=e,awaitPromise=True,returnByValue=True)['result'].get('value')
    def close(self): self.p.terminate(); self.p.wait()

class Q(http.server.SimpleHTTPRequestHandler):
    def log_message(self,*a): pass
srv=http.server.ThreadingHTTPServer(('127.0.0.1',0),functools.partial(Q,directory=WPT)); threading.Thread(target=srv.serve_forever,daemon=True).start()
base='http://127.0.0.1:%d/'%srv.server_port
def png(b):
    i,d=8,b''
    while i<len(b):
        n,t=struct.unpack('>I4s',b[i:i+8]); c=b[i+8:i+8+n]; i+=12+n
        if t==b'IHDR': w,h,_,ct=struct.unpack('>IIBB',c[:10])
        if t==b'IDAT': d+=c
    k={2:3,6:4}[ct]; r=zlib.decompress(d); s=w*k; out=bytearray(); p=bytearray(s)
    for y in range(h):
        f=r[y*(s+1)]; l=bytearray(r[y*(s+1)+1:(y+1)*(s+1)])
        for x in range(s):
            a=l[x-k] if x>=k else 0; u=p[x]; q=p[x-k] if x>=k else 0
            if f==1: l[x]=(l[x]+a)&255
            elif f==2: l[x]=(l[x]+u)&255
            elif f==3: l[x]=(l[x]+(a+u)//2)&255
            elif f==4:
                e=a+u-q; da,du,dq=abs(e-a),abs(e-u),abs(e-q); l[x]=(l[x]+(a if da<=du and da<=dq else u if du<=dq else q))&255
        p=l
        for x in range(w): out+=l[x*k:x*k+3]
    return w,h,bytes(out)
SER='''(()=>{const st=document.createElement('style');st.textContent='*,*::before,*::after,*::marker{color:transparent!important}';document.documentElement.append(st);
const sc=[];let i=0;const all=[...document.querySelectorAll('*')];const de=document.scrollingElement;
if(de.scrollTop||de.scrollLeft)sc.push(['@',de.scrollLeft,de.scrollTop]);
for(const e of all){if(e===de||e===document.body||e===document.documentElement)continue;if(e.scrollTop||e.scrollLeft){if(!e.id)e.id='sc'+(i++);sc.push([e.id,e.scrollLeft,e.scrollTop])}}
const top=all.filter(e=>e.matches(':popover-open,dialog:modal')).length, sh=all.filter(e=>e.shadowRoot).length;
const c=document.documentElement.cloneNode(true);c.querySelectorAll('script').forEach(s=>s.remove());
return JSON.stringify({html:(document.compatMode==='BackCompat'?'':'<!DOCTYPE html>')+c.outerHTML,sc,top,sh,wait:document.documentElement.className})})()'''
tot=[0,0]
for f in sorted(glob.glob(WPT+D+'*%s*.html'%opt.filter)):
    n=os.path.basename(f)
    if n.endswith('-ref.html') or n.startswith('zz-'): continue
    c=Page(base+D+n,w=800,h=600)
    time.sleep(.3); c.js('document.documentElement.dispatchEvent(new Event("TestRendered",{bubbles:true}))&&1')
    for _ in range(20):
        if 'reftest-wait' not in c.js('document.documentElement.className'): break
        time.sleep(.2)
    time.sleep(.3); s=json.loads(c.js(SER)); time.sleep(.3)
    w,h,a=png(base64.b64decode(c.call('Page.captureScreenshot',format='png')['data'])); c.p.terminate()
    tmp=WPT+D+'zz-'+n; ppm=os.path.join(OUT,'page.ppm')
    try:
        open(tmp,'w').write(s['html'])
        r=subprocess.run([opt.bench,'paint','--wpt',WPT,'--page',D+'zz-'+n,'--out',ppm]+['%s=%s,%s'%tuple(x) for x in s['sc']],capture_output=True,text=True)
    finally: os.remove(tmp)
    note=' '.join(x for x in r.stderr.split('\n') if x)[-160:]
    if r.returncode: print('ERROR',n,note); continue
    b=open(ppm,'rb').read().split(b'255\n',1)[1]
    diff=[i for i in range(w*h) if max(abs(a[3*i+k]-b[3*i+k]) for k in range(3))>40]
    ink=sum(1 for i in range(w*h) if a[3*i:3*i+3]!=b'\xff\xff\xff')
    ok=len(diff)<=max(20,ink//200); tot[0 if ok else 1]+=1
    box=[min(i%w for i in diff),min(i//w for i in diff),max(i%w for i in diff),max(i//w for i in diff)] if diff else ''
    ex=[tuple(a[3*diff[0]:3*diff[0]+3]),tuple(b[3*diff[0]:3*diff[0]+3])] if diff else ''
    print('same  ' if ok else 'DIFFER',n,'ink',ink,'diff',len(diff),box if not ok else '',ex if not ok else '','scroll',s['sc'],'top-layer' if s['top'] else '','shadow' if s['sh'] else '','WAIT' if 'reftest-wait' in s['wait'] else '',note)
print('same',tot[0],'differ',tot[1])
