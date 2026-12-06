// XML serialization and deep cloneNode recursed once per nesting level in
// native code, so a deep enough document overflowed the native stack.
var opens = [];
var closes = [];
for (var i = 0; i < 50000; i++) {
	opens.push("<a>");
	closes.push("</a>");
}
var text = opens.join("") + "x" + closes.join("");
var doc = new XML(text);
trace("parsed: " + doc.firstChild.nodeName);
var copy = doc.cloneNode(true);
trace("cloned");
var s = doc.toString();
trace("toString length: " + s.length);
trace("round trip: " + (s == text));
trace("clone length: " + copy.toString().length);

// An attribute's toString may change the children of the node being written
// (this panicked with "already borrowed"). The children queued before the
// attributes ran are written.
var small = new XML("<b><c/></b>");
var node = small.firstChild;
node.attributes.k = { toString: function() {
	var extra = new XML("<d/>");
	node.appendChild(extra.firstChild);
	return "v";
} };
trace(node.toString());
trace(node.toString());
