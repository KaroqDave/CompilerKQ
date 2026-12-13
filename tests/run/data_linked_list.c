struct Node {
    struct Node *next;
    char key;
};

struct Node *head;

int push(struct Node *node, char key) {
    node->next = head;
    node->key = key;
    head = node;
    return key;
}

int main(void) {
    struct Node nodes[4];
    char *text = "abcd";
    for (int i = 0; text[i]; i++) push(nodes + i, text[i]);
    if (head->next->key != 'c') return 1;
    int n = 4;
    while (head) {
        if (head->key != text[--n]) return 2;
        head = head->next;
    }
    return n;
}
