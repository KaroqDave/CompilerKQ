struct Record { int first; };
typedef struct Record Alias;
Alias shared;
struct Node { struct Node *next; int (*visit)(struct Node *, void *); };
enum Color { Red, Green };
enum { Offset = 3 };
