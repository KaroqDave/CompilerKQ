typedef long Number;
enum { Count = 7 };

int main(void) {
    Number total = Count;
    {
        enum { Number = 11 };
        typedef char Count;
        total += Number + sizeof(Count);
        {
            int Number = 13;
            enum { Count = 17 };
            total += Number + Count;
        }
        total += Number + sizeof(Count);
    }
    return total + sizeof(Number) + Count;
}
