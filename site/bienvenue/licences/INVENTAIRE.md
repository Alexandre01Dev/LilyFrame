# Ce qui vient des autres, et ce qu'il faut en dire

État au 31 décembre 2026. LilyFrame lu sur `main` (`ec807bdd6`) ; les programmes compilés examinés sont ceux de `~/build/lf-kit-release` (LilyFrame `3698eed7f`) et l'`Engine.dylib` de `frogcpp-wt/mac-perf`.

Je ne suis pas juriste. Dans ce document, « le texte dit » renvoie au texte d'une licence que j'ai lu ; « ma lecture » est mon interprétation, à faire confirmer avant de vendre.

`THIRD-PARTY-NOTICES.txt`, à côté, contient les mentions et les licences à livrer dans l'application macOS. Sa section 10 ne concerne que la version avec V8.

**Sommaire** : [les problèmes](#1-les-problèmes-à-régler) · [ce qu'une licence demande](#2-ce-que-chaque-licence-demande) · [LilyFrame](#3-lilyframe-froglight-et-le-pont-javascript) · [V8](#4-v8) · [FrogEngine-CPP](#5-frogengine-cpp) · [Unbound](#6-unbound-electron) · [Froglet](#7-froglet) · [la démo](#8-la-démo-bienvenue-dans-lilyframe) · [non vérifié](#9-ce-que-je-nai-pas-vérifié)

---

## 1. Les problèmes à régler

### Avant de publier la démo

**A. La police Fira Sans garde un nom réservé après avoir été réduite.**
- Constat : `site/home/fonts/source/subset.mjs` retire des signes (2 631 glyphes, puis 904). Le fichier réduit s'appelle toujours « Fira Sans » dans sa table de noms, et les lignes sur la licence, la marque et les auteurs y ont disparu.
- Le texte dit : la licence réserve le nom « Fira ». Une version modifiée, y compris par suppression, ne peut pas porter un nom réservé sans autorisation écrite. La FAQ officielle confirme que réduire une police est une modification.
- À faire, au choix : renommer la police à l'intérieur du fichier (par exemple « Bienvenue Sans ») en gardant le copyright et la licence, ou livrer les fichiers complets de `site/polices`. Le nom `Fira` écrit dans le CSS n'est pas le nom interne ; le changer seul ne suffit pas.

**B. La musique dépend de ton abonnement Suno.**
- Constat : le fichier porte la mention `made with suno; created=2026-12-30T21:03:09Z; id=ec1f8045-5eb2-41ec-8e37-9e02c343ccde`.
- Le texte dit (conditions du 10 août 2026, en vigueur le 3 septembre) : sans abonnement, usage personnel et non commercial seulement. Avec Pro ou Premier, usage commercial permis pour un morceau téléchargé par la voie autorisée. Un « remix » reste non commercial dans tous les cas. Il est interdit de retirer les métadonnées de Suno.
- L'aide de Suno ajoute que s'abonner ensuite ne donne pas, en principe, de droits sur les morceaux déjà créés.
- À vérifier : ton abonnement le 30 décembre 2026 à 21 h 03 UTC, que le morceau n'est pas un remix, et qu'il a bien été téléchargé depuis ton compte. Garde une preuve. Citer Suno n'est pas obligatoire.

**C. Les mentions actuelles de l'application sont incomplètes.**
- `package/THIRD-PARTY.txt` oublie : stb_image, glad et Khronos, GLM, Vulkan-Headers, Skia, HarfBuzz (dans FreeType), Unicode/CLDR, le standard HTML, le code écrit d'après Chromium, les feuilles de style de Blink et les bibliothèques liées avec Rust.
- Il cite deux choses absentes des programmes : Taffy (option éteinte) et libvterm (`FROG_TERMINAL_LIBVTERM=OFF`). C'est sans gravité.
- À faire : livrer `THIRD-PARTY-NOTICES.txt` à sa place.

**D. `Engine.dylib` est livré sans dire à quelles conditions.**
- Constat : `LICENSES/EXCLUSIONS.md` dit que FrogEngine n'est pas couvert par la licence de LilyFrame. Le dépôt FrogEngine-CPP n'a pas de licence pour ton propre code : son `licence.txt` est celui du modèle de projet GLFW dont il est parti.
- Ma lecture : toi, tu peux distribuer l'ensemble, puisque les deux sont à toi. Mais une personne qui choisit l'AGPL pour FrogLight ne sait pas ce qu'elle a le droit de faire d'`Engine.dylib`, et ne peut pas redistribuer l'ensemble en règle.
- À faire : ajouter une ligne sur les droits accordés pour `Engine.dylib`.

### Avant de vendre LilyFrame, ou de proposer Community ou Enterprise

**E. Un petit morceau de FrogLight vient d'un fichier sous LGPL. C'est la seule incompatibilité trouvée avec une licence propriétaire.**
- Constat : `native/lilyframe-compiler/src/quirks.rs` reprend `quirks.css` de Blink. Ses 13 couples règle/valeur sont tous identiques à l'original, jusqu'au nom interne `-internal-quirk-inherit`, présent dans le programme `froglight` livré. `ua.rs` dit aussi que ses règles `unicode-bidi` sont celles de `html.css` de Blink ; une centaine d'autres couples règle/valeur y sont identiques sans être écrits tels quels dans le standard HTML (souvent des valeurs évidentes, comme `h2` en gras).
- Le texte dit : ces deux fichiers sont sous « GNU Library General Public License […] version 2 […] or (at your option) any later version », © Lars Knoll et Apple.
- Ma lecture : compatible avec l'AGPL-3.0, à condition de livrer la mention et la licence (c'est fait dans les notices). En revanche, tu ne peux pas accorder de droits propriétaires sur ces lignes. On peut discuter si quelques règles aussi courtes sont protégées ; il est plus simple de ne pas avoir à le plaider.
- À faire : réécrire ces règles d'après le standard HTML (§ 15.3 et 15.4), qui décrit les mêmes comportements et que sa licence autorise en BSD dans du code. La section 9 des notices pourra alors partir.

