use crate::avm1::{PropertyMap as Avm1PropertyMap, PropertyMap};
use crate::avm2::{Class as Avm2Class, Domain as Avm2Domain};
use crate::backend::audio::SoundHandle;
use crate::character::Character;
use crate::display_object::{
    Bitmap, DisplayObject, Graphic, GraphicShared, MorphShape, ShapeData, Text,
};
use crate::font::{Font, FontDescriptor, FontLike, FontQuery, FontType};
use crate::string::AvmString;
use crate::tag_utils::{SwfMovie, SwfSlice};
use gc_arena::{Collect, Finalization, Gc, Mutation, collect::Trace};
use ruffle_render::backend::RenderBackend;
use ruffle_render::bitmap::BitmapHandle;
use ruffle_wstr::{WStr, WString};
use swf::CharacterId;

use crate::backend::ui::{FontDefinition, UiBackend};
use crate::font::DefaultFont;
use fnv::{FnvHashMap, FnvHashSet};
use std::cell::UnsafeCell;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::rc::{Rc, Weak};

#[derive(Clone, Collect)]
#[collect(no_drop)]
struct MovieSymbol<'gc>(SwfMovie<'gc>, CharacterId);

/// The mappings between class objects and library characters defined by
/// `SymbolClass`. Traced weakly: an entry would otherwise keep every room ever loaded alive
/// (its class, and its movie with the whole library); dead entries go in `drop_dead`.
pub struct Avm2ClassRegistry<'gc> {
    /// A list of AVM2 class objects and the character IDs they are expected to
    /// instantiate.
    class_map: HashMap<Avm2Class<'gc>, MovieSymbol<'gc>>,
}

unsafe impl<'gc> Collect<'gc> for Avm2ClassRegistry<'gc> {
    fn trace<C: Trace<'gc>>(&self, cc: &mut C) {
        for (class, MovieSymbol(movie, _)) in &self.class_map {
            class.trace_weak(cc);
            cc.trace(&movie.downgrade());
        }
    }
}

impl Default for Avm2ClassRegistry<'_> {
    fn default() -> Self {
        Self::new()
    }
}

impl<'gc> Avm2ClassRegistry<'gc> {
    pub fn new() -> Self {
        Self {
            class_map: HashMap::new(),
        }
    }

    /// Retrieve the library symbol for a given AVM2 class object.
    ///
    /// A value of `None` indicates that this AVM2 class is not associated with
    /// a library symbol.
    pub fn class_symbol(&self, class_def: Avm2Class<'gc>) -> Option<(SwfMovie<'gc>, CharacterId)> {
        match self.class_map.get(&class_def) {
            Some(MovieSymbol(movie, symbol)) => Some((*movie, *symbol)),
            None => None,
        }
    }

    /// Forgets the entries of classes or movies that nothing reaches any more.
    fn drop_dead(&mut self, fc: &Finalization<'gc>) {
        self.class_map
            .retain(|class, MovieSymbol(movie, _)| !class.is_dead(fc) && !movie.is_dead(fc));
    }

    /// Associate an AVM2 class definition with a given library symbol.
    pub fn set_class_symbol(
        &mut self,
        class_def: Avm2Class<'gc>,
        movie: SwfMovie<'gc>,
        symbol: CharacterId,
    ) {
        if let Some(old) = self.class_map.get(&class_def) {
            if SwfMovie::ptr_eq(&movie, &old.0) && symbol != old.1 {
                // Flash player actually allows using the same class in multiple SymbolClass
                // entries in the same swf, with *different* symbol ids. Whichever one
                // is processed first will *win*, and the second one will be ignored.
                // We still log a warning, since we wouldn't expect this to happen outside
                // of deliberately crafted SWFs.
                tracing::warn!(
                    "Tried to overwrite class {:?} id={:?} with symbol id={:?} from same movie",
                    class_def,
                    old.1,
                    symbol,
                );
            }
            // If we're trying to overwrite the class with a symbol from a *different* SwfMovie,
            // then just ignore it. This handles the case where a Loader has a class that shadows
            // a class in the main swf (possibly with a different ApplicationDomain). This will
            // result in the original class from the parent being used, even when the child swf
            // instantiates the clip on the timeline.
            return;
        }
        self.class_map.insert(class_def, MovieSymbol(movie, symbol));
    }
}

/// Symbol library for a single given SWF.
#[derive(Collect)]
#[collect(no_drop)]
pub struct MovieLibrary<'gc> {
    swf: SwfMovie<'gc>,
    characters: HashMap<CharacterId, Character<'gc>>,
    /// Shapes not yet placed: most never are, so their `GraphicShared` is made on first use.
    #[collect(require_static)]
    shapes: HashMap<CharacterId, Rc<ShapeData>>,
    export_characters: Avm1PropertyMap<'gc, CharacterId>,
    imported_assets: HashMap<AvmString<'gc>, CharacterId>,
    jpeg_tables: Option<SwfSlice>,
    fonts: FontMap<'gc>,
    avm2_domain: Option<Avm2Domain<'gc>>,
}

