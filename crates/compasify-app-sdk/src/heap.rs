//! Use the wasm32-wasip2 target's own allocator, including for canonical ABI
//! buffers. Linking Rust std here would add CLI streams to the guest imports.
use core::alloc::{GlobalAlloc, Layout};
use core::ptr::null_mut;

#[link(name = "c")]
unsafe extern "C" {
    fn posix_memalign(address: *mut *mut u8, alignment: usize, size: usize) -> i32;
    fn free(address: *mut u8);
}

struct Heap;

// SAFETY: this target's libc returns disjoint aligned storage. The alignment
// passed to posix_memalign is a power of two and a multiple of pointer size.
unsafe impl GlobalAlloc for Heap {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let mut out = null_mut();
        let align = layout.align().max(size_of::<*mut u8>());
        // SAFETY: out is writable and valid for the duration of the call.
        if unsafe { posix_memalign(&mut out, align, layout.size()) } == 0 {
            out
        } else {
            null_mut()
        }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, _: Layout) {
        // SAFETY: both Rust's global allocation and canonical ABI allocations
        // use this same libc heap; caller owns a currently live allocation.
        unsafe { free(ptr) };
    }
}

#[global_allocator]
static HEAP: Heap = Heap;

#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    core::arch::wasm32::unreachable()
}

// The wasm32-wasip2 standard library normally exports this entry point.
// A no_std component provides the same canonical ABI over its own allocator.
#[unsafe(no_mangle)]
unsafe extern "C" fn cabi_realloc(old: *mut u8, old_len: usize, align: usize, new_len: usize) -> *mut u8 {
    let Ok(layout) = Layout::from_size_align(new_len, align) else {
        core::arch::wasm32::unreachable()
    };
    if new_len == 0 && old_len == 0 {
        return align as *mut u8;
    }
    if new_len == 0 {
        core::arch::wasm32::unreachable();
    }
    // SAFETY: the canonical caller owns old_len bytes at old when nonempty.
    // Both existing and replacement buffers use the same component heap.
    let buf = unsafe {
        if old_len == 0 {
            alloc::alloc::alloc(layout)
        } else {
            let Ok(prior) = Layout::from_size_align(old_len, align) else {
                core::arch::wasm32::unreachable()
            };
            alloc::alloc::realloc(old, prior, new_len)
        }
    };
    if buf.is_null() {
        core::arch::wasm32::unreachable();
    }
    buf
}
