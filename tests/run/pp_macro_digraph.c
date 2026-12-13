#define RAW(x) %:x
#define CAT(a, b) a %:%: b

int main(void) {
    char text[] = RAW(<:);
    if (text[0] != '<' || text[1] != ':') return 1;
    return text CAT(<, :) 1 CAT(:, >);
}
