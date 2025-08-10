use std::env;
use std::fs::File;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::Path;
use std::time::Duration;
use tokio::fs::OpenOptions;
use tokio::io::{AsyncBufReadExt, AsyncSeekExt, BufReader as AsyncBufReader};
use tokio::time::sleep;

#[derive(Debug)]
struct Config {
    filename: String,
    lines: usize,
    follow: bool,
    help: bool,
}

impl Config {
    fn new(args: Vec<String>) -> Result<Config, String> {
        if args.len() < 2 {
            return Err("Usage: claudetail [OPTIONS] <file>".to_string());
        }

        let mut filename = String::new();
        let mut lines = 10;
        let mut follow = false;
        let mut help = false;
        let mut i = 1;

        while i < args.len() {
            match args[i].as_str() {
                "--help" | "-h" => {
                    help = true;
                    i += 1;
                }
                "--follow" | "-f" => {
                    follow = true;
                    i += 1;
                }
                "-n" | "--lines" => {
                    if i + 1 >= args.len() {
                        return Err("Option -n requires a value".to_string());
                    }
                    lines = args[i + 1].parse().map_err(|_| "Invalid number of lines")?;
                    i += 2;
                }
                arg if arg.starts_with("-n") => {
                    // Handle -n10 format
                    let num_str = &arg[2..];
                    lines = num_str.parse().map_err(|_| "Invalid number of lines")?;
                    i += 1;
                }
                arg if arg.starts_with("--lines=") => {
                    // Handle --lines=10 format
                    let num_str = &arg[8..];
                    lines = num_str.parse().map_err(|_| "Invalid number of lines")?;
                    i += 1;
                }
                arg if arg.starts_with('-') => {
                    return Err(format!("Unknown option: {}", arg));
                }
                _ => {
                    if filename.is_empty() {
                        filename = args[i].clone();
                    } else {
                        return Err("Multiple files not supported".to_string());
                    }
                    i += 1;
                }
            }
        }

        if help {
            return Ok(Config { filename, lines, follow, help });
        }

        if filename.is_empty() {
            return Err("No filename provided".to_string());
        }

        Ok(Config { filename, lines, follow, help })
    }
}

fn print_help() {
    println!("claudetail - Display the last part of a file");
    println!();
    println!("USAGE:");
    println!("    claudetail [OPTIONS] <file>");
    println!();
    println!("OPTIONS:");
    println!("    -f, --follow         Output appended data as the file grows");
    println!("    -n, --lines <NUM>    Output the last NUM lines (default: 10)");
    println!("    -h, --help           Print this help message");
    println!();
    println!("EXAMPLES:");
    println!("    claudetail file.txt           # Show last 10 lines");
    println!("    claudetail -n 20 file.txt     # Show last 20 lines");
    println!("    claudetail -f file.txt        # Follow file for new content");
    println!("    claudetail -n 5 -f file.txt   # Show last 5 lines and follow");
}

