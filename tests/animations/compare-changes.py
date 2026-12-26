import re,sys
def load(p):
    d={}
    for l in open(p,errors='replace'):
        l=re.sub(r'^\s*(ACT [\d.]+ )?','',l.rstrip('\n')); f=l.split('\t')
        if f[0].isdigit(): d[f[0]]=f[1:]
    return d
a,b=load(sys.argv[1]),load(sys.argv[2])
v=sum(a[k][3:]==b.get(k,[])[3:] for k in a); n=sum(a[k][1:3]==b.get(k,[])[1:3] for k in a)
print(len(a),'cases; values same',v,'; same transitions',n)
for k in a:
    if a[k]!=b.get(k): print(' ',k,a[k],'|',b.get(k,[])[1:])
