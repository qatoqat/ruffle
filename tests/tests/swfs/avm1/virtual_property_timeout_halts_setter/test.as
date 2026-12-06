// A script timeout inside a setter halts the AVM, like one anywhere else.
// The setter used to swallow every error except a thrown value.
var o = {};
o.addProperty("slow", function() {
	return 0;
}, function(v) {
	while (true) {}
});
this.onEnterFrame = function() {
	trace("onEnterFrame must not run");
};
trace("before");
o.slow = 1;
trace("after set");
