// SPDX-License-Identifier: MIT
use sha2::{Digest, Sha256};
use std::{env, fs, process};

fn main() {
    let mut args = env::args_os().skip(1).peekable();
    if args.peek().is_none() {
        eprintln!("usage: p0-hash-spike FILE...");
        process::exit(2);
    }

    for path in args {
        let bytes = fs::read(&path).unwrap_or_else(|error| {
            eprintln!("{}: {error}", path.to_string_lossy());
            process::exit(2);
        });
        println!("{:x}  {}", Sha256::digest(&bytes), path.to_string_lossy());
    }
}
