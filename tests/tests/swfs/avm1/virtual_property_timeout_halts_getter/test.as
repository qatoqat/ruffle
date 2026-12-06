// A script timeout inside a getter halts the AVM, like one anywhere else.
// The getter used to swallow it and return undefined.
var o = {};
o.addProperty("slow", function() {
	while (true) {}
}, null);
this.onEnterFrame = function() {
	trace("onEnterFrame must not run");
};
trace("before");
var v = o.slow;
trace("after get: " + v);