impl<'gc> MovieLibrary<'gc> {
    pub fn new(swf: SwfMovie<'gc>) -> Self {
        Self {
            swf,
            characters: HashMap::new(),
            shapes: HashMap::new(),
            imported_assets: HashMap::new(),
            export_characters: Avm1PropertyMap::new(),
            jpeg_tables: None,
            fonts: Default::default(),
            avm2_domain: None,
        }
    }

    /// Registers a character; returns `true` if successful, or `false` if a character with
    /// the given ID already exists.
    pub fn register_character(&mut self, id: CharacterId, character: Character<'gc>) -> bool {
        use std::collections::hash_map::Entry;
        match self.characters.entry(id) {
            Entry::Vacant(e) if !self.shapes.contains_key(&id) => {
                if let Character::Font(font) = character {
                    self.fonts.register(font);
                }
                e.insert(character);
                true
            }
            _ => {
                tracing::error!("Character ID collision: Tried to register ID {} twice", id);
                false
            }
        }
    }

    pub fn register_shape(&mut self, id: CharacterId, data: Rc<ShapeData>) {
        if self.contains_character(id) {
            tracing::error!("Character ID collision: Tried to register ID {} twice", id);
        } else {
            self.shapes.insert(id, data);
        }
    }

    /// Creates the `GraphicShared` of a shape registered by `register_shape`.
    pub fn materialize(&mut self, id: CharacterId, mc: &Mutation<'gc>) {
        if let Some(data) = self.shapes.remove(&id) {
            let graphic = GraphicShared::from_swf_tag(mc, id, data, self.swf);
            self.characters.insert(id, Character::Graphic(graphic));
        }
    }

    /// Registers an export name for a given character ID.
    /// This character will then be instantiable from AVM1.
    pub fn register_export(&mut self, id: CharacterId, export_name: AvmString<'gc>) {
        let character_exists = self.contains_character(id);
        debug_assert!(character_exists);
        if !character_exists {
            tracing::error!(
                "Tried to register export '{export_name}' for a non-existent character {id}"
            );
            return;
        }

        self.export_characters.insert(export_name, id, false);
    }

    pub fn register_font_name(&mut self, character_id: u16, font_name: &str) {
        let Some(Character::Font(font)) = self.character_by_id(character_id) else {
            return;
        };

        let descriptor = FontDescriptor::from_parts(
            font_name,
            font.descriptor().bold(),
            font.descriptor().italic(),
        );
        self.fonts.register_with_descriptor(font, &descriptor);
    }

