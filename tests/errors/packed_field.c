// expect-error: 2:38: error: expected ';', found '__attribute__'
struct Header { char tag; int length __attribute__((packed)); };
