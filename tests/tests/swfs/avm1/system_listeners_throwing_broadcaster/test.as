// The player looks up `_global.Mouse` to broadcast mouse events. A script may
// replace it with a throwing getter; that used to panic the player.
// Clear the built-in flags so the getter can replace `Mouse`.
ASSetPropFlags(_global, "Mouse", 0, 7);
// `_global` has no prototype, so borrow addProperty from Object.prototype.
Object.prototype.addProperty.call(_global, "Mouse", function() {
	trace("Mouse getter");
	throw "no Mouse";
}, null);

var frames = 0;
this.onEnterFrame = function() {
	frames++;
	trace("frame " + frames);
};
trace("ready");
