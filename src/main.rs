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

// Buffer size for reading chunks
const BUFFER_SIZE: usize = 256;
const MAX_LINES: usize = 10; // Default number of lines to show
const MAX_LINE_LENGTH: usize = 128;

#[derive(Debug, Clone, Copy)]
enum TailError {
    InvalidArguments,
    FileNotFound,
    ReadError,
}

#[derive(Debug)]
struct Config {
    filename: Option<&'static str>,
    lines: usize,
    follow: bool,
    help: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            filename: None,
            lines: MAX_LINES,
            follow: false,
            help: false,
        }
    }
}

// Simple line storage for tail functionality
struct LineBuffer {
    buffer: [u8; BUFFER_SIZE * 2], // Buffer to store file content
    size: usize,
}

impl LineBuffer {
    fn new() -> Self {
        LineBuffer {
            buffer: [0; BUFFER_SIZE * 2],
            size: 0,
        }
    }

    fn read_file(&mut self, fd: i32) -> Result<(), TailError> {
        self.size = sys_read(fd, &mut self.buffer)?;
        Ok(())
    }

    fn print_last_lines(&self, num_lines: usize) {
        if self.size == 0 {
            return;
        }

        // Count newlines from the end to find start position
        let mut lines_found = 0;
        let mut start_pos = 0;
        
        for i in (0..self.size).rev() {
            if self.buffer[i] == b'\n' {
                lines_found += 1;
                if lines_found >= num_lines {
                    start_pos = i + 1;
                    break;
                }
            }
        }
        
        // If we didn't find enough newlines, start from beginning
        if lines_found < num_lines {
            start_pos = 0;
        }
        
        // Print the last N lines
        sys_write(1, &self.buffer[start_pos..self.size]);
    }
}

// System call wrappers
fn sys_open(path: &str, flags: i32) -> Result<i32, TailError> {
    // Create null-terminated path
    let mut path_buf = [0u8; 256];
    let path_bytes = path.as_bytes();
    if path_bytes.len() >= 255 {
        return Err(TailError::FileNotFound);
    }
    
    // Copy path and ensure null termination
    for i in 0..path_bytes.len() {
        path_buf[i] = path_bytes[i];
    }
    path_buf[path_bytes.len()] = 0;
    
    let fd = unsafe {
        syscall3(SYS_OPEN, path_buf.as_ptr() as usize, flags as usize, 0)
    };
    
    if (fd as i32) >= 0 {
        Ok(fd as i32)
    } else {
        Err(TailError::FileNotFound)
    }
}

