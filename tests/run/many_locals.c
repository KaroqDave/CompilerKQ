// More variables than fit in the one-byte offsets of the frame.
int main(void) {
    int a0 = 0, a1 = 1, a2 = 2, a3 = 3, a4 = 4, a5 = 5, a6 = 6, a7 = 7, a8 = 8, a9 = 9;
    int b0 = 10, b1 = 11, b2 = 12, b3 = 13, b4 = 14, b5 = 15, b6 = 16, b7 = 17, b8 = 18, b9 = 19;
    int c0 = 20, c1 = 21, c2 = 22, c3 = 23, c4 = 24, c5 = 25, c6 = 26, c7 = 27, c8 = 28, c9 = 29;
    int d0 = 30, d1 = 31, d2 = 32, d3 = 33, d4 = 34, d5 = 35, d6 = 36, d7 = 37, d8 = 38, d9 = 39;
    d9 += a0;
    d8 = d9 - c9;
    c0++;
    int low = a0 + a1 + a2 + a3 + a4 + a5 + a6 + a7 + a8 + a9;
    int mid = b0 + b1 + b2 + b3 + b4 + b5 + b6 + b7 + b8 + b9
            + c0 + c1 + c2 + c3 + c4 + c5 + c6 + c7 + c8 + c9;
    int high = d0 + d1 + d2 + d3 + d4 + d5 + d6 + d7 + d8 + d9;
    if (low != 45) return 1;
    if (mid != 391) return 2;
    if (high != 317) return 3;
    return d8 + d5;
}
