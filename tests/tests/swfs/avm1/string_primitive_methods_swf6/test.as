// Methods called on primitive strings: the built-in ones, and everything that shows that the
// string is boxed for them.
var s = "Alpha,Beta";
function show(name) { trace(name + ": " + s[name](1, 3)); }
var all = ["valueOf", "toString", "toUpperCase", "toLowerCase", "charAt", "charCodeAt", "concat", "indexOf", "lastIndexOf", "slice", "substring", "split", "substr"];
for (var i = 0; i < all.length; i++) { show(all[i]); trace(all[i] + "(): " + s[all[i]]()); }
trace("typeof: " + typeof(s.valueOf()) + " " + typeof(s.toString()) + " " + typeof(s.split()[0]) + " " + s.split(",").length);
trace("wrong case: " + s.CHARAT(1) + " " + s.Split(",").length);
trace("missing: " + s.missing(1) + " " + s.length(1) + " " + s.constructor(5) + " " + s.__constructor__(6) + " " + s.hasOwnProperty("length"));

// A string method under a name of the box's own.
String.prototype.length = String.prototype.charAt;
String.prototype.__constructor__ = String.prototype.charAt;
trace("own names: " + s.length(1) + " " + s.__constructor__(1) + " " + s.length);

// Methods from scripts get a new box each time.
String.prototype.user = function(x) { this.mark = x; return typeof(this) + " " + (this instanceof String) + " " + this + " " + this.length + " " + arguments.length; };
trace("user: " + s.user(1) + " " + s.user(2, 3) + " " + s.mark);
String.prototype.alias = String.prototype.substr;
trace("alias: " + s.alias(2, 2));
Object.prototype.inherited = String.prototype.charAt;
trace("inherited: " + s.inherited(4));
String.prototype.stolen = Array.prototype.join;
trace("stolen: " + s.stolen("-"));
String.prototype.addProperty("virtual", function() { trace("getter " + typeof(this)); return String.prototype.charAt; }, null);
trace("virtual: " + s.virtual(3));
String.prototype.__resolve = function(name) { trace("resolve " + name + " " + typeof(this)); return function(x) { return "resolved " + x + " " + this; }; };
trace("resolve: " + s.nothing(1));
delete String.prototype.__resolve;

// Replaced methods; `toString` is not called on a boxed string.
var old = String.prototype.toString;
String.prototype.toString = function() { return "replaced"; };
trace("toString replaced: " + s.toString() + " " + s.charAt(0) + " " + s.split(",")[1]);
String.prototype.toString = old;
var oldCharAt = String.prototype.charAt;
String.prototype.charAt = function(i) { return "mine " + i; };
trace("charAt replaced: " + s.charAt(0));
String.prototype.charAt = oldCharAt;

// Other receivers of the same functions.
var box = new String("xyz");
trace("object: " + box.charAt(1) + " " + box.valueOf());
trace("call: " + oldCharAt.call("xyz", 1) + " " + oldCharAt.call(1234, 1) + " " + oldCharAt.call({toString: function() { return "obj"; }}, 1) + " " + oldCharAt.call(undefined, 0) + " " + oldCharAt.call(null, 0));
trace("toString.call: " + old.call("xyz") + " " + old.call(5) + " " + old.call({}) + " " + old.call(undefined));
trace("bare: " + oldCharAt(0) + " " + oldCharAt.apply("xyz", [2]));
var o = {f: oldCharAt, toString: function() { trace("toString of this"); return "o!"; }};
trace("member: " + o.f(1));

// `this` is converted only if there are arguments to work with.
var t = {slice: String.prototype.slice, substr: String.prototype.substr, substring: String.prototype.substring, charAt: oldCharAt, toString: function() { trace("converted"); return "t"; }};
trace("no arguments: " + t.slice() + " " + t.substr() + " " + t.substring() + " " + t.charAt());

// An argument's conversion runs a script.
var arg = {valueOf: function() { String.prototype.charAt = null; return 1; }};
trace("argument: " + s.charAt(arg) + " " + s.charAt(1));
String.prototype.charAt = oldCharAt;
trace("name: " + s[{toString: function() { trace("name converted"); return "charAt"; }}](2));

// Another String class, or prototype.
var klass = _global.String;
var proto = klass.prototype;
klass.prototype = {charAt: function() { return "other prototype"; }};
trace("prototype replaced: " + s.charAt(0) + " " + s.substr(1));
klass.prototype = proto;
trace("prototype back: " + s.charAt(0));
_global.String = function(x) { trace("new String " + x); this.charAt = function() { return "own"; }; };
trace("class replaced: " + s.charAt(0));
_global.String = undefined;
trace("no class: " + s.charAt(0));
_global.String = klass;
trace("class back: " + s.charAt(0));