**F. Une contribution extérieure est dans le programme, sans trace d'accord.**
- Constat : le commit `f9edcc31e` d'Olivier van de Wiel (17 décembre 2026, 27 lignes dans `input.rs`, `scroll.rs` et `view.rs` de `lilyframe-host`) est dans la version livrée. Je n'ai trouvé dans le dépôt aucune trace de l'acceptation du CLA.
- `CLA.md` dit : un travail antérieur à l'acceptation demande un accord écrit à part.
- À faire : obtenir cet accord écrit, ou réécrire ces lignes. Des commits portent aussi le nom de alexandre alexandre : 2 dans LilyFrame (le site), 1 304 dans Froglet. Si c'est quelqu'un d'autre que toi, même question.

**G. Le code source de l'option AGPL doit être accessible en entier.**
- Constat : FrogLight compile `frog-memory`, pris sur une adresse de ton réseau local. Son README dit « License: to be chosen by the author », alors que son `Cargo.toml` annonce `MIT OR Apache-2.0`. Je n'ai pas trouvé d'adresse publique du code de LilyFrame dans le README ni dans les pages de licence.
- Ma lecture : celui qui reçoit FrogLight sous AGPL doit pouvoir obtenir les sources correspondantes, `frog-memory` compris.
- À faire : choisir la licence de `frog-memory` et publier les sources de la version livrée.

### Sur les autres produits

**H. Le paquet Unbound Electron peut contenir Node sans sa licence.** `tools/make-package.cjs` copie Node et, sur Mac, ses bibliothèques (OpenSSL, ICU, libuv, SQLite…), mais ne copie que les licences de LilyFrame. À faire : y joindre le fichier `LICENSE` de Node, ceux des bibliothèques copiées et les notices du pont et du moteur.

**I. Le paquet Froglet `lilyframe.jsbridge` ne cite que QuickJS.** Il manque les dix modules npm (leurs textes sont déjà dans `VENDOR-LICENSES`), Unicode/CLDR et le standard HTML.

**J. NVIDIA DLSS ne va pas avec l'AGPL.** Rien n'est livré aujourd'hui (`FROG_WITH_DLSS=OFF`, en-têtes seulement). Le texte interdit d'utiliser le kit d'une façon qui le soumettrait à une licence libre. Si un jour un jeu l'utilise, il faut aussi prévenir NVIDIA avant une sortie commerciale, montrer ses marques dans l'écran de démarrage, l'« À propos » et les crédits, et protéger le kit par tes propres conditions. Ne rends pas public un dépôt qui contient ces en-têtes sans avoir relu ce point.

