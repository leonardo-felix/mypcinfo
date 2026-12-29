use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub type Items = BTreeMap<String, String>;
type Collected = Result<Vec<(String, String)>, String>;

/// Prefix of keys that can change on the same hardware.
pub const INFO: &str = "info ";

pub fn collect() -> (Items, Vec<String>) {
    let collectors: [(&str, fn() -> Collected); 10] = [
        ("board", board),
        ("board serial numbers", board_serials),
        ("cpu", cpu),
        ("memory", memory),
        ("disk", disks),
        ("gpu", gpu),
        ("panel", panel),
        ("battery", battery),
        ("network", network),
        ("devices", devices),
    ];
    let mut items = Items::new();
    let mut problems = Vec::new();
    for (name, collector) in collectors {
        match collector() {
            Ok(found) if found.is_empty() => problems.push(format!("{name}: nothing found")),
            Ok(found) => items.extend(found),
            Err(error) => problems.push(format!("{name}: {error}")),
        }
    }
    (items, problems)
}

pub fn to_text(items: &Items) -> String {
    items
        .iter()
        .map(|(key, value)| format!("{key} = {value}\n"))
        .collect()
}

pub fn from_text(text: &str) -> Result<Items, String> {
    let items: Items = text
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            line.split_once(" = ")
                .map(|(key, value)| (key.to_string(), value.to_string()))
                .ok_or_else(|| format!("invalid line: {line}"))
        })
        .collect::<Result<_, _>>()?;
    if items.is_empty() {
        return Err("the file has no items".into());
    }
    Ok(items)
}

pub struct Change {
    pub key: String,
    before: Option<String>,
    after: Option<String>,
}

impl fmt::Display for Change {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let show = |value: &Option<String>| value.clone().unwrap_or_else(|| "(not present)".into());
        write!(
            f,
            "  {}\n    before: {}\n    after:  {}",
            self.key,
            show(&self.before),
            show(&self.after)
        )
    }
}

pub fn diff(before: &Items, after: &Items) -> Vec<Change> {
    let mut keys: Vec<&String> = before.keys().chain(after.keys()).collect();
    keys.sort();
    keys.dedup();
    keys.into_iter()
        .filter(|key| before.get(*key) != after.get(*key))
        .map(|key| Change {
            key: key.clone(),
            before: before.get(key).cloned(),
            after: after.get(key).cloned(),
        })
        .collect()
}

pub fn placeholder_serials(items: &Items) -> Vec<&str> {
    let is_placeholder = |serial: &str| {
        let serial = serial.to_lowercase();
        serial.chars().all(|c| c == '0')
            || ["unknown", "default string", "not specified", "none", "to be filled by o.e.m."]
                .contains(&serial.as_str())
    };
    items
        .iter()
        .filter(|(key, value)| {
            let serial = match value.split_once("serial ") {
                Some((_, rest)) => rest.split(',').next().unwrap_or(rest),
                None if key.ends_with("serial") || key.ends_with("serial_number") => value,
                None => return false,
            };
            !value.ends_with("size No Module Installed") && is_placeholder(serial.trim())
        })
        .map(|(key, _)| key.as_str())
        .collect()
}

