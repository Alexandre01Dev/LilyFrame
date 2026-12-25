import sys,re
def load(p):
    d={}
    for l in open(p,errors='replace'):
        l=re.sub(r'^\s*(ACT [\d.]+ )?','',l.rstrip('\n'))
        f=l.split('\t')
        if len(f)>=2: d[f[0]]=f[1:]
    return d
a,b=load(sys.argv[1]),load(sys.argv[2])
common=[k for k in a if k in b]; bad=[k for k in common if a[k]!=b[k]]
print(sys.argv[2].split('/')[-2],len(a),'names,',len(common),'read,',len(common)-len(bad),'same')
for k in bad[:int(sys.argv[3])]: print('  ',k,'C',a[k],'| U',b[k])
