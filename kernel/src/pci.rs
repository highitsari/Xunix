//! PCI bus enumeration using legacy configuration mechanism #1.
//!
//! The CPU selects a register by writing a 32-bit address to CONFIG_ADDRESS (0xCF8), then
//! reads or writes the selected dword through CONFIG_DATA (0xCFC). Address layout: bit 31
//! enable, bits 23-16 bus, bits 15-11 device, bits 10-8 function, bits 7-2 dword-aligned
//! register offset.
//!
//! `init` walks buses 0..256, devices 0..32, and functions 0..8. A vendor ID of 0xFFFF means
//! no device is present. Function 0 is probed for multifunction devices (header type bit 7).
//! Each discovered function is logged to the serial console and framebuffer console.

use core::arch::asm;

const CONFIG_ADDRESS: u16 = 0xCF8;
const CONFIG_DATA: u16 = 0xCFC;
const NO_DEVICE: u16 = 0xFFFF;

/// Writes a dword to an I/O port.
unsafe fn outl(port: u16, value: u32) {
    asm!("out dx, eax", in("dx") port, in("eax") value, options(nomem, nostack, preserves_flags));
}

/// Reads a dword from an I/O port.
unsafe fn inl(port: u16) -> u32 {
    let value: u32;
    asm!("in eax, dx", out("eax") value, in("dx") port, options(nomem, nostack, preserves_flags));
    value
}

/// Reads a 32-bit register from PCI configuration space. `offset` is rounded down to a dword.
fn config_read32(bus: u8, device: u8, function: u8, offset: u8) -> u32 {
    let address: u32 = 0x8000_0000
        | (bus as u32) << 16
        | ((device as u32) & 0x1F) << 11
        | ((function as u32) & 0x07) << 8
        | ((offset as u32) & 0xFC);
    unsafe {
        outl(CONFIG_ADDRESS, address);
        inl(CONFIG_DATA)
    }
}

/// Identity and class information for one PCI function.
#[derive(Clone, Copy)]
pub struct PciDevice {
    pub bus: u8,
    pub device: u8,
    pub function: u8,
    pub vendor_id: u16,
    pub device_id: u16,
    pub class: u8,
    pub subclass: u8,
    pub prog_if: u8,
    pub revision: u8,
    pub header_type: u8,
}

/// Reads the identity and class registers for a function. Returns None if no device answers.
fn probe(bus: u8, device: u8, function: u8) -> Option<PciDevice> {
    let id = config_read32(bus, device, function, 0x00);
    let vendor_id = (id & 0xFFFF) as u16;
    if vendor_id == NO_DEVICE {
        return None;
    }
    let device_id = (id >> 16) as u16;
    let class_reg = config_read32(bus, device, function, 0x08);
    let header_reg = config_read32(bus, device, function, 0x0C);
    Some(PciDevice {
        bus,
        device,
        function,
        vendor_id,
        device_id,
        revision: (class_reg & 0xFF) as u8,
        prog_if: ((class_reg >> 8) & 0xFF) as u8,
        subclass: ((class_reg >> 16) & 0xFF) as u8,
        class: ((class_reg >> 24) & 0xFF) as u8,
        header_type: ((header_reg >> 16) & 0xFF) as u8,
    })
}

/// Human-readable name for a PCI base class code.
pub fn class_name(class: u8) -> &'static str {
    match class {
        0x00 => "unclassified",
        0x01 => "mass storage controller",
        0x02 => "network controller",
        0x03 => "display controller",
        0x04 => "multimedia controller",
        0x05 => "memory controller",
        0x06 => "bridge",
        0x07 => "communication controller",
        0x08 => "system peripheral",
        0x09 => "input device",
        0x0A => "docking station",
        0x0B => "processor",
        0x0C => "serial bus controller",
        0x0D => "wireless controller",
        0x0E => "intelligent controller",
        0x0F => "satellite communication",
        0x10 => "encryption controller",
        0x11 => "signal processing controller",
        _ => "unknown",
    }
}

/// Short description of a device's function, using class and subclass where they are well known.
fn describe(d: &PciDevice) -> &'static str {
    match (d.class, d.subclass) {
        (0x02, 0x00) => "Ethernet",
        (0x02, 0x80) => "other network",
        (0x03, 0x00) => "VGA-compatible display",
        (0x03, 0x01) => "XGA display",
        (0x03, 0x02) => "3D display",
        (0x03, 0x80) => "other display",
        (0x01, 0x06) => "SATA controller",
        (0x01, 0x08) => "NVMe controller",
        (0x06, 0x00) => "host bridge",
        (0x06, 0x01) => "ISA bridge",
        (0x06, 0x04) => "PCI-to-PCI bridge",
        (0x0C, 0x03) => "USB controller",
        _ => class_name(d.class),
    }
}

/// Known vendor names for the vendors most likely to appear on the target hardware.
fn vendor_name(vendor_id: u16) -> &'static str {
    match vendor_id {
        0x8086 => "Intel",
        0x10DE => "NVIDIA",
        0x1002 | 0x1022 => "AMD",
        0x10EC => "Realtek",
        0x14E4 => "Broadcom",
        0x1AF4 => "Red Hat/virtio",
        0x1234 => "QEMU",
        0x15AD => "VMware",
        0x80EE => "VirtualBox",
        _ => "unknown vendor",
    }
}

/// Logs one discovered function to the kernel console.
fn log_device(d: &PciDevice) {
    crate::println!(
        "pci {:02x}:{:02x}.{} [{:04x}:{:04x}] class {:02x}:{:02x} rev {:02x} prog-if {:02x} - {} {} ({})",
        d.bus,
        d.device,
        d.function,
        d.vendor_id,
        d.device_id,
        d.class,
        d.subclass,
        d.revision,
        d.prog_if,
        vendor_name(d.vendor_id),
        describe(d),
        class_name(d.class),
    );
    if d.class == 0x02 {
        crate::println!("pci:   network controller found: {} {}", vendor_name(d.vendor_id), describe(d));
    } else if d.class == 0x03 {
        crate::println!("pci:   display controller found: {} {}", vendor_name(d.vendor_id), describe(d));
    }
}

/// Enumerates every PCI function reachable through mechanism #1 and logs each one.
/// Returns the number of functions found.
pub fn scan() -> usize {
    let mut found = 0usize;
    for bus in 0u16..256 {
        let bus = bus as u8;
        for device in 0u8..32 {
            let Some(f0) = probe(bus, device, 0) else {
                continue;
            };
            log_device(&f0);
            found += 1;

            // Bit 7 of the header type marks a multifunction device. Without it, only
            // function 0 exists.
            if f0.header_type & 0x80 == 0 {
                continue;
            }
            for function in 1u8..8 {
                if let Some(d) = probe(bus, device, function) {
                    log_device(&d);
                    found += 1;
                }
            }
        }
    }
    found
}

/// Scans the PCI bus and logs the result. Safe to call before interrupts are enabled, since
/// config access uses only port I/O.
pub fn init() {
    crate::println!("pci: scanning bus 0-255 via config ports 0xCF8/0xCFC...");
    let count = scan();
    crate::println!("pci: scan complete, {} function(s) found.", count);
}
