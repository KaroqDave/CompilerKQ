// expect-error: 4:9: error: 'continue' outside of a loop
int main(void) {
    switch (1) {
        continue;
    }
}
