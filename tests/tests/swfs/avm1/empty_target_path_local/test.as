// Compiled with avm1-bench-records/as2c.py (DefineFunction2, locals in registers), plus a second frame.
// An empty target path (":x") is the innermost scope's object. In a DefineFunction2 function
// whose locals are all in registers, that is its own local scope, even if nothing was
// stored in it yet: the variable must not end up on _root, and gotoAndStop(":2") has no clip.
function f() { set(":x", 1); trace("f: " + eval("x")); }
function g() { set("::y", 2); trace("g: " + eval("y")); }
function h() { _root.gotoAndStop(":2"); trace("h: " + _root._currentframe); }
f(); g(); h();
trace("root: " + x + " " + y);