**K. AMD FidelityFX est livré avec FrogEngine-Csharp sous Windows, sans mention.** Trois DLL sont dans `Core/runtimes/win-x64/native/`. Le texte permet de les redistribuer sous forme binaire seulement, interdit la rétro-ingénierie et demande de joindre la notice d'AMD. Le fichier `LICENSE` de FrogEngine-Csharp ne la contient pas ; il ne cite pas non plus MoltenVK, libwinpthread, Lucide ni les bibliothèques d'`Engine`.

**L. Un commentaire à corriger.** `entities.rs` annonce « CC BY 4.0 ». Le texte du WHATWG dit que ce qui est repris dans du code source passe sous BSD-3-Clause. C'est plus simple pour toi.

---

## 2. Ce que chaque licence demande

| Licence | Pour livrer un programme | Vendre sous licence propriétaire |
| --- | --- | --- |
| MIT, ISC | Joindre le copyright et le texte | Oui |
| BSD-3-Clause | Pareil, et ne pas utiliser le nom des auteurs pour promouvoir | Oui |
| Apache-2.0 | Joindre la licence, garder les mentions, signaler les fichiers modifiés | Oui |
| zlib, libpng | Ne pas prétendre être l'auteur ; signaler les modifications ; citer est apprécié | Oui |
| FreeType (FTL) | **Obligatoire** : dire dans la documentation que le logiciel repose en partie sur le travail de l'équipe FreeType | Oui |
| Unicode-3.0 | Joindre la mention ; ne pas utiliser le nom pour promouvoir | Oui |
| OFL 1.1 (polices) | Joindre copyright et licence ; pas de nom réservé sur une version modifiée ; ne pas vendre la police seule | Oui, la police gardant sa licence |
| MPL-2.0 | Donner la source des fichiers concernés, modifications comprises | Oui, pour le reste |
| LGPL | Mention, licence, source de la partie concernée, et possibilité de la remplacer | Pas pour cette partie |
| Domaine public, CC0, MIT-0 | Rien | Oui |

---

## 3. LilyFrame, FrogLight et le pont JavaScript

Une bonne nouvelle : hors V8, un seul paquet Rust extérieur est demandé directement, `libc`. `frog-memory` est à toi.

Abréviations : **FL** = `froglight`, **Lite** = `froglight-lite`, **Pont** = `lilyframe_jsbridge` (QuickJS comme V8). « Notice » = déjà dans `THIRD-PARTY-NOTICES.txt`, rien d'autre à faire.

| Nom | Version | Auteur | Licence | Où | À faire | Preuve |
| --- | --- | --- | --- | --- | --- | --- |
| Bibliothèque standard de Rust | 1.98.1 | Projet Rust | MIT ou Apache-2.0 | FL, Lite, Pont | Notice | chemins `rustc/48a229ce` dans les programmes |
| libc | 0.2.191 | Projet Rust | MIT ou Apache-2.0 | FL, Lite, Pont | Notice | `cargo tree`, `LICENSE-MIT` |
| hashbrown, addr2line, gimli, object, rustc-demangle | 0.17.1, 0.25.1, 0.32.3, 0.37.3, 0.1.27 | A. d'Antras ; projet gimli ; A. Crichton | MIT ou Apache-2.0 | FL, Lite, Pont | Notice | noms lus dans les programmes |
| miniz_oxide, memchr, cfg-if | celles de Rust | Frommi, oyvindln ; A. Gallant ; A. Crichton | MIT (au choix) | avec Rust | Notice, par prudence | `Cargo.lock` de Rust 1.98.1 |
| Brotli : dictionnaire et tables | RFC 7932 | Les auteurs de Brotli (Google) | MIT | FL | Notice | `brotli.rs` : « the reference library's bytes » |
| Standard HTML : entités, styles par défaut | – | WHATWG | BSD-3-Clause dans du code | FL, Pont | Notice | `entities.rs`, `ua.rs`, `LICENSE` du WHATWG |
| Unicode, CLDR, ICU, fuseaux horaires : tables | Unicode 16-17, CLDR 48, ICU 78.3 | Unicode, Inc. | Unicode-3.0 | FL, Lite, Pont | Notice | `015-intl.js`, `line_class.rs`, `marks.rs` |
| Chromium : code réécrit d'après sa source | 158 | The Chromium Authors | BSD-3-Clause | FL, Pont | Notice | `multicol.rs` (« read and reimplemented »), `mathml.rs`, `math_operators.rs`, `0867-animations.js` |
| **Blink : `quirks.css`, une partie de `html.css`** | 158 | Lars Knoll, Apple | **LGPL 2 ou plus** | FL | **Problème E** | en-têtes des deux fichiers, comparaison ligne à ligne |
| quickjs-ng, modifié | 0.18.0 | F. Bellard, C. Gordon, B. Noordhuis, S. Ibarra Corretgé, M. Kolny | MIT | Pont (QuickJS) | Notice | `vendor/quickjs-ng`, `LICENSE` officiel |
| events, buffer, base64-js, path-browserify, readable-stream, string_decoder, safe-buffer, util-deprecate | voir `VENDOR-LICENSES` | Joyent et Node, F. Aboukhadijeh, J. Little, J. Halliday, N. Rajlich | MIT | Pont | Notice | `src/node/js/VENDOR-LICENSES` |
| zune-jpeg, zune-core | 0.5.19, 0.5.6 | zune-image developers | MIT, Apache-2.0 ou zlib (MIT retenue) | FL | Notice | `LICENSE-MIT` du paquet ; macOS seulement, depuis le 1er janvier 2027 |
| ieee754 | 1.2.1 | Fair Oaks Labs | BSD-3-Clause | Pont | Notice | idem |
| inherits | 2.0.4 | Isaac Z. Schlueter | ISC | Pont | Notice | idem |

