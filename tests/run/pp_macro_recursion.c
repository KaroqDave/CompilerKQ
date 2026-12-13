int left = 2;
int right = 3;
int twice(int x) { return x * 2; }

#define left right
#define right left
#define twice(x) twice((x) + 1)
#define PASS(x) x

int main(void) {
    return PASS(twice(twice(left))) + right;
}
