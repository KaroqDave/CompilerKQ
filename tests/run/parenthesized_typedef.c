typedef unsigned char T;

int main(void) {
    int a[] = {17, 23};
    int n = (T)257;
    {
        int T = 0;
        n += (a)[(T)++];
        if (sizeof(T) != sizeof(int) || sizeof(a)[T++] != sizeof(int)) return 1;
        n += (T) + (a)[T];
    }
    return (T)(n + sizeof(T));
}
