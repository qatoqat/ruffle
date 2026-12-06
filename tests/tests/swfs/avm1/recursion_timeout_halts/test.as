// Compiled with avm1-bench-records/as2c.py (DefineFunction2, locals in registers).
// The script time limit counts the work of every call together: branching recursion
// made of short calls must reach it like one long loop does. (Each call used to start
// counting from its caller's old count and forget its callees', so the clock was never read.)
// "finished" and "enter 3" must not be traced.
function fib(n) { if (n < 2) { return n; } return fib(n - 1) + fib(n - 2); }
var n = 0;
_root.onEnterFrame = function() {
  n++;
  trace("enter " + n);
  if (n == 1) { for (var i = 0; i < 150; i++) { } }
  if (n == 2) { fib(29); trace("finished"); }
};
trace("ready");
