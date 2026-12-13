// expect-error: 3:5: error: redefinition of 'counter'
int counter = 0;
int counter = 1;
int main(void) { return counter; }