fn sys_read(fd: i32, buf: &mut [u8]) -> Result<usize, TailError> {
    let bytes_read = unsafe {
        syscall3(SYS_READ, fd as usize, buf.as_mut_ptr() as usize, buf.len())
    };
    
    if (bytes_read as isize) >= 0 {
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

// String utilities without std
fn str_to_usize(s: &str) -> Option<usize> {
    let mut result = 0usize;
    let bytes = s.as_bytes();
    
    for &byte in bytes {
        if byte >= b'0' && byte <= b'9' {
            result = result.checked_mul(10)?.checked_add((byte - b'0') as usize)?;
        } else {
            return None;
        }
    }
    
    Some(result)
}

fn str_eq(a: &str, b: &str) -> bool {
    a.as_bytes() == b.as_bytes()
}

fn parse_args() -> Result<Config, TailError> {
    let args = get_args();
    let mut config = Config::default();
    let mut i = 1; // Skip program name
    
    while i < args.len() {
        let arg = match args[i] {
            Some(arg) => arg,
            None => continue,
        };
        
        if str_eq(arg, "--help") || str_eq(arg, "-h") {
            config.help = true;
            return Ok(config);
        } else if str_eq(arg, "-f") || str_eq(arg, "--follow") {
            config.follow = true;
        } else if str_eq(arg, "-n") {
            i += 1;
            if i >= args.len() {
                return Err(TailError::InvalidArguments);
            }
            let next_arg = match args[i] {
                Some(arg) => arg,
                None => return Err(TailError::InvalidArguments),
            };
            config.lines = str_to_usize(next_arg).ok_or(TailError::InvalidArguments)?;
        } else if arg.as_bytes().get(0) == Some(&b'-') && arg.as_bytes().get(1) == Some(&b'n') {
            // Handle -n10 format
            let num_str = &arg[2..];
            config.lines = str_to_usize(num_str).ok_or(TailError::InvalidArguments)?;
        } else if !arg.starts_with('-') {
            config.filename = Some(arg);
        } else {
            return Err(TailError::InvalidArguments);
        }
        
        i += 1;
    }
    
    Ok(config)
}

// Global storage for arguments parsed from command line
static mut ARGS_STORAGE: [Option<&'static str>; 16] = [None; 16];
static mut ARGS_COUNT: usize = 0;

fn parse_cmdline() {
    unsafe {
        // Read /proc/self/cmdline to get actual arguments
        let path = b"/proc/self/cmdline\0";
        let fd = match syscall3(SYS_OPEN, path.as_ptr() as usize, O_RDONLY as usize, 0) {
            fd if (fd as i32) >= 0 => fd,
            _ => {
                // Fallback to demo args
                ARGS_STORAGE[0] = Some("claudetail");
                ARGS_STORAGE[1] = Some("test.txt");
                ARGS_COUNT = 2;
                return;
            }
        };
        
        let mut buf = [0u8; 1024];
        let bytes_read = match syscall3(SYS_READ, fd, buf.as_mut_ptr() as usize, buf.len()) {
            n if (n as isize) > 0 => n,
            _ => {
                syscall1(SYS_CLOSE, fd);
                ARGS_STORAGE[0] = Some("claudetail");
                ARGS_STORAGE[1] = Some("test.txt");
                ARGS_COUNT = 2;
                return;
            }
        };
        syscall1(SYS_CLOSE, fd);
        
        // Parse null-terminated strings
        let mut start = 0;
        let mut arg_count = 0;
        
        for i in 0..bytes_read {
            if buf[i] == 0 && start < i && arg_count < 16 {
                // Convert to string slice
                let arg_bytes = &buf[start..i];
                let arg_str = core::str::from_utf8_unchecked(arg_bytes);
                // Store reference - this is unsafe but necessary for no_std
                ARGS_STORAGE[arg_count] = Some(core::mem::transmute::<&str, &'static str>(arg_str));
                arg_count += 1;
                start = i + 1;
            }
        }
        
        ARGS_COUNT = arg_count;
        
        // If no args parsed, use demo
        if ARGS_COUNT == 0 {
            ARGS_STORAGE[0] = Some("claudetail");
            ARGS_STORAGE[1] = Some("test.txt");
            ARGS_COUNT = 2;
        }
    }
}

fn get_args() -> &'static [Option<&'static str>] {
    unsafe {
        &ARGS_STORAGE[..ARGS_COUNT]
    }
}

fn print_help() {
    let help_text = b"Usage: claudetail [OPTION]... [FILE]...\n\
Print the last 10 lines of each FILE to standard output.\n\
With more than one FILE, precede each with a header giving the file name.\n\n\
  -f, --follow         output appended data as the file grows\n\
  -n, --lines=K        output the last K lines, instead of the last 10\n\
  -h, --help           display this help and exit\n\n\
Examples:\n\
  claudetail f - output the last 10 lines of f\n\
  claudetail -n 5 f - output the last 5 lines of f\n\
  claudetail -f f - output the last 10 lines of f and follow\n";
    
    sys_write(1, help_text);
}

fn simple_tail(filename: &str, num_lines: usize, follow: bool) -> Result<(), TailError> {
    sys_write(1, b"ClaudeTail - no_std implementation\n");
    sys_write(1, b"==================================\n\n");
    
    let fd = sys_open(filename, O_RDONLY)?;
    
    let mut buffer = LineBuffer::new();
    buffer.read_file(fd)?;
    
    sys_write(1, b"Last ");
    // Simple number to string conversion
    let mut num_str = [0u8; 10];
    let mut len = 0;
    let mut n = num_lines;
    if n == 0 {
        num_str[0] = b'0';
        len = 1;
    } else {
        while n > 0 {
            num_str[len] = (n % 10) as u8 + b'0';
            n /= 10;
            len += 1;
        }
        // Reverse the digits
        for i in 0..len/2 {
            num_str.swap(i, len - 1 - i);
        }
    }
    sys_write(1, &num_str[..len]);
    sys_write(1, b" lines:\n");
    sys_write(1, b"----------------\n");
    
    buffer.print_last_lines(num_lines);
    
    if follow {
        sys_write(1, b"\n[Following file for changes...]\n");
        // Simple follow mode - just read any new data
        let mut follow_buf = [0u8; BUFFER_SIZE];
        loop {
            match sys_read(fd, &mut follow_buf) {
                Ok(0) => {
                    // No new data, sleep briefly
                    sys_nanosleep(0, 100_000_000);
                    continue;
                },
                Ok(bytes_read) => {
                    sys_write(1, &follow_buf[..bytes_read]);
                },
                Err(_) => break,
            }
        }
    }
    
    sys_close(fd);
    Ok(())
}

// Use the simple_tail function instead
fn tail_file(filename: &str, config: &Config) -> Result<(), TailError> {
    simple_tail(filename, config.lines, config.follow)
}

#[no_mangle]
pub extern "C" fn _start() -> ! {
    sys_write(1, b"Starting program...\n");
    
    // Parse command line arguments first
    parse_cmdline();
    sys_write(1, b"Arguments parsed...\n");
    
    let config = match parse_args() {
        Ok(config) => config,
        Err(_) => {
            sys_write(2, b"Error: Invalid arguments\n");
            sys_exit(1);
        }
    };
    sys_write(1, b"Config parsed...\n");
    
    if config.help {
        print_help();
        sys_exit(0);
    }
    
    let filename = match config.filename {
        Some(name) => name,
        None => {
            sys_write(2, b"Error: No filename specified\n");
            sys_exit(1);
        }
    };
    sys_write(1, b"About to tail file...\n");
    
    match tail_file(filename, &config) {
        Ok(_) => sys_exit(0),
        Err(TailError::FileNotFound) => {
            sys_write(2, b"Error: File not found\n");
            sys_exit(1);
        },
        Err(TailError::ReadError) => {
            sys_write(2, b"Error: Cannot read file\n");
            sys_exit(1);
        },
        Err(_) => {
            sys_write(2, b"Error: Unknown error\n");
            sys_exit(1);
        }
    }
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    sys_write(2, b"Panic occurred\n");
    sys_exit(1);
}
