extern int total;
int *slot = &total;
int update(int n) { total += n; return *slot; }
int total = 22;
extern int total;
int main(void) { return update(20); }
