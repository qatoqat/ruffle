// Event handlers called by the player (here onEnterFrame) handle errors like a
// frame script: an uncaught exception is reported and execution goes on, and
// a script timeout halts the AVM. The timeout used to be dropped, so the
// handler ran (and timed out) again on every later frame.
var n = 0;
this.onEnterFrame = function() {
	n++;
	trace("enter " + n);
	if (n == 1) {
		throw "thrown by onEnterFrame";
	}
	if (n == 2) {
		while (true) {}
	}
};
trace("ready");
