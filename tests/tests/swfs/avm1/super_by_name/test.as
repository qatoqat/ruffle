// Every way a function gets at `super`: directly, by a built name, from nested functions and
// as a member of its locals.
function Base() { trace("Base(" + arguments.length + ")"); }
Base.prototype.hi = function(x) { return "Base.hi " + x + " " + this.id; };
function Sub() {
	super(1, 2);
	this.id = "sub";
}
Sub.prototype = new Base();
Sub.prototype.hi = function(x) { return "Sub.hi"; };
Sub.prototype.direct = function() { return super.hi("direct"); };
Sub.prototype.built = function() {
	var s = eval("sup" + "er");
	return typeof(s) + " " + s.hi("built");
};
Sub.prototype.path = function() { return typeof(eval("super.hi")); };
Sub.prototype.nested = function() {
	// The nested function's own `super` is that of its `this`.
	var o = {id: "o", __proto__: {}, f: function() { return typeof(super) + " " + super.hi; }};
	return o.f();
};
Sub.prototype.saved = function() {
	var parent = super;
	var f = function() { return parent.hi("saved"); };
	return f();
};
Sub.prototype.inWith = function() {
	with ({}) { return super.hi("with"); }
};
Sub.prototype.inCatch = function() {
	try { throw 1; } catch (e) { return super.hi("catch"); }
};
Sub.prototype.assigned = function() {
	super = "replaced";
	return super;
};
Sub.prototype.unused = function() { return "unused " + this.id; };
var o = new Sub();
var names = ["direct", "built", "path", "nested", "saved", "inWith", "inCatch", "assigned", "unused"];
for (var i = 0; i < names.length; i++) {
	trace(names[i] + ": " + o[names[i]]());
}
trace("on the timeline: " + super);
