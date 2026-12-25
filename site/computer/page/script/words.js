// The words of "Your JavaScript, as it is", and the script one reads there: the same lines in both languages, but for what they say.
const lines = (ready) => `const pizza = document.querySelector('.pizza')
const bowls = document.querySelectorAll('.bowl')
const oven = document.querySelector('.oven')

for (const bowl of bowls) {
  bowl.addEventListener('click', () => {
    bowl.classList.toggle('empty')
    pizza.classList.toggle(bowl.value)
  })
}

oven.addEventListener('click', async () => {
  const answer = await fetch('oven.json')
  const { minutes } = await answer.json()
  pizza.classList.add('baked')
  oven.textContent = \`${ready}\`
})`

export const strings = {
  en: {
    title: 'Your JavaScript, as it is.',
    lead: 'Your site or your application already has its scripts. Unbound runs them with V8 and connects them to LilyFrame, which draws the page.',
    press: 'Press a topping.', change: 'Change a line.',
    code: lines('Ready in ${minutes} min'),
    editor: 'The script pizza.js. You can change it.', page: 'The page pizza.html, running',
    yours: 'These lines are yours: change one, the page follows.', back: 'Put them back', attempt: 'Try <code>burnt</code>',
    v8: ['V8', 'runs your lines', 'Here, your browser’s JavaScript engine.'],
    lily: ['LilyFrame', 'draws the page', { engine: 'Here too, in WebGL.', frame: 'Here, your browser draws it.' }],
    behind: 'Your scripts find what they expect: the page, the network, storage and, in a desktop application, Node and Electron’s own interface.',
    quiet: 'V8 by default, QuickJS when size counts most.',
    answered: (many) => (many.length > 1 ? `Lines ${many.slice(0, -1).join(', ')} and ${many.at(-1)} answered.` : `Line ${many[0]} answered.`),
    fault: (line, why) => (line ? `Line ${line}: ${why}` : why), endless: 'This loop never ends. It was stopped.',
  },
  fr: {
    title: 'Votre JavaScript, tel quel.',
    lead: 'Votre site ou votre application a déjà ses scripts. Unbound les exécute avec V8 et les relie à LilyFrame, qui dessine la page.',
    press: 'Appuyez sur une garniture.', change: 'Changez une ligne.',
    code: lines('Prête dans ${minutes} min'),
    editor: 'Le script pizza.js. Vous pouvez le changer.', page: 'La page pizza.html, en marche',
    yours: 'Ces lignes sont à vous\u00a0: changez-en une, la page suit.', back: 'Les remettre', attempt: 'Essayez <code>burnt</code>',
    v8: ['V8', 'exécute vos lignes', 'Ici, le moteur JavaScript de votre navigateur.'],
    lily: ['LilyFrame', 'dessine la page', { engine: 'Ici aussi, en WebGL.', frame: 'Ici, votre navigateur la dessine.' }],
    behind: 'Vos scripts retrouvent ce qu’ils attendent\u00a0: la page, le réseau, le stockage et, dans une application de bureau, Node et l’interface d’Electron.',
    quiet: 'V8 par défaut, QuickJS quand la taille compte avant tout.',
    answered: (many) => (many.length > 1 ? `Les lignes ${many.slice(0, -1).join(', ')} et ${many.at(-1)} ont répondu.` : `La ligne ${many[0]} a répondu.`),
    fault: (line, why) => (line ? `Ligne ${line}\u00a0: ${why}` : why), endless: 'Cette boucle ne finit jamais. Elle a été arrêtée.',
  },
}
