int main(void) {
    if (sizeof(2147483648) != 8 || sizeof(0x80000000) != 4) return 1;
    if (sizeof(037777777777) != 4 || sizeof(040000000000) != 8) return 2;
    if (sizeof(42u) != 4 || sizeof(42L) != 8 || sizeof(42ll) != 8) return 3;
    if (0xffffffff + 1 != 0 || 4294967295 + 1 != 4294967296u) return 4;
    if (0xffffffffL + 1 != 4294967296LL || 0xffffffffuL + 1 != 4294967296llu) return 5;
    if (0xffffffffffffffffLL + 1 != 0 || 18446744073709551615U + 1 != 0) return 6;
    if (0xdeadBEEF != 3735928559U || ~0ULL != 0XFFFFFFFFFFFFFFFFLu) return 7;
    return 0;
}
