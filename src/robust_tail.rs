#![no_std]
#![no_main]

use core::panic::PanicInfo;

// Provide missing libc functions
#[no_mangle]
pub extern "C" fn memcpy(dest: *mut u8, src: *const u8, n: usize) -> *mut u8 {
    unsafe {
        for i in 0..n {
            *dest.add(i) = *src.add(i);
        }
    }
    dest
}

#[no_mangle]
pub extern "C" fn memset(s: *mut u8, c: i32, n: usize) -> *mut u8 {
    unsafe {
        for i in 0..n {
            *s.add(i) = c as u8;
        }
    }
    s
}

#[no_mangle]
pub extern "C" fn memcmp(s1: *const u8, s2: *const u8, n: usize) -> i32 {
    unsafe {
        for i in 0..n {
            let a = *s1.add(i);
            let b = *s2.add(i);
            if a != b {
                return (a as i32) - (b as i32);
            }
        }
    }
    0
}

#[no_mangle]
pub extern "C" fn rust_eh_personality() {}

#[no_mangle]
pub extern "C" fn __rust_start_panic(_info: usize) -> ! {
    loop {}
}

// System call numbers
const SYS_READ: usize = 0;
const SYS_WRITE: usize = 1;
const SYS_OPEN: usize = 2;
const SYS_CLOSE: usize = 3;
const SYS_LSEEK: usize = 8;
const SYS_EXIT: usize = 60;

// File constants
const O_RDONLY: i32 = 0;
const SEEK_END: i32 = 2;
const SEEK_SET: i32 = 0;

// Very small buffers to avoid stack overflow
const SMALL_BUFFER: usize = 512;

// System call wrappers
fn sys_write(fd: i32, buf: &[u8]) {
    unsafe {
        syscall3(SYS_WRITE, fd as usize, buf.as_ptr() as usize, buf.len());
    }
}

fn sys_exit(code: i32) -> ! {
    unsafe {
        syscall1(SYS_EXIT, code as usize);
    }
    loop {}
}

unsafe fn syscall1(n: usize, a1: usize) -> usize {
    let ret: usize;
    core::arch::asm!(
        "syscall",
        in("rax") n,
        in("rdi") a1,
        out("rcx") _,
        out("r11") _,
        lateout("rax") ret,
        options(nostack, preserves_flags)
    );
    ret
}

unsafe fn syscall3(n: usize, a1: usize, a2: usize, a3: usize) -> usize {
    let ret: usize;
    core::arch::asm!(
        "syscall",
        in("rax") n,
        in("rdi") a1,
        in("rsi") a2,
        in("rdx") a3,
        out("rcx") _,
        out("r11") _,
        lateout("rax") ret,
        options(nostack, preserves_flags)
    );
    ret
}

// Global storage for arguments (much smaller)
static mut ARGS: [u8; 256] = [0; 256];
static mut ARG_PTRS: [*const u8; 8] = [core::ptr::null(); 8];
static mut ARG_COUNT: usize = 0;

fn parse_args() -> (usize, &'static str) { // returns (num_lines, filename)
    unsafe {
        // Read /proc/self/cmdline
        let path = b"/proc/self/cmdline\0";
        let fd = syscall3(SYS_OPEN, path.as_ptr() as usize, O_RDONLY as usize, 0);
        
        if (fd as i32) < 0 {
            return (10, "test.txt"); // fallback
        }
        
        let bytes_read = syscall3(SYS_READ, fd, ARGS.as_mut_ptr() as usize, ARGS.len());
        syscall1(SYS_CLOSE, fd);
        
        if (bytes_read as isize) <= 0 {
            return (10, "test.txt");
        }
        
        // Parse arguments
        let mut arg_start = 0;
        let mut argc = 0;
        
        for i in 0..bytes_read {
            if ARGS[i] == 0 && arg_start < i && argc < 8 {
                ARG_PTRS[argc] = ARGS.as_ptr().add(arg_start);
                argc += 1;
                arg_start = i + 1;
            }
        }
        ARG_COUNT = argc;
        
        // Parse our arguments
        let mut lines = 10;
        let mut filename = "test.txt";
        let mut i = 1; // skip program name
        
        while i < argc {
            let arg_ptr = ARG_PTRS[i];
            let arg_len = {
                let mut len = 0;
                while *arg_ptr.add(len) != 0 && len < 64 {
                    len += 1;
                }
                len
            };
            
            if arg_len == 2 && *arg_ptr == b'-' && *arg_ptr.add(1) == b'n' {
                // -n flag
                i += 1;
                if i < argc {
                    let num_ptr = ARG_PTRS[i];
                    let mut num = 0;
                    let mut j = 0;
                    while *num_ptr.add(j) != 0 && *num_ptr.add(j) >= b'0' && *num_ptr.add(j) <= b'9' && j < 8 {
                        num = num * 10 + (*num_ptr.add(j) - b'0') as usize;
                        j += 1;
                    }
                    if num > 0 {
                        lines = num;
                    }
                }
            } else if *arg_ptr != b'-' {
                // filename
                filename = core::str::from_utf8_unchecked(
                    core::slice::from_raw_parts(arg_ptr, arg_len)
                );
            }
            i += 1;
        }
        
        (lines, filename)
    }
}

