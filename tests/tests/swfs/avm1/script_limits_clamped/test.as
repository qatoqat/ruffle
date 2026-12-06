// The movie asks for 65535 levels of recursion (ScriptLimits). That many
// AVM1 calls overflow the native stack, so the limit is clamped and
// unbounded recursion ends with the recursion limit error instead.
function f(n) {
	if (n % 256 == 0) {
		trace("depth " + n);
	}
	f(n + 1);
}
this.onEnterFrame = function() {
	trace("onEnterFrame must not run");
};
f(1);
trace("not reached");
