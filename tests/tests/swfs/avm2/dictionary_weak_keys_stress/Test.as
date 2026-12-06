package {
    import flash.display.MovieClip;
    import flash.events.Event;
    import flash.utils.Dictionary;

    public class Test extends MovieClip {
        private var dicts:Array = [];
        // Keys held elsewhere, with the dictionary each is in.
        private var held:Array = [];
        private var seed:uint = 12345;
        private var nextId:int = 0;
        private var made:int = 0;
        private var frame:int = 0;
        private var errors:int = 0;

        public function Test() {
            for (var i:int = 0; i < 8; i++) dicts.push(new Dictionary(true));
            addEventListener(Event.ENTER_FRAME, onFrame);
        }

        private function rand(n:int):int {
            seed = (seed * 1103515245 + 12345) & 0x7fffffff;
            return (seed >> 8) % n;
        }

        private function check(ok:Boolean, what:String):void {
            if (!ok && errors++ < 10) trace("frame " + frame + ": " + what);
        }

        private function onFrame(e:Event):void {
            var i:int, k:*, d:Dictionary;
            frame++;

            // Every held key is still there, with its value.
            for (i = 0; i < held.length; i++) {
                d = held[i].dict;
                k = held[i].key;
                check(k in d && d[k] != null && d[k].id == k.id, "lost key " + k.id);
            }

            // Every key listed is whole, and finds its value. Some are taken (nothing else may
            // have held them), some deleted, while enumerating.
            for each (d in dicts) {
                for (k in d) {
                    check(k != null && k.tag == "key" + k.id && d[k].id == k.id, "bad key");
                    var r:int = rand(40);
                    if (r == 0) {
                        held.push({dict: d, key: k});
                    } else if (r == 1) {
                        delete d[k];
                        for (i = held.length - 1; i >= 0; i--) {
                            if (held[i].dict === d && held[i].key === k) held.splice(i, 1);
                        }
                    }
                }
            }

            // New keys: most die at once, and some values refer to keys of other dictionaries.
            for (i = 0; i < 60; i++) {
                d = dicts[rand(8)];
                k = {id: nextId, tag: "key" + nextId};
                nextId++;
                made++;
                d[k] = {id: k.id, other: rand(10) == 0 && held.length ? held[rand(held.length)].key : null};
                if (rand(6) == 0) held.push({dict: d, key: k});
            }
            while (held.length > 200) held.splice(rand(held.length), 1);

            // Dictionaries die too, with their keys in them.
            if (frame % 7 == 0) {
                i = rand(8);
                d = dicts[i];
                dicts[i] = new Dictionary(true);
                held = held.filter(function(h:*, _:int, a:Array):Boolean { return h.dict !== d; });
            }

            if (frame == 399) {
                var left:int = 0;
                for each (d in dicts) for (k in d) left++;
                trace("made " + made + ", errors " + errors);
                trace("dead entries are removed: " + (left < 3000));
            }
        }
    }
}