    pub fn characters(&self) -> &HashMap<CharacterId, Character<'gc>> {
        &self.characters
    }

    pub fn export_characters(&self) -> &PropertyMap<'gc, CharacterId> {
        &self.export_characters
    }

    pub fn contains_character(&self, id: CharacterId) -> bool {
        self.characters.contains_key(&id) || self.shapes.contains_key(&id)
    }

    pub fn character_by_id(&self, id: CharacterId) -> Option<Character<'gc>> {
        self.characters.get(&id).copied()
    }

    pub fn character_by_export_name(&self, name: &WStr) -> Option<(CharacterId, Character<'gc>)> {
        if let Some(id) = self.export_characters.get(name, false)
            && let Some(character) = self.characters.get(id)
        {
            return Some((*id, *character));
        }
        None
    }

    pub fn character_id_by_import_name(&self, name: &WStr) -> Option<CharacterId> {
        self.imported_assets.get(name).copied()
    }

    pub fn register_import(&mut self, name: AvmString<'gc>, id: CharacterId) {
        self.imported_assets.insert(name, id);
    }

    /// Instantiates the library item with the given character ID into a display object.
    /// The object must then be post-instantiated before being used.
    pub fn instantiate_by_id(
        &mut self,
        id: CharacterId,
        mc: &Mutation<'gc>,
    ) -> Option<DisplayObject<'gc>> {
        self.materialize(id, mc);
        if let Some(&character) = self.characters.get(&id) {
            self.instantiate_display_object(id, character, mc)
        } else {
            tracing::error!("Tried to instantiate a non-registered character ID {id}");
            None
        }
    }

    /// Instantiates the library item with the given export name into a display object.
    /// The object must then be post-instantiated before being used.
    pub fn instantiate_by_export_name(
        &self,
        export_name: &WStr,
        mc: &Mutation<'gc>,
    ) -> Option<DisplayObject<'gc>> {
        if let Some((id, character)) = self.character_by_export_name(export_name) {
            self.instantiate_display_object(id, character, mc)
        } else {
            tracing::error!("Tried to instantiate a non-registered character {export_name}");
            None
        }
    }

    /// Instantiates the given character into a display object.
    /// The object must then be post-instantiated before being used.
    fn instantiate_display_object(
        &self,
        id: CharacterId,
        character: Character<'gc>,
        mc: &Mutation<'gc>,
    ) -> Option<DisplayObject<'gc>> {
        match character {
            Character::Bitmap(bitmap) => {
                let avm2_class = bitmap.avm2_class();
                let character = bitmap;
                let bitmap = bitmap.compressed().decode().unwrap();
                let bitmap = Bitmap::new(mc, id, bitmap, self.swf);
                if crate::inexact::on(crate::inexact::DROP_BITMAP_PIXELS) {
                    bitmap.bitmap_data().set_library_source(mc, character);
                }
                bitmap.set_avm2_bitmapdata_class(mc, avm2_class);
                Some(bitmap.instantiate(mc).into())
            }
            Character::EditText(edit_text) => Some(edit_text.instantiate(mc).into()),
            Character::Graphic(shared) => Some(Graphic::from_shared(mc, shared).into()),
            Character::MorphShape(morph_shape) => Some(morph_shape.instantiate(mc).into()),
            Character::MovieClip(shared) => Some(crate::display_object::MovieClip::from_shared(mc, shared).into()),
            Character::Avm1Button(button) => Some(button.instantiate(mc).into()),
            Character::Avm2Button(button) => Some(button.instantiate(mc).into()),
            Character::Text(text) => Some(text.instantiate(mc).into()),
            Character::Video(video) => Some(video.instantiate(mc).into()),
            _ => {
                // Cannot instantiate non-display object
                None
            }
        }
    }

    pub fn get_font(&self, id: CharacterId) -> Option<Font<'gc>> {
        if let Some(&Character::Font(font)) = self.characters.get(&id) {
            Some(font)
        } else {
            None
        }
    }

    pub fn embedded_fonts(&self) -> Vec<Font<'gc>> {
        self.fonts.all()
    }

    /// Returns the `Graphic` with the given character ID.
    /// Returns `None` if the ID does not exist or is not a `Graphic`.
    pub fn get_graphic(
        &mut self,
        id: CharacterId,
        mc: &Mutation<'gc>,
    ) -> Option<Gc<'gc, GraphicShared<'gc>>> {
        self.materialize(id, mc);
        if let Some(&Character::Graphic(graphic)) = self.characters.get(&id) {
            Some(graphic)
        } else {
            None
        }
    }

    /// Returns the `MorphShape` with the given character ID.
    /// Returns `None` if the ID does not exist or is not a `MorphShape`.
    pub fn get_morph_shape(&self, id: CharacterId) -> Option<MorphShape<'gc>> {
        if let Some(&Character::MorphShape(morph_shape)) = self.characters.get(&id) {
            Some(morph_shape)
        } else {
            None
        }
    }

    pub fn get_sound(&self, id: CharacterId) -> Option<SoundHandle> {
        if let Some(Character::Sound(sound)) = self.characters.get(&id) {
            Some(*sound)
        } else {
            None
        }
    }

    /// Returns the `Text` with the given character ID.
    /// Returns `None` if the ID does not exist or is not a `Text`.
    pub fn get_text(&self, id: CharacterId) -> Option<Text<'gc>> {
        if let Some(&Character::Text(text)) = self.characters.get(&id) {
            Some(text)
        } else {
            None
        }
    }

    pub fn set_jpeg_tables(&mut self, data: SwfSlice) {
        if self.jpeg_tables.is_some() {
            // SWF spec says there should only be one JPEGTables tag.
            // TODO: What is the behavior when there are multiples?
            tracing::warn!("SWF contains multiple JPEGTables tags");
            return;
        }
        // Some SWFs have a JPEGTables tag with 0 length; ignore these.
        // (Does this happen when there is only a single DefineBits tag?)
        self.jpeg_tables = if data.is_empty() { None } else { Some(data) }
    }

    pub fn jpeg_tables(&self) -> Option<SwfSlice> {
        self.jpeg_tables.clone()
    }

    pub fn set_avm2_domain(&mut self, avm2_domain: Avm2Domain<'gc>) {
        self.avm2_domain = Some(avm2_domain);
    }

    /// Get the AVM2 domain this movie runs under.
    ///
    /// Note that the presence of an AVM2 domain does *not* indicate that this
    /// movie provides AVM2 code. For example, a movie may have been loaded by
    /// AVM2 code into a particular domain, even though it turned out to be
    /// an AVM1 movie, and thus this domain is unused.
    pub fn avm2_domain(&self) -> Avm2Domain<'gc> {
        self.avm2_domain.unwrap()
    }

    pub fn try_avm2_domain(&self) -> Option<Avm2Domain<'gc>> {
        self.avm2_domain
    }
}

pub struct MovieLibrarySource<'a, 'gc> {
    pub library: &'a MovieLibrary<'gc>,
}

impl ruffle_render::bitmap::BitmapSource for MovieLibrarySource<'_, '_> {
    fn bitmap_size(&self, id: u16) -> Option<ruffle_render::bitmap::BitmapSize> {
        if let Some(Character::Bitmap(bitmap)) = self.library.characters.get(&id) {
            Some(bitmap.compressed().size())
        } else {
            None
        }
    }

    fn bitmap_handle(&self, id: u16, backend: &mut dyn RenderBackend) -> Option<BitmapHandle> {
        let Some(Character::Bitmap(bitmap)) = self.library.characters.get(&id) else {
            return None;
        };

        match bitmap.bitmap_handle(backend) {
            Ok(handle) => Some(handle),
            Err(e) => {
                tracing::error!("Failed to register bitmap character {id}: {e}");
                None
            }
        }
    }
}

/// A movie's library, reachable only through `MovieLibraries`.
struct LibraryBox<'gc>(UnsafeCell<MovieLibrary<'gc>>);

