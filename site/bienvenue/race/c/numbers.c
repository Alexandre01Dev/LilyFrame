#include "../works.h"
#include <stdlib.h>

// How many times each number comes, among 1,024. C has no table of numbers: here is one.

typedef struct { int64_t key, times; } Slot;
typedef struct { Slot *slots; size_t room, used; } Table;

static Slot *look(Table *table, int64_t key) {
    size_t at = (uint64_t)key * 0x9e3779b97f4a7c15 >> 32 & (table->room - 1);
    while (table->slots[at].times && table->slots[at].key != key) at = (at + 1) & (table->room - 1);
    return &table->slots[at];
}

static void widen(Table *table) {
    Table wide = { calloc(table->room * 2, sizeof(Slot)), table->room * 2, table->used };
    for (size_t i = 0; i < table->room; i++)
        if (table->slots[i].times) *look(&wide, table->slots[i].key) = table->slots[i];
    free(table->slots);
    *table = wide;
}

int64_t c_numbers(int64_t numbers) {
    Table table = { calloc(16, sizeof(Slot)), 16, 0 };
    for (int64_t i = 0; i < numbers; i++) {
        int64_t key = i * 7 % 1024;
        Slot *slot = look(&table, key);
        if (slot->times) slot->times++;
        else {
            *slot = (Slot){ key, 1 };
            if (++table.used * 4 > table.room * 3) widen(&table);
        }
        if (i % 4096 == 0) race_at(i);
    }
    int64_t sum = (int64_t)table.used;
    for (size_t i = 0; i < table.room; i++) sum += table.slots[i].key * table.slots[i].times;
    free(table.slots);
    return sum;
}
