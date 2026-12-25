import sys,re
def read(p):
    d={}
    for l in open(p,errors='replace'):
        f=l.rstrip('\n').split('\t')
        if len(f)==5 and f[0].strip().isdigit(): d[int(f[0])]=f[1:]
    return d
a,b=read(sys.argv[1]),read(sys.argv[2]); same=0
def near(x,y):
    n=re.compile(r'-?\d*\.?\d+(?:e-?\d+)?'); p,q=n.findall(x),n.findall(y)
    return n.sub('#',x)==n.sub('#',y) and len(p)==len(q) and all(abs(float(u)-float(v))<=max(.02,abs(float(u))*1e-3) for u,v in zip(p,q))
for i in sorted(a):
    y=b.get(i,['','','','(none)'])[3]
    if near(a[i][3],y): same+=1
    else: print(i,a[i][0],'|',a[i][1],'->',a[i][2],'\n    chromium',a[i][3],'\n    ours    ',y)
print(same,'same of',len(a))
