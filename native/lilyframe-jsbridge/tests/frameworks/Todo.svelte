<script>
  // The todo app of the other pages in Svelte 5's runes: $state (deep, a proxied array), $derived, $effect, bind:,
  // keyed each, if, and a class array (clsx).
  let next = 1;
  let todos = $state([]);
  let draft = $state('');
  let editing = $state(null);
  let edit = $state('');
  let hash = $state(location.hash);
  $effect(() => {
    const changed = () => (hash = location.hash);
    addEventListener('hashchange', changed);
    return () => removeEventListener('hashchange', changed);
  });
  const filter = $derived(hash === '#/active' ? 'active' : hash === '#/completed' ? 'completed' : 'all');
  const shown = $derived(todos.filter((t) => filter === 'all' || (filter === 'active') !== t.done));
  const left = $derived(todos.filter((t) => !t.done).length);
  function add(e) {
    if (e.key !== 'Enter' || !draft.trim()) return;
    todos.push({ id: next++, text: draft.trim(), done: false });
    draft = '';
  }
  function start(t) {
    editing = t.id;
    edit = t.text;
  }
  function save(e, t) {
    if (e.key !== 'Enter') return;
    t.text = edit.trim();
    editing = null;
  }
  function remove(t) {
    todos = todos.filter((x) => x.id !== t.id);
  }
</script>

<section class="todoapp">
  <header class="header"><h1>todos</h1><input class="new-todo" placeholder="What needs to be done?" bind:value={draft} onkeydown={add}></header>
  <ul class="todo-list">{#each shown as t (t.id)}<li class={[t.done && 'completed', editing === t.id && 'editing']}>
    <div class="view">
      <input class="toggle" type="checkbox" bind:checked={t.done}>
      <label ondblclick={() => start(t)}>{t.text}</label>
      <button class="destroy" onclick={() => remove(t)}></button>
    </div>
    {#if editing === t.id}<input class="edit" bind:value={edit} onkeydown={(e) => save(e, t)}>{/if}
  </li>{/each}</ul>
  <footer class="footer"><span class="todo-count"><strong>{left}</strong> {left === 1 ? 'item' : 'items'} left</span>
    <ul class="filters">
      <li><a href="#/" class={filter === 'all' ? 'selected' : ''}>All</a></li>
      <li><a href="#/active" class={filter === 'active' ? 'selected' : ''}>Active</a></li>
      <li><a href="#/completed" class={filter === 'completed' ? 'selected' : ''}>Completed</a></li>
    </ul></footer>
</section>
