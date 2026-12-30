"""Run on the generated LilyFrame site after tools/publish.mjs."""
from pathlib import Path
import re,sys,shutil
base=Path(__file__).resolve().parent
lily=Path(sys.argv[1]).resolve()
assert (lily/'home/index.html').is_file()
urls={'Froglet':'https://discord.gg/HMxDXytrRe','LilyFrame':'https://discord.gg/3Apmm6ZGmP'}
messages={'fr':'Rejoindre {p} sur Discord','en':'Join {p} on Discord','es':'Únete a {p} en Discord','pt-BR':'Entre no Discord de {p}','de':'{p} auf Discord beitreten','ru':'Присоединиться к {p} в Discord','zh-Hans':'加入 {p} 的 Discord 社区','ja':'{p} の Discord に参加する','ko':'{p} Discord 참여하기','ar':'انضم إلى {p} على Discord'}
style="""a.community-icon{display:inline-flex!important;align-items:center;justify-content:center;flex:0 0 40px;inline-size:40px;block-size:40px;color:inherit;border-radius:12px;transition:background .16s,color .16s;text-decoration:none}
a.community-icon::before{content:"";display:block;width:23px;height:23px;background:currentColor;mask:url(/discord.svg) center/contain no-repeat;-webkit-mask:url(/discord.svg) center/contain no-repeat}
a.community-icon:hover,a.community-icon:focus-visible{color:white;background:#4752c4}
a.community-icon:focus-visible,a.community-text:focus-visible{outline:3px solid #8791ff;outline-offset:3px}
a.community-text{text-decoration:underline;text-underline-offset:.2em;color:inherit}
@media (prefers-reduced-motion:reduce){a.community-icon{transition:none}}
"""
lstyle="""header.nav>a.community-icon,[data-nav]>a.community-icon{margin-left:-14px;color:#cfe3e0}
header.nav>a.community-icon:hover,[data-nav]>a.community-icon:hover{color:white}
@media(min-width:1121px) and (max-width:1460px){header.nav,[data-nav]{gap:18px!important}header.nav>nav,[data-nav]>nav{gap:16px!important}header.nav>a.community-icon,[data-nav]>a.community-icon{margin-left:0}}
@media(max-width:1390px){header.nav .nav-logo small,[data-nav]>a:first-child small{display:none}}
@media(max-width:1120px){header.nav>a.community-icon,[data-nav]>a.community-icon{margin-left:-8px}}
@media(max-width:480px){header.nav .nav-logo small{display:none}header.nav,[data-nav]{gap:10px!important}header.nav>a.community-icon,[data-nav]>a.community-icon{margin-left:0}}
@media(max-width:390px){header.nav,[data-nav]{padding-left:12px!important;padding-right:10px!important;gap:6px!important}header.nav .nav-menu,[data-nav] [data-menu]{padding-inline:10px!important}}
.site-bar>a.community-icon{margin-left:10px}
@media(max-width:550px){.site-bar>a.community-icon{margin-left:2px}}
"""
def anchors(product,lang):
    label=messages.get(lang,messages['en']).format(p=product)
    dest='href="'+urls[product]+'" target="_blank" rel="noopener noreferrer"'
    icon='<a class="community-icon" '+dest+' title="'+label+'" aria-label="'+label+'"></a>'
    words='<a class="community-text" '+dest+'>'+label+'</a>'
    return icon,words
def replace1(s,what,by):
    if what not in s:raise ValueError(what)
    return s.replace(what,by,1)
def patch(path,fn):
    data=path.read_text()
    out=fn(data)
    if out!=data:path.write_text(out)
def docs(f,product):
    s=f.read_text()
    if '<header class="site-bar">' not in s:return 0
    if 'class="community-icon"' in s:return 1
    lang=re.search(r'<html[^>]+lang="([^"]+)"',s)[1]
    icon,words=anchors(product,lang)
    s=replace1(s,'</head>','<link rel="stylesheet" href="/community.css"></head>')
    s=replace1(s,'</header>',icon+'</header>')
    s=replace1(s,'<p class="by">','<p>'+words+'</p><p class="by">')
    f.write_text(s)
    return 1
root,product,extra=lily,"LilyFrame",lstyle
shutil.copyfile(base/'discord.svg',root/'discord.svg')
(root/'community.css').write_text(style+extra)
folder=root/'docs'
count=sum(docs(f,product) for f in folder.rglob('*.html'))
print(product,count,'en-têtes et pieds de page')
for f in (folder/'shared').glob('froglet-*/frog.js'):
    patch(f,lambda s:s.replace('http://192.168.0.81:8790','https://frogpkg.com'))

def dynamic(idx):
    return "${lang === 'fr' ? '"+anchors('LilyFrame','fr')[idx]+"' : '"+anchors('LilyFrame','en')[idx]+"'}"
def navjs(s):
    if 'community-icon' in s:return s
    s=replace1(s,'  <div class="nav-sheet"', '  '+dynamic(0)+'\n  <div class="nav-sheet"')
    return replace1(s,'<p>${t.say}</p>','<p>${t.say}</p><p>'+dynamic(1)+'</p>')
def homejs(s):
    if 'community-text' in s:return s
    return replace1(s,'<p class="by">','<p>'+dynamic(1)+'</p><p class="by">')
def topjs(s):
    if 'community-icon' in s:return s
    return s+'\nconst lang = document.documentElement.lang\n'+'document.querySelector("header[data-nav]")?.insertAdjacentHTML("beforeend", `'+dynamic(0)+'`)\n'
patch(lily/'nav/nav.js',navjs)
patch(lily/'home/home.js',homejs)
patch(lily/'home/top/top.js',topjs)
for f in lily.rglob('*.html'):
    if 'docs' in f.relative_to(lily).parts:continue
    s=f.read_text()
    if '</head>' in s and '/community.css' not in s and ('class="nav"' in s or 'id="bar"' in s or 'nav/nav.css' in s):
        f.write_text(replace1(s,'</head>','<link rel="stylesheet" href="/community.css"></head>'))
# Les pages filles de la documentation renvoient à la page d'ensemble, un niveau au-dessus.
for lang in ('fr','en'):
    section=lily/'docs'/lang/'reference'/'host'
    assert section.with_suffix('.html').is_file()
    for f in section.glob('*.html'):
        patch(f,lambda s:s.replace('href=".html"', 'href="../host.html"'))
    for f in section.glob('*.md'):
        patch(f,lambda s:s.replace('](.html)','](../host.html)'))
patch(lily/'design/web/app/source/index.html',lambda s:s.replace('href="look.css"', 'href="../look.css"'))
redirect='/documentation/embed/ /docs/en/embed/ 301'
patch(lily/'_redirects',lambda s:s if redirect in s else s.rstrip()+'\n'+redirect+'\n')
