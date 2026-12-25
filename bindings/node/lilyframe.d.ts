export type Status =
  | 'INVALID_ARGUMENT' | 'BUFFER_TOO_SMALL' | 'NOTHING' | 'TIMEOUT' | 'INVALID_VIEW' | 'UNSUPPORTED' | 'LOAD_FAILED' | 'PANIC'
  | 'TOO_MANY' | 'ABI_MISMATCH' | 'ALREADY_SET' | 'WRONG_THREAD' | 'BUSY' | 'CALL_FAILED';

export class LilyFrameError extends Error {
  constructor(status: Status, message: string);
  readonly status: Status;
}

/** Optional, once, before the first view. */
export function open(options?: {
  /** The library's file; by default $LILYFRAME_EMBED, then beside this module, then ../lib. */
  library?: string;
  /** The folder where pages granted `storage` keep it, one folder for each site; by default it is in memory. */
  data?: string;
  /** Froglet's compiler, which builds the pages that changed; by default $LILYFRAME_FROG, then the PATH's. '': none, as in a
   *  program that is shipped. */
  frog?: string;
  /** The folder of the program that shows pages of the web; by default `web`, beside the library. */
  pageHost?: string;
}): void;

export interface ViewOptions {
  /** CSS pixels, as `height`. */
  width: number;
  height: number;
  /** The picture's pixels per CSS pixel, 0.25 to 8. Default 1. */
  scale?: number;
  /** What the page does not paint stays transparent, in place of white. */
  transparent?: boolean;
  /** False: the page's scripts do not run. */
  scripts?: boolean;
  /** A thread of the library runs the page: no `update`. */
  threaded?: boolean;
  /** Pictures a second at most, for a `threaded` view that moves. Default 60. */
  maxFps?: number;
  dark?: boolean;
  /** What the page may reach beyond its folder. Default: nothing. */
  grants?: Grant[];
  /** How the picture's bytes are laid out, premultiplied by alpha. Default `rgba`. */
  format?: 'rgba' | 'bgra';
}

export type Grant = 'network' | 'clipboard-write' | 'storage' | 'native-logic';

export interface Rect {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface Picture {
  number: bigint;
  width: number;
  height: number;
  /** Bytes from a row to the next. */
  stride: number;
  scale: number;
  /** What changed since the picture given before, in pixels. */
  dirty: Rect[];
  /** The view's own memory, written again by the next call of `picture`. */
  pixels: Uint8Array;
}

export type PageEvent = PlainEvent | MessageEvent | ChangeEvent | CallEvent | DiagnosticEvent;

export interface PlainEvent extends Rect {
  type: 'frame' | 'loaded' | 'load-failed' | 'title' | 'cursor' | 'navigate' | 'open' | 'clipboard' | 'caret' | 'console' | 'dead'
    | 'return' | 'address';
  /** address: where the page of the web in the picture is, to be shown to the user; '': a page of the program's own took its
   *  place. */
  text: string;
  /** frame: 1 while the page moves on its own. loaded: 1 when it is there again, its files saved. caret: 1 while a field is typed
   *  in. console: 0 log, 1 warning, 2 error. address: 1 when `go` can go back, plus 2 when it can go forward. */
  value: number;
}

export interface MessageEvent extends Rect {
  type: 'message';
  text: string;
  value: number;
  /** What the page posted. */
  data: any;
}

/** The page changed one of its values. (Not told when the program sets it.) */
export interface ChangeEvent extends Rect {
  type: 'change';
  text: string;
  name: string;
  value: any;
}

/** The page called a function that no `define` and no `allow` gives: an error there. */
export interface CallEvent extends Rect {
  type: 'call';
  text: string;
  value: number;
  name: string;
  /** Its arguments. */
  data: any[];
}

/** What the build of a page in Froglet says. */
export interface DiagnosticEvent extends Rect {
  type: 'diagnostic';
  text: string;
  /** 1 warning, 2 error. */
  value: number;
  data: { severity: string; code: string; message: string; file: string; line: number; column: number; help?: string };
}

/** The modifier keys held, named as in the web's events. */
export interface Modifiers {
  shiftKey?: boolean;
  ctrlKey?: boolean;
  altKey?: boolean;
  metaKey?: boolean;
}

export type PointerOptions = Modifiers & { button?: 'left' | 'right' | 'middle' };

export class View implements Disposable {
  constructor(options: ViewOptions);

  /** Ends the view; once more is nothing. With `using`, at the end of the block. */
  close(): void;
  [Symbol.dispose](): void;

  /** The address of the page of the web in the picture, as the events taken so far say it; '' for a page of the program's own.
   *  Show it to the user: it is whose page they see, whatever the page says of itself. */
  readonly address: string;
  /** Whether `go` has a page to go back to, told with the address. */
  readonly canGoBack: boolean;
  readonly canGoForward: boolean;
  /** For pages of the web; false: there is nowhere to go. Events tell how it went. */
  go(where: 'back' | 'forward' | 'reload' | 'stop'): boolean;

  /** The page is read at its next turn: a `loaded` or `load-failed` event, or `wait`, tells how it went, of the last one asked for. */
  loadFolder(folder: string, page?: string): void;
  loadFile(file: string): void;
  loadHtml(html: string): void;

