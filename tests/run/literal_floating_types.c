int main(void) {
    if (sizeof(.5F) != 4 || sizeof(1.) != 8 || sizeof(1e+3) != 8) return 1;
    if (.125 != 0X.8P-2 || 0x1.fp+4f != 31.0 || 0x1eP0 != 30.) return 2;
    if (0x1.000001p0f != 1.0f || 0x1.0000010000000001p0f != 0x1.000002p0f) return 3;
    if (16777217.0f != 16777216.0 || 16777217.0 == 16777216.0) return 4;
    if (0x1p-149f != 0x1p-149 || 0x1p-1074 == 0.0) return 5;
    return 0;
}
