  // ---- A file input: the system's dialog, on the user's gesture, and the files chosen there (lilyframe-host's
  // 'files.choose' and 'files.read'). The page is never told where they are, as in browsers. ----

  // A chosen file's bytes, read each time they are asked for and never kept: a film weighs gigabytes. `file` is the host's
  // number for it.
  class ChosenRecord extends BlobRecord {
    constructor(file, start, length, type) { super(null, length, type); this.file = file; this.start = start; }
    get pieces() { return [this.bytes]; }
    set pieces(_) {}
    get bytes() {
      if (!this.length) return new Uint8Array(0);
      const read = hostCall('files.read', `${this.file} ${this.start} ${this.length}`);
      if (read === undefined || read === null) {
        throw new DOMException('The requested file could not be read, typically due to permission problems that have occurred after a reference to a file was acquired.', 'NotReadableError');
      }
      return new Uint8Array(read);
    }
    copy() { return this.bytes; }
    part(start, length, type) { return new ChosenRecord(this.file, this.start + start, length, type); }
  }

  const listedFiles = new WeakMap();
  class FileList {
    constructor() { if (!allowConstruct) throw new TypeError('Illegal constructor'); }
    get length() { return listedFiles.get(this).length; }
    item(index) { return listedFiles.get(this)[index >>> 0] ?? null; }
  }
  Object.defineProperty(FileList.prototype, Symbol.toStringTag, { value: 'FileList', configurable: true });
  Object.defineProperty(FileList.prototype, Symbol.iterator, { value: Array.prototype[Symbol.iterator], writable: true, configurable: true });
  function fileList(files) {
    allowConstruct++;
    let list;
    try { list = new FileList(); } finally { allowConstruct--; }
    listedFiles.set(list, files);
    files.forEach((value, i) => Object.defineProperty(list, i, { value, enumerable: true, configurable: true }));
    return list;
  }

  const filesOf = (id) => (control(id).files ??= fileList([]));
  function setFiles(id, files) {
    control(id).files = fileList(files);
    fieldChanges++;
    setStated(id, 'chosen', files.length > 0);
    showFiles(id);
  }
  // The input's text: the file's name, or how many there are.
  function showFiles(id) {
    const files = [...controls.get(id)?.files ?? []];
    hostProperty(id, 'chosen', files.length > 1 ? wordsSaid().files(files.length) : files.length ? files[0].name : '');
  }

  // The dialogs asked for: the input each is for, held until its answer (one never put in the page, a page's own button
  // clicking it, is a common way).
  const choosing = new Map();
  let choicesAsked = 0;
  function chooseFiles(id) {
    if (isDisabledControl(id)) return;
    const say = (what) => hostCall('console', ['warn', what]);
    if (!transientActivation()) { say('File chooser dialog can only be shown with a user activation.'); return; }
    const folder = getA(id, 'webkitdirectory') !== null, request = ++choicesAsked;
    let shown;
    try {
      shown = hostCall('files.choose', { id: request, folder, multiple: getA(id, 'multiple') !== null, accept: getA(id, 'accept') ?? '' });
    } catch (e) { say(String(e && e.message || e)); return; }
    consumeActivation();
    if (shown === '1') choosing.set(request, wrap(id));
    else say('The system\'s dialog was not shown: no file can be chosen here.');
  }
  // Its answer: {id, files: [{n, name, size, type, modified, path}]}, none when it was cancelled.
  function filesChosen(answer) {
    const input = choosing.get(answer.id);
    if (!input) return;
    choosing.delete(answer.id);
    const id = input[ID], before = [...filesOf(id)].map((f) => blobData.get(f).file);
    if (answer.files.length === before.length && answer.files.every((f, i) => f.n === before[i]) || !answer.files.length) {
      fireSimple(id, 'cancel', { bubbles: true });
      return;
    }
    setFiles(id, answer.files.map(({ n, name, size, type, modified, path }) => {
      const file = new File([], name, { type, lastModified: modified });
      blobData.set(file, new ChosenRecord(n, 0, size, type));
      if (path) file._path = path;
      return file;
    }));
    fireSimple(id, 'input', { bubbles: true, composed: true });
    fireSimple(id, 'change', { bubbles: true });
  }

