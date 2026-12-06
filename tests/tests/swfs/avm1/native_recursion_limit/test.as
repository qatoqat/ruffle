// Natives make no activation, so the function recursion limit doesn't see
// them. Converting a cyclic array to a string recursed through Array.join
// until the native stack overflowed (SIGSEGV); it now ends with the
// recursion limit error, which halts the AVM like other recursion limits
// (trace prints its fallback "[type Object]" first).
var deep = [];
var inner = deep;
for (var i = 0; i < 100; i++) {
	var next = [];
	inner.push(next);
	inner = next;
}
inner.push("bottom");
trace("100 levels: " + deep);

this.onEnterFrame = function() {
	trace("onEnterFrame must not run");
};
var a = [1];
a.push(a);
trace("cyclic");
trace(a);
trace("not reached");
