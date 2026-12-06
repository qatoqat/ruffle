// A getter that throws while a target path is resolved must reach the
// script's catch block (it used to panic the player).
_root.addProperty("p", function() {
	trace("getter p");
	throw "thrown by p";
}, null);

try {
	trace(eval("_root/p:x"));
} catch (e) {
	trace("caught eval: " + e);
}

try {
	tellTarget("/p") {
		trace("inside tellTarget");
	}
	trace("after tellTarget");
} catch (e) {
	trace("caught tellTarget: " + e);
}

trace("done");
