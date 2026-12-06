// Serializing an XML node calls toString on its attribute values. One that
// throws used to panic the player; the node is now written as undefined.
var doc = new XML("<a/>");
doc.firstChild.attributes.b = { toString: function() {
	trace("toString called");
	throw "thrown by toString";
} };

var so = SharedObject.getLocal("amf_xml_throwing_attribute");
so.data.doc = doc;
so.data.after = "kept";
trace("flush: " + so.flush());

var lc = new LocalConnection();
lc.send("amf_xml_throwing_attribute_lc", "receive", doc);
trace("done");