// SAFETY: tracing only happens between mutations, when no reference handed out by
// `MovieLibraries` is alive.
unsafe impl<'gc> Collect<'gc> for LibraryBox<'gc> {
    fn trace<C: Trace<'gc>>(&self, cc: &mut C) {
        cc.trace(unsafe { &*self.0.get() });
    }
}

enum Slot<'gc> {
    /// Created since the last collection; holds its movie like any other pointer would.
    Fresh(Box<MovieLibrary<'gc>>),
    /// Traced weakly, and kept by [`MovieLibraries::keep_live`] while its movie is reachable.
    Boxed(Gc<'gc, LibraryBox<'gc>>),
}

/// Each movie's library, kept for as long as something other than the library itself holds
/// the movie. The characters in a library point back at their movie, so tracing libraries
/// as usual would keep every movie ever loaded alive; instead they are traced weakly and
/// settled once marking has finished, like an ephemeron table (see `Player::collect`).
struct MovieLibraries<'gc>(HashMap<SwfMovie<'gc>, Slot<'gc>>);

unsafe impl<'gc> Collect<'gc> for MovieLibraries<'gc> {
    fn trace<C: Trace<'gc>>(&self, cc: &mut C) {
        for (movie, slot) in &self.0 {
            match slot {
                Slot::Fresh(library) => {
                    cc.trace(movie);
                    cc.trace(&**library);
                }
                Slot::Boxed(library) => {
                    cc.trace(&movie.downgrade());
                    cc.trace(&Gc::downgrade(*library));
                }
            }
        }
    }
}

impl<'gc> MovieLibraries<'gc> {
    fn new() -> Self {
        Self(HashMap::new())
    }