**Présent dans le dépôt, absent des programmes macOS livrés**

| Nom | Licence | Pourquoi il n'y est pas |
| --- | --- | --- |
| Taffy 0.15.0 | MIT | option `taffy`, éteinte, pour des comparaisons |
| QuickJS de Fabrice Bellard | MIT | option `bellard` |
| cc, find-msvc-tools, shlex | MIT ou Apache-2.0 | outils de compilation |
| image-webp, quick-error, byteorder-lite | MIT ou Apache-2.0 ; la dernière Unlicense ou MIT | Windows seulement, depuis le 28 décembre |
| Skia : correction du contraste | BSD-3-Clause | dans `lilyframe-embed`, à citer si Embed est livré |
| Bibliothèque réseau de Chromium (paquet Cronet) | BSD-3-Clause et de nombreuses autres | livrée à part ; `docs/cronet.md` prévoit ses propres notices |
| Pages, polices et modules npm des tests | diverses | dossiers `tests` |

ANGLE (WebGL) est celui de macOS et n'est pas livré. La césure et le découpage du thaï, du lao, du khmer et du birman viennent aussi du système.

---

## 4. V8

Uniquement dans `lilyframe_jsbridge` compilé avec V8. Tout est permissif : livrer la section 10 des notices suffit.

| Nom | Version | Auteur | Licence | Preuve de présence |
| --- | --- | --- | --- | --- |
| rusty_v8 (paquet `v8`) | 152.2.0 | Les auteurs de Deno | MIT | chemins dans le programme |
| V8 | 15.2.124.1 | The V8 project authors | BSD-3-Clause | `v8-version.h` |
| – fdlibm, assembleur Strongtalk | – | Sun Microsystems | permissive ; BSD-3-Clause | `LICENSE.*` de V8 |
| – inspector_protocol | – | The Chromium Authors | BSD-3-Clause | `BUILD.gn` |
| – rapidhash | – | Nicolas De Carli | BSD-2-Clause | `BUILD.gn` |
| – SipHash | – | – | CC0 | `third_party/siphash` |
| – utf8-decoder | – | Björn Höhrmann | MIT | `third_party/utf8-decoder` |
| – tri des tableaux | – | Python Software Foundation | licence Python (PSF) | `third_party/v8/builtins` |
| ICU et ses données complètes | 78 | Unicode, Inc., IBM, Google et autres | Unicode-3.0 et plusieurs BSD | `icudt78l`, dictionnaires chinois/japonais, lao et birman trouvés |
| Abseil | – | The Abseil Authors | Apache-2.0 | chemins dans le programme |
| libc++, libc++abi | – | Projet LLVM | Apache-2.0 avec exceptions LLVM | chemins dans le programme |
| LLVM libc, Highway, Dragonbox, fast_float, FP16, simdutf | – | LLVM ; Google ; J. Jeon ; leurs auteurs ; Facebook ; leurs auteurs | Apache/LLVM ; BSD-3 ; Boost ; MIT ; MIT ; MIT | déclarés dans `BUILD.gn` ; aucune trace lisible dans le programme |
| ICU4X : 17 paquets Rust (`icu_calendar`, `zerovec`, `yoke`…) | 2.4.0 et autres | Unicode, Inc. | Unicode-3.0 | `cargo tree` |
| temporal_rs, temporal_capi, timezone_provider | 0.2.6 | Boa | MIT ou Apache-2.0 | chemins dans le programme |
| calendrical_calculations | 0.2.4 | ICU4X, d'après Reingold et Dershowitz | Apache-2.0 | `cargo tree` |
| bitflags, diplomat-runtime, num-traits, serde, serde_core, stable_deref_trait, core_maths, libm | voir les notices | divers | MIT (au choix) | `cargo tree` |

