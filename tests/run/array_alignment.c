int pad;
int zero[4];
int before = 1;
int initialized[4] = {1};
char other = 1;
char text[] = "123456789012345";
char tail = 1;
struct Record { char c; char bytes[16]; };

int main(void) {
    int first = 0;
    char local[17];
    if (sizeof(struct Record) != 17 || _Alignof(int[4]) != 4) return 1;
    return ((unsigned long)zero | (unsigned long)initialized |
            (unsigned long)text | (unsigned long)local) & 15;
}
