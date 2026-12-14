struct Sample { float samples[3]; };
union Value { double d; long bits; };
struct Mixed { double weight; union Value v; };

static double sum(struct Sample s, struct Mixed m, float bias) {
    return (s.samples[0] + s.samples[1] + s.samples[2]) * m.weight + m.v.d + bias;
}

int main(void) {
    struct Sample s = {{1.25f, 2.5f, 3.75f}};
    struct Mixed m = {5, {.d = 3.5}};
    return sum(s, m, 1);
}
