// LilyFrame Nano: an idea and a prototype, said as such. The figures: lilyframe-nano/README.md and the trial on Linux of 27 December 2026.
export const strings = {
  en: {
    page: 'LilyFrame Nano', about: 'A prototype: a page in HTML and CSS, drawn by LilyFrame on a computer, then shown by a tiny program made for a small chip.', stage: 'Prototype',
    title: 'Your app, down to your wrist.', lead: 'The screen of a watch or a thermostat is often rewritten apart, with other tools and another team. We want it to come out of the same project as your app.',
    device: 'A thermostat. Two buttons set the temperature.', less: 'Half a degree less', more: 'Half a degree more', slow: 'Watch it draw, eight rows at a time', failed: 'This browser cannot run the prototype.',
    facts: [['Its program, on an ESP32-C3', '1,154 bytes'], ['Its memory to draw', '5,120 bytes'], ['The whole picture, in memory', '153,600 bytes']], sent: 'Sent to the screen by your last press', bytes: n => `${n.toLocaleString('en')} bytes`,
    true: 'This is the chip’s own program, in C, running here in your browser. It has not run on a real board yet.',
    drawn: { title: 'Drawn by the engine, shown by a chip.', text: 'The thermostat is a page in HTML and CSS. LilyFrame draws it on the computer, shadows and gradients included, and keeps only what changes. The chip reads no HTML and no CSS: it shows the result. We compared 183 pictures with the engine’s own, and found no pixel that differs.' },
    sizes: { title: 'A version for each chip.', rows: [['A small chip', 'It receives a screen prepared ahead.', 'Prototype, on a simulated board'], ['A chip with more memory', 'It will keep the styles and lay the page out again.', 'Coming soon'], ['A processor with Linux', 'It will receive the whole engine, with your HTML and your CSS.', 'A first trial: a full page of 1024 by 600 opened in 28 ms, with 29 MB of memory. 27 December 2026, Linux ARM64, in a container on a Mac.']] },
    next: { title: 'Let’s build the first device together.', text: 'Do you make a watch, a home appliance or a machine? Choose with us the screen of the first trial.', subject: 'LilyFrame Nano, a first device' },
  },
  fr: {
    page: 'LilyFrame Nano', about: 'Un prototype\u00a0: une page en HTML et CSS, dessinée par LilyFrame sur un ordinateur, puis affichée par un tout petit programme fait pour une petite puce.', stage: 'Prototype',
    title: 'Votre app, jusqu’au poignet.', lead: 'L’écran d’une montre ou d’un thermostat est souvent réécrit à part, avec d’autres outils et une autre équipe. Nous voulons qu’il sorte du même projet que votre app.',
    device: 'Un thermostat. Deux boutons règlent la température.', less: 'Un demi-degré de moins', more: 'Un demi-degré de plus', slow: 'Le voir dessiner, huit lignes à la fois', failed: 'Ce navigateur ne peut pas lancer le prototype.',
    facts: [['Son programme, sur ESP32-C3', '1\u202f154 octets'], ['Sa mémoire pour dessiner', '5\u202f120 octets'], ['L’image entière, en mémoire', '153\u202f600 octets']], sent: 'Envoyé à l’écran par votre dernier appui', bytes: n => `${n.toLocaleString('fr')} octets`,
    true: 'C’est le vrai programme de la puce, en C, qui tourne ici dans votre navigateur. Il n’a pas encore tourné sur une vraie carte.',
    drawn: { title: 'Dessiné par le moteur, affiché par une puce.', text: 'Le thermostat est une page en HTML et CSS. LilyFrame la dessine sur l’ordinateur, ombres et dégradés compris, et ne garde que ce qui change. La puce ne lit ni HTML ni CSS\u00a0: elle montre le résultat. Nous avons comparé 183 images à celles du moteur, sans trouver un pixel différent.' },
    sizes: { title: 'À chaque puce sa version.', rows: [['Une petite puce', 'Elle reçoit un écran préparé d’avance.', 'Prototype, sur une carte simulée'], ['Une puce avec plus de mémoire', 'Elle gardera les styles et refera la mise en page.', 'Bientôt'], ['Un processeur sous Linux', 'Il recevra le moteur complet, avec votre HTML et votre CSS.', 'Premier essai\u00a0: une page complète de 1024 par 600, ouverte en 28\u00a0ms avec 29\u00a0Mo de mémoire. 27\u00a0décembre\u00a02026, Linux ARM64, dans un conteneur sur un Mac.']] },
    next: { title: 'Construisons le premier appareil ensemble.', text: 'Vous fabriquez une montre, un appareil ménager ou une machine\u00a0? Choisissez avec nous l’écran du premier essai.', subject: 'LilyFrame Nano, un premier appareil' },
  },
}
