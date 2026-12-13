struct Node { struct Node *next; int *value; };
int numbers[] = {12, 34};
struct Node nodes[] = {
    {&nodes[1], numbers + 1},
    {nodes, numbers},
};
struct Node copy = (struct Node){nodes, &numbers[1]};
int *choices[] = {numbers, numbers + 1, [0] = 0, [1] = numbers};
union U { int *ptr; int value; } u = {.ptr = numbers, .value = 7};

int main(void) {
    if (nodes[0].next->next != nodes || *nodes[1].next->value != 34) return 1;
    if (copy.next != nodes || copy.value != numbers + 1) return 2;
    if (choices[0] || *choices[1] != 12 || u.value != 7) return 3;
    struct Node local[] = {{local + 1, numbers}, {local, numbers + 1}};
    return local[0].next->next != local || *local[1].value != 34;
}