fn clean(text: &str) -> String {
    text.replace('\0', " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn read(path: impl AsRef<Path>) -> Result<String, String> {
    let path = path.as_ref();
    fs::read_to_string(path)
        .map(|text| clean(&text))
        .map_err(|error| format!("{}: {error}", path.display()))
}

fn list(directory: &str) -> Result<Vec<PathBuf>, String> {
    let entries = fs::read_dir(directory).map_err(|error| format!("{directory}: {error}"))?;
    let mut paths: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
    paths.sort();
    Ok(paths)
}

fn run(program: &str, args: &[&str]) -> Result<String, String> {
    let output = Command::new(program)
        .args(args)
        .stderr(Stdio::inherit())
        .output()
        .map_err(|error| format!("{program}: {error}"))?;
    if !output.status.success() {
        return Err(format!("{program} failed: {}", output.status));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

pub fn authenticate() -> Result<(), String> {
    println!("Some serial numbers need root access.");
    match Command::new("sudo").arg("-v").status() {
        Ok(status) if status.success() => Ok(()),
        Ok(_) => Err("sudo authentication failed, nothing was saved".into()),
        Err(error) => Err(format!("cannot run sudo: {error}")),
    }
}

fn dmi(prefix: &str, names: &[&str]) -> Collected {
    names
        .iter()
        .map(|name| Ok((format!("{prefix}{name}"), read(format!("/sys/class/dmi/id/{name}"))?)))
        .collect()
}

fn board() -> Collected {
    let mut items = dmi("board ", &["sys_vendor", "product_name", "board_name", "board_version"])?;
    items.extend(dmi(&format!("{INFO}board "), &["bios_version", "bios_date"])?);
    Ok(items)
}

fn board_serials() -> Collected {
    let names = ["board_serial", "product_serial", "product_uuid", "chassis_serial"];
    let paths = names.map(|name| format!("/sys/class/dmi/id/{name}"));
    let mut args = vec!["cat"];
    args.extend(paths.iter().map(String::as_str));
    let text = run("sudo", &args)?;
    let values: Vec<&str> = text.lines().collect();
    if values.len() != names.len() {
        return Err(format!("expected {} values, found {}", names.len(), values.len()));
    }
    Ok(names
        .iter()
        .zip(values)
        .map(|(name, value)| (format!("board {name}"), clean(value)))
        .collect())
}

fn cpu() -> Collected {
    let text = fs::read_to_string("/proc/cpuinfo").map_err(|error| error.to_string())?;
    let value = |name: &str| {
        text.lines()
            .filter_map(|line| line.split_once(':'))
            .find(|(key, _)| key.trim() == name)
            .map(|(_, value)| clean(value))
            .ok_or_else(|| format!("no {name} in /proc/cpuinfo"))
    };
    Ok(vec![
        ("cpu model".into(), value("model name")?),
        ("cpu stepping".into(), value("stepping")?),
    ])
}

fn memory() -> Collected {
    // SPD EEPROMs are unreadable when the BIOS sets SPD Write Disable.
    let text = run("sudo", &["dmidecode", "-t", "17"])?;
    Ok(memory_modules(&text))
}

fn memory_modules(dmidecode: &str) -> Vec<(String, String)> {
    let mut items = Vec::new();
    for block in dmidecode.split("\n\n") {
        if !block.contains("\nMemory Device\n") {
            continue;
        }
        let value = |name: &str| {
            block
                .lines()
                .filter_map(|line| line.trim().split_once(':'))
                .find(|(key, _)| *key == name)
                .map_or_else(|| "unknown".into(), |(_, value)| clean(value))
        };
        items.push((
            format!("memory slot {} / {}", value("Locator"), value("Bank Locator")),
            format!(
                "serial {}, part {}, manufacturer {}, size {}",
                value("Serial Number"),
                value("Part Number"),
                value("Manufacturer"),
                value("Size")
            ),
        ));
    }
    items
}

fn disks() -> Collected {
    let mut items = Vec::new();
    for disk in list("/sys/block")? {
        let device = disk.join("device");
        let is_usb = fs::canonicalize(&disk).is_ok_and(|path| path.to_string_lossy().contains("/usb"));
        if !device.exists() || is_usb {
            continue;
        }
        let serial = read(device.join("serial"))
            .or_else(|_| read(device.join("wwid")))
            .or_else(|_| read(disk.join("wwid")))?;
        let sectors: u64 = read(disk.join("size"))?
            .parse()
            .map_err(|_| format!("{}: invalid size", disk.display()))?;
        items.push((
            format!("disk serial {serial}"),
            format!("{}, {} GB", read(device.join("model"))?, sectors * 512 / 1_000_000_000),
        ));
        if let Ok(firmware) = read(device.join("firmware_rev")) {
            items.push((format!("{INFO}disk {serial} firmware"), firmware));
        }
    }
    Ok(items)
}

fn gpu() -> Collected {
    let query = "--query-gpu=uuid,name,vbios_version";
    let text = run("nvidia-smi", &[query, "--format=csv,noheader"])?;
    let mut items = Vec::new();
    for line in text.lines() {
        let [uuid, name, vbios] = line.split(", ").collect::<Vec<_>>()[..] else {
            return Err(format!("unexpected nvidia-smi output: {line}"));
        };
        items.push((format!("gpu {uuid}"), clean(name)));
        items.push((format!("{INFO}gpu {uuid} vbios"), clean(vbios)));
    }
    Ok(items)
}

fn panel() -> Collected {
    let mut items = Vec::new();
    for connector in list("/sys/class/drm")? {
        if !connector.to_string_lossy().contains("-eDP-") {
            continue;
        }
        let edid = fs::read(connector.join("edid")).map_err(|error| error.to_string())?;
        if !edid.is_empty() {
            items.push(("panel".into(), panel_identity(&edid).ok_or("invalid EDID")?));
        }
    }
    Ok(items)
}

fn panel_identity(edid: &[u8]) -> Option<String> {
    let id = edid.get(8..18)?;
    let vendor = u16::from_be_bytes([id[0], id[1]]);
    let letters: String = [10, 5, 0]
        .iter()
        .map(|shift| (b'@' + (vendor >> shift & 0x1f) as u8) as char)
        .collect();
    Some(format!(
        "{letters} product {:04x}, serial {:08x}, made {} week {}",
        u16::from_le_bytes([id[2], id[3]]),
        u32::from_le_bytes([id[4], id[5], id[6], id[7]]),
        1990 + u32::from(id[9]),
        id[8]
    ))
}

fn battery() -> Collected {
    let mut items = Vec::new();
    for supply in list("/sys/class/power_supply")? {
        let is_battery = read(supply.join("type")).is_ok_and(|kind| kind == "Battery");
        let is_peripheral = read(supply.join("scope")).is_ok_and(|scope| scope == "Device");
        if !is_battery || is_peripheral {
            continue;
        }
        let name = supply.file_name().unwrap_or_default().to_string_lossy().into_owned();
        for field in ["manufacturer", "model_name", "serial_number"] {
            items.push((format!("battery {name} {field}"), read(supply.join(field))?));
        }
        for field in ["energy_full_design", "energy_full"] {
            if let Ok(value) = read(supply.join(field)) {
                items.push((format!("{INFO}battery {name} {field}"), value));
            }
        }
    }
    Ok(items)
}

fn network() -> Collected {
    let mut items = Vec::new();
    for interface in list("/sys/class/net")? {
        let device = interface.join("device");
        if !device.join("subsystem_vendor").exists() {
            continue;
        }
        let name = interface.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let text = run("ethtool", &["-P", &name])?;
        let address = text.split_whitespace().last().ok_or("no ethtool output")?;
        items.push((format!("network address {address}"), pci_id(&device)?));
    }
    Ok(items)
}

fn pci_id(device: &Path) -> Result<String, String> {
    let id = |name: &str| read(device.join(name)).map(|text| text.replace("0x", ""));
    Ok(format!(
        "{}:{} subsystem {}:{} rev {}",
        id("vendor")?,
        id("device")?,
        id("subsystem_vendor")?,
        id("subsystem_device")?,
        id("revision")?
    ))
}

/// Counts devices by ID because PCI addresses can change.
fn devices() -> Collected {
    let mut counts = BTreeMap::<String, u32>::new();
    for device in list("/sys/bus/pci/devices")? {
        *counts.entry(format!("pci {}", pci_id(&device)?)).or_default() += 1;
    }
    for device in list("/sys/bus/usb/devices")? {
        if read(device.join("removable")).is_ok_and(|value| value == "fixed") {
            let id = format!("{}:{}", read(device.join("idVendor"))?, read(device.join("idProduct"))?);
            let product = read(device.join("product")).unwrap_or_default();
            *counts.entry(clean(&format!("usb {id} {product}"))).or_default() += 1;
        }
    }
    Ok(counts
        .into_iter()
        .map(|(id, count)| (id, format!("count {count}")))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn items(pairs: &[(&str, &str)]) -> Items {
        pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    #[test]
    fn text_round_trip() {
        let original = items(&[("disk serial A", "X = 1"), ("panel", "")]);
        assert_eq!(from_text(&to_text(&original)).unwrap(), original);
        assert!(from_text("").is_err());
        assert!(from_text("not a snapshot").is_err());
    }

    #[test]
    fn diff_finds_swap_and_edit() {
        let before = items(&[("disk serial A", "1 TB"), ("panel", "P1"), ("cpu", "C")]);
        let after = items(&[("disk serial B", "1 TB"), ("panel", "P2"), ("cpu", "C")]);
        let keys: Vec<String> = diff(&before, &after).into_iter().map(|c| c.key).collect();
        assert_eq!(keys, ["disk serial A", "disk serial B", "panel"]);
        assert!(diff(&before, &before).is_empty());
    }

    #[test]
    fn finds_placeholder_serials() {
        let items = items(&[
            ("battery BAT0 serial_number", "00D8"),
            ("board board_serial", "Default string"),
            ("board chassis_serial", "ABC123"),
            ("memory slot A", "serial Unknown, part P, manufacturer M, size 8 GB"),
            ("memory slot B", "serial Unknown, part P, manufacturer M, size No Module Installed"),
            ("panel", "ABC product 0001, serial 00000000, made 2022 week 1"),
        ]);
        assert_eq!(
            placeholder_serials(&items),
            ["board board_serial", "memory slot A", "panel"]
        );
    }

    #[test]
    fn decodes_memory_modules() {
        let text = "# dmidecode 3.7\nSMBIOS 3.5.0 present.\n\n\
            Handle 0x0010, DMI type 17, 92 bytes\nMemory Device\n\
            \tSize: 32 GB\n\tLocator: DIMM A\n\tBank Locator: BANK 0\n\
            \tManufacturer: Samsung\n\tSerial Number: 01234567\n\
            \tPart Number: M425-X       \n\n\
            Handle 0x0011, DMI type 17, 92 bytes\nMemory Device\n\
            \tSize: No Module Installed\n\tLocator: DIMM B\n\tBank Locator: BANK 1\n";
        let modules = memory_modules(text);
        assert_eq!(modules.len(), 2);
        assert_eq!(modules[0].0, "memory slot DIMM A / BANK 0");
        assert_eq!(
            modules[0].1,
            "serial 01234567, part M425-X, manufacturer Samsung, size 32 GB"
        );
        assert!(modules[1].1.ends_with("size No Module Installed"));
    }
}
