// A `return` in `finally` must not swallow a script timeout from the `try`
// block: the AVM still halts.
function f() {
	try {
		while (true) {}
	} finally {
		trace("finally must not run");
		return 1;
	}
}
this.onEnterFrame = function() {
	trace("onEnterFrame must not run");
};
trace("before");
trace("f returned " + f());