    fn get(&self, key: SwfMovie<'gc>) -> Option<&MovieLibrary<'gc>> {
        self.0.get(&key).map(|slot| match slot {
            Slot::Fresh(library) => &**library,
            // SAFETY: the box never leaves this map, and `&self` excludes `get_or_insert_mut`.
            Slot::Boxed(library) => unsafe { &*library.0.get() },
        })
    }

    fn get_or_insert_mut(&mut self, movie: SwfMovie<'gc>) -> &mut MovieLibrary<'gc> {
        let slot = self
            .0
            .entry(movie)
            .or_insert_with(|| Slot::Fresh(Box::new(MovieLibrary::new(movie))));
        match slot {
            Slot::Fresh(library) => library,
            // SAFETY: as in `get`, with `&mut self` making this the only reference. Boxes are
            // marked only while the map is settled, all at once after marking, so a mutator
            // only sees a marked box while sweeping, when every object it can reach is live.
            Slot::Boxed(library) => unsafe { &mut *library.0.get() },
        }
    }

    fn known_movies(&self) -> impl Iterator<Item = SwfMovie<'gc>> {
        self.0.keys().copied()
    }

    fn has_fresh(&self) -> bool {
        self.0.values().any(|slot| matches!(slot, Slot::Fresh(_)))
    }

    fn box_fresh(&mut self, mc: &Mutation<'gc>) {
        let fresh: Vec<_> = (self.0.iter())
            .filter_map(|(movie, slot)| matches!(slot, Slot::Fresh(_)).then_some(*movie))
            .collect();
        for movie in fresh {
            if let Some(Slot::Fresh(library)) = self.0.remove(&movie) {
                let library = Gc::new(mc, LibraryBox(UnsafeCell::new(*library)));
                self.0.insert(movie, Slot::Boxed(library));
            }
        }
    }

    /// Marks the library of each movie that marking reached, returning whether any were.
    fn keep_live(&self, fc: &Finalization<'gc>) -> bool {
        let mut kept = false;
        for (movie, slot) in &self.0 {
            if let Slot::Boxed(library) = slot
                && !movie.is_dead(fc)
                && Gc::is_dead(fc, *library)
            {
                Gc::resurrect(fc, *library);
                kept = true;
            }
        }
        kept
    }

    fn drop_dead(&mut self, fc: &Finalization<'gc>) {
        self.0.retain(|movie, slot| {
            if !movie.is_dead(fc) {
                return true;
            }
            // Its sounds go from the audio backend too (see `take_dead_sounds`).
            let library = match slot {
                Slot::Fresh(library) => Some(&**library),
                // SAFETY: nothing borrows a library while the arena settles (see `LibraryBox`).
                Slot::Boxed(library) => Some(unsafe { &*library.0.get() }),
            };
            if let Some(library) = library {
                DEAD_SOUNDS.with(|d| {
                    d.borrow_mut().extend(library.characters.values().filter_map(|c| match c {
                        Character::Sound(handle) => Some(*handle),
                        _ => None,
                    }))
                });
            }
            false
        });
    }
}

/// Drops the list without freeing anything: for another audio backend.
pub(crate) fn forget_dead_sounds() {
    DEAD_SOUNDS.with_borrow_mut(|sounds| sounds.clear());
}

thread_local! {
    /// Sounds of libraries dropped with their movies, for the player to unregister.
    static DEAD_SOUNDS: std::cell::RefCell<Vec<crate::backend::audio::SoundHandle>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// Takes the sounds of the libraries dropped since the last call.
pub fn take_dead_sounds() -> Vec<crate::backend::audio::SoundHandle> {
    DEAD_SOUNDS.with(|d| std::mem::take(&mut *d.borrow_mut()))
}

/// The shapes of the copies of one movie file (see `Library::shape_data`).
#[derive(Default)]
struct UrlShapes {
    /// The bytes of the copy last seen, shared by the shapes made from it.
    source: Weak<SwfSlice>,
    /// By where their tag starts in the file.
    shapes: FnvHashMap<u32, Rc<ShapeData>>,
}

/// Symbol library for multiple movies.
#[derive(Collect)]
#[collect(no_drop)]
pub struct Library<'gc> {
    /// All the movie libraries.
    movie_libraries: MovieLibraries<'gc>,

    /// The library shapes that have meshes, for dropping idle ones without walking every shape
    /// of every movie (weak: this list keeps none of them).
    #[collect(require_static)]
    tessellated: Vec<Weak<ShapeData>>,

    /// Shapes holding a parsed form that can be read again from their tag (see
    /// `release_idle_parses`).
    #[collect(require_static)]
    parsed: Vec<Weak<ShapeData>>,

    /// Shapes by where they are in which movie file, for sharing them between copies of a movie
    /// (see `shape_data`). Kept while in use and for a while after (see
    /// `release_idle_tessellations`): clients load the same movie again and again (Club Penguin
    /// reloads a clothing item's sprites as the penguin changes animation), and each copy
    /// would otherwise tessellate every shape anew.
    #[collect(require_static)]
    /// Keyed by the FNV hash of the movie's URL.
    shapes: FnvHashMap<u64, UrlShapes>,

    /// Frames this player has run, for telling which shapes haven't been drawn in a while (per
    /// player: a process can run several, each at its own frame rate).
    #[collect(require_static)]
    frame: u32,

    /// A cache of seen device fonts.
    // TODO: Descriptors shouldn't be stored in fonts. Fonts should be a list that we iterate and ask "do you match". A font can have zero or many names.
    device_fonts: FontMap<'gc>,

    /// "Global" embedded fonts, registered through AVM2 `Font.registerFont`.
    /// These should be checked before any Movie-specific library's own fonts.
    global_fonts: FontMap<'gc>,

    /// A set of which fonts we've asked from the backend already, to help with negative caching.
    /// If we've asked for a specific font, record it here and don't ask again.
    font_lookup_cache: FnvHashSet<FontQuery>,

    /// Cached font sort queries.
    font_sort_cache: FnvHashMap<FontQuery, Vec<Font<'gc>>>,

    /// The implementation names of each default font.
    default_font_names: FnvHashMap<DefaultFont, Vec<String>>,

    /// The cached list of implementations per default font.
    default_font_cache: FnvHashMap<(DefaultFont, bool, bool), Vec<Font<'gc>>>,

    /// A list of the symbols associated with specific AVM2 constructor
    /// prototypes.
    avm2_class_registry: Avm2ClassRegistry<'gc>,
}

impl<'gc> Library<'gc> {
    pub fn empty() -> Self {
        Self {
            movie_libraries: MovieLibraries::new(),
            tessellated: Vec::new(),
            parsed: Vec::new(),
            shapes: Default::default(),
            frame: 0,
            device_fonts: Default::default(),
            global_fonts: Default::default(),
            font_lookup_cache: Default::default(),
            font_sort_cache: Default::default(),
            default_font_names: Default::default(),
            default_font_cache: Default::default(),
            avm2_class_registry: Default::default(),
        }
    }

