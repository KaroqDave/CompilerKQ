// expect-error: 3:27: error: use of undeclared variable 'unknown'
#define F(x) (x)
int main(void) { return F(unknown); }
