//! The list of relocations of the program: the dynamic loader reads all of it before `main` and
//! nobody ever does again, but its pages (some 0.7 MB) stay mapped and count as memory in use.
//! They are the program's file as it is: letting go of them loses nothing, and if they were
//! wanted again they would be read again.
use std::ffi::{c_int, c_void};

const PT_DYNAMIC: u32 = 2;
const DT_NULL: i64 = 0;
const DT_RELA: i64 = 7;
const DT_RELASZ: i64 = 8;
#[repr(C)]
struct Dynamic {
    tag: i64,
    value: usize,
}

/// Whole pages inside `size` bytes at `begin`: the ones at the ends hold other things too.
fn whole_pages(begin: usize, size: usize, page: usize) -> Option<(usize, usize)> {
    let end = begin.checked_add(size)? / page * page;
    let begin = begin.checked_next_multiple_of(page)?;
    (begin < end).then(|| (begin, end - begin))
}

/// Of the first object, which is the program.
unsafe extern "C" fn first(info: *mut libc::dl_phdr_info, _: usize, out: *mut c_void) -> c_int {
    let (info, out) = (&*info, &mut *out.cast::<Option<(usize, usize)>>());
    let base = info.dlpi_addr as usize;
    if info.dlpi_phdr.is_null() {
        return 1;
    }
    let headers = std::slice::from_raw_parts(info.dlpi_phdr, info.dlpi_phnum as usize);
    let segment = |a: usize, n: usize| {
        headers.iter().any(|h| {
            let from = base.wrapping_add(h.p_vaddr as usize);
            // Only what is mapped from the file and is not written to.
            h.p_type == libc::PT_LOAD && h.p_flags & libc::PF_W == 0 && a >= from && a - from <= h.p_filesz as usize && n <= h.p_filesz as usize - (a - from)
        })
    };
    let Some(d) = headers.iter().find(|h| h.p_type == PT_DYNAMIC) else { return 1 };
    let mut p = base.wrapping_add(d.p_vaddr as usize) as *const Dynamic;
    let (mut at, mut size) = (0, 0);
    for _ in 0..d.p_memsz as usize / size_of::<Dynamic>() {
        match (*p).tag {
            DT_NULL => break,
            DT_RELA => at = (*p).value,
            DT_RELASZ => size = (*p).value,
            _ => {}
        }
        p = p.add(1);
    }
    // Some loaders write the final address over the one in the file.
    let at = if at < base { base.wrapping_add(at) } else { at };
    if at != 0 && segment(at, size) {
        *out = Some((at, size));
    }
    1
}

/// Lets go of them. To be called once, when the program has started.
pub fn let_go() {
    let mut found: Option<(usize, usize)> = None;
    // SAFETY: the callback only reads the headers of the program, which the loader has checked and
    // which last as long as it. The pages are of a read-only segment of its file, mapped privately
    // and never written: after MADV_DONTNEED they read the same.
    unsafe {
        libc::dl_iterate_phdr(Some(first), (&raw mut found).cast());
        let page = libc::sysconf(libc::_SC_PAGESIZE);
        if let Some((a, n)) = found.zip(usize::try_from(page).ok()).and_then(|((a, n), page)| whole_pages(a, n, page.max(1))) {
            libc::madvise(a as *mut c_void, n, libc::MADV_DONTNEED);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_whole_pages() {
        assert_eq!(whole_pages(4100, 20_000, 4096), Some((8192, 12288)));
        assert_eq!(whole_pages(4096, 8192, 4096), Some((4096, 8192)));
        assert_eq!(whole_pages(4100, 5000, 4096), None);
        assert_eq!(whole_pages(usize::MAX - 10, 100, 4096), None);
    }
    #[test]
    fn they_read_the_same_afterwards() {
        let mut found: Option<(usize, usize)> = None;
        unsafe { libc::dl_iterate_phdr(Some(first), (&raw mut found).cast()) };
        let Some((a, n)) = found else { return };
        assert!(n > 0 && n % 24 == 0, "{n}");
        let read = || unsafe { std::slice::from_raw_parts(a as *const u8, n) }.to_vec();
        let before = read();
        let_go();
        assert!(before == read());
    }
}
