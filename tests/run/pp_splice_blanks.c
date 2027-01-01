// Like gcc, splice lines with blanks between the backslash and the line end.
#define SUM(x, y) \  
    ((x) + \	
     (y))
int main(void) {
    int r = 7; // This comment goes on \ 
    r = 1;
    /* A comment can end after one, too. *\ 	
/ r += SUM(1, 2);
    return r + "ab\ 
c"[2];
}
