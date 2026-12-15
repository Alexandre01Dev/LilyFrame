// Optional web editor for a connected project. Only the host owns file access and builds.
(() => {
    "use strict";
    // Edit copies only. The project session owns applying and saving the result.
    function editProjectViews(views, fields, current, onApply) {
        const formats = {
            desktop: [t("Ordinateur", "Desktop"), "desktop", 1280, 800],
            tablet: [t("Tablette", "Tablet"), "tablet", 768, 1024],
            mobile: [t("Téléphone", "Phone"), "phone", 390, 844]
        };
        const safe = /^[a-z][a-z0-9-]{0,31}$/;
        const draft = views.map(v => ({...v, layer: v.layer || ""}));
        const bound = fields.map(f => f.layer).filter(key => key && safe.test(key));
        const reserved = new Set([...bound, ...draft.flatMap(v => [v.id,v.layer])]);
        let active = draft.find(v => v.id === current) || draft[0];

        const dialog = node("dialog");
        dialog.id = "project-views";
        const heading = node("h2", "", t("Vues du projet", "Project views"));
        heading.id = "pd-view-title";
        dialog.setAttribute("aria-labelledby", heading.id);
        const header = node("header");
        const close = () => { dialog.close(); dialog.remove(); };
        header.append(heading, action(t("Fermer", "Close"), "close", close));
        dialog.oncancel = event => { event.preventDefault(); close(); };

        const form = node("form");
        form.noValidate = true;
        const content = node("div", "views-content");
        const rail = node("section", "views-rail");
        const list = node("div", "views-list");
        const controls = node("section", "views-controls");
        const add = action(t("Ajouter une vue", "Add view"), "add", create, true);
        add.id = "pd-view-add";
        const remove = action(t("Supprimer", "Remove"), "trash", discard, true);
        remove.id = "pd-view-remove";
        const total = node("span", "views-total");
        const actions = node("div", "views-actions");
        actions.append(add,total);
        rail.append(actions,list);

        function input(key, title, type) {
            const wrapper = node("label", "view-field", title);
            const el = node("input");
            el.id = "pd-view-" + key;
            el.type = type;
            el.required = true;
            el.autocomplete = "off";
            if (type === "number") {
                el.min = "240"; el.max = "4096"; el.step = "1";
                el.inputMode = "numeric";
            } else el.maxLength = 40;
            el.oninput = () => {
                active[key === "name" ? "label" : key] = el.value;
                clearError();
                updateList();
            };
            wrapper.append(el);
            controls.append(wrapper);
            return el;
        }
        const name = input("name", t("Nom de la vue", "View name"), "text");
        const reference = node("fieldset", "view-reference");
        reference.append(node("legend", "", t("Format de référence", "Reference layout")));
        const choices = node("div", "view-formats");
        for (const [key,[title,glyph]] of Object.entries(formats)) {
            const button = action(title, glyph, () => {
                const previous = formats[active.formFactor];
                const preset = Number(active.width) === previous[2] && Number(active.height) === previous[3];
                active.formFactor = key;
                if (preset) {
                    active.width = formats[key][2];
                    active.height = formats[key][3];
                }
                show();
            }, true);
            button.dataset.viewFormat = key;
            choices.append(button);
        }
        reference.append(choices);
        controls.append(reference);
        const size = node("div", "view-size");
        const width = input("width", t("Largeur (px)", "Width (px)"), "number");
        const height = input("height", t("Hauteur (px)", "Height (px)"), "number");
        size.append(width.parentElement,height.parentElement);
        const layer = node("fieldset", "view-layer");
        const radios = node("div", "view-layers");
        const note = node("p", "view-note");
        note.id = "pd-view-layer-note";
        note.setAttribute("role","status");
        layer.append(node("legend", "", t("Couche de réglages", "Settings layer")),radios,note);
        const error = node("p","view-error");
        error.id = "pd-view-error";
        error.setAttribute("role","alert");
        controls.append(size,layer,error);
        const footer = node("footer");
        const cancel = action(t("Annuler", "Cancel"), "", close, true);
        cancel.id = "pd-view-cancel";
        const apply = node("button", "", t("Appliquer", "Apply"));
        apply.id = "pd-view-apply";
        apply.type = "submit";
        footer.append(remove,cancel,apply);
        content.append(rail,controls);
        form.append(content,footer);
        dialog.append(header,form);

        function updateList() {
            list.replaceChildren();
            for (const view of draft) {
                const button = node("button", "view-item");
                button.type = "button";
                button.dataset.viewId = view.id;
                button.setAttribute("aria-current",String(view === active));
                const caption = node("span");
                caption.append(node("strong","",view.label.trim() || t("Sans nom","Untitled")),
                    node("small","",(view.width || "—") + " × " + (view.height || "—")));
                button.append(icon(formats[view.formFactor][1]),caption);
                button.onclick = () => {
                    active = view;
                    show();
                    list.querySelector('[aria-current=true]').focus();
                };
                list.append(button);
            }
            total.textContent = draft.length + " / 12";
            add.disabled = draft.length >= 12;
            remove.disabled = draft.length <= 1;
        }
        function describeLayer() {
            const key = active.layer;
            const count = bound.filter(id => id === key).length;
            const shared = draft.filter(v => v.layer === key).length > 1;
            note.textContent = !key ? t("Les champs communs s’appliquent à toutes les vues.",
                "Shared fields apply to every view.") :
                !count ? t("Aucun champ lié à « " + key + " ». Associez les champs dans design/project.json.",
                    "No fields are linked to “" + key + "”. Link fields in design/project.json.") :
                shared ? t("Ces réglages sont partagés avec les autres vues de cette couche.",
                    "These settings are shared with other views on this layer.") :
                t("Seuls les champs liés à cette couche ont leurs propres valeurs.",
                    "Only fields linked to this layer have separate values.");
        }
        function show() {
            clearError();
            updateList();
            name.value = active.label;
            width.value = active.width;
            height.value = active.height;
            for (const button of choices.children) pressed(button,button.dataset.viewFormat === active.formFactor);
            radios.replaceChildren();
            const keys = new Set(["",active.id,...bound,...views.map(v => v.layer || ""),...draft.map(v => v.layer)]);
            for (const key of keys) {
                const option = node("label");
                const radio = node("input");
                radio.type = "radio";
                radio.name = "view-layer";
                radio.value = key;
                radio.dataset.viewLayer = key;
                radio.checked = key === active.layer;
                radio.onchange = () => { active.layer = key; describeLayer(); };
                const title = !key ? t("Commune","Shared") : key === active.id ?
                    t("Dédiée · ","Dedicated · ") + key : key;
                option.append(radio,node("span","",title));
                radios.append(option);
            }
            describeLayer();
        }
        function create() {
            if (draft.length >= 12) return;
            let number = 1;
            while (reserved.has("view-" + number)) number++;
            const id = "view-" + number;
            reserved.add(id);
            const [, , w, h] = formats[active.formFactor];
            active = {id, label:t("Vue ","View ") + number, formFactor:active.formFactor,
                width:w, height:h, layer:""};
            draft.push(active);
            show();
            list.lastElementChild.scrollIntoView({block:"nearest"});
            name.focus();
            name.select();
        }
        function discard() {
            if (draft.length <= 1) return;
            const index = draft.indexOf(active);
            draft.splice(index,1);
            active = draft[Math.min(index,draft.length-1)];
            show();
            name.focus();
        }
        function clearError() {
            error.textContent = "";
            for (const el of [name,width,height]) {
                el.removeAttribute("aria-invalid");
                el.removeAttribute("aria-describedby");
            }
        }
        function fail(view, el, message) {
            active = view;
            show();
            error.textContent = message;
            el.setAttribute("aria-invalid","true");
            el.setAttribute("aria-describedby",error.id);
            el.focus();
        }
        form.onsubmit = event => {
            event.preventDefault();
            const validSize = value => /^\d+$/.test(String(value)) && Number(value)>=240 && Number(value)<=4096;
            for (const view of draft) {
                if (!safe.test(view.id) || (view.layer && !safe.test(view.layer)))
                    return fail(view,name,t("Identifiant de vue ou de couche invalide.","Invalid view or layer identifier."));
                if (!view.label.trim() || view.label.length>40 || /[\x00-\x1f\x7f]/.test(view.label))
                    return fail(view,name,t("Indiquez un nom de 1 à 40 caractères.","Enter a name of 1 to 40 characters."));
                if (!validSize(view.width) || !validSize(view.height))
                    return fail(view,!validSize(view.width) ? width : height,t("Saisissez un entier entre 240 et 4 096 px.",
                        "Enter a whole number between 240 and 4,096 px."));
            }
            const result = draft.map(v => ({...v,label:v.label.trim(),width:Number(v.width),height:Number(v.height)}));
            close();
            onApply(result,active.id);
        };
        show();
        document.body.append(dialog);
        dialog.showModal();
        list.querySelector('[aria-current=true]').focus();
    }

    const endpoint = "/__project/design";
    const icons = {
        add: "M12 5v14M5 12h14",
        note: "M4 3h16v12l-6 6H4zM14 21v-6h6M8 8h8M8 12h4",
        trend: "M3 4v16h18M5 15l4-6 4 3 7-8",
        gauges: "M3 17a10 10 0 1 1 18 0M12 14l5-6M10 15a2 2 0 1 0 4 0a2 2 0 1 0-4 0",
        capacity: "M3 5h18v5H3zM3 14h18v5H3zM7 5v5M14 14v5",
        columns: "M3 4h18v16H3zM12 4v16",
        stack: "M3 4h18v6H3zM3 14h18v6H3z",
        row: "M3 4h6v16H3zM13 4h8v16h-8z",
        panel: "M3 4h18v16H3zM3 10h18",
        blocks: "M3 3h8v8H3zM15 3h6v8h-6zM3 15h8v6H3zM15 15h6v6h-6z",
        copy: "M8 8h12v13H8zM15 5V3H3v13h2",
        trash: "M4 6h16M6 6l1 15h10l1-15M9 6V3h6v3M10 10v7M14 10v7",
        order: "M4 5h16M4 12h16M4 19h16",
        up: "M6 15l6-6 6 6",
        grip: "M9 5h.2M15 5h.2M9 12h.2M15 12h.2M9 19h.2M15 19h.2",
        layers: "M3 8l9-5 9 5-9 5zM3 12l9 5 9-5M3 16l9 5 9-5",
        properties: "M4 5h16v14H4zM14 5v14M17 9h1m-1 3h1",
        inspect: "M8 3H3v5m13-5h5v5M3 16v5h5M9 9l4 12 2-5 6-2z",
        desktop: "M3 4h18v13H3zM12 17v3m-4 0h8",
        tablet: "M5 3h14v18H5zM11 18h2",
        phone: "M7 2h10v20H7zM11 19h2",
        undo: "M9 5L4 10l5 5M4 10h10a6 6 0 0 1 6 6v2",
        redo: "M15 5l5 5-5 5m5-5H10a6 6 0 0 0-6 6v2",
        reload: "M4 11a8 8 0 1 1 2 7M4 5v6h6",
        code: "M8 6l-6 6 6 6m8-12 6 6-6 6M14 4l-4 16",
        save: "M4 3h12l4 4v14H4zM8 3v6h8V3M8 21v-7h8v7",
        text: "M5 7V4h14v3M12 4v16m-4 0h8",
        boolean: "M8 6a6 6 0 0 0 0 12h8a6 6 0 0 0 0-12zM15 10a2 2 0 1 0 0 4 2 2 0 1 0 0-4",
        select: "M4 5h16v14H4zM9 11l3 3 3-3",
        color: "M12 2C10 6 5 11 5 15a7 7 0 0 0 14 0c0-4-5-9-7-13Z",
        number: "M9 4L6 20M18 4l-3 16M4 9h17M3 15h17",
        down: "M6 9l6 6 6-6", close: "M6 6l12 12M6 18L18 6",
        search: "M10 3a7 7 0 1 0 0 14 7 7 0 0 0 0-14M15 15l6 6",
        open: "M14 4h6v6m0-6L10 14M10 5H4v15h15v-6"
    };
    const currentView = s => s.views.find(v=>v.id===s.device) || s.views[0];
    function viewFields(s, view = currentView(s)) {
        const overrides = new Set(s.data.fields.filter(f=>f.layer && f.layer===view.layer).map(f=>f.overrides));
        return s.data.fields.filter(f=>f.layer ? f.layer===view.layer : !overrides.has(f.id));
    }
    const viewsChanged = s => Boolean(s.data && JSON.stringify(s.views)!==JSON.stringify(s.data.views));
    const pendingCount = s => changed(s).length + Number(viewsChanged(s));
    const french = () => !/^en(?:-|$)/i.test(document.documentElement.lang);
    const t = (fr, en) => french() ? fr : en;
    const fieldLabel = f => t(f.labelFr || f.label, f.label);
    const groupLabel = f => t(f.groupFr || f.group, f.group);
    const frameLabel = () => t("Aperçu du projet", "Project preview");
    const layerLabel = () => t("Calques", "Layers");
    const propertyLabel = () => t("Propriétés", "Properties");
    const refreshLabel = () => t("Relire le projet et actualiser l’aperçu", "Reload project and preview");
    const sessions = new WeakMap();
    let mounted;

    function node(tag, name, text) {
        const element = document.createElement(tag);
        if (name) element.className = "pd-" + name;
        if (text !== undefined) element.textContent = text;
        return element;
    }
    function icon(name) {
        const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
        const path = document.createElementNS(svg.namespaceURI, "path");
        svg.setAttribute("viewBox", "0 0 24 24");
        svg.setAttribute("aria-hidden", "true");
        path.setAttribute("d", icons[name]);
        svg.append(path);
        return svg;
    }
    function label(el, text) {
        el.setAttribute("aria-label", text);
        el.title = text;
        return el;
    }
    function action(text, glyph, click, visible = false) {
        const button = label(node("button", "action"), text);
        button.type = "button";
        if (glyph) button.append(icon(glyph));
        if (visible) button.append(node("span", "caption", text));
        button.onclick = click;
        return button;
    }
    function pressed(button, on) { button.setAttribute("aria-pressed", String(on)); }
    // Resolve ownership from IDs. Source order only determines sibling order.
    function ancestors(list,row) {
        const path=[];
        while (row && path.length<list.length) {
            row=list.find(x=>x.id===row.slot);
            if (row) path.push(row);
        }
        return path;
    }
    function subtree(list,id) {
        const ids=new Set([id]);
        for (const parent of ids) {
            for (const row of list) if (row.slot===parent) ids.add(row.id);
        }
        return ids;
    }
    const validBlockText = text => typeof text==="string" && text.trim().length && text.length<=240 && !/[\x00-\x1f$]/.test(text);
    function valid(field, value) {
        switch (field.type) {
            case "blocks": {
                try {
                    const list=JSON.parse(value);
                    return Array.isArray(list) && list.length <= 48 && list.every(row=>validBlockText(row.text));
                } catch { return false; }
            }
            case "order": {
                if (typeof value !== "string" || !Array.isArray(field.items)) return false;
                const keys = value.split(",");
                return keys.length === field.items.length && new Set(keys).size === keys.length &&
                    keys.every(key => field.items.some(item => item.id === key));
            }
            case "text": return typeof value === "string";
            case "boolean": return typeof value === "boolean";
            case "select": return Array.isArray(field.options) && field.options.includes(value);
            case "color": return typeof value === "string" && /^#[\da-f]{6}$/i.test(value);
            case "number": return Number.isFinite(value) && value >= (field.min ?? -Infinity) && value <= (field.max ?? Infinity);
            default: return false;
        }
    }
    function checked(data) {
        if (!data || !data.file || typeof data.revision !== "string" || !Array.isArray(data.fields)) throw Error("schema");
        data.views ??= [
            {id:"desktop",label:"PC",formFactor:"desktop",width:1280,height:800,layer:""},
            {id:"phone",label:"Mobile",formFactor:"mobile",width:390,height:844,layer:""}
        ];
        if(!Array.isArray(data.views)||!data.views.length) throw Error("views");
        const url = new URL(data.preview);
        if (!["http:", "https:"].includes(url.protocol) || url.username || url.password ||
            !["127.0.0.1", "localhost", "[::1]"].includes(url.hostname)) throw Error("preview");
        const ids = new Set();
        for (const f of data.fields) {
            if (!f.id || ids.has(f.id) || !valid(f, f.value)) throw Error("schema");
            ids.add(f.id);
        }
        return data;
    }

    // Retain draft values and history while Studio switches to Code or another mode.
    function session(host) {
        if (!sessions.has(host)) sessions.set(host, {
            data: null, values: new Map(), undo: [], redo: [], selected: null, busy: false, inspect: true,
            device: "desktop", zoom: "fit", notice: null, conflict: false, saved: false, groupFold: new Set()
        });
        return sessions.get(host);
    }
    function changed(s) { return s.data?.fields.filter(f => s.values.get(f.id) !== f.value) || []; }
    function replace(s, data) {
        s.data = data;
        s.views = data.views;
        s.device = currentView(s).id;
        s.values = new Map(data.fields.map(f => [f.id, f.value]));
        s.undo.length = s.redo.length = 0;
        s.conflict = false;
        s.notice = null;
        if (!s.values.has(s.selected)) s.selected = data.fields[0]?.id;
    }
    async function request(host, operation) {
        const s = session(host);
        if (s.busy) return;
        const saving = operation === "save";
        s.busy = saving ? "save" : "read";
        s.notice = null;
        s.saved = false;
        const update = () => mounted?.host === host && mounted.update();
        update();
        let rebuild = false;
        try {
            const options = saving ? { method: "POST", body: JSON.stringify({
                revision: s.data.revision, values: Object.fromEntries(s.values),
                viewsRevision:s.data.viewsRevision, ...(viewsChanged(s) ? {views:s.views} : {})
            }) } : undefined;
            const data = checked(await host.request(endpoint, options));
            const staged = changed(s);
            if (!saving && operation !== "discard" && pendingCount(s)) {
                if (data.viewsRevision !== s.data.viewsRevision) {
                    s.conflict = true;
                    s.notice = "collision";
                    return;
                }
                if (data.revision === s.data.revision) {
                    s.data = data;
                    s.conflict = false;
                } else {
                    // A clean three-way merge changes only fields untouched by the external edit.
                    const edits = new Map();
                    for (const original of staged) {
                        const next = data.fields.find(f => f.id === original.id);
                        const value = s.values.get(original.id);
                        if (!next || next.type !== original.type || !valid(next, value) || data.file !== s.data.file ||
                            (next.value !== original.value && next.value !== value)) {
                            s.conflict = true;
                            s.notice = "collision";
                            return;
                        }
                        if (next.value !== value) edits.set(original.id, value);
                    }
                    const views = s.views;
                    replace(s, data);
                    s.views = views;
                    for (const [id, value] of edits) {
                        s.undo.push({ id, from: s.values.get(id), to: value });
                        s.values.set(id, value);
                    }
                    s.notice = "merged";
                }
            } else {
                replace(s, data);
                s.saved = saving;
            }
            rebuild = true;
        } catch (error) {
            if (saving && (error.status === 409 || /409|conflict|revision|conflit/i.test(error.message))) {
                s.conflict = true;
                s.notice = "conflict";
            } else {
                s.notice = saving ? "writeError" : "readError";
            }
        } finally {
            s.busy = false;
            const reveal = s.reveal;
            s.reveal = null;
            if (mounted?.host === host) {
                if (rebuild) mounted.render();
                else update();
                if (rebuild && reveal && reveal.file === s.data.file && reveal.revision === s.data.revision) {
                    if (reveal.block) s.block = reveal.block;
                    mounted.choose(reveal.id, true);
                }
            }
        }
    }

    function createEditor(root, host) {
        const s = session(host);
        const lifetime = new AbortController();
        const signal = lifetime.signal;
        const narrow = () => root.clientWidth < 990;
        let left = root.clientWidth >= 1276, right = !narrow();
        let ui, origin, renderTimer, editGroup, selectedGroup, lastWidth = root.clientWidth;
        const fields = new Map(), rows = new Map();
        const selected = () => s.data?.fields.find(f => f.id === s.selected);
        const load = () => request(host, "read");
        const save = () => {
            if (!s.busy && !s.conflict && pendingCount(s) &&
                s.data.fields.every(f => valid(f, s.values.get(f.id)))) request(host, "save");
        };
        function message(payload) {
            if (ui?.frame && origin) ui.frame.contentWindow?.postMessage(payload, origin);
        }
        function preview() {
            previewDevice();
            const values = viewFields(s).map(f => [f.id, f.type==="blocks" || valid(f, s.values.get(f.id)) ? s.values.get(f.id) : f.value]);
            message({ type: "lily:design", values: Object.fromEntries(values) });
            message({ type: "lily:inspect", enabled: s.inspect, locale: french() ? "fr" : "en" });
            if (s.inspect && s.selected) message({ type: "lily:focus", id: s.selected, panel:s.panel, block:s.block });
        }
        function previewDevice() {
            const {id,formFactor,layer} = currentView(s);
            message({type:"lily:device", id, formFactor, layer, fields:viewFields(s).map(f=>f.id)});
        }
        function resize() {
            if (!ui?.frame) return;
            const {width:w, height:h} = currentView(s);
            const fit = Math.min(1, (ui.stage.clientWidth - 32) / w, (ui.stage.clientHeight - 32) / h);
            const scale = s.zoom === "fit" ? Math.max(.05, fit) : Number(s.zoom);
            ui.frame.style.width = w + "px";
            ui.frame.style.height = h + "px";
            ui.frame.style.transform = "scale(" + scale + ")";
            ui.paper.style.width = w * scale + "px";
            ui.paper.style.height = h * scale + "px";
            ui.size.textContent = w + " × " + h + " · " + Math.round(100 * scale) + "%";
        }
        const observer = new ResizeObserver(() => {
            if (lastWidth >= 990 && narrow()) { left = right = false; panels(); }
            if (lastWidth < 990 && !narrow()) { right = true; panels(); }
            if (lastWidth >= 1276 && root.clientWidth < 1276) { left = false; panels(); }
            lastWidth = root.clientWidth;
            resize();
        });
        function panels() {
            if (!ui?.frame) return;
            ui.layers.hidden = !left;
            ui.props.hidden = !right;
            ui.shade.hidden = !(narrow() && (left || right));
            pressed(ui.showLayers, left);
            pressed(ui.showProps, right);
            ui.frame.inert = !ui.shade.hidden;
            resize();
        }
        function choose(id, focus) {
            if (s.busy || !s.values.has(id)) return;
            if (!viewFields(s).some(f=>f.id===id)) {
                const view=s.views.find(v=>viewFields(s,v).some(f=>f.id===id));
                if(!view)return;
                s.device=view.id;
                s.selected=id;
                render();
            }
            s.selected = id;
            editGroup = null;
            right = true;
            if (narrow()) left = false;
            const group = selected().group;
            if (group !== selectedGroup) inspector();
            panels();
            update();
            if (focus) {
                const input = fields.get(id)?.input;
                input?.focus({ preventScroll: true });
                input?.scrollIntoView({ block: "nearest" });
            }
            if (s.inspect) message({ type: "lily:focus", id, panel:s.panel, block:s.block });
        }
        function edit(field, value, merge) {
            const id = field.id, previous = s.values.get(id);
            if (s.busy || previous === value) return;
            const last = s.undo.at(-1);
            if (merge && editGroup === id && last?.id === id) {
                last.to = value;
                if (last.from === value) s.undo.pop();
            } else {
                s.undo.push({ id, from: previous, to: value });
                if (s.undo.length > 200) s.undo.shift();
            }
            editGroup = merge ? id : null;
            s.redo.length = 0;
            s.selected = id;
            s.values.set(id, value);
            s.saved = false;
            if (s.notice === "merged") s.notice = null;
            update();
            preview();
        }
        function history(back) {
            if (s.busy) return;
            const entry = (back ? s.undo : s.redo).pop();
            if (!entry) return;
            (back ? s.redo : s.undo).push(entry);
            if (entry.views) {
                [s.views,s.device]=back ? entry.from : entry.to;
                s.saved=false;
                render();
                return;
            }
            s.values.set(entry.id, back ? entry.from : entry.to);
            if ("fromBlock" in entry) s.block = back ? entry.fromBlock : entry.toBlock;
            s.saved = false;
            choose(entry.id, false);
            const control = fields.get(entry.id);
            control?.sync(true);
            control?.focusPanel?.(s.panel);
            preview();
        }
        function layers() {
            rows.clear();
            const groups = new Map();
            for (const f of viewFields(s)) {
                if (!groups.has(f.group)) groups.set(f.group, []);
                groups.get(f.group).push(f);
            }
            const list = node("div", "tree");
            const search = node("input", "search");
            search.type = "search";
            search.placeholder = t("Rechercher un calque", "Find a layer");
            label(search, search.placeholder);
            const box = node("div", "search-box");
            box.append(icon("search"), search);
            const pageField = viewFields(s).find(f=>f.type==="blocks" && f.pages);
            const pageTree = node("div","page-tree");
            const empty = node("p","muted",t("Aucun résultat","No matches"));
            if (pageField) {
                let key;
                ui.syncPages = ()=>{
                    const query = search.value.trim().toLowerCase();
                    const items = JSON.parse(s.values.get(pageField.id));
                    const active = s.selected===pageField.id && items.find(x=>x.id===s.block);
                    const all = items.filter(x=>x.kind==="page");
                    const current = active && (active.kind==="page" ? active : ancestors(items,active).find(x=>x.kind==="page"));
                    const names = all.filter(x=>x.text.toLowerCase().includes(query));
                    empty.hidden = Boolean(rows.size || !query || names.length);
                    const next = JSON.stringify([query,names.map(x=>[x.id,x.text])]);
                    if (key!==next) {
                        key=next;
                        pageTree.replaceChildren();
                        if (!query || names.length) pageTree.append(node("strong","page-heading","Pages"));
                        if (!query) {
                            const home=action(t("Vue d’ensemble","Overview"),"blocks",()=>{
                                s.inspect=true;
                                s.block="";
                                choose(pageField.id,false);
                                ui.form.scrollTop=0;
                            },true);
                            home.dataset.page="";
                            pageTree.append(home);
                        }
                        for (const page of names) {
                            const item=action(page.text || t("Sans titre","Untitled"),"note",()=>{
                                s.inspect=true;
                                s.block=page.id;
                                choose(pageField.id,true);
                                ui.form.scrollTop=0;
                            },true);
                            item.dataset.page=page.id;
                            pageTree.append(item);
                        }
                    }
                    pageTree.hidden=!pageTree.childElementCount;
                    for (const item of pageTree.querySelectorAll("button")) {
                        item.setAttribute("aria-current",item.dataset.page===(current?.id || "")?"page":"false");
                        item.disabled=s.busy;
                    }
                };
            }
            function filter() {
                const query = search.value.trim().toLowerCase();
                list.replaceChildren();
                if (pageField) list.append(pageTree);
                rows.clear();
                for (const [group, items] of groups) {
                    const matches = items.filter(f => [groupLabel(f), fieldLabel(f), f.id].join(" ").toLowerCase().includes(query));
                    if (!matches.length) continue;
                    const folded = !query && s.groupFold.has(group);
                    const title = action(groupLabel(items[0]), "down", () => {
                        if (folded) s.groupFold.delete(group); else s.groupFold.add(group);
                        filter();
                        list.querySelectorAll(".pd-branch")[Array.from(groups.keys()).indexOf(group)]?.focus();
                    }, true);
                    title.classList.add("pd-branch");
                    title.setAttribute("aria-expanded", String(!folded));
                    title.disabled = Boolean(query);
                    list.append(title);
                    if (folded) continue;
                    for (const f of matches) {
                        const row = action(fieldLabel(f), f.type, () => choose(f.id, true), true);
                        row.classList.add("pd-layer");
                        row.dataset.field = f.id;
                        if(f.layer) {
                            row.dataset.layer=f.layer;
                            row.append(node("small","scope",f.layer));
                        }
                        list.append(row);
                        rows.set(f.id, row);
                    }
                }
                if (!rows.size && query) list.append(empty);
                update();
            }
            search.oninput = filter;
            ui.layers.append(box, list);
            filter();
        }
        function movePanel(f, id, target) {
            if (s.busy || f?.type !== "order") return;
            const order = s.values.get(f.id).split(",");
            const from = order.indexOf(id), to = order.indexOf(target);
            if (from < 0 || to < 0) return;
            s.panel = id;
            if (s.selected !== f.id || !right) choose(f.id, false);
            if (from !== to) {
                order.splice(from, 1);
                order.splice(to, 0, id);
                edit(f, order.join(","), false);
            }
            fields.get(f.id)?.focusPanel(id);
            if (s.inspect) message({type:"lily:focus", id:f.id, panel:id});
        }
        function blockControl(f) {
            const wrapper = node("div", "blocks");
            wrapper.dataset.field = f.id;
            const palette = node("div", "palette");
            const areas = node("div", "areas");
            const details = node("div", "block-details");
            const hint = node("p", "block-hint", t("Cliquez pour ajouter ou glissez vers une zone.", "Click to add or drag into a section."));
            const note = node("p", "block-hint");
            note.setAttribute("role","status");
            const reset = action(t("Rétablir les composants enregistrés","Restore saved components"),"undo",()=>{
                commit(JSON.parse(f.value), null);
            });
            const header = node("div", "block-head");
            header.append(node("strong","",t("Insérer","Insert")),reset);
            wrapper.append(header,palette,hint,areas,details,note);
            const items = () => JSON.parse(s.values.get(f.id));
            const pageType = {label:"Page name",labelFr:"Nom de la page"};
            const kind = id => f.pages && id==="page" ? pageType : f.kinds.find(k=>k.id===id);
            const pages = () => f.pages ? items().filter(x=>x.kind==="page") : [];
            const pageOptions = () => pages().map(x=>({id:x.id,label:x.text || t("Sans titre","Untitled")}));
            const containers=f.kinds.filter(x=>x.container);
            const isContainer=row=>!!row && containers.some(k=>k.id===row.kind);
            const owner = row => f.pages && (row?.kind==="page" ? row : ancestors(items(),row).find(x=>x.kind==="page"));
            function slots(exclude) {
                const list=items();
                const blocked=subtree(list,exclude);
                const groups=list.filter(row=>isContainer(row) && !blocked.has(row.id));
                return [...f.slots,...pageOptions(),...groups.map(row=>{
                    const path=[row,...ancestors(list,row)];
                    return {id:row.id,label:path.map(x=>x.text || fieldLabel(kind(x.kind))).join("  ‹  ")+" · "+row.id};
                })];
            }
            const visibleSlots = () => {
                const page = owner(current());
                return page ? pageOptions().filter(x=>x.id===page.id) : [...f.slots];
            };
            const pageBar = node("div","page-bar");
            const picker = label(node("select","value"),t("Page à modifier","Edit page"));
            const pageEdit = action(t("Modifier la page","Edit page settings"),"properties",()=>selectPage(picker.value));
            const pageAdd = action(t("Nouvelle page","New page"),"add",()=>{
                const id = fresh("page");
                const text = t("Page sans titre","Untitled page");
                commit([...items(),{id,kind:"page",slot:"pages",text,target:""}],id);
            },true);
            pageAdd.dataset.newPage = "";
            if (f.pages) {
                pageBar.append(picker,pageEdit,pageAdd);
                wrapper.prepend(pageBar);
                picker.onchange = ()=>selectPage(picker.value);
            }
            function selectPage(id) {
                s.block = id;
                s.inspect = true;
                choose(f.id,!!id);
            }
            function syncPages(row) {
                if (!f.pages) return;
                const page = owner(row);
                const choices = [{id:"",label:t("Vue d’ensemble","Overview")},...pageOptions()];
                if (picker.dataset.options!==JSON.stringify(choices)) {
                    picker.dataset.options=JSON.stringify(choices);
                    picker.replaceChildren(...choices.map(x=>new Option(x.label,x.id)));
                }
                picker.value = page?.id || "";
                pageEdit.hidden = !page;
                pageAdd.disabled = s.busy || items().length>=48;
            }
            const current = () => items().find(row=>row.id===s.block);
            const activeSlot = () => {
                const row=current();
                if (isContainer(row) || (f.pages && row?.kind==="page")) return row.id;
                return row?.slot || f.slots[0].id;
            };
            // Keep names readable in Ribbit. A deleted ID may still be in the undo stack.
            s.issuedBlocks ??= new Set();
            for (const row of [...items(),...f.slots]) s.issuedBlocks.add(row.id);
            function fresh(key) {
                let serial = 1;
                while (s.issuedBlocks.has(key + serial)) serial++;
                const id = key + serial;
                s.issuedBlocks.add(id);
                return id;
            }
            const glyph = key => ({title:"text",text:"order",metric:"number",shortcut:"open",note:"note",columns:"columns",panel:"panel",row:"row",stack:"stack",trend:"trend",totals:"blocks",capacity:"capacity",gauges:"gauges"})[key] || "blocks";
            let shown, moving, overlay;
            const folded=s.foldedBlocks ??= new Set();
            function commit(list, id, type = false) {
                if (s.busy || list.length>48) return;
                const before = s.block;
                s.block = id;
                s.inspect = true;
                const previous = s.undo.at(-1);
                edit(f, JSON.stringify(list), type);
                const entry = s.undo.at(-1);
                if (entry?.id===f.id && entry.to===JSON.stringify(list)) {
                    if (entry!==previous) entry.fromBlock = before;
                    entry.toBlock = s.block;
                }
                if (!type) {
                    const el = details.querySelector("input");
                    if (el) {
                        el.focus({preventScroll:true});
                        el.select();
                        details.scrollIntoView({block:"nearest"});
                    }
                    else palette.querySelector("button")?.focus();
                }
            }
            function duplicate(row) {
                const list=items();
                const ids=subtree(list,row.id);
                if (list.length+ids.size>48) return;
                const copies=new Map();
                for (const item of list) if (ids.has(item.id)) copies.set(item.id,fresh(item.kind));
                const clone=list.filter(item=>ids.has(item.id)).map(item=>{
                    const copy={...item,id:copies.get(item.id),slot:copies.get(item.slot) || item.slot};
                    if (f.pages && row.kind==="page" && item.target===row.id) copy.target=copies.get(row.id);
                    if (item.id===row.id && (isContainer(row) || (f.pages && row.kind==="page"))) {
                        copy.text=item.text.slice(0,231).replace(/[\uD800-\uDBFF]$/,"").trimEnd()+t(" (copie)"," (copy)");
                    }
                    return copy;
                });
                list.splice(list.findIndex(item=>item.id===row.id)+1,0,...clone);
                commit(list,copies.get(row.id));
            }
            function insert(key, slot, before) {
                const list = items(), template = kind(key);
                const dest = template.targeted ? f.targets[0] : null;
                const entry = {id:fresh(key),kind:key,slot,text:fieldLabel(dest || template),target:dest?.id || ""};
                const index = list.findIndex(item=>item.id===before);
                list.splice(index<0 ? list.length : index,0,entry);
                commit(list,entry.id);
            }
            function move(id, slot, before) {
                if (before===id) return;
                const list = items(), index = list.findIndex(row=>row.id===id);
                if (index<0) return;
                if (list[index].kind==="page" && f.pages ? slot!=="pages" : !slots(id).some(zone=>zone.id===slot)) return;
                const [row] = list.splice(index,1);
                row.slot = slot;
                const at = list.findIndex(other=>other.id===before && other.slot===slot);
                list.splice(at<0 ? list.length : at,0,row);
                commit(list,id);
            }
            function shift(id,dir) {
                const list = items(), row = list.find(x=>x.id===id);
                const peers = list.filter(x=>x.slot===row.slot);
                const index = peers.indexOf(row);
                if (!peers[index+dir]) return;
                move(id,row.slot,peers[index+(dir<0?-1:2)]?.id);
                areas.querySelector('[data-block="'+id+'"]')?.focus();
            }
            function cleanup() {
                moving = null;
                overlay?.remove();
                overlay = null;
                for (const el of wrapper.querySelectorAll("[data-drop]")) delete el.dataset.drop;
            }
            function dropAt(slot,before) {
                if (!moving || s.busy) return;
                const transfer = moving;
                cleanup();
                if (transfer.id) move(transfer.id,slot,before);
                else insert(transfer.kind,slot,before);
            }
            function showDestinations() {
                if (!ui.shade.hidden) return;
                overlay=node("div","destinations");
                const destinations=visibleSlots();
                const parent=items().find(row=>row.id===activeSlot());
                if (isContainer(parent) && (!moving.id || !subtree(items(),moving.id).has(parent.id))) {
                    destinations.unshift({id:parent.id,label:parent.text});
                }
                for (const slot of destinations) {
                    const zone=node("div","destination");
                    const title=node("span","drop-label",fieldLabel(slot));
                    title.prepend(icon("add"));
                    zone.append(title);
                    zone.dataset.destination=slot.id;
                    zone.ondragover=e=>{
                        if (!moving) return;
                        e.preventDefault();
                        e.dataTransfer.dropEffect=moving.id?"move":"copy";
                        zone.dataset.over="true";
                    };
                    zone.ondragleave=()=>delete zone.dataset.over;
                    zone.ondrop=e=>{
                        e.preventDefault();
                        dropAt(slot.id);
                    };
                    overlay.append(zone);
                }
                ui.paper.append(overlay);
            }
            function dragSource(el, data) {
                el.draggable = true;
                el.ondragstart = e => {
                    moving = data;
                    showDestinations();
                    e.dataTransfer.setData("text/plain",data.id || data.kind);
                    e.dataTransfer.effectAllowed = data.id ? "move" : "copy";
                };
                el.ondragend = cleanup;
            }
            const widgets=f.kinds.filter(k=>k.widget && !k.container);
            for (const template of [...f.kinds.filter(k=>!k.container && !k.widget),...widgets,...containers]) {
                if (template===widgets[0]) palette.append(node("strong","layout-title",t("Tableau de bord","Dashboard")));
                if (template===containers[0]) palette.append(node("strong","layout-title",t("Disposition","Layout")));
                const add = action(fieldLabel(template),glyph(template.id),()=>insert(template.id,activeSlot()),true);
                add.dataset.insert = template.id;
                dragSource(add, {kind:template.id});
                palette.append(add);
            }
            function selectBlock(id,focus=true) {
                s.block = id;
                s.inspect = true;
                choose(f.id,focus);
            }
            function buildAreas(list) {
                areas.replaceChildren();
                for (const parent of ancestors(list,current())) folded.delete(parent.id);
                function branch(section,slot,depth) {
                    const siblings = list.filter(item=>item.slot===slot);
                    if (!siblings.length) section.append(node("p","empty",t("Déposer ici","Drop here")));
                    for (const row of siblings) {
                        const el=action(row.text || fieldLabel(kind(row.kind)),glyph(row.kind),()=>selectBlock(row.id),true);
                        el.dataset.block = row.id;
                        el.setAttribute("aria-current",String(row.id===s.block));
                        el.setAttribute("aria-keyshortcuts","Control+ArrowUp Control+ArrowDown Meta+ArrowUp Meta+ArrowDown");
                        el.onkeydown = e=>{
                            if ((e.ctrlKey || e.metaKey) && ["ArrowUp","ArrowDown"].includes(e.key)) {
                                e.preventDefault();
                                shift(row.id,e.key==="ArrowUp"?-1:1);
                            }
                        };
                        dragSource(el,{id:row.id});
                        if (!isContainer(row)) {
                            section.append(el);
                            continue;
                        }
                        el.dataset.container="";
                        el.append(node("span","child-count",String(list.filter(x=>x.slot===row.id).length)));
                        const children=node("div","children");
                        children.dataset.slot=row.id;
                        children.setAttribute("role","group");
                        children.setAttribute("aria-label",row.text);
                        if (depth>=5) children.classList.add("pd-deep");
                        const head=node("div","group-head");
                        const toggle=action(row.text,"down",()=>{
                            if (folded.has(row.id)) folded.delete(row.id); else folded.add(row.id);
                            expanded();
                        });
                        toggle.dataset.fold=row.id;
                        function expanded() {
                            const open=!folded.has(row.id);
                            toggle.setAttribute("aria-expanded",String(open));
                            const verb=open ? t("Replier","Collapse") : t("Déplier","Expand");
                            label(toggle,verb+" · "+el.querySelector(".pd-caption").textContent);
                            children.hidden=!open;
                        }
                        expanded();
                        head.append(toggle,el);
                        branch(children,row.id,depth+1);
                        section.append(head,children);
                    }
                }
                for (const slot of visibleSlots()) {
                    const section = node("section","slot");
                    section.dataset.slot = slot.id;
                    section.append(node("h3","",f.slots.includes(slot) ? fieldLabel(slot) : t("Sur cette page","On this page")));
                    branch(section,slot.id,0);
                    function destination(e) {
                        const el=e.target.closest("[data-block]") || e.target.closest(".pd-group-head")?.querySelector("[data-block]");
                        const inside=el?.hasAttribute("data-container") && e.clientY>el.getBoundingClientRect().top+8;
                        const zone=e.target.closest("[data-slot]");
                        const id=inside ? el.dataset.block : zone.dataset.slot;
                        if (moving.id && subtree(list,moving.id).has(id)) return null;
                        return {id,before:inside ? null : el?.dataset.block,el:el || zone,mark:inside?"inside":el?"before":"end"};
                    }
                    section.ondragover = e=>{
                        if (!moving || s.busy) return;
                        for (const el of wrapper.querySelectorAll("[data-drop]")) delete el.dataset.drop;
                        const dest=destination(e);
                        if (!dest) return;
                        e.preventDefault();
                        dest.el.dataset.drop=dest.mark;
                    };
                    section.ondrop = e=>{
                        if (!moving || s.busy) return;
                        e.preventDefault();
                        const dest=destination(e);
                        if (dest) dropAt(dest.id,dest.before);
                        else cleanup();
                    };
                    areas.append(section);
                }
            }
            function groupTools(row) {
                if (!containers.length) return;
                const list=items();
                const parent=list.find(x=>x.id===row.slot);
                const tools=node("div","group-tools");
                const group=action(t("Grouper","Group"),"layers",()=>{
                    const box=node("fieldset","group-options");
                    box.append(node("legend","",t("Éléments à grouper","Group items")));
                    for (const item of list.filter(x=>x.slot===row.slot)) {
                        const line=node("label","group-option");
                        const check=node("input");
                        check.type="checkbox";
                        check.value=item.id;
                        check.checked=check.disabled=item.id===row.id;
                        line.append(check,node("span","caption",item.text));
                        box.append(line);
                    }
                    const apply=action(t("Créer le groupe","Create group"),"layers",()=>{
                        const selected=new Set([...box.querySelectorAll("input:checked")].map(x=>x.value));
                        const next=items();
                        const at=next.findIndex(x=>selected.has(x.id));
                        const template=containers.find(x=>x.id==="stack") || containers[0];
                        const id=fresh(template.id);
                        for (const child of next) if (selected.has(child.id)) child.slot=id;
                        next.splice(at,0,{id,slot:row.slot,kind:template.id,text:fieldLabel(template),target:""});
                        commit(next,id);
                    },true);
                    box.append(apply,action(t("Annuler","Cancel"),"close",()=>{
                        box.remove();
                        tools.hidden=false;
                        group.focus();
                    },true));
                    tools.hidden=true;
                    tools.after(box);
                    box.querySelector("input:enabled,button")?.focus();
                    box.scrollIntoView({block:"nearest"});
                },true);
                group.dataset.wrap="";
                tools.append(group);
                if (isContainer(parent)) {
                    tools.append(action(t("Sortir du groupe","Move out"),"up",()=>{
                        const peers=items().filter(x=>x.slot===parent.slot);
                        move(row.id,parent.slot,peers[peers.findIndex(x=>x.id===parent.id)+1]?.id);
                    },true));
                }
                if (isContainer(row) && list.some(x=>x.slot===row.id)) {
                    tools.append(action(t("Dégrouper","Ungroup"),"order",()=>{
                        const next=items();
                        const children=next.filter(x=>x.slot===row.id).map(x=>({...x,slot:row.slot}));
                        const result=next.flatMap(x=>x.id===row.id ? children : x.slot===row.id ? [] : [x]);
                        commit(result,children[0].id);
                    },true));
                }
                details.append(tools);
            }
            function pageTools(row) {
                const tools=node("div","block-tools");
                for (const [dir,name,glyph] of [[-1,t("Avancer dans le menu","Earlier in menu"),"up"],[1,t("Reculer dans le menu","Later in menu"),"down"]]) {
                    const arrow=action(name,glyph,()=>shift(row.id,dir));
                    arrow.dataset.step=dir;
                    tools.append(arrow);
                }
                const copy=action(t("Dupliquer la page","Duplicate page"),"copy",()=>duplicate(row));
                copy.dataset.duplicate="";
                tools.append(copy,action(t("Retirer la page","Remove page"),"trash",()=>{
                    const list=items();
                    const ids=subtree(list,row.id);
                    const link=list.find(item=>item.target===row.id && !ids.has(item.id));
                    if (link) {
                        s.block=link.id;
                        choose(f.id,true);
                        note.textContent=t("Ce raccourci pointe vers la page à retirer. Changez sa destination.","This shortcut links to the page. Change its destination before removing the page.");
                        note.hidden=false;
                        note.scrollIntoView({block:"nearest"});
                        return;
                    }
                    const count=list.filter(item=>item.slot===row.id).length;
                    if (count && !confirm(t("Retirer cette page et ses composants ?","Remove this page and its components?"))) return;
                    commit(list.filter(item=>!ids.has(item.id)),"");
                }));
                details.append(tools);
            }
            function buildDetails(row) {
                details.replaceChildren();
                if (!row) return;
                const updateRow = (patch,typing=false)=>commit(items().map(item=>item.id===row.id?{...item,...patch}:item),row.id,typing);
                const caption = node("label","label",fieldLabel(kind(row.kind)));
                const input = node("input","value");
                input.id = caption.htmlFor = "pd-block-"+f.id;
                input.maxLength = 240;
                input.value = row.text;
                input.oninput = ()=>updateRow({text:input.value},true);
                input.onblur = ()=>{editGroup=null;};
                details.append(caption,input);
                function select(title,options,value,change) {
                    const control = label(node("select","value"),title);
                    for (const opt of options) control.add(new Option(fieldLabel(opt),opt.id));
                    control.value = value;
                    control.onchange = ()=>change(control.value);
                    const pair = node("label","block-choice");
                    pair.append(node("span","",title),control);
                    details.append(pair);
                }
                if (f.pages && row.kind==="page") {
                    pageTools(row);
                    return;
                }
                const hasChildren=isContainer(row) && items().some(x=>x.slot===row.id);
                select(t("Type","Type"),hasChildren ? containers : f.kinds,row.kind,key=>{
                    const target=kind(key).targeted ? (f.targets.find(x=>x.id===row.target) || f.targets[0]).id : "";
                    updateRow({kind:key,target});
                });
                if (kind(row.kind).targeted) {
                    const targets = row.kind==="shortcut" ? [...f.targets,...pageOptions()] : f.targets;
                    select(t("Source","Source"),targets,row.target,target=>{
                        const original = fieldLabel(targets.find(x=>x.id===row.target));
                        const text = current().text;
                        updateRow({target,text:text===original?fieldLabel(targets.find(x=>x.id===target)):text});
                    });
                }
                select(t("Zone","Section"),slots(row.id),row.slot,slot=>move(row.id,slot));
                const tools = node("div","block-tools");
                for (const [dir,name,glyph] of [[-1,t("Monter","Move up"),"up"],[1,t("Descendre","Move down"),"down"]]) {
                    const arrow=action(name,glyph,()=>shift(row.id,dir));
                    arrow.dataset.step=dir;
                    tools.append(arrow);
                }
                const copy=action(t("Dupliquer","Duplicate"),"copy",()=>duplicate(row));
                copy.dataset.duplicate="";
                tools.append(copy,action(t("Retirer","Remove"),"trash",()=>{
                    const ids=subtree(items(),row.id);
                    if (ids.size>1 && !confirm(t("Retirer ce groupe et tout son contenu ?","Remove this group and all its contents?"))) return;
                    const list=items().filter(item=>!ids.has(item.id));
                    commit(list,list.findLast(item=>item.slot===row.slot)?.id || list.find(item=>item.id===row.slot)?.id || "");
                }));
                details.append(tools);
                groupTools(row);
            }
            function sync(force=false) {
                const list = items();
                for (const item of list) s.issuedBlocks.add(item.id);
                if (!list.some(row=>row.id===s.block)) s.block = f.pages ? "" : list[0]?.id;
                const row = list.find(x=>x.id===s.block);
                const structure = JSON.stringify([s.block,list.map(x=>[x.id,x.kind,x.slot,x.target])]);
                if (shown!==structure) {
                    shown=structure;
                    buildAreas(list);
                    buildDetails(row);
                    if (f.pages && row?.kind==="page") {
                        pageBar.after(details);
                        ui.form.scrollTop=0;
                    } else if (containers.length && row) {
                        hint.after(details);
                    } else areas.after(details);
                }
                for (const control of wrapper.querySelectorAll("button,input,select")) {
                    control.disabled = Boolean(s.busy || (control.type==="checkbox" && control.value===row?.id) ||
                        (list.length>=48 && (control.dataset.insert || control.hasAttribute("data-wrap"))));
                }
                syncPages(row);
                reset.hidden = s.values.get(f.id)===f.value;
                const invalid = list.find(x=>!validBlockText(x.text));
                note.textContent = invalid ? t("Saisissez un texte sans $ ni saut de ligne.","Enter text without $ or line breaks.") :
                    list.length>=48 ? t("Limite de 48 composants.","Limit of 48 components.") : "";
                note.hidden=!note.textContent;
                if (containers.length) {
                    const slot=activeSlot();
                    const group=list.find(x=>x.id===slot && isContainer(x));
                    hint.replaceChildren();
                    if (group) {
                        hint.append(t("Insérer dans ","Insert into "),action(group.text,"layers",()=>selectBlock(group.id),true));
                    } else hint.textContent=t("Cliquez pour ajouter ou glissez dans un groupe.","Click to add or drag into a group.");
                }
                if (!row) return;
                for (const block of list) {
                    const el = areas.querySelector('[data-block="'+block.id+'"] .pd-caption');
                    if (!el) continue;
                    const name = block.text || fieldLabel(kind(block.kind));
                    if (el.textContent!==name) {
                        el.textContent=name;
                        label(el.parentElement,name);
                        if (isContainer(block)) {
                            const head=el.closest(".pd-group-head");
                            const toggle=head.querySelector("[data-fold]");
                            const open=toggle.getAttribute("aria-expanded")==="true";
                            label(toggle,(open?t("Replier","Collapse"):t("Déplier","Expand"))+" · "+name);
                            head.nextElementSibling.setAttribute("aria-label",name);
                        }
                    }
                }
                const input=details.querySelector("input");
                if (force || input!==document.activeElement) input.value=row.text;
                input.setAttribute("aria-invalid",String(!validBlockText(row.text)));
                const copy = details.querySelector("[data-duplicate]");
                copy.disabled = Boolean(s.busy || list.length+subtree(list,row.id).size>48);
                const peers=list.filter(x=>x.slot===row.slot);
                for (const button of details.querySelectorAll("[data-step]")) {
                    button.disabled = Boolean(s.busy || !peers[peers.indexOf(row)+Number(button.dataset.step)]);
                }
            }
            fields.set(f.id,{get input(){return details.querySelector("input") || palette.querySelector("button");},sync});
            return wrapper;
        }
        function panelControl(f) {
            const wrapper = node("div", "field");
            wrapper.dataset.field = f.id;
            const title = node("span", "label", fieldLabel(f));
            const list = label(node("div", "order"), fieldLabel(f));
            list.setAttribute("role", "group");
            const note = node("span", "order-note", t("Glisser ou utiliser Ctrl + ↑ ↓", "Drag or use Ctrl + ↑ ↓"));
            const result = node("span", "order-result");
            result.setAttribute("role", "status");
            const reset = action(t("Rétablir l’ordre enregistré","Restore saved order"), "undo", () => {
                edit(f, f.value, false);
                focusPanel(s.panel);
            });
            reset.classList.add("pd-reset");
            wrapper.append(title, reset, list, note, result);
            const buttons = new Map();
            const order = () => s.values.get(f.id).split(",");
            let drag, target, shown;
            function focusPanel(id) {
                const key = buttons.has(id) ? id : order()[0];
                const {handle, row, name} = buttons.get(key);
                handle.focus({preventScroll:true});
                row.scrollIntoView({block:"nearest"});
                result.textContent = name + " · " + (order().indexOf(key) + 1) + " / " + buttons.size;
            }
            function clear() {
                if (!drag) return;
                const current = drag;
                drag = null;
                if (current.hasPointerCapture(current.pointer)) current.releasePointerCapture(current.pointer);
                for (const {row} of buttons.values()) delete row.dataset.drop;
                target = null;
            }
            for (const item of f.items) {
                const {id} = item;
                const name = fieldLabel(item);
                const row = node("div", "order-row");
                row.dataset.panel = id;
                const handle = action(name, "grip", () => focusPanel(id), true);
                handle.setAttribute("aria-keyshortcuts","Control+ArrowUp Control+ArrowDown Meta+ArrowUp Meta+ArrowDown");
                handle.onfocus = () => {
                    s.panel = id;
                    if (s.selected !== f.id) { s.selected = f.id; editGroup = null; update(); }
                    if (s.inspect) message({type:"lily:focus", id:f.id, panel:id});
                };
                const shift = delta => {
                    const keys = order();
                    movePanel(f, id, keys[keys.indexOf(id) + delta]);
                };
                const up = action(t("Monter","Move up") + " · " + name, "up", () => shift(-1));
                const down = action(t("Descendre","Move down") + " · " + name, "down", () => shift(1));
                handle.onkeydown = e => {
                    if (e.key === "Escape" && drag) { e.preventDefault(); e.stopPropagation(); clear(); }
                    if (!(e.ctrlKey || e.metaKey) || !["ArrowUp","ArrowDown"].includes(e.key)) return;
                    e.preventDefault();
                    shift(e.key === "ArrowUp" ? -1 : 1);
                };
                handle.onpointerdown = e => {
                    if (!e.isPrimary || e.button !== 0 || s.busy) return;
                    clear();
                    handle.focus({preventScroll:true});
                    drag = handle;
                    drag.pointer = e.pointerId;
                    handle.setPointerCapture(e.pointerId);
                };
                handle.onpointermove = e => {
                    if (drag !== handle || drag.pointer !== e.pointerId) return;
                    const hit = document.elementFromPoint(e.clientX, e.clientY)?.closest("[data-panel]");
                    target = hit && list.contains(hit) ? hit.dataset.panel : null;
                    const keys = order();
                    for (const [key, controls] of buttons) {
                        if (target === key && key !== id) controls.row.dataset.drop = keys.indexOf(id) < keys.indexOf(key) ? "after" : "before";
                        else delete controls.row.dataset.drop;
                    }
                };
                handle.onpointerup = e => {
                    if (drag !== handle || drag.pointer !== e.pointerId) return;
                    const next = target;
                    clear();
                    if (next) movePanel(f,id,next);
                };
                handle.onlostpointercapture = handle.onpointercancel = clear;
                row.append(handle, up, down);
                buttons.set(id, {handle, row, name, up, down});
            }
            function sync() {
                const value = s.values.get(f.id);
                const keys = order();
                keys.forEach((key, index) => {
                    const {handle, row, up, down} = buttons.get(key);
                    if (value !== shown) list.append(row);
                    handle.disabled = Boolean(s.busy);
                    up.disabled = Boolean(s.busy || !index);
                    down.disabled = Boolean(s.busy || index === keys.length - 1);
                });
                shown = value;
                reset.hidden = value === f.value;
                reset.disabled = Boolean(s.busy);
                wrapper.classList.toggle("pd-selected", s.selected === f.id);
            }
            fields.set(f.id,{get input() { return buttons.get(s.panel)?.handle || buttons.get(order()[0]).handle; }, sync, focusPanel});
            return wrapper;
        }
        function control(f, index) {
            if (f.type === "blocks") return blockControl(f);
            if (f.type === "order") return panelControl(f);
            const wrapper = node("div", "field");
            wrapper.dataset.field = f.id;
            const caption = node("label", "label", fieldLabel(f));
            const line = node("div", "line");
            const input = node(f.type === "select" ? "select" : "input", "value");
            input.id = caption.htmlFor = "pd-input-" + index;
            const reset = action(t("Rétablir la valeur enregistrée", "Restore saved value"), "undo", () => {
                edit(f, f.value, false);
                fields.get(f.id).sync(true);
                input.focus();
            });
            reset.classList.add("pd-reset");
            const error = node("div", "invalid");
            error.id = input.id + "-error";
            input.setAttribute("aria-describedby", error.id);
            let extra;
            if (f.type === "select") {
                for (const value of f.options) input.add(new Option(value, value));
            } else if (f.type === "boolean") {
                input.type = "checkbox";
                input.setAttribute("role", "switch");
                wrapper.classList.add("pd-switch");
            } else if (f.type === "number") {
                input.type = "number";
                input.step = "any";
                if (f.min != null) input.min = f.min;
                if (f.max != null) input.max = f.max;
                if (f.min != null && f.max != null) {
                    extra = label(node("input", "range"), fieldLabel(f));
                    extra.type = "range";
                    extra.min = f.min;
                    extra.max = f.max;
                    extra.step = Number.isInteger(f.value) && Number.isInteger(f.min) && Number.isInteger(f.max) ? "1" : "any";
                }
                wrapper.classList.add("pd-number");
            } else if (f.type === "color") {
                extra = label(node("input", "color"), fieldLabel(f));
                extra.type = "color";
                input.spellcheck = false;
            }
            const focus = () => {
                if (s.selected !== f.id) {
                    s.selected = f.id;
                    editGroup = null;
                    update();
                    if (s.inspect) message({ type: "lily:focus", id: f.id });
                }
            };
            for (const el of [input, extra].filter(Boolean)) {
                el.onfocus = focus;
                el.onblur = () => { editGroup = null; };
                el.oninput = () => {
                    let value = el.value;
                    if (f.type === "boolean") value = el.checked;
                    if (f.type === "number" && value !== "") value = el.valueAsNumber;
                    edit(f, value, !["boolean", "select"].includes(f.type));
                };
            }
            function sync(force = false) {
                const value = s.values.get(f.id), ok = valid(f, value);
                if (f.type === "boolean") input.checked = value;
                else if (force || input !== document.activeElement) input.value = value;
                if (extra && ok) extra.value = value;
                input.disabled = reset.disabled = Boolean(s.busy);
                if (extra) extra.disabled = Boolean(s.busy);
                input.setAttribute("aria-invalid", String(!ok));
                reset.hidden = value === f.value;
                wrapper.classList.toggle("pd-selected", s.selected === f.id);
                error.hidden = ok;
                if (!ok) error.textContent = f.type === "color"
                    ? t("Saisissez une couleur #RRGGBB.", "Use a #RRGGBB color.")
                    : t("Nombre attendu", "Enter a number") + (extra ? " (" + f.min + " – " + f.max + ")" : "");
            }
            if (extra) line.append(extra);
            line.append(input);
            wrapper.append(caption, reset, line, error);
            fields.set(f.id, { input, sync });
            return wrapper;
        }
        function inspector() {
            fields.clear();
            ui.form.replaceChildren();
            if (!selected()) return;
            selectedGroup = selected().group;
            const selector = label(node("select", "group"), t("Groupe de propriétés", "Property group"));
            const visible = viewFields(s);
            const groups = new Map(visible.map(f => [f.group, groupLabel(f)]));
            for (const [group, title] of groups) selector.add(new Option(title, group));
            selector.value = selectedGroup;
            selector.onchange = () => choose(visible.find(f => f.group === selector.value).id, true);
            ui.form.append(selector);
            visible.forEach((f, index) => {
                if (f.group === selectedGroup) ui.form.append(control(f, index));
            });
        }
        function status() {
            const count = pendingCount(s);
            const invalid = s.data.fields.find(f => !valid(f, s.values.get(f.id)));
            let text = t("À jour", "Up to date");
            if (s.saved) text = t("Projet reconstruit", "Project rebuilt");
            if (count) text = count === 1 ? t("1 modification locale", "1 local change")
                : count + t(" modifications locales", " local changes");
            if (invalid) text = t("Valeur à corriger", "Invalid value") + " · " + fieldLabel(invalid);
            if (s.busy) text = s.busy === "save" ? t("Reconstruction…", "Rebuilding…") : t("Lecture…", "Reading…");
            ui.status.textContent = text;
            ui.status.classList.toggle("pd-dirty", count > 0);
            ui.status.classList.toggle("pd-invalid", Boolean(invalid));
            ui.status.disabled = !invalid;
            ui.status.onclick = () => {
                if (!invalid) return;
                if (invalid.type === "blocks") {
                    s.block = JSON.parse(s.values.get(invalid.id)).find(row=>!validBlockText(row.text))?.id;
                }
                choose(invalid.id, true);
            };
            ui.save.disabled = Boolean(!count || s.busy || invalid || s.conflict);
            ui.undo.disabled = Boolean(!s.undo.length || s.busy);
            ui.redo.disabled = Boolean(!s.redo.length || s.busy);
            ui.reload.disabled = ui.code.disabled = Boolean(s.busy);
            ui.configureViews.disabled = Boolean(s.busy || !s.data.viewsRevision);
            ui.save.setAttribute("aria-busy", String(s.busy === "save"));
        }
        function notice() {
            const kind = s.notice;
            if (ui.notice.dataset.state === (kind || "")) return;
            ui.notice.dataset.state = kind || "";
            ui.notice.replaceChildren();
            ui.notice.hidden = !kind;
            if (!kind) return;
            const messages = {
                readError: t("Lecture impossible. Vérifiez la connexion au projet.", "Could not read the project. Check the connection."),
                writeError: t("Échec de l’enregistrement ou de la compilation. Brouillon conservé.",
                    "Save or build failed. Your draft is still here."),
                conflict: t("Le fichier a changé sur le disque. Vérifiez les modifications avant d’enregistrer.",
                    "The file changed on disk. Check for changes before saving."),
                collision: t("La même propriété a changé sur le disque. Votre brouillon reste local.",
                    "A property also changed on disk. Your draft is still local."),
                merged: t("Modifications externes intégrées. Vérifiez le résultat avant d’enregistrer.",
                    "External changes merged. Review before saving."),
                confirm: t("Remplacer le brouillon par la version du disque ?", "Replace your draft with the version on disk?"),
                empty: t("Aucune propriété modifiable dans ce projet.", "No editable properties in this project.")
            };
            ui.notice.append(node("span", "", messages[kind]));
            if (kind === "confirm") {
                ui.notice.append(action(t("Abandonner le brouillon", "Discard draft"), null, () => request(host, "discard"), true));
            } else if (kind === "collision") {
                ui.notice.append(action(t("Utiliser le disque", "Use disk version"), null, () => {
                    s.notice = "confirm";
                    update();
                }, true));
            } else if (kind === "readError" || kind === "conflict") {
                ui.notice.append(action(t("Actualiser", "Reload"), "reload", load, true));
            }
            if (s.data && kind !== "empty" && kind !== "conflict" && kind !== "collision") {
                ui.notice.append(action(t("Fermer", "Close"), "close", () => {
                    s.notice = kind === "confirm" ? "collision" : null;
                    update();
                }));
            }
        }
        function update() {
            if (!ui) return;
            notice();
            if (!ui.frame) {
                ui.wait.hidden = Boolean(s.notice);
                return;
            }
            for (const [id, row] of rows) {
                row.setAttribute("aria-current", String(s.selected === id));
                row.classList.toggle("pd-modified", s.values.get(id) !== s.data.fields.find(f => f.id === id).value);
            }
            for (const item of fields.values()) item.sync();
            ui.syncPages?.();
            status();
            pressed(ui.inspect, s.inspect);
            for (const [id, button] of Object.entries(ui.devices)) pressed(button, s.device === id);
        }

        function render() {
            observer.disconnect();
            clearTimeout(renderTimer);
            editGroup = null;
            origin = null;
            const noticeBar = node("div", "notice");
            noticeBar.setAttribute("role", "status");
            const wait = node("p", "wait", t("Ouverture du projet…", "Opening project…"));
            ui = { notice: noticeBar, wait };
            const shell = node("div", "editor");
            root.replaceChildren(shell);
            if (!s.data) {
                shell.append(noticeBar, wait);
                update();
                return;
            }
            const data = s.data;
            s.device=currentView(s).id;
            const visible=viewFields(s);
            if(!visible.some(f=>f.id===s.selected)) {
                const base=selected()?.overrides || s.selected;
                s.selected=(visible.find(f=>f.id===base || f.overrides===base) || visible[0])?.id;
                s.block=s.panel="";
            }
            const bar = node("div", "toolbar");
            const start = node("div", "start");
            const middle = node("div", "viewport");
            const end = node("div", "end");
            ui.showLayers = action(layerLabel(), "layers", () => {
                left = !left;
                if (left && narrow()) right = false;
                panels();
            });
            ui.showProps = action(propertyLabel(), "properties", () => {
                right = !right;
                if (right && narrow()) left = false;
                panels();
            });
            ui.undo = action(t("Annuler", "Undo") + " (Ctrl+Z)", "undo", () => history(true));
            ui.redo = action(t("Rétablir", "Redo") + " (Ctrl+Y)", "redo", () => history(false));
            const name = node("strong", "name", data.name);
            name.title = data.name;
            start.append(ui.showLayers, name, ui.undo, ui.redo);
            const blocks = visible.find(f=>f.type==="blocks");
            if (blocks) {
                const insert=action(t("Ajouter un composant","Add component"),"add",()=>{
                    choose(blocks.id,false);
                    const first = ui.form.querySelector("[data-insert]");
                    first?.focus();
                    first?.scrollIntoView({block:"nearest"});
                });
                insert.classList.add("pd-insert");
                start.append(insert);
            }
            ui.inspect = action(t("Sélectionner dans l’aperçu", "Select in preview"), "inspect", () => {
                s.inspect = !s.inspect;
                update();
                preview();
            });
            middle.append(ui.inspect, node("span", "divider"));
            ui.devices = Object.create(null);
            const strip = node("div","view-list");
            strip.setAttribute("role","group");
            strip.setAttribute("aria-label",t("Vues du projet","Project views"));
            for (const view of s.views) {
                const key=view.id;
                const button = action(view.label+" · "+view.width+" × "+view.height, view.formFactor==="mobile"?"phone":view.formFactor, () => {
                    if(s.device===key || s.busy)return;
                    s.device=key;
                    // A fresh frame clears any inline draft styles from the previous layer.
                    render();
                    ui.devices[key].focus();
                });
                button.dataset.device = key;
                button.append(node("span","caption",view.label));
                ui.devices[key] = button;
                strip.append(button);
            }
            ui.configureViews=action(t("Configurer les vues","Configure views"),"properties",()=>{
                editProjectViews(s.views,s.data.fields,s.device,(views,id)=>{
                    if(JSON.stringify(views)!==JSON.stringify(s.views)) {
                        s.undo.push({views:true,from:[s.views,s.device],to:[views,id]});
                        s.redo.length=0;
                        s.saved=false;
                    }
                    s.views=views;
                    s.device=id;
                    render();
                    ui.devices[s.device]?.focus();
                });
            });
            ui.configureViews.id="pd-configure-views";
            middle.append(strip,ui.configureViews);
            const zoom = label(node("select", "zoom"), "Zoom");
            for (const [key, title] of [["fit", t("Ajuster", "Fit")], [".5", "50%"], [".75", "75%"], ["1", "100%"], ["1.25", "125%"]]) {
                zoom.add(new Option(title, key));
            }
            zoom.value = s.zoom;
            zoom.onchange = () => { s.zoom = zoom.value; resize(); };
            middle.append(zoom);
            ui.reload = action(refreshLabel(), "reload", load);
            ui.code = action("Code", "code", () => {
                const field = selected();
                const row = field?.lines?.find(item=>item.id===s.block);
                host.code(data.file,row?.line || field?.line);
            }, true);
            ui.code.title = t("Ouvrir dans Code", "Open in Code") + " · " + data.file;
            ui.save = action(t("Enregistrer et reconstruire", "Save and rebuild"), "save", save, true);
            ui.save.classList.add("pd-save");
            ui.save.title += " (Ctrl+S)";
            end.append(ui.reload, ui.code, ui.save, ui.showProps);
            bar.append(start, middle, end);

            const body = node("div", "body");
            const stage = ui.stage = node("div", "stage");
            const paper = ui.paper = node("div", "paper");
            const frame = ui.frame = node("iframe", "frame");
            frame.title = frameLabel();
            frame.referrerPolicy = "no-referrer";
            origin = new URL(data.preview).origin;
            frame.setAttribute("sandbox", "allow-scripts allow-same-origin allow-forms");
            const cover = node("div", "cover");
            const pending = node("span", "", t("Chargement de l’aperçu…", "Loading preview…"));
            cover.append(pending);
            frame.onload = () => {
                if (frame !== ui.frame) return;
                clearTimeout(renderTimer);
                cover.hidden = true;
                preview();
            };
            renderTimer = setTimeout(() => {
                pending.textContent = t("L’aperçu tarde à répondre.", "The preview is taking longer than expected.");
                cover.append(action(refreshLabel(), "reload", load, true));
            }, 12000);
            frame.src = data.preview;
            paper.append(frame);
            stage.append(paper);
            const board = node("div", "board");
            board.append(stage, cover);
            ui.shade = node("div", "shade");
            ui.shade.onclick = () => { left = right = false; panels(); };
            function pane(title, className, toggle) {
                const pane = node("aside", className);
                pane.setAttribute("aria-label", title);
                const head = node("div", "head");
                head.append(node("h2", "", title), action(t("Fermer", "Close") + " · " + title, "close", () => {
                    toggle.click();
                    toggle.focus();
                }));
                pane.append(head);
                return pane;
            }
            ui.layers = pane(layerLabel(), "layers", ui.showLayers);
            ui.props = pane(propertyLabel(), "props", ui.showProps);
            ui.form = node("div", "form");
            ui.props.append(ui.form);
            const foot = node("div", "foot");
            ui.status = node("button", "status");
            ui.status.type = "button";
            ui.status.setAttribute("aria-live", "polite");
            const path = node("span", "path", data.file);
            path.title = data.file;
            ui.size = node("span", "size");
            const open = label(node("a", "action"), t("Ouvrir l’aperçu", "Open preview"));
            open.href = data.preview;
            open.target = "_blank";
            open.rel = "noopener noreferrer";
            open.append(icon("open"));
            foot.append(ui.status, path, ui.size, open);
            body.append(ui.layers, board, ui.shade, ui.props);
            shell.append(bar, noticeBar, body, foot);
            if (!visible.length) s.notice = "empty";
            else if(s.notice==="empty")s.notice=null;
            ui.devices[s.device].scrollIntoView({block:"nearest",inline:"nearest"});
            inspector();
            layers();
            panels();
            observer.observe(root);
            observer.observe(stage);
            update();
        }
        window.addEventListener("message", event => {
            if (!ui?.frame || event.source !== ui.frame.contentWindow || event.origin !== origin) return;
            if (event.data?.type === "lily:ready") return preview();
            if (!s.inspect) return;
            if (event.data?.type === "lily:move") {
                const {id, panel, target} = event.data;
                const field=viewFields(s).find(f=>f.id===id && f.type==="order");
                if(field)movePanel(field, panel, target);
            }
            if (event.data?.type === "lily:select") {
                if (event.data.block) s.block = event.data.block;
                choose(event.data.id, true);
            }
        }, { signal });
        document.addEventListener("keydown", event => {
            if (!ui?.frame || event.defaultPrevented || event.isComposing || event.altKey ||
                !root.isConnected || root.clientWidth === 0 || document.querySelector("dialog[open],[aria-modal=true]")) return;
            if (event.key === "Escape" && narrow() && (left || right)) {
                event.preventDefault();
                const toggle = left ? ui.showLayers : ui.showProps;
                left = right = false;
                panels();
                toggle.focus();
                return;
            }
            if (!event.ctrlKey && !event.metaKey) return;
            if (!root.contains(event.target) && event.target !== document.body) return;
            const key = event.key.toLowerCase();
            if (!["s", "z", "y"].includes(key)) return;
            if (event.target.type === "search" && key !== "s") return;
            event.preventDefault();
            if (key === "s") save();
            else history(key === "z" && !event.shiftKey);
        }, { capture: true, signal });
        return { root, host, render, update, choose, lang: french(), destroy() {
            lifetime.abort();
            observer.disconnect();
            clearTimeout(renderTimer);
        } };
    }

    function connect() {
        const root = document.getElementById("project-design");
        const host = window.lilyProject;
        if (mounted?.root === root && mounted?.host === host && mounted?.lang === french()) return;
        mounted?.destroy();
        mounted = null;
        if (!root || !host || typeof host.request !== "function") return;
        mounted = createEditor(root, host);
        mounted.render();
        request(host, "read");
    }
    const observer = new MutationObserver(connect);
    observer.observe(document.documentElement, { subtree: true, childList: true, attributes: true, attributeFilter: ["lang"] });
    window.addEventListener("lily:reveal", ({ detail }) => {
        const rail = document.getElementById("rail-design");
        if (!rail || !window.lilyProject || !document.getElementById("project-code")) return;
        session(window.lilyProject).reveal = detail;
        rail.click();
    });
    window.addEventListener("load", connect);
    window.addEventListener("lily:project", connect);
    window.addEventListener("beforeunload", event => {
        const host = window.lilyProject;
        if (host && pendingCount(session(host))) {
            event.preventDefault();
            event.returnValue = "";
        }
    });
    connect();
})();
