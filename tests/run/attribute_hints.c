// No header provides a fallback for __attribute__ here.
#define EXPORT __attribute__((visibility("default")))
#define HOT __attribute__((hot, __no_sanitize__("address"), noinline))

typedef unsigned __attribute__((may_alias)) raw;
extern EXPORT const char *names[];
EXPORT const char *names[] = {"a", "b"};
struct __attribute__((packed)) entry {
    char tag;
    int value __attribute__((unused));
};

HOT static int first(const float *p) {
    return *(const raw *)p >> 24;
}

__attribute__((cold, const)) static int pick(int n) {
    switch (n) {
    case 1:
        n++;
        __attribute__((fallthrough));
    case 2:
        return n;
    }
    return 0;
}

int main(void) {
    float one = 1.0f;
    return first(&one) + pick(1) + names[1][0] + sizeof(struct entry);
}