    pub fn library_for_movie(&self, movie: SwfMovie<'gc>) -> Option<&MovieLibrary<'gc>> {
        self.movie_libraries.get(movie)
    }

    pub fn library_for_movie_mut(&mut self, movie: SwfMovie<'gc>) -> &mut MovieLibrary<'gc> {
        self.movie_libraries.get_or_insert_mut(movie)
    }

    pub fn frame(&self) -> u32 {
        self.frame
    }

    /// Counts a frame, returning the new count.
    pub fn next_frame(&mut self) -> u32 {
        self.frame = self.frame.wrapping_add(1);
        self.frame
    }

    /// A shape got its first mesh (see `release_idle_tessellations`).
    pub fn note_tessellated(&mut self, shape: &Rc<ShapeData>) {
        self.tessellated.push(Rc::downgrade(shape));
    }

    /// A shape was parsed (see `release_idle_parses`).
    pub fn note_parsed(&mut self, shape: &Rc<ShapeData>) {
        self.parsed.push(Rc::downgrade(shape));
    }

    /// Drops the parsed forms of shapes not tessellated or hit tested for `idle` frames; they
    /// are read again from their tags when next needed.
    pub fn release_idle_parses(&mut self, now: u32, idle: u32) {
        self.parsed.retain(|shape| match shape.upgrade() {
            Some(shape) => !shape.release_idle_parse(now, idle),
            None => false,
        });
    }

    /// Drops the meshes of library shapes not drawn for `idle` frames (see
    /// `ShapeData::release_idle_tessellation`); only shapes noted as having meshes are visited.
    /// Shapes no movie uses any more go once idle for `dead_idle` frames: long enough for an
    /// item shown again soon (a penguin's clothing reloading), short enough that a room left
    /// doesn't keep its SWF data and meshes through a walk across a dozen rooms.
    pub fn release_idle_tessellations(&mut self, now: u32, idle: u32, dead_idle: u32) {
        self.tessellated.retain(|shape| match shape.upgrade() {
            Some(shape) => !shape.release_idle_tessellation(now, idle),
            None => false,
        });
        self.shapes.retain(|_, url| {
            url.shapes
                .retain(|_, shape| Rc::strong_count(shape) > 1 || !shape.idle(now, dead_idle));
            !url.shapes.is_empty()
        });
    }

    /// The data for the DefineShape tag `tag` of `movie`: the same as for that tag in an earlier
    /// copy of the movie (one loaded from the same URL with the same bytes there) while that
    /// copy is alive. Byte-identical tags at the same place of the same file draw the same, the
    /// bitmaps they fill with included.
    pub fn shape_data(
        &mut self,
        movie: SwfMovie<'gc>,
        slice: SwfSlice,
        version: u8,
        header: swf::Shape,
    ) -> Rc<ShapeData> {
        let (Ok(start), Ok(end)) = (u32::try_from(slice.start), u32::try_from(slice.end)) else {
            // Too far into the file to note compactly: kept parsed.
            let shape = slice
                .read_from(0)
                .read_define_shape(version)
                .unwrap_or(header);
            return Rc::new(ShapeData::new(shape));
        };
        let mut url = fnv::FnvHasher::default();
        movie.url().hash(&mut url);
        let url = self.shapes.entry(url.finish()).or_default();
        if let Some(data) = url.shapes.get(&start)
            && data.same_tag(end, version, slice.data())
        {
            return data.clone();
        }
        let source = match url.source.upgrade() {
            Some(source)
                if std::ptr::eq(source.entire_data(), slice.entire_data())
                    && source.swf_version() == slice.swf_version() =>
            {
                source
            }
            _ => {
                let source = Rc::new(slice.whole());
                url.source = Rc::downgrade(&source);
                source
            }
        };
        let data = Rc::new(ShapeData::tagged(source, start, end, version, &header));
        url.shapes.insert(start, data.clone());
        data
    }

    pub fn known_movies(&self) -> impl Iterator<Item = SwfMovie<'gc>> {
        self.movie_libraries.known_movies()
    }

    /// Settles the movie libraries once marking has finished: returns true if anything was
    /// marked or moved, after which marking has to finish again before calling this again.
    pub fn keep_live_movies(&self, fc: &Finalization<'gc>) -> bool {
        self.movie_libraries.keep_live(fc)
    }

    pub fn has_fresh_movies(&self) -> bool {
        self.movie_libraries.has_fresh()
    }

    pub fn box_fresh_movies(&mut self, mc: &Mutation<'gc>) {
        self.movie_libraries.box_fresh(mc)
    }

    /// Forgets the libraries of movies that nothing reaches any more.
    pub fn drop_dead_movies(&mut self, fc: &Finalization<'gc>) {
        self.movie_libraries.drop_dead(fc);
        self.avm2_class_registry.drop_dead(fc);
    }

    /// Returns the default Font implementations behind the built in names (ie `_sans`)
    pub fn default_font(
        &mut self,
        name: DefaultFont,
        is_bold: bool,
        is_italic: bool,
        ui: &dyn UiBackend,
        renderer: &mut dyn RenderBackend,
        gc_context: &Mutation<'gc>,
    ) -> Vec<Font<'gc>> {
        // Can't use entry api here as we want to use self for `load_device_font`.
        // Cache the value as this will be looked up a lot, and font lookup by name can be expensive if lots of fonts exist.
        if let Some(cache) = self.default_font_cache.get(&(name, is_bold, is_italic)) {
            return cache.clone();
        }

        let mut result = vec![];
        // First try to find any exactly matching fonts.
        for name in self.default_font_names.entry(name).or_default().clone() {
            let query = FontQuery::new(FontType::Device, name, is_bold, is_italic);
            if let Some(font) = self.get_or_load_exact_device_font(&query, ui, renderer, gc_context)
            {
                result.push(font);
                break; // TODO: Return multiple fonts when it's needed.
            }
        }

        // Nothing found, try a compatible font.
        if result.is_empty() {
            for name in self.default_font_names.entry(name).or_default().clone() {
                let query = FontQuery::new(FontType::Device, name, is_bold, is_italic);
                if let Some(font) = self.device_fonts.find(&query) {
                    result.push(font);
                    break; // TODO: Return multiple fonts when it's needed.
                }
            }
        }

        self.default_font_cache
            .insert((name, is_bold, is_italic), result.clone());
        result
    }

    /// Returns the device font exactly matching the requested options.
    fn get_or_load_exact_device_font(
        &mut self,
        query: &FontQuery,
        ui: &dyn UiBackend,
        renderer: &mut dyn RenderBackend,
        gc_context: &Mutation<'gc>,
    ) -> Option<Font<'gc>> {
        // If we have the exact matching font already, use that
        // TODO: We should instead ask each font if it matches a given name. Partial matches are allowed, and fonts may have any amount of names.
        if let Some(font) = self.device_fonts.get(query) {
            return Some(font);
        }

