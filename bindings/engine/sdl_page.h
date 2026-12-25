/*
 * sdl_page.h: the mouse, the keys, the text and the cursor of a LilyFrame page that covers a part of an SDL3 window. To copy
 * as it is, with lilyframe_load.h, which is included before it.
 *
 *     static sdl_page hud;                                     its view, its window and its place are given by the engine
 *     while (SDL_PollEvent(&event))
 *         if (!sdl_page_event(&hud, &event)) ...               the engine's own
 *     while (lfe.view_poll(hud.view, &said, text, room) == LFE_OK)
 *         if (!sdl_page_said(&hud, &said, text)) ...           what the page says to the program
 *
 * The pointer is the page's where it shows something, and the engine's elsewhere. A button that went down on one side keeps
 * the pointer there until it is let go. A key is the engine's too, unless a field of the page is being typed in.
 */
#ifndef SDL_PAGE_H
#define SDL_PAGE_H

typedef struct {
    lfe_view view; /* 0: no page, everything is the engine's */
    SDL_Window *window;
    float left, top; /* where the page is in the window, in pixels */
    float scale;     /* pixels for one of the page's CSS pixels */
    float density;   /* pixels for one of the window's units, in which SDL gives the pointer */

    /* Its own. */
    uint32_t held, elsewhere; /* the buttons that went down on the page, and on the rest */
    bool hovered, keyboard, caret, composing;
    SDL_Cursor *cursor;
} sdl_page;

static uint32_t sdl_page_mods(SDL_Keymod m) {
    return (m & SDL_KMOD_SHIFT ? LFE_MOD_SHIFT : 0) | (m & SDL_KMOD_CTRL ? LFE_MOD_CONTROL : 0) |
           (m & SDL_KMOD_ALT ? LFE_MOD_ALT : 0) | (m & SDL_KMOD_GUI ? LFE_MOD_SUPER : 0);
}

/* A point of the window in the page's CSS pixels. */
static SDL_FPoint sdl_page_point(const sdl_page *p, float x, float y) {
    return (SDL_FPoint){(x * p->density - p->left) / p->scale, (y * p->density - p->top) / p->scale};
}

static uint32_t sdl_page_alpha(const sdl_page *p, SDL_FPoint at) {
    uint32_t alpha = 0;
    LFE(view_alpha_at(p->view, at.x, at.y, &alpha));
    return alpha;
}

/* The system gives text, and shows its input method, only while a field of the page is being typed in. */
static void sdl_page_typing(sdl_page *p) {
    if (p->keyboard && p->caret) SDL_StartTextInput(p->window);
    else SDL_StopTextInput(p->window);
}

static void sdl_page_keyboard(sdl_page *p, bool to_page) {
    if (p->keyboard == to_page) return;
    if (p->composing) {
        /* What an input method had not finished goes with it. */
        SDL_ClearComposition(p->window);
        LFE(view_compose(p->view, NULL, 0, 0, 0));
        p->composing = false;
    }
    p->keyboard = to_page;
    LFE(view_focus(p->view, to_page));
    sdl_page_typing(p);
}

static bool sdl_page_pointer(sdl_page *p, uint32_t kind, float x, float y, uint32_t button) {
    SDL_FPoint at = sdl_page_point(p, x, y);
    bool mine = p->held || (!p->elsewhere && sdl_page_alpha(p, at));
    if (mine) LFE(view_pointer(p->view, kind, at.x, at.y, button, sdl_page_mods(SDL_GetModState())));
    else if (p->hovered) LFE(view_pointer(p->view, LFE_POINTER_LEAVE, 0, 0, 0, 0));
    /* Elsewhere the cursor is the engine's: it is only given back. */
    if (mine || p->hovered) SDL_SetCursor(mine && p->cursor ? p->cursor : SDL_GetDefaultCursor());
    p->hovered = mine;
    if (kind == LFE_POINTER_DOWN) {
        if (mine) p->held |= 1u << button;
        else p->elsewhere |= 1u << button;
        sdl_page_keyboard(p, mine);
    } else if (kind == LFE_POINTER_UP) {
        p->held &= ~(1u << button);
        p->elsewhere &= ~(1u << button);
    }
    return mine;
}

