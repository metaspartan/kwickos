use std::fs;
use std::path::Path;

use crate::devices::read_trim;

#[derive(Debug, Clone, PartialEq)]
pub struct Card {
    pub name: String,
    pub driver: String,
    pub vendor: u32,
    pub device: u32,
    pub boot_vga: bool,
    pub hardware: Option<bool>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Gpu {
    pub cards: Vec<Card>,
    pub renderer: String,
    pub renderer_class: &'static str,
    pub accelerated: Option<bool>,
}

pub fn driver_hardware(driver: &str) -> Option<bool> {
    match driver {
        "i915" | "xe" | "amdgpu" | "radeon" | "nouveau" | "nvidia" | "nvidia-drm" | "nvidia_drm" | "msm" | "panfrost" | "panthor" | "lima" | "v3d" | "etnaviv" | "asahi" | "vmwgfx" | "powervr" | "imagination" | "virtio_gpu" | "virtio-gpu" | "mali" | "tegra" | "rockchip-drm" | "mediatek-drm" | "pvrsrvkm" => Some(true),
        "simpledrm" | "simple-framebuffer" | "efidrm" | "vesadrm" | "ofdrm" | "bochs-drm" | "bochs" | "cirrus" | "cirrus-qemu" | "qxl" | "hyperv_drm" | "hyperv-drm" | "udl" | "ast" | "mgag200" | "gm12u320" | "gud" | "vkms" | "vboxvideo" | "gma500" => Some(false),
        _ => None,
    }
}

pub fn classify_renderer(s: &str) -> &'static str {
    let l = s.to_ascii_lowercase();
    if l.trim().is_empty() {
        return "unknown";
    }
    const SOFT: [&str; 5] = ["llvmpipe", "softpipe", "swrast", "software rasterizer", "lavapipe"];
    if SOFT.iter().any(|p| l.contains(p)) {
        return "software";
    }
    "hardware"
}

pub fn vendor_name(v: u32) -> &'static str {
    match v {
        0x8086 => "Intel",
        0x1002 | 0x1022 => "AMD",
        0x10de => "NVIDIA",
        0x1af4 => "virtio",
        0x15ad => "VMware",
        0x1234 => "QEMU",
        0x80ee => "VirtualBox",
        0x1414 => "Hyper-V",
        0x5143 => "Qualcomm",
        0x13b5 => "Arm",
        0x106b => "Apple",
        _ => "",
    }
}

fn hex(s: &str) -> u32 {
    u32::from_str_radix(s.trim().trim_start_matches("0x"), 16).unwrap_or(0)
}

pub fn cards(root: &Path) -> Vec<Card> {
    let mut out: Vec<Card> = Vec::new();
    let Ok(dir) = fs::read_dir(root.join("sys/class/drm")) else { return out };
    let mut ents: Vec<_> = dir.flatten().collect();
    ents.sort_by_key(|e| e.file_name());
    for e in ents {
        let name = e.file_name().to_string_lossy().to_string();
        if !name.starts_with("card") || name.contains('-') {
            continue;
        }
        let dev = e.path().join("device");
        let mut driver = fs::read_link(dev.join("driver"))
            .ok()
            .and_then(|p| p.file_name().map(|s| s.to_string_lossy().to_string()))
            .unwrap_or_default();
        if driver == "virtio-pci" {
            driver = "virtio_gpu".into();
        }
        out.push(Card {
            hardware: driver_hardware(&driver),
            name,
            vendor: hex(&read_trim(&dev.join("vendor"))),
            device: hex(&read_trim(&dev.join("device"))),
            boot_vga: read_trim(&dev.join("boot_vga")) == "1",
            driver,
        });
    }
    out
}

pub fn check(root: &Path, renderer: &str) -> Gpu {
    let cards = cards(root);
    let class = classify_renderer(renderer);
    let hw = cards.iter().any(|c| c.hardware == Some(true));
    let accelerated = match class {
        "software" => Some(false),
        "hardware" => Some(true),
        _ if cards.is_empty() => None,
        _ if hw => Some(true),
        _ if cards.iter().all(|c| c.hardware == Some(false)) => Some(false),
        _ => None,
    };
    Gpu { cards, renderer: renderer.trim().to_string(), renderer_class: class, accelerated }
}
