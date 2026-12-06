//! Internal representation of the AVM2 value stack

use crate::avm2::method::Method;
use crate::avm2::value::Value;

use gc_arena::collect::Trace;
use gc_arena::{Collect, Gc, Mutation};
use std::cell::{Cell, RefCell};
use std::mem::MaybeUninit;
use std::ptr::NonNull;

/// The most values all live frames may hold together (as the old preallocated stack).
const MAX_STACK_SIZE: usize = 200000;

/// Values per stack chunk (16 bytes each). A chunk is allocated the first time the frames
/// reach it, so a player that runs little or shallow AVM2 code holds one 32 KiB chunk
/// instead of a 3.2 MB reservation.
const CHUNK_SIZE: usize = 2048;

type Slot<'gc> = Cell<MaybeUninit<Value<'gc>>>;

/// The global value stack. This has little use directly due to
/// the way AVM2 works; to do anything with it, an StackFrame must be
/// obtained first through the `get_stack_slice` method.
///
/// We use this instead of a `Vec<Value>` to allow for obtaining "mutable" (via
/// interior mutability) references to the stack without requiring a mutable
/// borrow on the stack or the `Avm2`.
#[derive(Clone, Collect, Copy)]
#[collect(no_drop)]
pub struct Stack<'gc>(Gc<'gc, StackData<'gc>>);

/// One chunk: a leaked `Box<[Slot]>`, freed in `StackData::drop`. Kept as a raw pointer so
/// that growing `chunks` never moves or retags memory that live frames point into.
struct Chunk<'gc>(NonNull<[Slot<'gc>]>);

struct StackData<'gc> {
    /// Chunks of stack slots, allocated on demand and kept for reuse. Slots are
    /// uninitialized until get_frame initializes them before handing them out.
    /// A frame is always contiguous within one chunk.
    chunks: RefCell<Vec<Chunk<'gc>>>,

    /// The chunk the next frame goes into.
    chunk: Cell<usize>,

    /// The slots of `chunk` (none before the first chunk is allocated), kept here so that
    /// making a frame doesn't go through `chunks`.
    slots: Cell<NonNull<[Slot<'gc>]>>,

    /// The number of slots of `chunk` currently in use by frames.
    offset: Cell<usize>,

    /// For each chunk below `chunk`: its `offset` when frames moved on to the next chunk.
    resume: RefCell<Vec<usize>>,

    /// The number of values currently stored on the stack, over all chunks.
    used: Cell<usize>,
}

impl StackData<'_> {
    /// Makes `chunk` one with room for a frame of `frame_size` values: the first chunk, or the
    /// one after the current chunk, whose frames stay where they are.
    #[cold]
    fn next_chunk(&self, frame_size: usize) {
        let mut chunks = self.chunks.borrow_mut();
        let mut chunk = self.chunk.get();
        if !chunks.is_empty() {
            self.resume.borrow_mut().push(self.offset.get());
            chunk += 1;
        }
        if chunks.get(chunk).is_some_and(|c| c.0.len() < frame_size) {
            // Too small for this frame; it and the chunks after it hold no live frame.
            for stale in chunks.drain(chunk..) {
                // SAFETY: made by Box::leak in `alloc_chunk`; no frame points into it.
                drop(unsafe { Box::from_raw(stale.0.as_ptr()) });
            }
        }
        if chunks.len() == chunk {
            chunks.push(alloc_chunk(CHUNK_SIZE.max(frame_size)));
        }
        self.chunk.set(chunk);
        self.slots.set(chunks[chunk].0);
        self.offset.set(0);
    }
}

impl Drop for StackData<'_> {
    fn drop(&mut self) {
        for chunk in self.chunks.get_mut().drain(..) {
            // SAFETY: made by Box::into_raw in `alloc_chunk`, freed only here.
            drop(unsafe { Box::from_raw(chunk.0.as_ptr()) });
        }
    }
}

