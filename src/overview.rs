use std::fmt::Display;

use sysinfo::{
    Components, CpuRefreshKind, Disks, Error, Gpus, MemoryRefreshKind, Motherboard, Networks,
    Product, RefreshKind, System,
};

pub fn print() {
    section("System", print_system);
    section("Motherboard", print_motherboard);
    section("CPU", print_cpu);
    section("Memory", print_memory);
    section("GPU", print_gpus);
    section("Disks", print_disks);
    section("Network", print_networks);
    section("Temperatures", print_temperatures);
}

fn section(title: &str, print: fn() -> Result<(), Error>) {
    println!("\n=== {title} ===");
    if let Err(error) = print() {
        println!("unavailable: {error}");
    }
}

fn field(name: &str, value: impl Display) {
    println!("{name:<14} {value}");
}

fn optional_field(name: &str, value: Option<impl Display>) {
    match value {
        Some(value) => field(name, value),
        None => field(name, "unknown"),
    }
}

fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    format!("{value:.1} {}", UNITS[unit])
}

fn format_uptime(seconds: u64) -> String {
    format!("{}h {}m", seconds / 3600, seconds % 3600 / 60)
}

fn print_system() -> Result<(), Error> {
    optional_field("Vendor", Product::vendor_name().ok());
    optional_field("Model", Product::name().ok());
    optional_field("Host", System::host_name().ok());
    optional_field("OS", System::long_os_version().ok());
    optional_field("Kernel", System::kernel_version().ok());
    optional_field("Uptime", System::uptime().ok().map(format_uptime));
    Ok(())
}

fn print_motherboard() -> Result<(), Error> {
    let board = Motherboard::new()?;
    optional_field("Vendor", board.vendor_name());
    optional_field("Name", board.name());
    optional_field("Version", board.version());
    Ok(())
}

fn print_cpu() -> Result<(), Error> {
    let sys = System::new_with_specifics(
        RefreshKind::nothing().with_cpu(CpuRefreshKind::nothing().with_frequency()),
    )?;
    optional_field("Model", sys.cpus().first().map(|cpu| cpu.brand().trim()));
    field("Architecture", System::cpu_arch());
    optional_field("Cores", System::physical_core_count().ok());
    field("Threads", sys.cpus().len());
    let frequency = sys.cpus().iter().map(|cpu| cpu.frequency()).max();
    optional_field("Frequency", frequency.map(|mhz| format!("{mhz} MHz")));
    Ok(())
}

fn print_memory() -> Result<(), Error> {
    let sys = System::new_with_specifics(
        RefreshKind::nothing().with_memory(MemoryRefreshKind::everything()),
    )?;
    field("Total", format_bytes(sys.total_memory()));
    field("Used", format_bytes(sys.used_memory()));
    field("Swap", format_bytes(sys.total_swap()));
    Ok(())
}

fn print_gpus() -> Result<(), Error> {
    for gpu in &Gpus::new_with_refreshed_list()? {
        println!(
            "{} {}",
            gpu.vendor().unwrap_or("Unknown vendor"),
            gpu.model().unwrap_or("unknown model"),
        );
        if let Some(memory) = gpu.total_memory() {
            field("  Memory", format_bytes(memory));
        }
    }
    Ok(())
}

fn print_disks() -> Result<(), Error> {
    for disk in &Disks::new_with_refreshed_list()? {
        println!(
            "{} on {} ({}, {}): {} free of {}",
            disk.name().display(),
            disk.mount_point().display(),
            disk.kind(),
            disk.file_system().display(),
            format_bytes(disk.available_space()),
            format_bytes(disk.total_space()),
        );
    }
    Ok(())
}

fn print_networks() -> Result<(), Error> {
    for (name, data) in &Networks::new_with_refreshed_list()? {
        field(&name.to_string_lossy(), data.mac_address());
    }
    Ok(())
}

fn print_temperatures() -> Result<(), Error> {
    for component in &Components::new_with_refreshed_list()? {
        if let Some(celsius) = component.temperature() {
            println!("{:<32} {celsius:.1} °C", component.label());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_bytes() {
        assert_eq!(format_bytes(512), "512.0 B");
        assert_eq!(format_bytes(1536), "1.5 KiB");
        assert_eq!(format_bytes(16 << 30), "16.0 GiB");
    }

    #[test]
    fn formats_uptime() {
        assert_eq!(format_uptime(3_720), "1h 2m");
    }
}
