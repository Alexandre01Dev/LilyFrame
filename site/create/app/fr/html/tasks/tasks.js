const list = document.querySelector('ul'), form = document.querySelector('form'), field = form.querySelector('input')

function count() { document.querySelector('b').textContent = list.querySelectorAll('li:not(.done)').length }

function add(title, done = false) {
  const row = document.createElement('li'), label = document.createElement('label'), box = document.createElement('input')
  box.type = 'checkbox'
  box.checked = done
  row.className = done ? 'done' : ''
  box.addEventListener('change', () => { row.classList.toggle('done', box.checked); count() })
  label.append(box, title)
  row.append(label)
  list.append(row)
  count()
}

form.addEventListener('submit', e => { e.preventDefault(); if (field.value) add(field.value); field.value = '' })
add('Acheter du pain', true)
add('Arroser les plantes')
add('Appeler Nour')
