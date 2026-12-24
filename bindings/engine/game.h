/*
 * game.h: the game behind the page, the same for both engines: what the player has, and what the page may ask. Plain data of
 * the program's: the page (../examples/hud.fletx) shows it, and never holds it. Included after lilyframe_load.h.
 */
#include <math.h>

typedef struct {
    const char *name, *rank;
    int count, price, heals;
} game_item;

static struct {
    int health;
    float life; /* the health as the scene shows it, 0 to 1: it follows the other */
    float wave; /* seconds since an item was used */
    float time;
    game_item bag[3];
} game = {40, 0.4f, 9, 0, {{"Potion", "common", 3, 12, 20}, {"Elixir", "epic", 1, 250, 60}, {"Poison", "rare", 2, 40, -30}}};

/* Gives the page its values: `health` and `items`, the store of hud.fletx. */
static void game_show(lfe_view page) {
    char items[512];
    size_t length = 0;
    for (int i = 0; i < 3; i++) {
        const game_item *item = &game.bag[i];
        if (item->count == 0) continue;
        length += (size_t)snprintf(items + length, sizeof items - length, "%c{\"name\":\"%s\",\"count\":%d,\"rank\":\"%s\"}",
                                   length ? ',' : '[', item->name, item->count, item->rank);
    }
    length += (size_t)snprintf(items + length, sizeof items - length, length ? "]" : "[]");
    LFE(view_set_int(page, "health", game.health));
    LFE(view_set(page, "items", items, (uint32_t)length));
}

/* The item the page means: the arguments of its calls are a JSON array, ["Potion"]. */
static game_item *game_named(const char *arguments) {
    for (int i = 0; i < 3; i++) {
        char wanted[64];
        snprintf(wanted, sizeof wanted, "[\"%s\"]", game.bag[i].name);
        if (strcmp(arguments, wanted) == 0) return &game.bag[i];
    }
    return NULL;
}

/* The page's `extern "app" fun price(item: String): Int;`: answered at once, on the page's thread. (A price never changes.) */
static void game_price(void *context, const char *name, const char *arguments, uint32_t length, lfe_reply *reply) {
    (void)context, (void)name, (void)length;
    const game_item *item = game_named(arguments);
    char price[16];
    if (!item) {
        LFE(reply_error(reply, "the game has no such item"));
        return;
    }
    snprintf(price, sizeof price, "%d", item->price);
    LFE(reply_json(reply, price, (uint32_t)strlen(price)));
}

/* The player uses an item. On the engine's thread. */
static void game_use(lfe_view page, game_item *item) {
    if (!item || item->count == 0) return;
    item->count--;
    game.health += item->heals;
    if (game.health < 5) game.health = 5;
    if (game.health > 100) game.health = 100;
    game.wave = 0;
    game_show(page);
}

static void game_frame(float seconds) {
    game.time += seconds;
    game.wave += seconds;
    game.life += ((float)game.health / 100 - game.life) * (1 - expf(-5 * seconds));
}
