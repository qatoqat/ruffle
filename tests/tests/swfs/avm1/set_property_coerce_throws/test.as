// SetProperty coerces the value even when the target is invalid or the
// property is read-only. An exception thrown by that coercion used to be
// dropped there, while it propagates for a valid target.
var throwing = { valueOf: function() {
	trace("valueOf called");
	throw "thrown by valueOf";
} };

try {
	setProperty("", _x, throwing);
	trace("valid target: no exception");
} catch (e) {
	trace("valid target: caught " + e);
}

try {
	setProperty("no_such_clip", _x, throwing);
	trace("invalid target: no exception");
} catch (e) {
	trace("invalid target: caught " + e);
}

try {
	setProperty("", _totalframes, throwing);
	trace("read-only: no exception");
} catch (e) {
	trace("read-only: caught " + e);
}
