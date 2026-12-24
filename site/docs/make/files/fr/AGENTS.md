# Travailler dans ce projet

Les pages sont en HTML, CSS et JavaScript. FrogLight les affiche.
Rien à compiler, rien à installer.

- `pizza/index.html` est la page.
- `pizza.test.flet` contient ses tests.

## Après chaque changement

1. Lance les tests jusqu'à lire `0 failed` à la dernière ligne.

       froglight --site pizza --size 720x420 --test pizza.test.flet

   Un échec donne le fichier, la ligne, ce qui était attendu et ce
   qui est venu. Il laisse `pizza.test.flet.0.failure.bmp`, une image.
   Rejoue un test en échec une fois avant de changer la page.
   S'il passe alors, ne change rien et dis-le-moi.

2. Prends deux images et regarde-les : la fenêtre, puis un téléphone.

       froglight --site pizza --size 720x420 --capture wide.bmp
       froglight --site pizza --size 360x640 --capture narrow.bmp

   Ce sont des fichiers BMP. Sur un Mac, ceci donne un PNG :

       sips -s format png narrow.bmp --out narrow.png

3. Montre-moi les images et les lignes changées, puis attends.

## Écrire des tests

- Prends les noms de Playwright : `getByRole`, `getByLabel`,
  `getByText`, `locator("#id")`. Une ligne est un pas.
- `getByLabel` trouve un champ de texte nommé par `<label for="son-id">`.
- Donne un `id` à ce que tu testes. Une classe, `a > b` et
  `data-testid` ne trouvent rien ici.
- Il n'y a ni `if`, ni `for`, ni `beforeEach`.

## Demande-moi d'abord

- avant d'ajouter `--grant` ou `--net` à une commande
- avant qu'une page charge quoi que ce soit d'un autre site

N'écris jamais de mot de passe ni de clé dans ce dossier.
