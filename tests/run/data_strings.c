char message[12] = "A\n\t" "\101\x42" "C\0!";
char exact[3] = "abc";
char *quote = "\"\\\'";

int main(void) {
    char local[8] = "\x41" "B\0C";
    char short_text[2] = "xy";
    if (message[0] != 'A' || message[1] != '\n' || message[2] != '\t') return 1;
    if (message[3] != 'A' || message[4] != 'B' || message[5] != 'C') return 2;
    if (message[6] || message[7] != '!' || message[8] || message[11]) return 3;
    if (quote[0] != '"' || quote[1] != '\\' || quote[2] != '\'' || quote[3]) return 4;
    if (exact[2] != 'c' || short_text[1] != 'y') return 5;
    if (local[0] != '\101' || local[1] != '\x42' || local[2] || local[3] != 'C') return 6;
    if (local[4] || local[7] || ""[0] || "abc"[3]) return 7;
    message[0] = local[0] = 'a';
    if (message[0] != 'a' || local[0] != 'a') return 8;
    if ('\xff' != -1 || "\200"[0] != -128) return 9;
    return 0;
}
