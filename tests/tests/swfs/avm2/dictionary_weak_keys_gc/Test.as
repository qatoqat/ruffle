package {
    import flash.display.MovieClip;
    import flash.events.Event;
    import flash.utils.ByteArray;
    import flash.utils.Dictionary;

    public class Test extends MovieClip {
        private var weak:Dictionary = new Dictionary(true);
        private var strong:Dictionary = new Dictionary();
        private var selfRef:Dictionary = new Dictionary(true);
        private var functions:Dictionary = new Dictionary(true);
        private var mixed:Dictionary = new Dictionary(true);
        private var vectorClass:Dictionary = new Dictionary(true);
        private var loop:Dictionary = new Dictionary(true);
        private var amf:Dictionary;
        private var live:Object = {name: "live"};
        private var loopKeys:Array = [];
        private var frame:int = 0;

        public function Test() {
            weak[live] = "live value";
            weak[{name: "dead"}] = "dead value";
            strong[{name: "kept"}] = "kept value";

            var key:Object = {name: "self"};
            selfRef[key] = {key: key};

            functions[method] = "method";
            functions[closure()] = "closure";

            mixed["string"] = 1;
            mixed[7] = 2;
            mixed[live] = 3;
            mixed[{name: "dead"}] = 4;
            mixed[String] = 5;

            vectorClass[Vector.<Test>] = "vector";

            for (var i:int = 0; i < 20; i++) {
                var k:Object = {id: i};
                loop[k] = i;
                // Odd keys have no other reference.
                if (i % 2 == 0) loopKeys.push(k);
            }

            var bytes:ByteArray = new ByteArray();
            bytes.writeObject(weak);
            bytes.position = 0;
            amf = bytes.readObject();

            report("before any collection");
            addEventListener(Event.ENTER_FRAME, onFrame);
        }

        private function method():void {}

        // Apart from the constructor, whose locals (keys) the closure would keep alive.
        private function closure():Function {
            return function():void {};
        }

        private function count(d:Dictionary):int {
            var n:int = 0;
            for (var k:* in d) n++;
            var m:int = 0;
            for each (var v:* in d) m++;
            return n == m ? n : -1;
        }

        private function report(when:String):void {
            trace("// " + when);
            trace("weak: " + count(weak) + ", live key: " + weak[live] + ", in: " + (live in weak));
            trace("strong: " + count(strong));
            trace("value refers to its key: " + count(selfRef));
            for (var k:* in selfRef) trace("  same key: " + (selfRef[k].key === k) + " " + k.name);
            trace("function keys: " + count(functions) + ", method: " + functions[method]);
            trace("mixed: " + count(mixed) + ", " + [mixed["string"], mixed[7], mixed[live], mixed[String]]);
            trace("Vector class key: " + vectorClass[Vector.<Test>]);
            trace("loop: " + count(loop));
            trace("read from AMF: " + count(amf));
        }

        private function onFrame(e:Event):void {
            frame++;
            if (frame == 2) {
                report("after a collection");
                // Deletes every entry while enumerating it, adding one whose key dies.
                var sum:int = 0;
                var seen:int = 0;
                for (var k:* in loop) {
                    sum += k.id;
                    seen++;
                    delete loop[k];
                }
                trace("deleted " + seen + ", ids " + sum + ", left " + count(loop));
                for each (k in loopKeys) loop[k] = k.id;
                loop[{id: 1000}] = 1000;
                trace("set again: " + count(loop));
                // A key read from the dictionary and stored elsewhere stays.
                for (k in selfRef) loopKeys.push(k);
                delete selfRef[loopKeys[10]];
                weak[loopKeys.pop()] = "moved";
                var late:Object = {name: "late"};
                weak[late] = "late value";
                strong["late"] = late;
            } else if (frame == 4) {
                report("after another collection");
                trace("late: " + weak[strong["late"]]);
                live = {name: "new live"};
                loopKeys = [];
                delete strong["late"];
            } else if (frame == 5) {
                trace("// all keys released");
                trace("weak: " + count(weak) + ", loop: " + count(loop) + ", mixed: " + count(mixed));
            }
        }
    }
}
