typedef float (*operation)(float, double, int);

int selections;

float scale(float x, double y, int z) { return x * y + z; }

operation select_scale(void) {
    ++selections;
    return scale;
}

float apply(operation fn, float x) {
    return (*fn)(fn(x, 2.0, 1), fn(2.0f, 1.5, 0), 3);
}

int main(void) {
    if (apply(scale, 1.5f) != 15) return 1;
    // Neither the indirect target nor its arguments can stay in a register
    // while another call is evaluated.
    if (select_scale()(apply(scale, 1.5f), scale(2.0f, 1.25, 0), 4) != 41.5) return 2;
    return selections != 1;
}
