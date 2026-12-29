mod overview;
mod snapshot;

use std::error::Error;
use std::fs::{self, File};
use std::io::Write;
use std::path::Path;
use std::process::ExitCode;

const USAGE: &str = "mypcinfo: record PC hardware identifiers and compare them

Usage:
  mypcinfo                           Show an overview of this PC
  mypcinfo save <file>               Save the hardware identifiers to a file
  mypcinfo compare <before> <after>  Compare two saved files
  mypcinfo --help                    Show this help
  mypcinfo --version                 Show the version

Exit codes: 0 = no change, 1 = change found or incomplete file, 2 = error";

const PARTS: [(&str, &str); 10] = [
    ("board", "Motherboard"),
    ("cpu", "CPU"),
    ("memory", "Memory"),
    ("disk", "Disks"),
    ("gpu", "NVIDIA GPU"),
    ("panel", "Screen"),
    ("battery", "Battery"),
    ("network", "Network"),
    ("pci", "PCI devices"),
    ("usb", "Built-in USB devices"),
];

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let result = match args[..] {
        [] => {
            overview::print();
            Ok(true)
        }
        ["--help" | "-h" | "help"] => {
            println!("{USAGE}");
            Ok(true)
        }
        ["--version" | "-V"] => {
            println!("mypcinfo {}", env!("CARGO_PKG_VERSION"));
            Ok(true)
        }
        ["save", path] => save(path),
        ["compare", before, after] => compare(before, after),
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        },
    };
    match result {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(error) => {
            eprintln!("Error: {error}");
            ExitCode::from(2)
        }
    }
}

fn save(path: &str) -> Result<bool, Box<dyn Error>> {
    if Path::new(path).exists() {
        return Err(format!("{path} already exists").into());
    }
    snapshot::authenticate()?;
    let (items, problems) = snapshot::collect();
    let text = snapshot::to_text(&items);
    File::create_new(path)
        .and_then(|mut file| file.write_all(text.as_bytes()))
        .map_err(|error| format!("cannot create {path}: {error}"))?;

    for (part, title) in PARTS {
        let found: Vec<_> = items
            .iter()
            .filter(|(key, _)| part_of(key) == part)
            .collect();
        if part == "pci" {
            println!("\n{title}: {} types", found.len());
        } else if !found.is_empty() {
            println!("\n{title}");
            for (key, value) in found {
                println!("  {}: {value}", key.trim_start_matches(snapshot::INFO));
            }
        }
    }

    println!("\nSaved {} items to {path}", items.len());
    let weak = snapshot::placeholder_serials(&items);
    if !weak.is_empty() {
        println!("\nNOTE: these items have no real serial number:");
        weak.iter().for_each(|key| println!("  {key}"));
    }
    if !problems.is_empty() {
        println!("\nWARNING: this file is INCOMPLETE. These items were not read:");
        problems.iter().for_each(|problem| println!("  {problem}"));
        return Ok(false);
    }
    Ok(true)
}

fn part_of(key: &str) -> &str {
    let key = key.strip_prefix(snapshot::INFO).unwrap_or(key);
    key.split(' ').next().unwrap_or(key)
}

fn compare(before: &str, after: &str) -> Result<bool, Box<dyn Error>> {
    let load = |path: &str| -> Result<snapshot::Items, Box<dyn Error>> {
        let text = fs::read_to_string(path).map_err(|error| format!("{path}: {error}"))?;
        Ok(snapshot::from_text(&text).map_err(|error| format!("{path}: {error}"))?)
    };
    let (before, after) = (load(before)?, load(after)?);
    let changes = snapshot::diff(&before, &after);
    let (info, hardware): (Vec<_>, Vec<_>) = changes
        .iter()
        .partition(|change| change.key.starts_with(snapshot::INFO));

    for (part, title) in PARTS {
        let recorded = before.keys().chain(after.keys()).any(|key| part_of(key) == part);
        let status = if hardware.iter().any(|change| part_of(&change.key) == part) {
            "CHANGED"
        } else if recorded {
            "same"
        } else {
            "not recorded"
        };
        println!("{title:<22} {status}");
    }

    if hardware.is_empty() {
        println!("\nResult: no hardware identifier changed.");
    } else {
        println!("\nResult: hardware identifiers CHANGED:");
        hardware.iter().for_each(|change| println!("{change}"));
    }
    if !info.is_empty() {
        println!("\nFirmware and battery values that changed:");
        info.iter().for_each(|change| println!("{change}"));
    }
    Ok(hardware.is_empty())
}
