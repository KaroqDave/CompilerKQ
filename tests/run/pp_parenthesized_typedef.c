#define GROUP(x) (x)
#define APPLY(x) GROUP(T) + (x)

typedef unsigned char T;

int main(void) {
    int n = APPLY(260);
    {
        int T = 30;
        n += APPLY(7);
        if (sizeof GROUP(T) != sizeof(int)) return 1;
    }
    return n + sizeof GROUP(T);
}
