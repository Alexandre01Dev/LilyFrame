import os,shutil,subprocess,json
site=os.path.abspath(os.path.join(os.path.dirname(__file__),'..','..','..'))
skip=shutil.ignore_patterns('.frog','frog.lock','native','gen','notes','pond.bmp','card','*.bin','.DS_Store','gen_app.flet')
def files(src,dst):
    if os.path.exists(dst): shutil.rmtree(dst)
    def ig(d,names):
        out=[n for n in names if n in ('.frog','frog.lock','native','gen','pond.bmp','card','.DS_Store') or (d==src and n=='notes') or n.endswith(('.dSYM','.c','.o'))]
        return out
    shutil.copytree(src,dst,ignore=ig)
spec={
 'graphic':('packages/graphic','notes','notes','index.html',420,['main.flet','pond.dew','index.html','project.pad']),
 'shader':('packages/shader','notes','notes','index.html',420,['rain.dew','main.flet','index.html','project.pad']),
 'willow':('packages/willow','notes','notes/main.fletx','main.html',460,['main.fletx','scene.css','project.pad']),
 'router':('packages/router','notes','notes/main.fletx','main.html',272,['main.fletx','notes.css','project.pad']),
 'workspace':('packages/workspace','notes','notes/main.fletx','main.html',374,['main.fletx','notes.css','project.pad']),
 'app':('packages/app','notes','src/main.fletx','main.html',520,['app.flet','src/screens.fletx','src/rules.flet','src/main.fletx','src/app.css','src/notes.css','project.pad']),
}
for name,(pid,folder,entry,page,height,order) in spec.items():
    own=f'{site}/examples/{pid}'
    os.makedirs(own+'/froglet',exist_ok=True)
    files(f'{name}/notes', own+'/froglet/notes')
    fr=os.path.exists(f'{name}/notes.fr')
    if fr:
        if os.path.exists(own+'/froglet/notes.fr'): shutil.rmtree(own+'/froglet/notes.fr')
        shutil.copytree(f'{name}/notes.fr', own+'/froglet/notes.fr')
    for lang in ['']+(['.fr'] if fr else []):
        work=f'{name}/build{lang}'
        if os.path.exists(work): shutil.rmtree(work)
        os.makedirs(work)
        os.symlink('../LilyFrame',f'{work}/LilyFrame')
        files(f'{name}/notes',f'{work}/notes')
        if lang: shutil.copytree(f'{name}/notes.fr',f'{work}/notes',dirs_exist_ok=True)
        frog=site+'/frog'
        if name=='app':
            cwd=f'{work}/notes'
            subprocess.run(['nice','-n','15',os.path.expanduser('~/.frog/bin/frog'),'install','--allow-capability','fs'],cwd=cwd,capture_output=True)
            r=subprocess.run(['nice','-n','15',os.path.expanduser('~/.frog/bin/frog'),'x','lily','gen'],cwd=cwd,capture_output=True,text=True)
            print(name,lang,r.stdout.strip()[-200:],r.stderr.strip()[-300:])
            v=open(cwd+"/src/gen/view.fletx").read()
            assert "    installHistory(appStack());\n" in v
            open(cwd+"/src/gen/view.fletx","w").write(v.replace("    installHistory(appStack());\n",""))
            args=['build','--target','web','src/main.fletx','-o','../out']
        else:
            cwd=work
            args=['build','--target','web',entry,'-o','out']
        r=subprocess.run(['nice','-n','15',frog]+args,cwd=cwd,capture_output=True,text=True)
        if r.returncode: print(name,lang,r.stdout+r.stderr); continue
        dst=f'{own}/froglet/out{lang}'
        if os.path.exists(dst): shutil.rmtree(dst)
        shutil.copytree(f'{work}/out',dst)
        print(name,lang,'built',os.listdir(dst))
    meta={"id":pid,"folder":folder,"order":order,"window":{"from":"out","page":page,"height":height,**({} if name=="router" else {"under":True})}}
    build='frog build --target web '+(entry)+' -o out'
    if name=='app':
        meta["run"]={"froglet":"cd notes\nfrog install --allow-capability fs\nfrog x lily gen\nfrog build --target web src/main.fletx -o out\nfroglight --site out --page main.html --size 900x560"}
    else:
        meta["run"]={"froglet":build+'\nfroglight --site out'+('' if page=='index.html' else ' --page '+page)+' --size 720x460'}
    json.dump(meta,open(own+'/example.json','w'),indent=4)
# webgl and angle: a program, no window
for name,pid,order in (('webgl','packages/webgl',['main.flet','project.pad']),('angle','packages/angle',['main.flet','project.pad'])):
    own=f'{site}/examples/{pid}'
    os.makedirs(own+'/froglet',exist_ok=True); os.makedirs(own+'/output',exist_ok=True)
    files(f'{name}/notes', own+'/froglet/notes')
    for f in ('notes','card'):
        p=f'{own}/froglet/notes/{f}'
        if os.path.isfile(p): os.remove(p)
    run = "cd notes\nfrog install --allow-capability ffi\nfrog build --native main.flet -o "+('pond\n./pond' if name=='webgl' else 'card\n./card')
    json.dump({"id":pid,"folder":"notes","order":order,"run":{"froglet":run,"on":"macOS"}},open(own+'/example.json','w'),indent=4)
shutil.copy('webgl/pond.png',site+'/examples/packages/webgl/output/pond.png')
shutil.copy('angle/out.txt',site+'/examples/packages/angle/output/card.txt')