static bool sdl_page_wheel(sdl_page *p, const SDL_MouseWheelEvent *e) {
    SDL_FPoint at = sdl_page_point(p, e->mouse_x, e->mouse_y);
    if (!sdl_page_alpha(p, at)) return false;
    uint32_t unit = LFE_WHEEL_NOTCHES;
    float dx = e->x, dy = -e->y;
#ifdef SDL_PLATFORM_MACOS
    /* SDL gives a trackpad's pixels there as tenths of a notch. A gesture has whole numbers too: they are among fractions. */
    static Uint64 fraction;
    if (dx != SDL_truncf(dx) || dy != SDL_truncf(dy)) fraction = e->timestamp;
    if (fraction && e->timestamp - fraction < SDL_NS_PER_SECOND / 2) {
        unit = LFE_WHEEL_PIXELS;
        dx *= 10;
        dy *= 10;
    }
#endif
    LFE(view_wheel(p->view, at.x, at.y, dx, dy, unit, sdl_page_mods(SDL_GetModState())));
    return true;
}

/* A key by its place: SDL's scancodes, KeyboardEvent.code's names. */
static uint32_t sdl_page_key_at(SDL_Scancode at) {
    static const char *const names[] = {
        [SDL_SCANCODE_RETURN] = "Enter", [SDL_SCANCODE_ESCAPE] = "Escape", [SDL_SCANCODE_BACKSPACE] = "Backspace",
        [SDL_SCANCODE_TAB] = "Tab", [SDL_SCANCODE_SPACE] = "Space", [SDL_SCANCODE_MINUS] = "Minus",
        [SDL_SCANCODE_EQUALS] = "Equal", [SDL_SCANCODE_LEFTBRACKET] = "BracketLeft",
        [SDL_SCANCODE_RIGHTBRACKET] = "BracketRight", [SDL_SCANCODE_BACKSLASH] = "Backslash",
        [SDL_SCANCODE_NONUSHASH] = "Backslash", [SDL_SCANCODE_SEMICOLON] = "Semicolon", [SDL_SCANCODE_APOSTROPHE] = "Quote",
        [SDL_SCANCODE_GRAVE] = "Backquote", [SDL_SCANCODE_COMMA] = "Comma", [SDL_SCANCODE_PERIOD] = "Period",
        [SDL_SCANCODE_SLASH] = "Slash", [SDL_SCANCODE_CAPSLOCK] = "CapsLock", [SDL_SCANCODE_PRINTSCREEN] = "PrintScreen",
        [SDL_SCANCODE_SCROLLLOCK] = "ScrollLock", [SDL_SCANCODE_PAUSE] = "Pause", [SDL_SCANCODE_INSERT] = "Insert",
        [SDL_SCANCODE_HOME] = "Home", [SDL_SCANCODE_PAGEUP] = "PageUp", [SDL_SCANCODE_DELETE] = "Delete",
        [SDL_SCANCODE_END] = "End", [SDL_SCANCODE_PAGEDOWN] = "PageDown", [SDL_SCANCODE_RIGHT] = "ArrowRight",
        [SDL_SCANCODE_LEFT] = "ArrowLeft", [SDL_SCANCODE_DOWN] = "ArrowDown", [SDL_SCANCODE_UP] = "ArrowUp",
        [SDL_SCANCODE_NUMLOCKCLEAR] = "NumLock", [SDL_SCANCODE_KP_DIVIDE] = "NumpadDivide",
        [SDL_SCANCODE_KP_MULTIPLY] = "NumpadMultiply", [SDL_SCANCODE_KP_MINUS] = "NumpadSubtract",
        [SDL_SCANCODE_KP_PLUS] = "NumpadAdd", [SDL_SCANCODE_KP_ENTER] = "NumpadEnter", [SDL_SCANCODE_KP_0] = "Numpad0",
        [SDL_SCANCODE_KP_PERIOD] = "NumpadDecimal", [SDL_SCANCODE_KP_EQUALS] = "NumpadEqual",
        [SDL_SCANCODE_NONUSBACKSLASH] = "IntlBackslash", [SDL_SCANCODE_APPLICATION] = "ContextMenu",
        [SDL_SCANCODE_LCTRL] = "ControlLeft", [SDL_SCANCODE_LSHIFT] = "ShiftLeft", [SDL_SCANCODE_LALT] = "AltLeft",
        [SDL_SCANCODE_LGUI] = "MetaLeft", [SDL_SCANCODE_RCTRL] = "ControlRight", [SDL_SCANCODE_RSHIFT] = "ShiftRight",
        [SDL_SCANCODE_RALT] = "AltRight", [SDL_SCANCODE_RGUI] = "MetaRight", [SDL_SCANCODE_0] = "Digit0",
    };
    static const struct {
        SDL_Scancode first, last;
        const char *name;
        int from;
    } rows[] = {
        {SDL_SCANCODE_A, SDL_SCANCODE_Z, "Key%c", 'A'},
        {SDL_SCANCODE_1, SDL_SCANCODE_9, "Digit%d", 1},
        {SDL_SCANCODE_KP_1, SDL_SCANCODE_KP_9, "Numpad%d", 1},
        {SDL_SCANCODE_F1, SDL_SCANCODE_F12, "F%d", 1},
        {SDL_SCANCODE_F13, SDL_SCANCODE_F24, "F%d", 13},
    };
    char name[16];
    for (size_t i = 0; i < SDL_arraysize(rows); i++) {
        if (at < rows[i].first || at > rows[i].last) continue;
        SDL_snprintf(name, sizeof name, rows[i].name, rows[i].from + (int)(at - rows[i].first));
        return lfe.key_from_name(name);
    }
    return (size_t)at < SDL_arraysize(names) ? lfe.key_from_name(names[at]) : 0;
}

