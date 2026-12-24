import sys,re
def load(p):
    K={};V={}
    for l in open(p,errors='replace'):
        l=l.rstrip('\n').lstrip()
        f=l.split('\t')
        if f[0]=='K': K[f[1]]=f[2:]
        elif f[0] in 'VB' and len(f)>=5: V[(f[1],f[2],f[3])]=f[4]
    return K,V
num=re.compile(r'-?\d+\.?\d*(?:e-?\d+)?')
def same(a,b):
    if a==b: return True
    if num.sub('#',a)!=num.sub('#',b): return False
    return all(abs(float(x)-float(y))<=max(0.02*max(abs(float(x)),abs(float(y))),0.6 if abs(float(x))>2 else 0.02) for x,y in zip(num.findall(a),num.findall(b)))
ka,va=load(sys.argv[1]); kb,vb=load(sys.argv[2]); show=int(sys.argv[3]) if len(sys.argv)>3 else 12
both=set(ka)&set(kb)
print(f"animations: Chromium {len(ka)}, ours {len(kb)}, both {len(both)}")
common=[k for k in va if k in vb]; bad=[k for k in common if not same(va[k],vb[k])]
print(f"values: {len(common)} compared, {len(common)-len(bad)} same")
seen={}
for k in bad: seen.setdefault((k[0].split('|')[1],k[2]),[]).append(k)
for (n,p),l in sorted(seen.items(),key=lambda x:-len(x[1]))[:show]:
    k=l[0]; print(f"  {len(l)}x {n} {p} @{k[1]}: C {va[k][:110]} | U {vb[k][:110]}   [{k[0][-60:]}]")
for name,a,b in (("only Chromium",ka,kb),("only ours",kb,ka)):
    o=[k for k in a if k not in b]
    g={}
    for k in o: g.setdefault(tuple(k.split('|')[:2])+(a[k][0],),[]).append(k)
    for t,l in sorted(g.items(),key=lambda x:-len(x[1]))[:show]: print(f"  {name}: {len(l)}x {t} {l[0].split('|')[2][-70:]}")
t=[k for k in both if ka[k][1:6]!=kb[k][1:6]]
for k in t[:show]: print("  timing:",k[:80],ka[k][1:6],kb[k][1:6])
