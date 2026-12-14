static char message[] = "é—" u8"水🌍";
_Static_assert(sizeof(message) == 13, "UTF-8 length in bytes");
int main(void) {
    char bytes[12] = u8"\u00e9\u2014\u6c34\U0001f30d";
    for (int i = 0; i < 12; ++i)
        if (message[i] != bytes[i]) return 1;
    if (message[12] || (unsigned char)bytes[11] != 0x8d) return 2;
    return sizeof(u8"😀\0" "ß");
}