/* The letter of a shortcut, or what a key types where SDL gives no text (which it does while a field is being typed in). */
static const char *sdl_page_letter(const sdl_page *p, const SDL_KeyboardEvent *e, uint32_t mods) {
    static char letter[5];
    /* (Control and Alt together are AltGr, which types.) */
    bool shortcut = mods & LFE_MOD_SUPER || (mods & LFE_MOD_CONTROL && !(mods & LFE_MOD_ALT));
    if (!shortcut && SDL_TextInputActive(p->window)) return NULL;
    SDL_Keycode typed = shortcut ? e->key : SDL_GetKeyFromScancode(e->scancode, e->mod, false);
    if (typed < ' ' || typed == SDLK_DELETE || typed >= SDLK_EXTENDED_MASK) return NULL;
    *SDL_UCS4ToUTF8(typed, letter) = 0;
    return letter;
}

static bool sdl_page_key(sdl_page *p, const SDL_KeyboardEvent *e) {
    if (!p->keyboard) return false;
    /* What an input method composes with a key is its own; a key let go is always told. */
    if (e->down && p->composing) return true;
    uint32_t mods = sdl_page_mods(e->mod);
#ifdef SDL_PLATFORM_MACOS
    const uint32_t paste = LFE_MOD_SUPER;
#else
    const uint32_t paste = LFE_MOD_CONTROL;
#endif
    if (e->down && e->key == SDLK_V && mods & paste) {
        char *held = SDL_GetClipboardText();
        if (held) LFE(view_clipboard(p->view, held, (uint32_t)SDL_strlen(held)));
        SDL_free(held);
    }
    uint32_t action = !e->down ? LFE_KEY_UP : e->repeat ? LFE_KEY_REPEAT : LFE_KEY_DOWN;
    LFE(view_key(p->view, action, sdl_page_key_at(e->scancode), mods, e->down ? sdl_page_letter(p, e, mods) : NULL));
    return p->caret;
}

/* SDL counts the selection of a composed text in characters, the library in bytes; -1 is none: the caret at the end. */
static uint32_t sdl_page_bytes(const char *text, Sint32 characters) {
    const char *at = text;
    while (*at && characters-- != 0) SDL_StepUTF8(&at, NULL);
    return (uint32_t)(at - text);
}

/* true: the event is the page's alone. */
static bool sdl_page_event(sdl_page *p, const SDL_Event *e) {
    if (!p->view) return false;
    switch (e->type) {
    case SDL_EVENT_MOUSE_MOTION:
        return sdl_page_pointer(p, LFE_POINTER_MOVE, e->motion.x, e->motion.y, 0);
    case SDL_EVENT_MOUSE_BUTTON_DOWN:
    case SDL_EVENT_MOUSE_BUTTON_UP: {
        static const uint32_t buttons[] = {0, LFE_BUTTON_LEFT, LFE_BUTTON_MIDDLE, LFE_BUTTON_RIGHT}; /* SDL's 1, 2, 3 */
        if (e->button.button > SDL_BUTTON_RIGHT) return false;
        uint32_t kind = e->button.down ? LFE_POINTER_DOWN : LFE_POINTER_UP;
        return sdl_page_pointer(p, kind, e->button.x, e->button.y, buttons[e->button.button]);
    }
    case SDL_EVENT_MOUSE_WHEEL:
        return sdl_page_wheel(p, &e->wheel);
    case SDL_EVENT_WINDOW_MOUSE_LEAVE:
        if (p->hovered && !p->held) LFE(view_pointer(p->view, LFE_POINTER_LEAVE, 0, 0, 0, 0));
        p->hovered = p->held != 0;
        return false;
    case SDL_EVENT_KEY_DOWN:
    case SDL_EVENT_KEY_UP:
        return sdl_page_key(p, &e->key);
    case SDL_EVENT_TEXT_INPUT:
        /* Behind its key, or without one: composed, dictated, chosen in a list of signs. */
        p->composing = false;
        if (p->keyboard) LFE(view_text(p->view, e->text.text, (uint32_t)SDL_strlen(e->text.text)));
        return p->keyboard;
    case SDL_EVENT_TEXT_EDITING: {
        const char *text = e->edit.text;
        uint32_t start = sdl_page_bytes(text, e->edit.start), end = start;
        if (e->edit.start >= 0 && e->edit.length >= 0) end = sdl_page_bytes(text, e->edit.start + e->edit.length);
        p->composing = *text != 0;
        if (p->keyboard) LFE(view_compose(p->view, text, (uint32_t)SDL_strlen(text), start, end));
        return p->keyboard;
    }
    case SDL_EVENT_WINDOW_MINIMIZED:
    case SDL_EVENT_WINDOW_RESTORED:
        LFE(view_visible(p->view, e->type == SDL_EVENT_WINDOW_RESTORED));
        return false;
    case SDL_EVENT_WINDOW_FOCUS_LOST:
    case SDL_EVENT_WINDOW_FOCUS_GAINED:
        LFE(view_focus(p->view, p->keyboard && e->type == SDL_EVENT_WINDOW_FOCUS_GAINED));
        return false;
    case SDL_EVENT_SYSTEM_THEME_CHANGED:
        LFE(view_color_scheme(p->view, SDL_GetSystemTheme() == SDL_SYSTEM_THEME_DARK));
        return false;
    }
    return false;
}

