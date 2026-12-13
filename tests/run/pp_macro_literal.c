#define CAT(a, b) a ## b
#define RAW(x) #x
#define SHOW(x) RAW(x)
#define L ignored

int main(void) {
    char text[] = SHOW(CAT(L, "abc"));
    return text[0] == 'L' && text[1] == '"' && text[5] == '"';
}
