%:define ADD(a, b) ((a) + (b))
%:define SPELL(x) %:x
#define PLUS +
int main(void) <%
    int a<:2:>;
    a<:0:> = ADD(4, 1);
    return SPELL(<:)[0] == '<' ? a[0] PLUS +2 : 1;
%>
