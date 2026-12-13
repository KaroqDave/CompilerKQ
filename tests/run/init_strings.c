struct Labels { char name[5]; unsigned char key[3]; };
struct Labels table[] = {{"hi", "abc"}, [2].name = {"abc" "d"}};
signed char greeting[] = {"hello"};

int main(void) {
    if (sizeof table != 3 * sizeof(struct Labels) || table[1].key[0]) return 1;
    if (table[0].name[4] || table[0].key[2] != 'c') return 2;
    if (table[2].name[3] != 'd' || table[2].name[4]) return 3;
    if (sizeof greeting != 6 || greeting[4] != 'o' || greeting[5]) return 4;
    char words[][4] = {"abc", "de", [3] = "wxyz"};
    if (words[0][3] || words[1][3] || words[2][0] || words[3][3] != 'z') return 5;
    unsigned char bytes[6] = {"\377\0" "a"};
    return bytes[0] != 255 || bytes[1] || bytes[2] != 'a' || bytes[5];
}
