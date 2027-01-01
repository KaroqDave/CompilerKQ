#include <stdio.h>

// The usual shape of an interpreter: a static table and threaded dispatch.
static int interpret(const unsigned char *code) {
    static const void *const targets[256] = {
        [0 ... 255] = &&unknown, [0] = &&stop, [1] = &&push, [2] = &&add, [3] = &&jump_back,
    };
    int stack[8], top = 0, budget = 3;
    goto *targets[*code++];
push:
    stack[top++] = *code++;
    goto *targets[*code++];
add:
    top--;
    stack[top - 1] += stack[top];
    goto *targets[*code++];
jump_back:
    if (budget-- > 0) code -= *code;
    else code++;
    goto *targets[*code++];
unknown:
    return -1;
stop:
    return stack[0];
}

static int states(int n) {
    struct state { void *go; const char *name; };
    static struct state table[] = {{&&even, "even"}, {.name = "odd", .go = &&odd + 0}};
    void *next = n ? table[n & 1].go : &&none;
    int steps = 0;
    for (;;) {
        steps++;
        if (steps > 40) break;
        goto *next;
    even:
        n /= 2;
        next = table[n & 1].go;
        continue;
    odd:
        if (n == 1) return steps;
        n = 3 * n + 1;
        next = &&even;
    }
none:
    return -steps;
}

inline int unused(int n) {
    static void *table[] = {&&a, &&b};
    goto *table[n];
a:
    return 1;
b:
    return 2;
}

static int nested(int n) {
    int total = 0;
    void *out = &&done, *in = &&inside;
    switch (n) {
    case 0:
        goto *out;
    default:
        while (n-- > 0) {
        inside:
            total += 3;
            if (total > 20) goto *out;
        }
        if (total < 9) goto *in;
    }
done:
    return total + (&&done == out) + (in != 0);
}

int main(void) {
    static const unsigned char program[] = {1, 5, 1, 7, 2, 3, 3, 0}, bad[] = {1, 2, 77};
    printf("%d %d\n", interpret(program), interpret(bad));
    for (int i = 0; i < 12; i++) printf("%d %d ", states(i), nested(i));
    puts("");
    return 0;
}
