// The same todo app in every framework, driven the same way, as a user would: typing and Enter, a checkbox clicked, a
// label double-clicked and its edit field changed, a destroy button clicked, the hash router's filters. After each
// step the app's DOM is logged (TODO-STEP <name> <outerHTML>), then TODO-DONE. Run in Edge for the reference and in
// the emulated DOM; the serializations are compared step by step.
(function () {
  'use strict';
  const settle = () => new Promise((resolve) => setTimeout(resolve, 60));
  // A field's value set as a user's typing sets it: through the prototype's setter (React tracks the element's own).
  function setValue(input, value) {
    const proto = Object.getPrototypeOf(input);
    const descriptor = Object.getOwnPropertyDescriptor(proto, 'value') || Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value');
    descriptor.set.call(input, value);
    input.dispatchEvent(new Event('input', { bubbles: true }));
  }
  function enter(input) {
    input.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', code: 'Enter', keyCode: 13, bubbles: true, cancelable: true }));
    input.dispatchEvent(new KeyboardEvent('keyup', { key: 'Enter', code: 'Enter', keyCode: 13, bubbles: true, cancelable: true }));
  }
  function serialize() {
    const app = document.querySelector('.todoapp') || document.getElementById('app');
    // Lit's markers carry a random number per template: the same everywhere once normalized.
    return (app ? app.outerHTML : '(no app)').replace(/lit\$\d+\$/g, 'lit$N$');
  }
  function log(name) {
    console.log('TODO-STEP ' + name + ' ' + serialize());
  }
  const q = (selector) => document.querySelector(selector);
  const items = () => Array.from(document.querySelectorAll('.todo-list li'));
  window.runScenario = async function () {
    try {
      await settle();
      log('render');
      for (const text of ['one', 'two', 'three']) {
        setValue(q('.new-todo'), text);
        enter(q('.new-todo'));
        await settle();
      }
      log('add');
      items()[1].querySelector('.toggle').click();
      await settle();
      log('toggle');
      items()[0].querySelector('label').dispatchEvent(new MouseEvent('dblclick', { bubbles: true, cancelable: true, detail: 2 }));
      await settle();
      log('editing');
      const edit = q('.todo-list li .edit');
      setValue(edit, 'one, edited');
      enter(edit);
      await settle();
      log('edited');
      items()[2].querySelector('.destroy').click();
      await settle();
      log('destroy');
      location.hash = '#/active';
      await settle();
      log('active');
      location.hash = '#/completed';
      await settle();
      log('completed');
      location.hash = '#/';
      await settle();
      log('all');
    } catch (e) {
      console.log('TODO-ERROR ' + (e && e.stack ? e.stack : e));
    }
    console.log('TODO-DONE');
  };
})();
