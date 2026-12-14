#define ALIGN __attribute__((aligned(sizeof(void *))))
extern char data[] ALIGN;
char pad = 1;
char data[] = {1, 2, 3};
char zero[3] __attribute__((__aligned__(__alignof__(long))));
int main(void) {
    char local[] ALIGN = "abc";
    return (((unsigned long)local | (unsigned long)data | (unsigned long)zero) & 7)
        || sizeof(data) != 3 || sizeof(local) != 4;
}
