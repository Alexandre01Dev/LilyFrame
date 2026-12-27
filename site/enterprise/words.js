// The Enterprise page's words. Languages a program can be written in: native/lilyframe-embed. The licence: a draft, so no figure and no promise.
const MAIL = 'ata@taillet.net'
export const mail = subject => `mailto:${MAIL}?subject=${encodeURIComponent(subject)}`
export const strings = {
  en: {
    page: 'LilyFrame for companies', about: 'Your program keeps its logic and its data. LilyFrame draws a new interface in it, in HTML and CSS, one screen at a time.',
    title: 'Change the screen. Keep the software.', lead: 'Your program in Java, C#, C++, Python, Rust or Swift keeps its logic and its data. LilyFrame draws a new interface in it, in HTML and CSS, one screen at a time.',
    state: 'Experimental. These six languages were tried on macOS.', show: 'Show us a screen', subject: 'A screen to rebuild', try: 'Try the examples',
    till: { old: 'Old screen', new: 'New screen', picture: 'The stock screen of a warehouse program, before and after. The same three products and the same button in both.', pick: 'The same data, two screens', name: 'STOCK', cancel: 'Cancel the order', said: ['Order cancelled.', 'Pump ordered.'], head: ['REF', 'ITEM', 'QTY'], rows: [['0181', 'Moisture sensor', 36], ['0182', 'Valve, 12 mm', 210], ['0190', 'Pump', 4]], order: 'Order', low: 'Running low', ok: 'In stock', ordered: 'Ordered', title: 'Warehouse stock', note: 'A drawing with invented data. Drag the pink line, then order the pump: both screens follow.' },
    lab: 'Four screens to try', labText: 'They run in your browser, with invented data. In your software, LilyFrame would draw them.',
    partner: { title: 'Let’s work on a real screen.', text: ['We are looking for a few teams with an interface to rebuild. You pick the screen and the action that matters. We port it with you, we measure before and after, and you keep the results, good or bad.'], bring: 'What helps us answer', list: ['the system and the machine it runs on', 'a picture of the screen', 'the memory it may use', 'the number of machines'] },
    licence: { title: 'Licence and price', text: 'The licence of LilyFrame and Unbound is not settled yet: a lawyer still has to read the text. Froglet is free for everyone, companies included. There is no price list: write to us, and we will tell you where things stand.' },
  },
  fr: {
    page: 'LilyFrame pour les entreprises', about: 'Votre programme garde ses calculs et ses données. LilyFrame y dessine une interface neuve, en HTML et CSS, un écran à la fois.',
    title: 'Changez l’écran. Gardez le logiciel.', lead: 'Votre programme en Java, C#, C++, Python, Rust ou Swift garde ses calculs et ses données. LilyFrame y dessine une interface neuve en HTML et CSS, un écran à la fois.',
    state: 'Expérimental. Ces six langages ont été essayés sur macOS.', show: 'Nous montrer un écran', subject: 'Un écran à refaire', try: 'Essayer les exemples',
    till: { old: 'Ancien écran', new: 'Nouvel écran', picture: 'L’écran de stock d’un logiciel d’entrepôt, avant et après. Les trois mêmes produits et le même bouton dans les deux.', pick: 'Les mêmes données, deux écrans', name: 'STOCK', cancel: 'Annuler la commande', said: ['Commande annulée.', 'Pompe commandée.'], head: ['REF', 'ARTICLE', 'QTE'], rows: [['0181', 'Capteur d’humidité', 36], ['0182', 'Vanne 12 mm', 210], ['0190', 'Pompe', 4]], order: 'Commander', low: 'Bientôt épuisé', ok: 'En stock', ordered: 'Commandé', title: 'Stock du dépôt', note: 'Un dessin, avec des données inventées. Tirez la ligne rose, puis commandez la pompe\u00a0: les deux écrans suivent.' },
    lab: 'Quatre écrans à essayer', labText: 'Ils tournent dans votre navigateur, avec des données inventées. Dans votre logiciel, c’est LilyFrame qui les dessinerait.',
    partner: { title: 'Travaillons sur un vrai écran.', text: ['Nous cherchons quelques équipes qui ont une interface à refaire. Vous choisissez l’écran et le geste qui compte. Nous le portons avec vous, nous mesurons avant et après, et vous gardez les résultats, bons ou mauvais.'], bring: 'Ce qui nous aide à répondre', list: ['le système et la machine visés', 'une image de l’écran', 'la mémoire disponible', 'le nombre de postes'] },
    licence: { title: 'Licence et tarif', text: 'La licence de LilyFrame et d’Unbound n’est pas encore arrêtée\u00a0: un avocat doit encore relire le texte. Froglet est gratuit pour tout le monde, entreprises comprises. Il n’y a pas de tarif\u00a0: écrivez-nous, et nous vous dirons où nous en sommes.' },
  },
}
export { MAIL }
