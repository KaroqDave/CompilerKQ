// expect-error: 2:10: error: statement expression outside a function
int n = ({ int x = 1; x; });