fn alloc_chunk<'gc>(len: usize) -> Chunk<'gc> {
    let chunk = Box::<[Slot<'gc>]>::new_uninit_slice(len);
    // SAFETY: Cell<MaybeUninit<T>> is valid uninitialized (Cell is repr(transparent)).
    let chunk = unsafe { chunk.assume_init() };
    Chunk(NonNull::from(Box::leak(chunk)))
}

impl<'gc> Stack<'gc> {
    pub fn new(mc: &Mutation<'gc>) -> Self {
        Stack(Gc::new(
            mc,
            StackData {
                chunks: RefCell::new(Vec::new()),
                chunk: Cell::new(0),
                slots: Cell::new(NonNull::from(&mut [])),
                offset: Cell::new(0),
                resume: RefCell::new(Vec::new()),
                used: Cell::new(0),
            },
        ))
    }

    /// Returns a slice of stack data for the specified method
    pub fn get_frame_for_method(&self, method: Method<'gc>) -> StackFrame<'_, 'gc> {
        // Calculate the frame size
        assert!(method.has_body(), "Cannot execute non-native method without body");
        let frame_size = method.max_stack() as usize + method.num_locals() as usize;

        self.get_frame(frame_size)
    }

    /// Returns a slice of stack data with the specified size, starting at the
    /// current stack pointer. Stack frames obtained from this method must be
    /// properly disposed of by using the `dispose_stack_frame` method.
    pub fn get_frame(&self, frame_size: usize) -> StackFrame<'_, 'gc> {
        let data = &self.0;
        let used = data.used.get() + frame_size;
        assert!(used <= MAX_STACK_SIZE, "AVM2 value stack overflow");
        data.used.set(used);

        if frame_size > data.slots.get().len() - data.offset.get() {
            data.next_chunk(frame_size);
        }
        let offset = data.offset.get();
        data.offset.set(offset + frame_size);

        // SAFETY: the chunk stays allocated (and never moves) for as long as `self`'s Gc
        // lives, and `next_chunk` never frees a chunk with live frames.
        let chunk_slots: &[Slot<'gc>] = unsafe { &*data.slots.get().as_ptr() };
        let subslice = &chunk_slots[offset..offset + frame_size];

        // Ensure the StackFrame returned to the caller does not have any
        // old values on it, as these may contain Gc pointers that have already
        // been collected (and initializes never-used slots).
        for value in subslice {
            value.set(MaybeUninit::new(Value::Undefined));
        }

        // SAFETY: every slot was just initialized; MaybeUninit<T> and Cell<T> share T's layout.
        let subslice = unsafe { &*(subslice as *const [Slot<'gc>] as *const [Cell<Value<'gc>>]) };

        StackFrame::for_data(subslice)
    }

    pub fn dispose_stack_frame(self, stack_frame: StackFrame<'_, 'gc>) {
        // Frames are disposed in the reverse order they were obtained.
        let data = &self.0;
        let len = stack_frame.data.len();
        data.used.set(data.used.get() - len);
        let offset = data.offset.get() - len;
        let chunk = data.chunk.get();
        if offset == 0 && len > 0 && chunk > 0 {
            // This frame opened its chunk: go back to where the previous chunk left off.
            let resume = data.resume.borrow_mut().pop();
            data.chunk.set(chunk - 1);
            data.slots.set(data.chunks.borrow()[chunk - 1].0);
            data.offset
                .set(resume.expect("AVM2 stack chunk without a resume point"));
        } else {
            data.offset.set(offset);
        }
    }
}

unsafe impl<'gc> Collect<'gc> for StackData<'gc> {
    // SAFETY: The only way to access values on the stack is by using StackFrames
    // obtained from get_stack_frame. StackFrame doesn't implement Collect, so
    // StackFrames from before a collection can't be accessed after the collection.
    fn trace<C: Trace<'gc>>(&self, _cc: &mut C) {
        // There should be no values on the value stack when collection is triggered
        assert_eq!(self.used.get(), 0);
    }
}

/// A stack frame for a particular method. Despite its name, this stores both
/// method locals and method stack.
pub struct StackFrame<'a, 'gc> {
    data: &'a [Cell<Value<'gc>>],
    stack_pointer: Cell<usize>,
}

impl<'a, 'gc> StackFrame<'a, 'gc> {
    pub fn empty() -> StackFrame<'a, 'gc> {
        Self {
            data: &[],
            stack_pointer: Cell::new(0),
        }
    }

    fn for_data(data: &'a [Cell<Value<'gc>>]) -> StackFrame<'a, 'gc> {
        Self {
            data,
            stack_pointer: Cell::new(0),
        }
    }

    /// Push a value onto the operand stack.
    #[inline(always)]
    pub fn push(&self, value: Value<'gc>) {
        self.data[self.stack_pointer.get()].set(value);
        self.stack_pointer.set(self.stack_pointer.get() + 1);
    }

    /// Retrieve the top-most value on the operand stack.
    #[inline(always)]
    pub fn pop(&self) -> Value<'gc> {
        self.stack_pointer.set(self.stack_pointer.get() - 1);

        self.data[self.stack_pointer.get()].get()
    }

    /// Peek the n-th value from the end of the operand stack.
    #[inline(always)]
    pub fn peek(&self, index: usize) -> Value<'gc> {
        self.data[self.stack_pointer.get() - index - 1].get()
    }

    #[inline(always)]
    pub fn stack_top(&self) -> &'a Cell<Value<'gc>> {
        &self.data[self.stack_pointer.get() - 1]
    }

    #[inline(always)]
    pub fn value_at(&self, index: usize) -> Value<'gc> {
        self.data[index].get()
    }

    #[inline(always)]
    pub fn set_value_at(&self, index: usize, value: Value<'gc>) {
        self.data[index].set(value);
    }

    #[inline(always)]
    pub fn pop_args(&self, arg_count: u32) -> &'a [Cell<Value<'gc>>] {
        let arg_count = arg_count as usize;
        let base = self.stack_pointer.get() - arg_count;

        self.set_stack_pointer(base);

        &self.data[base..base + arg_count]
    }

    #[inline(always)]
    pub fn set_stack_pointer(&self, size: usize) {
        self.stack_pointer.set(size);
    }

    /// Get the number of entries currently on the stack.
    pub fn len(&self) -> usize {
        self.stack_pointer.get()
    }

    /// Move out of this StackFrame, leaving it empty and creating a new StackFrame
    /// that points to the same data as this one.
    pub fn take(&mut self) -> Self {
        let new_frame = Self {
            data: self.data,
            stack_pointer: self.stack_pointer.clone(),
        };

        self.data = &[];
        self.stack_pointer = Cell::new(0);

        new_frame
    }
}
