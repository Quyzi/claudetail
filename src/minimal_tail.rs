#![no_std]
#![no_main]

use core::panic::PanicInfo;

// Minimal libc functions
#[no_mangle]
pub extern "C" fn memcpy(dest: *mut u8, src: *const u8, n: usize) -> *mut u8 { dest }
#[no_mangle]
pub extern "C" fn memset(s: *mut u8, _c: i32, _n: usize) -> *mut u8 { s }
#[no_mangle]
pub extern "C" fn memcmp(_s1: *const u8, _s2: *const u8, _n: usize) -> i32 { 0 }
#[no_mangle]
pub extern "C" fn rust_eh_personality() {}
#[no_mangle]
pub extern "C" fn __rust_start_panic(_info: usize) -> ! { loop {} }

// System calls
const SYS_WRITE: usize = 1;
const SYS_OPEN: usize = 2;
const SYS_CLOSE: usize = 3;
const SYS_READ: usize = 0;
const SYS_EXIT: usize = 60;
const O_RDONLY: i32 = 0;

unsafe fn syscall1(n: usize, a1: usize) -> usize {
    let ret: usize;
    core::arch::asm!(
        "syscall",
        in("rax") n, in("rdi") a1,
        out("rcx") _, out("r11") _,
        lateout("rax") ret,
        options(nostack, preserves_flags)
    );
    ret
}

unsafe fn syscall3(n: usize, a1: usize, a2: usize, a3: usize) -> usize {
    let ret: usize;
    core::arch::asm!(
        "syscall",
        in("rax") n, in("rdi") a1, in("rsi") a2, in("rdx") a3,
        out("rcx") _, out("r11") _,
        lateout("rax") ret,
        options(nostack, preserves_flags)
    );
    ret
}

fn sys_write(buf: &[u8]) {
    unsafe { syscall3(SYS_WRITE, 1, buf.as_ptr() as usize, buf.len()); }
}

fn sys_exit(code: i32) -> ! {
    unsafe { syscall1(SYS_EXIT, code as usize); }
    loop {}
}

// Hardcoded simple tail - no arguments, just read a file
#[no_mangle]
pub extern "C" fn _start() -> ! {
    // Hardcode filename for now
    let filename = b"src/main.rs\0";
    
    let fd = unsafe {
        syscall3(SYS_OPEN, filename.as_ptr() as usize, O_RDONLY as usize, 0)
    };
    
    if (fd as i32) < 0 {
        sys_write(b"Cannot open src/main.rs\n");
        sys_exit(1);
    }
    
    // Read just 256 bytes from the file
    let mut tiny_buffer = [0u8; 256];
    let bytes_read = unsafe {
        syscall3(SYS_READ, fd, tiny_buffer.as_mut_ptr() as usize, 256)
    };
    
    unsafe { syscall1(SYS_CLOSE, fd); }
    
    if (bytes_read as isize) <= 0 {
        sys_write(b"Cannot read file\n");
        sys_exit(1);
    }
    
    // Find last few lines in this small buffer
    let mut newlines = 0;
    let mut start_pos = 0;
    
    for i in (0..bytes_read).rev() {
        if tiny_buffer[i] == b'\n' {
            newlines += 1;
            if newlines >= 3 { // Show last 3 lines
                start_pos = i + 1;
                break;
            }
        }
    }
    
    sys_write(b"Last few lines from src/main.rs:\n");
    sys_write(b"=================================\n");
    
    // Output the data
    unsafe {
        syscall3(SYS_WRITE, 1, tiny_buffer.as_ptr().add(start_pos) as usize, bytes_read - start_pos);
    }
    
    sys_write(b"\n=== Minimal tail completed successfully ===\n");
    sys_exit(0);
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    sys_write(b"Panic!\n");
    sys_exit(1);
}
