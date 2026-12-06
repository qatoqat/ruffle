// `super.m()` where m sits 254 prototypes above `super`, called from a method
// that is itself one level up: the method's prototype depth (1 + 254 + 1) no
// longer fits in a u8. That overflowed (a panic with overflow checks on, a
// wrong `super` without); it now ends with the prototype recursion error.
function chain(n) {
	var base = { m: function() { trace("m reached"); } };
	var p = base;
	for (var i = 0; i < n; i++) {
		var q = {};
		q.__proto__ = p;
		p = q;
	}
	var mid = {};
	mid.__proto__ = p;
	mid.caller = function() {
		super.m();
	};
	var o = {};
	o.__proto__ = mid;
	return o;
}

this.onEnterFrame = function() {
	trace("onEnterFrame must not run");
};
trace("253 levels:");
chain(253).caller();
trace("254 levels:");
chain(254).caller();
trace("not reached");