  /** The page's turn, now. In how many seconds it wants the next: 0 at once, below 0 when only input changes it. */
  update(): number;
  /** Polls without blocking until the page is there, or idle; an error LOAD_FAILED or TIMEOUT when it is not. Default: idle, 10 s. */
  wait(what?: 'loaded' | 'idle', milliseconds?: number): Promise<void>;

  resize(width: number, height: number, scale?: number): void;
  focus(on?: boolean): void;
  visible(on?: boolean): void;
  dark(on?: boolean): void;

  /** The newest picture; null when it is the one given last. */
  picture(): Picture | null;
  /** The opacity of the last picture at a point, 0 to 255. */
  alphaAt(x: number, y: number): number;

  /** The oldest event, taken; null when there is none. What the program says next goes to the page whose `address` it was given
   *  last: a program that polls does it at each turn, for where the user went waits for that, and all that is said there. */
  poll(): PageEvent | null;
  /** All the events there are, taken. */
  events(): Generator<PageEvent, void, void>;

  pointer(kind: 'move' | 'down' | 'up' | 'leave', x: number, y: number, options?: PointerOptions): void;
  click(x: number, y: number, options?: PointerOptions): void;
  /** Positive `dy`: towards the page's end. Default unit: pixels. */
  wheel(x: number, y: number, dx: number, dy: number, options?: Modifiers & { unit?: 'pixels' | 'notches' }): void;
  /** `code`: as KeyboardEvent.code. `text`: what the key types; with Control or Command held, its letter. */
  key(action: 'down' | 'up' | 'repeat', code: string, options?: Modifiers & { text?: string }): void;
  text(text: string): void;
  /** An input method's text at the caret, until `text` replaces it; `start` and `end` are its selection. */
  compose(text: string, start?: number, end?: number): void;
  /** The text the next paste takes. */
  clipboard(text: string): void;
  /** A value for the page's `lilyframe.onmessage`. */
  post(value: unknown): void;
}

export interface PageOptions extends ViewOptions {
  /** For development: the page is loaded again when one of its files is saved, with the values it had. A mistake goes to
   *  `console.error`, with its file, line and column, and the page stays. */
  watch?: boolean;
  /** How long `call` waits for an answer, in milliseconds. Default 10 000. */
  timeout?: number;
}

/** A file, a folder, or an address of the web, 'https://example.com'; or files as texts by their names, the page first:
 *  `{ 'hud.fletx': '...', 'hud.moss': '...' }`. */
export type Source = string | URL | Record<string, string>;

/** A page of the program's own, bound to it: a .fletx file with its .moss styles, or an .html one. */
export class Page extends View {
  constructor(options: PageOptions);
  /** The page, there and drawn. Froglet's is built first when it changed; an error says why not, with file, line and column. */
  static open(source: Source, options: PageOptions): Promise<Page>;
  /** Shows another page in this one's place, at its next turns; functions stay defined. */
  show(source: Source): void;

  /** Numbers, texts, booleans, arrays, objects, null. A bigint is a whole number past 2^53. */
  set(name: string, value: unknown): void;
  /** The last value, the program's or the page's; undefined when there is none yet. */
  get<T = any>(name: string): T;

  /** Calls a function of the page's: a promise, for it may itself wait for a function of the program's. */
  call<T = any>(name: string, ...given: unknown[]): Promise<T>;
  /** The same without waiting; a failure is told on the page's console. */
  send(name: string, ...given: unknown[]): void;
  /** Gives the page a function by its name; null takes it back. An async one answers the page later. A `threaded` page cannot
   *  wait for its answer at once: `extern "app" fun price(item: String): Int` is an error there. */
  define(name: string, run: ((...given: any[]) => unknown) | null): void;

  /** Binds a site of the web: its pages have the `lilyframe` object of an own page for these functions, these values of `set`'s, and
   *  messages, and for nothing else. The last call for an origin counts: 'https://docs.example.com', or 'https://*.example.com' for
   *  every site under that one. Any script the site loads speaks for it: give it small functions, and check what they are given. */
  allow(origin: string, functions?: Record<string, (...given: any[]) => unknown>, values?: string[]): void;
  /** Takes back all that `allow` gave: once this returns, no function runs for the site and nothing it said comes. */
  disallow(origin: string): void;
  /** Runs a script in the page of the web there: its last value, awaited, as untrue as the site wants. It needs no `allow`. With an
   *  origin, an error NOTHING when another page is there. */
  run<T = any>(script: string, origin?: string): Promise<T>;

  /** Changes a MOSS token ('color.accent') or a CSS custom property ('--accent'); '' gives it back its own value. */
  setStyle(name: string, value: string): void;
  /** What a Froglet page shares, with its types: values, functions, styles. Null for another page. */
  describe(): any;

  /** Called with each event of this type, from `update`, `wait`, `call`, `run`, `poll` and `events`. */
  on<T extends PageEvent['type']>(type: T, listener: (event: PageEvent & { type: T }) => void): this;
  off<T extends PageEvent['type']>(type: T, listener: (event: PageEvent & { type: T }) => void): this;
}

/** A Froglet script without a page (.flet): rules, tools, mods. What a Page has, but no picture. */
export class Script extends Page {
  constructor(options?: Partial<PageOptions>);
  static open(source: Source, options?: Partial<PageOptions>): Promise<Script>;
}
