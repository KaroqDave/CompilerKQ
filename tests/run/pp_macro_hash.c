// A pasted ## token is ordinary input to the next macro, not an operator.
#define HASH_HASH # ## #
#define STRING(x) #x
#define EXPAND(x) STRING(x)
#define JOIN(x, y) EXPAND(x HASH_HASH y)

int main(void) {
    char text[] = JOIN(one, two);
    return text[4] == '#' && text[5] == '#' && text[7] == 't';
}
