// What closures, `with`, `tellTarget`, `catch` and paths see of a function's locals.
// The names below are looked up at run time (eval), so they must be real named locals.
var log = [];
var name = "timeline";
this.createEmptyMovieClip("clip", 1);
clip.name = "clip";
clip.only = "clip only";

trace("// late binding after capture");
function late() {
	var read = function() { return eval("v"); };
	var a = read();
	var v = "late";
	var b = read();
	v = "later";
	return a + " " + b + " " + read();
}
trace(late());

trace("// sibling closures share one scope, separate calls do not");
function counter() {
	var n = 0;
	return {
		inc: function() { n = n + 1; return eval("n"); },
		read: function() { return eval("n"); }
	};
}
var c1 = counter();
var c2 = counter();
c1.inc(); c1.inc(); c2.inc();
trace(c1.read() + " " + c2.read());

trace("// the frame sees what a closure stored, and the other way round");
function both() {
	var x = 1;
	var f = function() { x = x * 10; };
	f();
	x = x + 1;
	f();
	return eval("x");
}
trace(both());

trace("// delete of a captured local");
function del() {
	var name = "local";
	var read = function() { return eval("name"); };
	var before = read();
	delete name;
	return before + " " + read();
}
trace(del());

trace("// closures made in with");
function inWith() {
	var name = "function";
	var other = "other";
	var obj = {name: "with object"};
	var f;
	with (obj) {
		f = function() { return eval("name") + ", " + eval("other"); };
		name = "changed";
		other = "changed other";
		var fresh = "fresh";
	}
	return f() + ", " + obj.name + ", " + eval("name") + ", " + eval("fresh") + ", " + obj.fresh;
}
trace(inWith());

trace("// closures made in tellTarget");
function inTarget() {
	var local = "local";
	var f;
	tellTarget (clip) {
		f = function() { return eval("local") + ", " + eval("only") + ", " + eval("name"); };
		local = "changed in target";
		var made = "made in target";
	}
	return f() + " | " + eval("local") + ", " + eval("made") + ", " + eval("only") + ", " + eval("name");
}
trace(inTarget());

trace("// tellTarget before any local exists");
function emptyTarget() {
	tellTarget (clip) {
		var first = "first";
		second = "second";
	}
	return eval("first") + ", " + eval("second") + ", " + clip.second;
}
trace(emptyTarget());

trace("// catch runs in the function's scope");
function inCatch() {
	var v = "before";
	var f, g;
	try {
		f = function() { return eval("v") + "/" + eval("e"); };
		v = "try";
		throw "thrown";
	} catch (e) {
		v = v + "+catch";
		var c = "from catch";
		g = function() { return eval("v") + "/" + eval("c"); };
		tellTarget (clip) { v = v + "+target"; }
	} finally {
		v = v + "+finally";
	}
	return f() + " | " + g() + " | " + eval("c") + ", " + eval("name");
}
trace(inCatch());
trace("e on the timeline: " + e);

trace("// first capture inside catch");
function captureInCatch() {
	var v = "a";
	var f;
	try {
		throw 1;
	} catch (e) {
		f = function() { return eval("v"); };
	}
	v = "b";
	return f() + eval("v");
}
trace(captureInCatch());

trace("// paths into locals");
function paths() {
	var o = {p: {q: "deep"}};
	var r = eval("o.p.q");
	o.p.q = "set by path";
	return r + ", " + o.p.q + ", " + eval("o:p:q");
}
trace(paths());

trace("// a function called by its local name gets the locals as `this`");
function locals() {
	var zz = "zz" + (eval("zz") == undefined);
	var f = function() { return this.zz; };
	return f();
}
trace(locals());

trace("// every level of a recursion keeps its own scope");
var kept = [];
function deep(n) {
	var level = n;
	kept.push(function() { return eval("level"); });
	if (n < 200) {
		deep(n + 1);
	}
	level = level * 2;
}
deep(0);
var sum = 0;
for (var i = 0; i < kept.length; i++) {
	if (kept[i]() !== i * 2) {
		trace("wrong level " + i + ": " + kept[i]());
	}
	sum += kept[i]();
}
trace(kept.length + " levels, sum " + sum);

trace("// the scopes outlive the frame");
this.onEnterFrame = function() {
	trace(c1.inc() + " " + c2.inc() + " " + kept[150]());
	delete this.onEnterFrame;
};
