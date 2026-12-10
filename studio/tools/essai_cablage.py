# Écrit studio/src/cablage_essai.flet : le jeu d'essai du Câblage, lignes relues dans le code du Studio.
# Depuis studio/ : py tools/essai_cablage.py .  (à relancer quand cablage_test dit qu'une ligne a bougé)
import json, re, sys
root = sys.argv[1]
N = [  # id, lane, label, kind, file, motif, spec
 ("e-modes","spec","Modes tirés des plugins","element","","",""),
 ("e-selection","spec","Sélection partagée","element","","",""),
 ("e-themes","spec","Thèmes Nuit et Neutre","element","","",""),
 ("e-messages","spec","Messages des modules","element","","",""),
 ("e-cablage","spec","Câblage à quatre couloirs","element","","",""),
 ("f:Entete","front","Entete","component","src/ecrans.fletx","export fun Entete(",""),
 ("f:boutonsRail","front","boutonsRail","component","src/ecrans.fletx","fun boutonsRail(","e-modes"),
 ("f:Navigation","front","Navigation","component","src/ecrans.fletx","export fun Navigation(","e-modes"),
 ("f:contenu","front","contenu","component","src/ecrans.fletx","fun contenu(","e-modes"),
 ("f:Inspecteur","front","Inspecteur","component","src/ecrans.fletx","export fun Inspecteur(","e-selection"),
 ("f:ParametresApparence","front","ParametresApparence","component","src/ecrans.fletx","export fun ParametresApparence(","e-themes"),
 ("f:ParametresRaccourcis","front","ParametresRaccourcis","component","src/ecrans.fletx","export fun ParametresRaccourcis(",""),
 ("f:CablageVue","front","CablageVue","component","src/cablagevue.fletx","export fun CablageVue(","e-cablage"),
 ("b:railEntries","back","railEntries","function","src/hote.flet","export fun railEntries(","e-modes"),
 ("b:modesOf","back","modesOf","function","src/hote.flet","export fun modesOf(","e-modes"),
 ("b:moduleOf","back","moduleOf","function","src/hote.flet","export fun moduleOf(",""),
 ("b:chooseMode","back","chooseMode","function","src/hote.flet","export fun chooseMode(",""),
 ("b:select","back","select","function","src/hote.flet","export fun select(","e-selection"),
 ("b:setTheme","back","setTheme","function","src/hote.flet","export fun setTheme(","e-themes"),
 ("b:receive","back","receive","function","src/hote.flet","export fun receive(","e-messages"),
 ("b:viewModule","back","viewModule","function","src/hote.flet","export fun viewModule(",""),
 ("b:specOf","back","specOf","function","src/cablage.flet","export fun specOf(","e-cablage"),
 ("d:plugins","donnees","plugins()","function","src/gen/model.fletx","export fun plugins(","e-modes"),
 ("d:toml","donnees","lily.plugin.toml","file","plugins/tadpole/lily.plugin.toml","[module]","e-modes"),
 ("d:store","donnees","store","store","src/ecrans.fletx","store {","e-selection"),
 ("d:hub","donnees","hub (broadcast)","function","src/gen/model.fletx","export fun broadcast(","e-messages"),
 ("d:essai","donnees","essai()","function","src/cablage_essai.flet","export fun essai(","e-cablage"),
]
W = [("f:boutonsRail","b:railEntries","call"),("f:boutonsRail","b:chooseMode","call"),("f:boutonsRail","d:plugins","read"),
 ("b:railEntries","b:modesOf","call"),("f:Navigation","d:plugins","read"),("f:contenu","b:moduleOf","call"),
 ("f:contenu","b:viewModule","call"),("f:contenu","f:CablageVue","call"),("f:Inspecteur","d:store","read"),
 ("f:Inspecteur","b:moduleOf","call"),("f:ParametresApparence","b:setTheme","call"),("f:Entete","d:store","read"),
 ("b:chooseMode","d:hub","call"),("b:select","d:hub","call"),("b:setTheme","d:hub","call"),("b:receive","b:chooseMode","call"),
 ("b:receive","d:hub","call"),("f:CablageVue","b:specOf","call"),("f:CablageVue","d:essai","read"),("d:plugins","d:toml","read"),
 ("b:moduleOf","e-modes","realise"),("b:chooseMode","e-selection","realise"),("b:viewModule","e-messages","realise")]
nodes=[]
for i,l,lab,k,f,m,sp in N:
    line=0
    if f:
        if f.endswith("cablage_essai.flet"): line=3
        else:
            lines=open(root+"/"+f,encoding="utf-8").read().split("\n")
            hits=[n+1 for n,t in enumerate(lines) if t.startswith(m)]
            assert len(hits)==1,(f,m,hits); line=hits[0]
    o={"id":i,"lane":l,"label":lab,"kind":k}
    if f: o["file"]=f; o["line"]=line
    if sp: o["spec"]=sp
    nodes.append(o)
text=json.dumps({"nodes":nodes,"wires":[{"from":a,"to":b,"kind":k} for a,b,k in W]},ensure_ascii=False,separators=(",",":"))
esc=text.replace("\\","\\\\").replace('"','\\"')
out='''/// Le jeu d'essai du Câblage : le code du Studio lui-même, tiré à la main (lignes relues par tools/essai_cablage.py), en
/// attendant que Tadpole exporte ce graphe (docs/decisions.md, D3). Le test vérifie que chaque ligne déclare son nœud.
export fun essai(): String {
    return "''' + esc + '''";
}
'''
open(root+"/src/cablage_essai.flet","w",encoding="utf-8",newline="\n").write(out)
print(len(nodes),"nodes",len(W),"wires")
