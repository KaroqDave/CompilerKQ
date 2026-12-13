int value(void) { return 1; }

int twice(int value) {      // hides the function inside this one
    return value * 2;
}

int main(void) {
    int result = value();
    {
        int value = 10;
        result += value;
    }
    return result + twice(4) + value();
}
