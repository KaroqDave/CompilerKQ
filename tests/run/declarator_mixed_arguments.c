int check(int a, int b, int c, int d, int e, int f, int g,
          double p, float q, double r, double s, double t, float u, double v,
          int h, double w, double x, int i) {
    if (a + b + c + d + e + f != 21 || g != 7 || h != 8 || i != 9) return 1;
    if (p + q + r + s + t + u + v != 28 || w != 8 || x != 9.5) return 2;
    return 42;
}

int main(void) {
    return check(1,2,3,4,5,6,7, 1,2,3,4,5,6,7, 8,8,9.5,9);
}