        // We don't have this font already. Did we ask for it before?
        let new_request = self.font_lookup_cache.insert(query.clone());
        if new_request {
            // First time asking for this font, see if our backend can provide anything relevant
            ui.load_device_font(query, &mut |definition| {
                self.register_device_font(gc_context, renderer, definition)
            });

            // Check again. A backend may or may not have provided some new fonts,
            // and they may or may not be relevant to the one we're asking for.
            if let Some(font) = self.device_fonts.get(query) {
                return Some(font);
            }

            let name = &query.name;
            let is_bold = query.is_bold;
            let is_italic = query.is_italic;
            tracing::warn!("Unknown device font \"{name}\" (bold: {is_bold}, italic: {is_italic})");
        }

        None
    }

    /// Returns the device font compatible with the requested options.
    pub fn get_or_load_device_font(
        &mut self,
        name: &str,
        is_bold: bool,
        is_italic: bool,
        ui: &dyn UiBackend,
        renderer: &mut dyn RenderBackend,
        gc_context: &Mutation<'gc>,
    ) -> Option<Font<'gc>> {
        let query = FontQuery::new(FontType::Device, name.to_owned(), is_bold, is_italic);

        // Try to find an exactly matching font.
        if let Some(font) = self.get_or_load_exact_device_font(&query, ui, renderer, gc_context) {
            return Some(font);
        }

        // Fallback: Try to find an existing font to re-use instead of giving up.
        self.device_fonts.find(&query)
    }

    fn sort_device_fonts(
        &mut self,
        query: &FontQuery,
        ui: &dyn UiBackend,
        renderer: &mut dyn RenderBackend,
        gc_context: &Mutation<'gc>,
    ) -> Vec<Font<'gc>> {
        // First, ask the backend to sort the fonts for us.
        let fonts = ui.sort_device_fonts(query, &mut |definition| {
            self.register_device_font(gc_context, renderer, definition)
        });

        let fonts: Vec<Font<'gc>> = fonts
            .iter()
            .filter_map(|font_query| self.device_fonts.get(font_query))
            .collect();

        if !fonts.is_empty() {
            return fonts;
        }

        // When the backend failed (or doesn't support sorting fonts), fall back
        // to loading one font only without sorting.
        let font = self.get_or_load_device_font(
            &query.name,
            query.is_bold,
            query.is_italic,
            ui,
            renderer,
            gc_context,
        );
        font.map(|font| vec![font]).unwrap_or_default()
    }

    pub fn get_or_sort_device_fonts(
        &mut self,
        name: &str,
        is_bold: bool,
        is_italic: bool,
        ui: &dyn UiBackend,
        renderer: &mut dyn RenderBackend,
        gc_context: &Mutation<'gc>,
    ) -> Vec<Font<'gc>> {
        // TODO We should be able to return a &Vec here, but (1) the borrow
        //   checker is too strict and doesn't allow if branching, and
        //   (2) there's no way to insert a value and get a reference to
        //   it at the same time.
        let query = FontQuery::new(FontType::Device, name.to_owned(), is_bold, is_italic);
        if let Some(fonts) = self.font_sort_cache.get(&query) {
            return fonts.clone();
        }

        let fonts = self.sort_device_fonts(&query, ui, renderer, gc_context);
        self.font_sort_cache.insert(query, fonts.clone());
        fonts
    }

    pub fn set_default_font(&mut self, font: DefaultFont, names: Vec<String>) {
        self.default_font_names.insert(font, names);
        self.default_font_cache.clear();
    }

    pub fn register_device_font(
        &mut self,
        gc_context: &Mutation<'gc>,
        renderer: &mut dyn RenderBackend,
        definition: FontDefinition<'_>,
    ) {
        match definition {
            FontDefinition::SwfTag(tag, encoding, body) => {
                let font = Font::from_swf_tag_in(gc_context, renderer, tag, encoding, FontType::Device, body.as_ref());
                let name = font.descriptor().name().to_owned();
                let is_bold = font.descriptor().bold();
                let is_italic = font.descriptor().italic();
                tracing::debug!(
                    "Loaded new device font \"{name}\" (bold: {is_bold}, italic: {is_italic}) from swf tag"
                );
                self.device_fonts.register(font);
            }
            FontDefinition::FontFile {
                name,
                is_bold,
                is_italic,
                data,
                index,
            } => {
                let descriptor = FontDescriptor::from_parts(&name, is_bold, is_italic);
                if let Ok(font) =
                    Font::from_font_file(gc_context, descriptor, data, index, FontType::Device)
                {
                    let name = font.descriptor().name().to_owned();
                    tracing::debug!(
                        "Loaded new device font \"{name}\" (bold: {is_bold}, italic: {is_italic}) from file"
                    );
                    self.device_fonts.register(font);
                } else {
                    tracing::warn!("Failed to load device font from file");
                }
            }
            FontDefinition::ExternalRenderer {
                name,
                is_bold,
                is_italic,
                font_renderer,
            } => {
                let descriptor = FontDescriptor::from_parts(&name, is_bold, is_italic);
                let font = Font::from_renderer(gc_context, descriptor, font_renderer);
                tracing::debug!(
                    "Loaded new externally rendered font \"{name}\" (bold: {is_bold}, italic: {is_italic})"
                );
                self.device_fonts.register(font);
            }
        }
        self.default_font_cache.clear();
    }

    /// Find a font by its name and parameters.
    pub fn get_embedded_font_by_name(
        &self,
        name: &str,
        font_type: FontType,
        is_bold: bool,
        is_italic: bool,
        movie: Option<SwfMovie<'gc>>,
    ) -> Option<Font<'gc>> {
        let query = FontQuery::new(font_type, name.to_owned(), is_bold, is_italic);
        if let Some(font) = self.global_fonts.find(&query) {
            return Some(font);
        }
        if let Some(movie) = movie
            && let Some(library) = self.library_for_movie(movie)
        {
            if let Some((_, font)) = library.character_by_export_name(&WString::from_utf8(name)) {
                // Exporting a font seems to override font lookup completely.
                return if let Character::Font(font) = font {
                    Some(font)
                } else {
                    None
                };
            }
            if let Some(font) = library.fonts.find(&query) {
                return Some(font);
            }
        }
        None
    }

    pub fn global_fonts(&self) -> Vec<Font<'gc>> {
        self.global_fonts.all()
    }

    pub fn register_global_font(&mut self, font: Font<'gc>) {
        self.global_fonts.register(font);
    }

    /// Get the AVM2 class registry.
    pub fn avm2_class_registry(&self) -> &Avm2ClassRegistry<'gc> {
        &self.avm2_class_registry
    }

    /// Mutate the AVM2 class registry.
    pub fn avm2_class_registry_mut(&mut self) -> &mut Avm2ClassRegistry<'gc> {
        &mut self.avm2_class_registry
    }

    /// Evicts cached font resources that haven't been used, across all device
    /// fonts. Meant to be called once per rendered frame.
    pub fn sweep_font_caches(&self) {
        for font in self.device_fonts.iter_all() {
            font.sweep_caches();
        }
    }
}

