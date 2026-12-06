// `o[n]` with a number `n` gives what `o[String(n)]` gives.
var keys = [0, -0, 1, 9, 10, 11, 12, 99, 12345, -1, -10, -12, 1.5, 10.5, NaN, Infinity, -Infinity,
	2147483647, 2147483648, -2147483648, -2147483649, 4294967296, 1e15, 1e21];
function check(label, o) {
	var line = "";
	for (var i = 0; i < keys.length; i++) {
		var k = keys[i];
		var a = o[k];
		var b = o[String(k)];
		if (a !== b) {
			trace(label + ": [" + k + "] is " + a + ", but by string " + b);
		}
		line += k + ":" + a + " ";
	}
	trace(label + " " + line);
}

var array = [];
for (var i = 0; i < 15; i++) {
	array[i] = "e" + i;
}
check("array", array);
trace(array.length + " " + array[14] + " " + array[15] + " " + array.length);
array[20] = "gap";
trace(array.length + " " + array[19] + " " + array[20]);
array.length = 12;
trace(array.length + " " + array[11] + " " + array[12] + " " + array[20]);

var filled = {};
for (var i = 0; i < keys.length; i++) {
	filled[keys[i]] = "v" + i;
}
check("object", filled);

var Base = function() {};
Base.prototype[12] = "from prototype";
Base.prototype[99] = "from prototype";
var child = new Base();
child[99] = "own";
check("inherited", child);

trace("// getters, on the object and its prototype");
var calls = 0;
Base.prototype.addProperty("11", function() { calls++; return "proto getter " + (this === child); }, null);
child.addProperty("10", function() { calls++; return "own getter " + (this === child); }, null);
trace(child[10] + ", " + child[11] + ", " + calls);

trace("// __resolve");
var resolver = {};
resolver[10] = "stored";
resolver[11] = undefined;
resolver.__resolve = function(name) { return typeof(name) + " " + name; };
trace(resolver[10] + ", " + resolver[11] + ", " + resolver[12] + ", " + resolver[-0] + ", " + resolver[-12]);

trace("// watch");
var watched = {};
watched[12] = "old";
watched.watch("12", function(name, old, now) { trace("watch " + typeof(name) + " " + name + " " + old + " " + now); return now + "!"; });
watched[12] = "new";
trace(watched[12]);

trace("// hidden from this SWF version (ASSetPropFlags)");
var hidden = {};
hidden[12] = "hidden";
hidden.__proto__ = {};
hidden.__proto__[12] = "below";
ASSetPropFlags(hidden, "12", 8192);
trace(hidden[12] + ", " + hidden["12"]);

trace("// primitives, clips, nothing");
String.prototype[12] = "on String";
Number.prototype[12] = "on Number";
trace("abc"[12] + ", " + (5)[12] + ", " + undefined[12] + ", " + null[12]);
this.createEmptyMovieClip("clip", 1);
clip.createEmptyMovieClip("12", 1);
trace(clip[12]);
clip[12] = "variable";
trace(clip[12]);
clip.createEmptyMovieClip("13", 2)[14] = "in 13";
trace(clip[13] + " " + clip[13][14]);

trace("// super");
function Sub() {}
Sub.prototype = new Base();
Sub.prototype[12] = function() { return "sub"; };
Sub.prototype.read = function() { var parent = super; return parent[12]; };
trace((new Sub()).read());
