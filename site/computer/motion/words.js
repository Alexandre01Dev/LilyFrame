// Every word of the scene, once in each language.
export const strings = {
  en: {
    title: 'Animate in code, export a\u00a0video.', soon: 'Coming soon',
    lead: 'A title sequence, a clip, an announcement: write it as a page that moves. LilyFrame already draws each picture at its exact moment. Soon it will make the video too, from HTML and CSS, a Three.js scene or a Remotion project.',
    export: 'Export the film', again: 'Export again', save: file => `Save ${file}`, file: 'lily-pad.mp4', here: 'Try it on this one. Here, your browser draws and encodes it.',
    drawing: (n, all) => `Picture ${n} of ${all}`, done: (seconds, size) => `Ready: ${seconds} seconds, 1920 × 1080, ${size} MB.`,
    ready: 'Your browser cannot encode a video. Here is the same film, made beforehand.', failed: 'The encoder of your browser stopped. Here is the same film, made beforehand.',
    size: n => (n / 1e6).toFixed(1), picture: 'An open-air cinema on the pond, at night. A cloth is laced in a wooden frame; its light falls on the water, the lilies and the planks. The film: frogs receive a large lily pad by water, measure it, cut it, and each one floats off on its share. On the planks, a lantern and a pink cassette.',
    play: 'Play', stop: 'Pause', ruler: 'The film, picture by picture', at: n => `Picture ${n} of 150`,
    code: 'The film, in code', change: 'Change the words, the number of shares, the colour of the flower: the screen follows, and so does the video.', petals: 'The flower', colours: { pink: 'Pink', white: 'White', yellow: 'Yellow', violet: 'Violet', coral: 'Coral' },
    beats: { arrives: 'it arrives', measure: 'one measures', cut: 'one cuts', leave: 'one leaves', words: 'the title' }, edit: { title: 'The title', below: 'The line below it', shares: 'The number of shares, from 3 to 5', petals: 'The colour of the flower' },
  },
  fr: {
    title: 'Animez en code, exportez en\u00a0vidéo.', soon: 'Bientôt',
    lead: 'Un générique, un clip, une annonce\u00a0: écrivez-les comme une page qui bouge. LilyFrame dessine déjà chaque image à son instant exact. Bientôt, il fera aussi la vidéo, à partir de HTML et CSS, d’une scène Three.js ou d’un projet Remotion.',
    export: 'Exporter le film', again: 'Exporter à nouveau', save: file => `Enregistrer ${file}`, file: 'nenuphar.mp4', here: 'Essayez avec celui-ci. Ici, c’est votre navigateur qui le dessine et l’encode.',
    drawing: (n, all) => `Image ${n} sur ${all}`, done: (seconds, size) => `C’est prêt\u00a0: ${seconds}\u00a0secondes, 1920\u00a0×\u00a01080, ${size}\u00a0Mo.`,
    ready: 'Votre navigateur ne sait pas encoder une vidéo. Voici le même film, préparé d’avance.', failed: 'L’encodeur de votre navigateur s’est arrêté. Voici le même film, préparé d’avance.',
    size: n => (n / 1e6).toFixed(1).replace('.', ','), picture: 'Un cinéma en plein air sur l’étang, la nuit. Une toile est lacée dans un cadre de bois\u00a0; sa lumière tombe sur l’eau, les nénuphars et les planches. Le film\u00a0: des grenouilles reçoivent un grand nénuphar par l’eau, le mesurent, le coupent, et chacune repart sur sa part. Sur les planches, une lanterne et une cassette rose.',
    play: 'Lire', stop: 'Arrêter', ruler: 'Le film, image par image', at: n => `Image ${n} sur 150`,
    code: 'Le film, en code', change: 'Changez les mots, le nombre de parts, la couleur de la fleur\u00a0: l’écran suit, et la vidéo aussi.', petals: 'La fleur', colours: { pink: 'Rose', white: 'Blanche', yellow: 'Jaune', violet: 'Violette', coral: 'Corail' },
    beats: { arrives: 'il arrive', measure: 'on mesure', cut: 'on coupe', leave: 'on repart', words: 'le titre' }, edit: { title: 'Le titre', below: 'La ligne du dessous', shares: 'Le nombre de parts, de 3 à 5', petals: 'La couleur de la fleur' },
  },
}
