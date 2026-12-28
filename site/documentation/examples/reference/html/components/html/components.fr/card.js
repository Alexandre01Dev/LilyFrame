class FrogCard extends HTMLElement {
  constructor() {
    super();
    const root = this.attachShadow({ mode: 'closed' });
    const card = document.querySelector('#card');
    root.append(card.content.cloneNode(true));
  }
}
customElements.define('frog-card', FrogCard);

const first = document.querySelector('frog-card');
document.querySelector('#out').value =
  'Vu du dehors, l’arbre caché est ' + first.shadowRoot;