static SDL_Cursor *sdl_page_cursor(const char *css) {
    static const struct {
        const char *css;
        SDL_SystemCursor id;
    } looks[] = {
        {"pointer", SDL_SYSTEM_CURSOR_POINTER},           {"text", SDL_SYSTEM_CURSOR_TEXT},
        {"wait", SDL_SYSTEM_CURSOR_WAIT},                 {"progress", SDL_SYSTEM_CURSOR_PROGRESS},
        {"crosshair", SDL_SYSTEM_CURSOR_CROSSHAIR},       {"not-allowed", SDL_SYSTEM_CURSOR_NOT_ALLOWED},
        {"move", SDL_SYSTEM_CURSOR_MOVE},                 {"grab", SDL_SYSTEM_CURSOR_MOVE},
        {"grabbing", SDL_SYSTEM_CURSOR_MOVE},             {"ew-resize", SDL_SYSTEM_CURSOR_EW_RESIZE},
        {"col-resize", SDL_SYSTEM_CURSOR_EW_RESIZE},      {"ns-resize", SDL_SYSTEM_CURSOR_NS_RESIZE},
        {"row-resize", SDL_SYSTEM_CURSOR_NS_RESIZE},      {"nwse-resize", SDL_SYSTEM_CURSOR_NWSE_RESIZE},
        {"nesw-resize", SDL_SYSTEM_CURSOR_NESW_RESIZE},
    };
    static SDL_Cursor *made[SDL_SYSTEM_CURSOR_COUNT];
    for (size_t i = 0; i < SDL_arraysize(looks); i++) {
        if (SDL_strcmp(looks[i].css, css) != 0) continue;
        SDL_SystemCursor id = looks[i].id;
        if (!made[id]) made[id] = SDL_CreateSystemCursor(id);
        return made[id];
    }
    return NULL; /* the system's own arrow */
}

/* The page has ended, and its view with it: the engine goes on without it. */
static void sdl_page_forget(sdl_page *p) {
    if (p->hovered) SDL_SetCursor(SDL_GetDefaultCursor());
    if (p->keyboard) SDL_StopTextInput(p->window);
    p->view = 0;
    p->held = p->elsewhere = 0;
    p->hovered = p->keyboard = p->caret = p->composing = false;
    p->cursor = NULL;
}

/* true: what the page said was for its window. */
static bool sdl_page_said(sdl_page *p, const lfe_event *e, const char *text) {
    switch (e->kind) {
    case LFE_EVENT_CURSOR:
        p->cursor = sdl_page_cursor(text);
        if (p->hovered) SDL_SetCursor(p->cursor ? p->cursor : SDL_GetDefaultCursor());
        return true;
    case LFE_EVENT_CARET: {
        /* The input method's window goes below the caret, in the window's units. */
        float unit = p->scale / p->density;
        SDL_Rect area = {(int)(p->left / p->density + e->x * unit), (int)(p->top / p->density + e->y * unit), 1, (int)(e->height * unit)};
        p->caret = e->value == 1;
        if (p->caret) SDL_SetTextInputArea(p->window, &area, 0);
        sdl_page_typing(p);
        return true;
    }
    case LFE_EVENT_CLIPBOARD:
        SDL_SetClipboardText(text);
        return true;
    }
    return false;
}

#endif