// Robust tail implementation using minimal stack
fn tail_file(filename: &str, num_lines: usize) -> i32 {
    // Open file
    let mut path_buf = [0u8; 128];
    let filename_bytes = filename.as_bytes();
    if filename_bytes.len() >= 127 {
        sys_write(2, b"Filename too long\n");
        return 1;
    }
    
    for i in 0..filename_bytes.len() {
        path_buf[i] = filename_bytes[i];
    }
    path_buf[filename_bytes.len()] = 0;
    
    let fd = unsafe {
        syscall3(SYS_OPEN, path_buf.as_ptr() as usize, O_RDONLY as usize, 0)
    };
    
    if (fd as i32) < 0 {
        sys_write(2, b"Cannot open file: ");
        sys_write(2, filename.as_bytes());
        sys_write(2, b"\n");
        return 1;
    }
    
    // Get file size
    let file_size = unsafe {
        syscall3(SYS_LSEEK, fd, 0, SEEK_END as usize)
    };
    
    if (file_size as isize) < 0 {
        unsafe { syscall1(SYS_CLOSE, fd); }
        sys_write(2, b"Cannot get file size\n");
        return 1;
    }
    
    // Use very small buffer and read from end
    let mut buffer = [0u8; SMALL_BUFFER];
    let read_size = if file_size < SMALL_BUFFER { file_size } else { SMALL_BUFFER };
    let start_pos = if file_size > SMALL_BUFFER { file_size - SMALL_BUFFER } else { 0 };
    
    // Seek to position
    unsafe {
        syscall3(SYS_LSEEK, fd, start_pos, SEEK_SET as usize);
    }
    
    // Read data
    let bytes_read = unsafe {
        syscall3(SYS_READ, fd, buffer.as_mut_ptr() as usize, read_size)
    };
    
    unsafe { syscall1(SYS_CLOSE, fd); }
    
    if (bytes_read as isize) <= 0 {
        sys_write(2, b"Cannot read file\n");
        return 1;
    }
    
    // Find last N lines
    let mut newline_positions = [0usize; 16]; // Max 16 lines to avoid stack issues
    let mut newline_count = 0;
    
    // Scan backwards for newlines
    for i in (0..bytes_read).rev() {
        if buffer[i] == b'\n' && newline_count < 16 {
            newline_positions[newline_count] = i + 1;
            newline_count += 1;
            if newline_count >= num_lines {
                break;
            }
        }
    }
    
    // Determine start position
    let output_start = if newline_count == 0 {
        0
    } else if newline_count < num_lines {
        0 // Show from beginning if not enough lines
    } else {
        newline_positions[num_lines - 1]
    };
    
    // Output the lines
    unsafe {
        syscall3(SYS_WRITE, 1, buffer.as_ptr().add(output_start) as usize, bytes_read - output_start);
    }
    
    0
}

#[no_mangle]
pub extern "C" fn _start() -> ! {
    let (num_lines, filename) = parse_args();
    
    // Simple help check
    if filename == "--help" || filename == "-h" {
        sys_write(1, b"Usage: robust_tail [-n NUM] FILE\n");
        sys_write(1, b"Show last NUM lines of FILE (default: 10)\n");
        sys_exit(0);
    }
    
    let exit_code = tail_file(filename, num_lines);
    sys_exit(exit_code);
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    sys_write(2, b"Panic in robust_tail\n");
    sys_exit(1);
}
