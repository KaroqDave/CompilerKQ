// expect-error: link failed: undefined reference to 'missing_data'
extern int missing_data;
int *p = &missing_data;
int main(void) { return *p; }
