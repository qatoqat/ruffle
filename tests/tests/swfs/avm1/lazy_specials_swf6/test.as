// `arguments` and `super` are named locals of a function, there before its parameters. Every way
// to see them, or that they come first, without (or before) reading them by their plain name.
function keys(o) {
	var all = [];
	for (var k in o) { all.push(k + "=" + typeof(o[k])); }
	return all.join(" ");
}
function own() { return this; }
function Base() {}
Base.prototype.hi = function(x) { return "Base.hi " + x + " " + this.id; };
function Sub() { this.id = "sub"; }
Sub.prototype = new Base();
Sub.prototype.hi = function() { return "Sub.hi"; };
var o = new Sub();
var t = {};
var names = [];
function add(name, f) { names.push(name); Sub.prototype[name] = f; }

// The caller's locals as `this`.
add("locals", function(a, me) { var l = me(); return keys(l) + " | " + l.arguments.length + " " + l["super"].hi("l"); });
add("localsNoParams", function() { var me = own; var l = me(); return keys(l); });
add("localsMember", function(a, me) { return me()["argu" + "ments"][0] + " " + typeof(me()["sup" + "er"]); });
add("localsEmptyPath", function(a) { var b = 1; set(":c", 2); return c + " " + arguments.length; });
add("localsSame", function(a, me) { var x = arguments; var s = super; var l = me(); return "" + (l.arguments === x) + " " + (l["super"] === s) + " " + (arguments === x) + " " + keys(l); });
add("localsLater", function(a, me) { var l = me(); var z = 1; arguments = 5; return l.arguments + " " + keys(l); });
add("many", function(a, me) {
	var a0, a1, a2, a3, a4, a5, a6, a7, a8, a9, b0, b1, b2, b3, b4, b5, b6, b7, b8, b9;
	var c0, c1, c2, c3, c4, c5, c6, c7, c8, c9, d0, d1, d2, d3, d4, d5, d6, d7, d8, d9;
	return keys(me());
});

// Reading.
add("same", function(a) { return "" + (arguments === arguments) + " " + (super === super); });
add("wrongCase", function(a) { return typeof(eval("Arguments")) + " " + typeof(eval("SUPER")); });
add("builtName", function(a) { return eval("argu" + "ments").length + " " + typeof(eval("sup" + "er")); });
add("path", function(a) { return eval("arguments.length") + " " + eval("arguments:0") + " " + eval(":arguments:length") + " " + typeof(eval("super.hi")) + " " + eval("super:id"); });
add("pathSet", function(a) { set("arguments.foo", 3); set("arguments:0", "new"); return arguments.foo + " " + arguments[0] + " " + a; });
add("paramsApart", function(a) { a = "changed"; return arguments[0]; });
add("callee", function(a) { return "" + (arguments.callee === this.callee) + " " + arguments.caller; });
add("called", function(a) { return arguments(1) + " " + typeof(super()); });
add("sharedElements", function(a) { arguments[0] = "x"; arguments.push("y"); return a + " " + arguments.length; });

// Writing, shadowing, deleting.
add("set", function(a, me) { arguments = 1; super = 2; return arguments + " " + super + " | " + keys(me()); });
add("setCase", function(a, me) { set("Arguments", 1); var r = arguments + " " + keys(me()); var gone = delete _root.Arguments; return r; });
add("varNoValue", function(a, me) { var arguments; var super_; return typeof(arguments) + " | " + keys(me()); });
add("varValue", function(a, me) { var z = 1; var arguments = 7; return arguments + " | " + keys(me()); });
add("paramNamed", function(a, arguments, me) { return typeof(arguments) + " | " + keys(arguments()); });
add("deleted", function(a, me) { return delete arguments; });
add("deletedGone", function(a, me) { var gone = delete arguments; return typeof(arguments) + " | " + keys(me()); });
add("deletedBuilt", function(a, me) { var gone = delete eval("arguments").length; var d = delete super; return d + " " + typeof(super) + " " + arguments.length + " | " + keys(me()); });
add("deletedOther", function(a, me) { var z = 1; var gone = delete a; a = 2; var a = 3; return keys(me()); });
add("deletedTwice", function(a) { return "" + (delete arguments) + " " + (delete arguments); });
add("globalBehind", function(a) { var gone = delete arguments; return arguments; });