- **zlib n'y est pas** : rusty_v8 compile avec `v8_use_zlib = false`, et je n'en ai trouvé aucune trace.
- Le paquet `v8` téléchargé ne contient pas les fichiers de licence. Je les ai pris dans les dépôts officiels, aux révisions que V8 indique.

---

## 5. FrogEngine-CPP

**Dans l'`Engine.dylib` de macOS** (liste d'édition de liens de `cmake-build-release/build.ninja`, `otool -L`, `nm`)

| Nom | Version | Auteur | Licence | À faire |
| --- | --- | --- | --- | --- |
| GLFW | 3.5.0 en développement (`dc557ecf`) | M. Geelnard, C. Löwy | zlib | Notice |
| glad et en-tête Khronos | 0.1.36 | D. Herberth, Khronos | MIT ; Apache-2.0 pour la spécification | Notice |
| stb_image | 2.29 | Sean Barrett | MIT ou domaine public | Notice |
| **FreeType** | 2.14.1 | D. Turner, R. Wilhelm, W. Lemberg | FTL | **Phrase de crédit obligatoire** (écrite dans les notices) |
| – pilotes BDF, PCF et table de hachage | – | F. Zappa Nardelli, New Mexico State University | MIT | Notice |
| – morceaux de HarfBuzz | – | Red Hat, Google | « Old MIT » | Notice |
| GLM | – | G-Truc Creation | MIT | Notice |
| SPIRV-Cross | `aa217aeb` | Arm, Khronos, H.-K. Arntzen | Apache-2.0 | Notice |
| metal-cpp | macOS 27 | Apple | Apache-2.0 | Notice |
| Vulkan-Headers | 1.4.357 | Khronos | Apache-2.0 ou MIT | Notice |
| Jolt Physics | 5.6.0 | Jorrit Rouwe | MIT | Notice |
| Box3D, avec Verstable et qsort | 0.1.0 | Erin Catto ; J. L. Allan ; A. Tourbin | MIT | Notice |
| Recast et Detour | 1.6.0 | Mikko Mononen | zlib | Notice |
| miniaudio, avec dr_wav, dr_flac, dr_mp3 | 0.11.26 | David Reid | domaine public ou MIT-0 | Rien ; cité par politesse |
| Skia : `SkMaskGamma`, « line for line » | – | Google | BSD-3-Clause | Notice (absente jusqu'ici) |
| Curseurs de Chromium | 22/11/2026 | The Chromium Authors | BSD-3-Clause | Notice |
| libpng (Homebrew) | 1.6.58 | C. Truta, G. Randers-Pehrson et autres | licence libpng v2 | Notice, bibliothèque livrée à côté |
| Brotli (Homebrew) | 1.2.0 | The Brotli Authors | MIT | Notice, bibliothèque livrée à côté |

zlib et bzip2 sont ceux de macOS : non livrés. HarfBuzz entier n'est pas livré : FreeType le charge s'il le trouve. MoltenVK est cherché à l'exécution et n'est pas dans l'application.

**Seulement ailleurs**

| Nom | Où | Licence | À faire |
| --- | --- | --- | --- |
| libvterm 0.3.3 | option éteinte | MIT | Citer si on l'allume |
| DirectXShaderCompiler | outil de préparation des shaders | licence LLVM (NCSA) | Rien tant qu'il n'est pas livré |
| Tracy 0.14.1 | version de mesure seulement | BSD-3-Clause (d'après `CMakeLists.txt`) | Ne pas livrer |
| NVIDIA DLSS 310.9.16 | option éteinte, Windows et Linux | contrat NVIDIA RTX SDKs | **Problème J** |
| AMD FidelityFX 2.4.0 | DLL Windows de FrogEngine-Csharp | licence AMD, binaire seulement | **Problème K** |
| MoltenVK | macOS, FrogEngine-Csharp | Apache-2.0 | À citer là-bas |
| libwinpthread, WebView2Loader | Windows, FrogEngine-Csharp | non vérifiées | À vérifier |
| Icônes Lucide | éditeur de FrogEngine-Csharp | ISC | À citer là-bas |

Le `licence.txt` à la racine (Juliette Foucaut, Doug Binks, zlib) concerne le modèle de projet de départ. Il faut le garder dans le code source ; rien de lui n'est dans le programme.

---

## 6. Unbound Electron

| Nom | Version | Auteur | Licence | À faire | Preuve |
| --- | --- | --- | --- | --- | --- |
| Public Suffix List | 30/11/2026 | Mozilla et contributeurs | MPL-2.0 | Garder l'en-tête et le README ; si tu modifies la liste, publier la version modifiée | en-tête du fichier |
| Node, quand le paquet l'embarque | celui de la machine (26.5.0 ici) | contributeurs de Node | MIT, plus une longue liste | **Problème H** | `make-package.cjs`, `LICENSE` de Node |
| Bibliothèques de Node (Homebrew) | – | OpenSSL, ICU, libuv, SQLite, nghttp2… | chacune la sienne | **Problème H** | `otool -L` |
| FrogLight, moteur et pont | – | – | voir plus haut | Joindre leurs notices | – |

`package.json` ne demande aucun paquet npm. Je n'ai pas trouvé de code ni de définitions de types d'Electron. `node-api.h` redéclare quelques fonctions publiques de Node, réécrites.

---

## 7. Froglet

| Nom | Auteur | Licence | Où | À faire |
| --- | --- | --- | --- | --- |
| Environnement d'exécution web (`froglet-vm.js`, ou le code placé dans `main.js`) | Alexandre Taillet | MIT ou Apache-2.0 | page compilée | Rien, c'est à toi |
| Compilateur `frog` | Alexandre Taillet | MPL-2.0 | pas dans la page | Rien |
| mimalloc | Microsoft | MIT | programmes natifs seulement | À citer dans ceux-là |

Je n'ai trouvé aucune mention de code repris dans ces fichiers.

---

## 8. La démo « Bienvenue dans LilyFrame »

| Nom | Auteur | Licence | À faire |
| --- | --- | --- | --- |
| Fira Sans Regular et Medium 4.106 | Mozilla et Telefónica ; dessin de Carrois et Edenspiekermann | OFL 1.1, nom réservé « Fira » | **Problème A** ; licence jointe |
| Musique `music.m4a` (41 s) | faite avec Suno | conditions de Suno | **Problème B** |
| Grenouille, icône, dessins | tes propres sources (`Site/design/identite`) | à toi | Rien trouvé à citer. Ta note `recherche.md` conseille une vérification du nom et du dessin avant publication |
| Shaders | – | à toi | Rien trouvé à citer. Le `fract(sin(…) * 43758.5453)` est une formule courante |
| video-shotcraft | Vincentwei1021 | Apache-2.0 | Rien : idées seulement |
| Remotion | – | licence propre | Rien : ni code ni dépendance |

Pour video-shotcraft, j'ai comparé les textes gardés dans `scratchpad/shotcraft` avec toutes les sources de la démo : aucune suite commune de 7 mots ou signes. Je n'ai pas comparé avec le code des exemples de leur dépôt.

`app.jpg`, `histoire.jpg` et `voir.html` ne sont pas mis dans l'application par `package.sh`.

---

## 9. Ce que je n'ai pas vérifié

- Les programmes Windows et Linux : je n'ai lu que leurs réglages.
- La partie C#, Studio, les liaisons Python, Node, Avalonia et Unreal, `lilyframe-wasm`, `unbound-tauri`, `unbound-cef` et `unbound-webview2`.
- Le site : ses autres polices (Inter, JetBrains Mono, Newsreader) sont aussi réduites. Je n'ai pas vu de fichier de licence pour Inter dans `site/polices`.
- Le code repris sans que rien ne le dise : j'ai cherché les mentions dans les commentaires et comparé les feuilles de style de Blink, pas chaque fichier avec tout Chromium.
- Les brevets, les marques, et le nom « Froglet » ou « LilyFrame ».
- Ton abonnement Suno.