/// Read the last N lines from a file efficiently without loading the entire file
fn read_last_lines(filename: &str, num_lines: usize) -> Result<Vec<String>, Box<dyn std::error::Error>> {
    let file = File::open(filename)?;
    let file_size = file.metadata()?.len();
    
    if file_size == 0 {
        return Ok(Vec::new());
    }

    let mut reader = BufReader::new(file);
    let mut lines = Vec::new();
    
    // For small files, just read all lines
    if file_size < 8192 {
        let all_lines: Vec<String> = reader.lines().collect::<Result<Vec<_>, _>>()?;
        let start = if all_lines.len() > num_lines {
            all_lines.len() - num_lines
        } else {
            0
        };
        return Ok(all_lines.into_iter().skip(start).collect());
    }

    // For larger files, read backwards in chunks
    let mut buffer = vec![0u8; 8192];
    let mut position = file_size;
    let mut leftover = Vec::new();
    
    loop {
        // Calculate how much to read
        let chunk_size = std::cmp::min(buffer.len() as u64, position) as usize;
        if chunk_size == 0 {
            break;
        }
        
        position -= chunk_size as u64;
        reader.seek(SeekFrom::Start(position))?;
        reader.read_exact(&mut buffer[..chunk_size])?;
        
        // Combine with leftover from previous iteration
        let mut chunk = buffer[..chunk_size].to_vec();
        chunk.extend_from_slice(&leftover);
        
        // Split into lines (in reverse order)
        let mut chunk_lines: Vec<String> = chunk
            .split(|&b| b == b'\n')
            .map(|line| String::from_utf8_lossy(line).to_string())
            .collect();
        
        // Handle partial line at the beginning
        if position > 0 && !chunk_lines.is_empty() {
            leftover = chunk_lines.remove(0).into_bytes();
        } else {
            leftover.clear();
        }
        
        // Add lines in reverse order (since we're reading backwards)
        chunk_lines.reverse();
        
        // Remove empty line that might be at the end of file
        if lines.is_empty() && chunk_lines.last().map_or(false, |s| s.is_empty()) {
            chunk_lines.pop();
        }
        
        lines.extend(chunk_lines);
        
        // If we have enough lines, break
        if lines.len() >= num_lines {
            break;
        }
        
        if position == 0 {
            break;
        }
    }
    
    // Handle any remaining leftover
    if !leftover.is_empty() && position == 0 {
        lines.push(String::from_utf8_lossy(&leftover).to_string());
    }
    
    // Reverse to get correct order and take only the requested number
    lines.reverse();
    if lines.len() > num_lines {
        let skip_count = lines.len() - num_lines;
        lines = lines.into_iter().skip(skip_count).collect();
    }
    
    Ok(lines)
}

/// Follow a file for new content
async fn follow_file(filename: &str) -> Result<(), Box<dyn std::error::Error>> {
    let mut file = OpenOptions::new().read(true).open(filename).await?;
    
    // Seek to the end of the file
    file.seek(SeekFrom::End(0)).await?;
    
    let mut reader = AsyncBufReader::new(file);
    let mut line = String::new();
    
    loop {
        line.clear();
        match reader.read_line(&mut line).await {
            Ok(0) => {
                // No new data, sleep briefly
                sleep(Duration::from_millis(100)).await;
                continue;
            }
            Ok(_) => {
                // Print the new line (read_line includes the newline)
                print!("{}", line);
            }
            Err(e) => {
                eprintln!("Error reading file: {}", e);
                break;
            }
        }
    }
    
    Ok(())
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = env::args().collect();
    
    let config = match Config::new(args) {
        Ok(config) => config,
        Err(err) => {
            eprintln!("Error: {}", err);
            std::process::exit(1);
        }
    };
    
    if config.help {
        print_help();
        return;
    }
    
    // Check if file exists
    if !Path::new(&config.filename).exists() {
        eprintln!("Error: File '{}' not found", config.filename);
        std::process::exit(1);
    }
    
    // Read and display the last N lines
    match read_last_lines(&config.filename, config.lines) {
        Ok(lines) => {
            for line in lines {
                println!("{}", line);
            }
        }
        Err(err) => {
            eprintln!("Error reading file: {}", err);
            std::process::exit(1);
        }
    }
    
    // If follow mode is enabled, continue watching the file
    if config.follow {
        if let Err(err) = follow_file(&config.filename).await {
            eprintln!("Error following file: {}", err);
            std::process::exit(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn test_config_parsing() {
        let args = vec![
            "claudetail".to_string(),
            "-n".to_string(),
            "5".to_string(),
            "-f".to_string(),
            "test.txt".to_string(),
        ];
        
        let config = Config::new(args).unwrap();
        assert_eq!(config.lines, 5);
        assert_eq!(config.follow, true);
        assert_eq!(config.filename, "test.txt");
    }

    #[test]
    fn test_read_last_lines_small_file() {
        use tempfile::NamedTempFile;
        
        let mut temp_file = NamedTempFile::new().unwrap();
        writeln!(temp_file, "line1").unwrap();
        writeln!(temp_file, "line2").unwrap();
        writeln!(temp_file, "line3").unwrap();
        
        let lines = read_last_lines(temp_file.path().to_str().unwrap(), 2).unwrap();
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0], "line2");
        assert_eq!(lines[1], "line3");
    }
}