# How to work in this project

The pages are plain HTML, CSS and JavaScript. FrogLight shows them.
Nothing is built, nothing is installed.

- `pizza/index.html` is the page.
- `pizza.test.flet` holds its tests.

## After each change

1. Run the tests until the last line says `0 failed`.

       froglight --site pizza --size 720x420 --test pizza.test.flet

   A failure gives the file, the line, what was expected and what
   came. It leaves a picture: `pizza.test.flet.0.failure.bmp`.
   Play a failed test a second time before you change the page.
   If it passes then, change nothing and tell me.

2. Take two pictures and look at them: the window, then a phone.

       froglight --site pizza --size 720x420 --capture wide.bmp
       froglight --site pizza --size 360x640 --capture narrow.bmp

   They are BMP files. On a Mac, this makes a PNG:

       sips -s format png narrow.bmp --out narrow.png

3. Show me the pictures and the lines you changed, then wait.

## Writing tests

- Use Playwright's names: `getByRole`, `getByLabel`, `getByText`,
  `locator("#id")`. One line is one step.
- `getByLabel` finds a text field named by `<label for="its-id">`.
- Give an `id` to what you test. A class, `a > b` and `data-testid`
  find nothing here.
- There is no `if`, no `for` and no `beforeEach`.

## Ask me first

- before you add `--grant` or `--net` to a command
- before a page loads anything from another site

Never write a password or a key in this folder.