#[derive(Collect, Default)]
#[collect(no_drop)]
struct FontMap<'gc>(FnvHashMap<FontQuery, Font<'gc>>);

impl<'gc> FontMap<'gc> {
    pub fn register(&mut self, font: Font<'gc>) {
        self.register_with_descriptor(font, font.descriptor());
    }

    pub fn register_with_descriptor(&mut self, font: Font<'gc>, descriptor: &FontDescriptor) {
        self.0
            .entry(FontQuery::from_descriptor(font.font_type(), descriptor))
            .or_insert(font);
    }

    pub fn get(&self, font_query: &FontQuery) -> Option<Font<'gc>> {
        self.0.get(font_query).copied()
    }

    pub fn find(&self, font_query: &FontQuery) -> Option<Font<'gc>> {
        // The order here is specific, and tested in `tests/swfs/fonts/embed_matching/fallback_preferences`

        // Exact match
        if let Some(font) = self.get(font_query) {
            return Some(font);
        }

        let is_italic = font_query.is_italic;
        let is_bold = font_query.is_bold;

        let mut fallback_query = font_query.clone();
        if is_italic ^ is_bold {
            // If one is set (but not both), then try upgrading to bold italic...
            fallback_query.is_bold = true;
            fallback_query.is_italic = true;
            if let Some(font) = self.get(&fallback_query) {
                return Some(font);
            }

            // and then downgrading to regular
            fallback_query.is_bold = false;
            fallback_query.is_italic = false;
            if let Some(font) = self.get(&fallback_query) {
                return Some(font);
            }

            // and then finally whichever one we don't have set
            fallback_query.is_bold = !is_bold;
            fallback_query.is_italic = !is_italic;
            if let Some(font) = self.get(&fallback_query) {
                return Some(font);
            }
        } else {
            // We don't have an exact match and we were either looking for regular or bold-italic

            if is_italic && is_bold {
                // Do we have regular? (unless we already looked for it)
                fallback_query.is_bold = false;
                fallback_query.is_italic = false;
                if let Some(font) = self.get(&fallback_query) {
                    return Some(font);
                }
            }

            // Do we have bold?
            fallback_query.is_bold = true;
            fallback_query.is_italic = false;
            if let Some(font) = self.get(&fallback_query) {
                return Some(font);
            }

            // Do we have italic?
            fallback_query.is_bold = false;
            fallback_query.is_italic = true;
            if let Some(font) = self.get(&fallback_query) {
                return Some(font);
            }

            if !is_bold && !is_italic {
                // Do we have bold italic? (unless we already looked for it)
                fallback_query.is_bold = true;
                fallback_query.is_italic = true;
                if let Some(font) = self.get(&fallback_query) {
                    return Some(font);
                }
            }
        }

        None
    }

    pub fn all(&self) -> Vec<Font<'gc>> {
        self.0.values().copied().collect()
    }

    pub fn iter_all(&self) -> impl Iterator<Item = Font<'gc>> {
        self.0.values().copied()
    }
}
