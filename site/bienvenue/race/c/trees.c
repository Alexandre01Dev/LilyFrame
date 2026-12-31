#include "../works.h"
#include <stdlib.h>

// A tree of 65,535 leaves and forks, made, counted, and given back to the system, a round.

typedef struct Tree { struct Tree *left, *right; } Tree;

static Tree *grow(int depth) {
    Tree *tree = malloc(sizeof *tree);
    tree->left = depth > 0 ? grow(depth - 1) : NULL;
    tree->right = depth > 0 ? grow(depth - 1) : NULL;
    return tree;
}

static int64_t count(const Tree *tree) { return tree ? 1 + count(tree->left) + count(tree->right) : 0; }

static void fell(Tree *tree) {
    if (!tree) return;
    fell(tree->left);
    fell(tree->right);
    free(tree);
}

int64_t c_trees(int64_t rounds) {
    int64_t sum = 0;
    for (int64_t round = 0; round < rounds; round++) {
        Tree *tree = grow(15);
        sum += count(tree);
        fell(tree);
        race_at(round);
    }
    return sum;
}
