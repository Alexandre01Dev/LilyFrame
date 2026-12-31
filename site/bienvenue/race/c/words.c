#include "../works.h"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

// How many times each word comes, among 5,000. C has no table of words: here is one.

typedef struct { char *word; uint64_t hash; int64_t times; } Slot;
typedef struct { Slot *slots; size_t room, used; } Table;

static uint64_t hashed(const char *word, size_t length) {
    uint64_t hash = 0xcbf29ce484222325;
    for (size_t i = 0; i < length; i++) hash = (hash ^ (unsigned char)word[i]) * 0x100000001b3;
    return hash;
}

static Slot *look(Table *table, const char *word, uint64_t hash) {
    size_t at = hash & (table->room - 1);
    while (table->slots[at].word && (table->slots[at].hash != hash || strcmp(table->slots[at].word, word) != 0))
        at = (at + 1) & (table->room - 1);
    return &table->slots[at];
}

static void widen(Table *table) {
    Table wide = { calloc(table->room * 2, sizeof(Slot)), table->room * 2, table->used };
    for (size_t i = 0; i < table->room; i++)
        if (table->slots[i].word) *look(&wide, table->slots[i].word, table->slots[i].hash) = table->slots[i];
    free(table->slots);
    *table = wide;
}

int64_t c_words(int64_t words) {
    Table table = { calloc(16, sizeof(Slot)), 16, 0 };
    int64_t seed = 12345, sum = 0;
    for (int64_t i = 0; i < words; i++) {
        seed = (seed * 1103515245 + 12345) % 2147483648;
        char word[24];
        int length = snprintf(word, sizeof word, "frog%lld", (long long)(seed / 65536 % 5000));
        uint64_t hash = hashed(word, (size_t)length);
        Slot *slot = look(&table, word, hash);
        if (slot->word) slot->times++;
        else {
            *slot = (Slot){ strdup(word), hash, 1 };
            if (++table.used * 4 > table.room * 3) widen(&table);
        }
        if (i % 4096 == 0) race_at(i);
    }
    for (size_t i = 0; i < table.room; i++) {
        Slot *slot = &table.slots[i];
        if (slot->word) sum += slot->times * slot->times * (int64_t)strlen(slot->word);
        free(slot->word);
    }
    free(table.slots);
    return sum;
}
