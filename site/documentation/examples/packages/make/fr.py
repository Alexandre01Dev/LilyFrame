import sys,os,shutil,subprocess
def fr(ex, name, pairs):
    s=open(f'{ex}/notes/{name}').read()
    for a,b in pairs:
        assert a in s, (ex,name,a)
        s=s.replace(a,b)
    os.makedirs(os.path.dirname(f'{ex}/notes.fr/{name}'),exist_ok=True)
    open(f'{ex}/notes.fr/{name}','w').write(s)
fr('graphic','index.html',[('lang="en"','lang="fr"'),('<title>Pond</title>','<title>Mare</title>'),('A pond with two water lily leaves','Une mare et deux feuilles de nénuphar')])
fr('shader','index.html',[('lang="en"','lang="fr"'),('<title>Rain</title>','<title>Pluie</title>'),('Rain drops making rings on a pond','Des gouttes de pluie font des ronds sur une mare'),('>Drizzle<','>Bruine<'),('>Rain</button>','>Pluie</button>'),('>Storm<','>Orage<')])
fr('willow','main.fletx',[("A small frog on a water lily leaf, seen at an angle","Une petite grenouille sur une feuille de nénuphar"),("This browser has no WebGL2.","Ce navigateur n’a pas WebGL2.")])
fr('router','main.fletx',[('<h1>Notebook</h1>','<h1>Carnet</h1>'),('Open a note, or read the help.','Ouvrez une note, ou lisez l’aide.'),('<h1>Notes</h1>','<h1>Notes</h1>'),('>The pond<','>La mare<'),('>Lily pads,\n                in big letters<','>Les nénuphars,\n                en grand<'),('<h1>Note {id}</h1>','<h1>Note {id}</h1>'),('Nine pads, shared in three.','Neuf feuilles, partagées en trois.'),('>Back<','>Retour<'),('<h1>Help</h1>','<h1>Aide</h1>'),('"contents"','"sommaire"'),('Page: ','Page : '),('<h1>Who is there?</h1>','<h1>Qui est là ?</h1>'),('>I am Lily<','>Je suis Lily<'),('<h1>Nothing here</h1>','<h1>Rien ici</h1>'),('No page at {currentPath()}.','Aucune page à {currentPath()}.'),('>Home<','>Accueil<'),('>Help<','>Aide<'),('>Lost link<','>Lien perdu<')])
fr('workspace','main.fletx',[('title: "Notes"','title: "Notes"'),('"The page"','"La page"'),('"History"','"Historique"'),('names.join(" and ")','names.join(" et ")'),('Drop here: {zone}','Posez ici : {zone}'),('I own this notebook','Ce carnet est à moi')])
fr('app','app.flet',[('locales = ["en", "fr"];','locales = ["fr", "en"];')])
