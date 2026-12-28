use std::mem;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::ptr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use glib::{prelude::*, translate::*, Object, PtrSlice, Slice};

#[test]
fn truncate_keeps_prefix_and_releases_only_removed_items() {
    let first = Object::new::<Object>();
    let last = Object::new::<Object>();
    let kept = first.downgrade();
    let removed = last.downgrade();
    let mut slice = PtrSlice::new();
    slice.push(first);
    slice.push(last);

    slice.truncate(3);
    assert_eq!(slice.len(), 2);
    assert!(removed.upgrade().is_some());
    slice.truncate(1);
    assert_eq!(slice.len(), 1);
    assert_eq!(slice[0], kept.upgrade().unwrap());
    assert!(removed.upgrade().is_none());

    slice.truncate(0);
    assert!(kept.upgrade().is_none());
    assert!(slice.is_empty());
    slice.push(Object::new::<Object>());
    assert!(slice.pop().is_some());
    assert!(slice.is_empty());
}

#[test]
fn from_empty_slice_with_or_without_capacity_is_valid_empty_ptr_slice() {
    let empty: PtrSlice<Object> = Slice::new().into();
    assert!(empty.is_empty());

    let reserved: PtrSlice<Object> = Slice::with_capacity(8).into();
    assert!(reserved.is_empty());

    let back_to_slice: Slice<Object> = PtrSlice::<Object>::new().into();
    assert!(back_to_slice.is_empty());
}

#[test]
fn clear_releases_items_and_preserves_null_termination() {
    let obj = Object::new::<Object>();
    let weak = obj.downgrade();
    let mut slice = PtrSlice::new();
    slice.push(obj);
    slice.clear();
    assert!(slice.is_empty());
    assert!(weak.upgrade().is_none());
    assert!(unsafe { (*slice.as_ptr()).is_null() });
}

#[test]
fn as_mut_ptr_returns_writable_null_terminated_buffer_for_empty_and_reserved_slices() {
    let immutable_empty = PtrSlice::<Object>::new();

    // Empty PtrSlice::new() must allocate a writable heap buffer rather than
    // casting an immutable static sentinel to *mut.
    let mut empty = PtrSlice::<Object>::new();
    let empty_ptr = empty.as_mut_ptr();
    assert!(!empty_ptr.is_null());
    assert_ne!(empty_ptr as *const _, immutable_empty.as_ptr());
    assert!(empty.capacity() > 0);
    assert!(unsafe { (*empty_ptr).is_null() });

    let obj = Object::new::<Object>();
    unsafe {
        ptr::write(empty_ptr, obj.to_glib_full());
        ptr::write(empty_ptr.add(1), ptr::null_mut());
        empty.set_len(1);
    }
    assert_eq!(empty.len(), 1);
    assert_eq!(empty[0], obj);

    // Pre-reserved PtrSlice::with_capacity() must reuse its buffer and already
    // be null-terminated at index 0.
    let mut reserved = PtrSlice::<Object>::with_capacity(8);
    let initial_cap = reserved.capacity();
    assert!(initial_cap > 0);
    let reserved_ptr = reserved.as_mut_ptr();
    assert_eq!(reserved.capacity(), initial_cap);
    assert_ne!(reserved_ptr as *const _, immutable_empty.as_ptr());
    assert!(unsafe { (*reserved_ptr).is_null() });

    let second = Object::new::<Object>();
    unsafe {
        ptr::write(reserved_ptr, second.to_glib_full());
        ptr::write(reserved_ptr.add(1), ptr::null_mut());
        reserved.set_len(1);
    }
    assert_eq!(reserved.len(), 1);
    assert_eq!(reserved[0], second);
}

#[test]
#[should_panic(expected = "capacity overflow")]
fn reserve_rejects_overflowing_additional_capacity() {
    let mut slice = PtrSlice::<Object>::new();
    slice.reserve(usize::MAX);
}

#[test]
#[should_panic(expected = "capacity overflow")]
fn ptr_slice_reserve_rejects_byte_size_above_isize_max() {
    let mut slice = PtrSlice::<Object>::new();
    slice.reserve((isize::MAX as usize) / mem::size_of::<Object>() + 1);
}

#[repr(C)]
#[derive(Clone)]
struct PanicOnDrop {
    id: usize,
    panic_id: usize,
    drops: Arc<[AtomicUsize; 3]>,
}

unsafe impl TransparentType for PanicOnDrop {
    type GlibType = Self;
}

impl Drop for PanicOnDrop {
    fn drop(&mut self) {
        self.drops[self.id].fetch_add(1, Ordering::SeqCst);
        if self.id == self.panic_id {
            panic!("intentional drop panic for id {}", self.id);
        }
    }
}

#[test]
fn slice_clear_panic_in_drop_does_not_double_free_on_unwind() {
    let drops = Arc::new([
        AtomicUsize::new(0),
        AtomicUsize::new(0),
        AtomicUsize::new(0),
    ]);
    let drops_for_panic = Arc::clone(&drops);

    let result = catch_unwind(AssertUnwindSafe(move || {
        let mut slice = Slice::new();
        for id in 0..3 {
            slice.push(PanicOnDrop {
                id,
                panic_id: 1,
                drops: Arc::clone(&drops_for_panic),
            });
        }
        slice.clear();
    }));

    assert!(result.is_err());
    assert_eq!(
        [
            drops[0].load(Ordering::SeqCst),
            drops[1].load(Ordering::SeqCst),
            drops[2].load(Ordering::SeqCst),
        ],
        [1, 1, 1],
        "each element must be dropped exactly once even when Drop panics during clear()"
    );
}

#[test]
fn slice_truncate_panic_in_drop_keeps_remaining_prefix_and_avoids_double_free() {
    let drops = Arc::new([
        AtomicUsize::new(0),
        AtomicUsize::new(0),
        AtomicUsize::new(0),
    ]);
    let mut slice = Slice::new();
    for id in 0..3 {
        slice.push(PanicOnDrop {
            id,
            panic_id: 1,
            drops: Arc::clone(&drops),
        });
    }

    let result = catch_unwind(AssertUnwindSafe(|| {
        slice.truncate(0);
    }));
    assert!(result.is_err());
    assert_eq!(slice.len(), 1);
    assert_eq!(
        [
            drops[0].load(Ordering::SeqCst),
            drops[1].load(Ordering::SeqCst),
            drops[2].load(Ordering::SeqCst),
        ],
        [0, 1, 1]
    );

    drop(slice);
    assert_eq!(
        [
            drops[0].load(Ordering::SeqCst),
            drops[1].load(Ordering::SeqCst),
            drops[2].load(Ordering::SeqCst),
        ],
        [1, 1, 1]
    );
}

#[test]
#[should_panic(expected = "capacity overflow")]
fn slice_reserve_rejects_overflowing_additional_capacity() {
    let mut slice = Slice::<Object>::new();
    slice.reserve(usize::MAX);
}

#[test]
#[should_panic(expected = "capacity overflow")]
fn slice_reserve_rejects_byte_size_above_isize_max() {
    let mut slice = Slice::<Object>::new();
    slice.reserve((isize::MAX as usize) / mem::size_of::<Object>() + 1);
}