// Locals with a prototype or __resolve.
add("proto", function(a, me) { var __proto__ = {p: "proto", arguments: "hidden"}; return p + " " + arguments.length + " | " + keys(me()); });
add("protoGetter", function(a, me) { var __proto__ = t.virtual; return viaGetter; });
add("resolve", function(a, me) { var __resolve = t.resolve; return eval("foo.bar"); });

// What outlives or leaves the frame.
add("closure", function(a) { return function() { return eval("argu" + "ments").length + " " + arguments.length; }; });
add("closureOuter", function(a) { var f = function(n) { var gone = delete arguments; return eval(n).length; }; return f("arguments", 1, 2, 3); });
add("closureSuper", function(a) { return function(n) { var gone = delete super; return eval(n).hi("closure"); }; });
add("closureAfterSet", function(a) { arguments = "set"; return function(n) { var gone = delete arguments; return eval(n); }; });
add("inWith", function(a) { with ({}) { return arguments.length + " " + super.hi("with"); } });
add("withShadow", function(a) { with ({arguments: "w"}) { return arguments; } });
add("withSet", function(a) { with ({}) { arguments = "w"; } return arguments; });
add("inCatch", function(a) { try { throw 1; } catch (e) { return arguments.length + " " + super.hi("catch") + " " + e; } });
add("catchShadow", function(a, me) { try { throw 1; } catch (arguments) { var k = keys(me()); } return k + " " + typeof(arguments); });
add("target", function(a) { var r; tellTarget ("_root") { r = arguments.length + " " + super.hi("target"); } return r + " " + arguments.length; });
add("dump", function(a) { var b = 2; loadVariables("dump.txt", "_root", "GET"); getURL("page", "_self", "GET"); return "ok"; });

// `arguments` is made by the Array class of the time of the call.
add("arrayReplaced", function(a) {
	var old = _global.Array, oldProto = Array.prototype;
	_global.Array = function() {};
	var r = (arguments.__proto__ === oldProto) + " " + (arguments.constructor === old);
	_global.Array = old;
	return r;
});
add("arrayReplacedByCallee", function(a) {
	var old = _global.Array, oldProto = Array.prototype;
	t.replace();
	var r = (arguments.__proto__ === oldProto) + " " + (arguments.constructor === old);
	_global.Array = old;
	return r;
});
add("arrayProtoReplaced", function(a) {
	var old = Array.prototype;
	Array.prototype = {other: true};
	var r = (arguments.__proto__ === old) + " " + arguments.other;
	Array.prototype = old;
	return r;
});
add("arrayDeleted", function(a) {
	var old = _global.Array;
	ASSetPropFlags(_global, "Array", 0, 7);
	var d = delete _global.Array;
	var r = d + " " + typeof(arguments.constructor) + " " + typeof(arguments.push);
	_global.Array = old;
	return r;
});
t.replace = function() { _global.Array = undefined; };

t.virtual = {};
t.virtual.addProperty("viaGetter", function() { return keys(this); }, null);
t.resolve = function(name) { return {bar: name + " " + keys(this)}; };
_global.arguments = "global";

for (var i = 0; i < names.length; i++) {
	o.callee = o[names[i]];
	var r = o[names[i]]("A", own, own);
	if (typeof(r) == "function") { r = r(names[i].indexOf("Super") > 0 ? "super" : "arguments", 1, 2, 3, 4); }
	trace(names[i] + ": " + r);
}
// Without a `this` object there is no `super`.
function plain(a, me) { return keys(me()); }
trace("plain: " + plain(1, own));
trace("call: " + plain.call(null, 1, own));
trace("call with a string: " + plain.call("s", 1, own));
function recursive(n) { if (n == 0) { return arguments.length; } return arguments.callee(n - 1) + arguments[0]; }
trace("recursive: " + recursive(4));
