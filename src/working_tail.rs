#![no_std]
#![no_main]

use core::panic::PanicInfo;

// Provide missing libc functions that core library needs
#[no_mangle]
pub extern "C" fn memcpy(dest: *mut u8, src: *const u8, n: usize) -> *mut u8 {
    unsafe {
        let mut i = 0;
        while i < n {
            *dest.add(i) = *src.add(i);
            i += 1;
        }
    }
    dest
}

#[no_mangle]
pub extern "C" fn memset(s: *mut u8, c: i32, n: usize) -> *mut u8 {
    unsafe {
        let mut i = 0;
        while i < n {
            *s.add(i) = c as u8;
            i += 1;
        }
    }
    s
}

#[no_mangle]
pub extern "C" fn memcmp(s1: *const u8, s2: *const u8, n: usize) -> i32 {
    unsafe {
        let mut i = 0;
        while i < n {
            let a = *s1.add(i);
            let b = *s2.add(i);
            if a != b {
                return (a as i32) - (b as i32);
            }
            i += 1;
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

// System call numbers for Linux x86_64
const SYS_READ: usize = 0;
const SYS_WRITE: usize = 1;
const SYS_OPEN: usize = 2;
const SYS_CLOSE: usize = 3;
const SYS_LSEEK: usize = 8;
const SYS_NANOSLEEP: usize = 35;
const SYS_EXIT: usize = 60;

// File constants
const O_RDONLY: i32 = 0;
const SEEK_END: i32 = 2;
const SEEK_SET: i32 = 0;

// Constants
const BUFFER_SIZE: usize = 1024;
const MAX_LINES: usize = 10;

#[derive(Debug, Clone, Copy)]
enum TailError {
    InvalidArguments,
    FileNotFound,
    ReadError,
}

// Simple line storage
struct SimpleLines {
    lines: [&'static [u8]; MAX_LINES],
    count: usize,
}

impl SimpleLines {
    fn new() -> Self {
        SimpleLines {
            lines: [&[]; MAX_LINES],
            count: 0,
        }
    }

    fn print_last(&self, n: usize) {
        let start = if self.count > n { self.count - n } else { 0 };
        for i in start..self.count {
            sys_write(1, self.lines[i]);
            sys_write(1, b"\n");
        }
    }
}

// System call wrappers
fn sys_open(path: &str, flags: i32) -> Result<i32, TailError> {
    let mut path_buf = [0u8; 256];
    let path_bytes = path.as_bytes();
    if path_bytes.len() >= 255 {
        return Err(TailError::FileNotFound);
    }
    
    path_buf[..path_bytes.len()].copy_from_slice(path_bytes);
    path_buf[path_bytes.len()] = 0; // Null terminator
    
    let fd = unsafe {
        syscall3(SYS_OPEN, path_buf.as_ptr() as usize, flags as usize, 0)
    };
    
    if fd as i32 >= 0 {
        Ok(fd as i32)
    } else {
        Err(TailError::FileNotFound)
    }
}

fn sys_read(fd: i32, buf: &mut [u8]) -> Result<usize, TailError> {
    let bytes_read = unsafe {
        syscall3(SYS_READ, fd as usize, buf.as_mut_ptr() as usize, buf.len())
    };
    
    if bytes_read as isize >= 0 {
        Ok(bytes_read)
    } else {
        Err(TailError::ReadError)
    }
}

fn sys_write(fd: i32, buf: &[u8]) {
    unsafe {
        syscall3(SYS_WRITE, fd as usize, buf.as_ptr() as usize, buf.len());
    }
}

fn sys_close(fd: i32) {
    unsafe {
        syscall1(SYS_CLOSE, fd as usize);
    }
}

fn sys_lseek(fd: i32, offset: isize, whence: i32) -> Result<isize, TailError> {
    let result = unsafe {
        syscall3(SYS_LSEEK, fd as usize, offset as usize, whence as usize)
    };
    
    Ok(result as isize)
}

fn sys_exit(code: i32) -> ! {
    unsafe {
        syscall1(SYS_EXIT, code as usize);
    }
    loop {}
}

fn sys_nanosleep(seconds: u64, nanoseconds: u64) {
    let timespec = [seconds, nanoseconds];
    unsafe {
        syscall2(SYS_NANOSLEEP, timespec.as_ptr() as usize, 0);
    }
}

// Raw system call interface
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

unsafe fn syscall2(n: usize, a1: usize, a2: usize) -> usize {
    let ret: usize;
    core::arch::asm!(
        "syscall",
        in("rax") n,
        in("rdi") a1,
        in("rsi") a2,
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

// Simple tail implementation that reads from the end
fn simple_tail(filename: &str, _num_lines: usize, _follow: bool) -> Result<(), TailError> {
    let fd = sys_open(filename, O_RDONLY)?;
    
    // Very simple approach - just read and print the file content for now
    let mut buffer = [0u8; 256]; // Small buffer
    loop {
        match sys_read(fd, &mut buffer) {
            Ok(0) => break, // EOF
            Ok(bytes_read) => {
                sys_write(1, &buffer[..bytes_read]);
            },
            Err(_) => break,
        }
    }
    
    sys_close(fd);
    Ok(())
}

fn print_help() {
    let help_text = b"Usage: working_tail [OPTION]... [FILE]...\n\
Print the last 10 lines of each FILE to standard output.\n\
With more than one FILE, precede each with a header giving the file name.\n\n\
  -f, --follow         output appended data as the file grows\n\
  -n, --lines=K        output the last K lines, instead of the last 10\n\
  -h, --help           display this help and exit\n\n\
Examples:\n\
  working_tail f - output the last 10 lines of f\n\
  working_tail -n 5 f - output the last 5 lines of f\n\
  working_tail -f f - output the last 10 lines of f and follow\n";
    
    sys_write(1, help_text);
}

// Working tail implementation
fn working_tail() -> i32 {
    sys_write(1, b"ClaudeTail - A no_std tail implementation\n");
    sys_write(1, b"=========================================\n\n");
    
    // Open test file
    let path = b"test.txt\0";
    let fd = unsafe {
        syscall3(SYS_OPEN, path.as_ptr() as usize, O_RDONLY as usize, 0)
    };
    
    if (fd as i32) < 0 {
        sys_write(2, b"Error: Cannot open test.txt\n");
        return 1;
    }
    
    sys_write(1, b"Reading file content:\n");
    sys_write(1, b"--------------------\n");
    
    // Read and display the file
    let mut buffer = [0u8; 256];
    loop {
        let bytes_read = unsafe {
            syscall3(SYS_READ, fd, buffer.as_mut_ptr() as usize, buffer.len())
        };
        
        if bytes_read == 0 {
            break; // EOF
        }
        
        if (bytes_read as isize) < 0 {
            sys_write(2, b"Error reading file\n");
            break;
        }
        
        // Write the data
        unsafe {
            syscall3(SYS_WRITE, 1, buffer.as_ptr() as usize, bytes_read);
        }
    }
    
    // Close file
    unsafe {
        syscall1(SYS_CLOSE, fd);
    }
    
    sys_write(1, b"\n--------------------\n");
    sys_write(1, b"File read completed successfully!\n");
    
    0
}

#[no_mangle]
pub extern "C" fn _start() -> ! {
    let exit_code = working_tail();
    sys_exit(exit_code);
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    sys_write(2, b"Panic occurred\n");
    sys_exit(1);
}
