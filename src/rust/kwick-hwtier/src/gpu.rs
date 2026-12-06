#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub enum Render {
    Hardware,
    Software,
    #[default]
    Unknown,
}

impl Render {
    pub fn label(self) -> &'static str {
        match self {
            Render::Hardware => "hardware",
            Render::Software => "software",
            Render::Unknown => "unknown",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum IntelClass {
    Old,
    Gen8,
    Gen9Lp,
    LowPower,
    Gen9,
    Modern,
}

impl IntelClass {
    pub fn label(self) -> &'static str {
        match self {
            IntelClass::Old => "gen7-or-older",
            IntelClass::Gen8 => "gen8",
            IntelClass::Gen9Lp => "gen9-lp",
            IntelClass::LowPower => "low-power",
            IntelClass::Gen9 => "gen9",
            IntelClass::Modern => "gen11+",
        }
    }
}

pub fn intel_class(id: u32) -> IntelClass {
    const LP: [u32; 7] = [0x0A84, 0x1A84, 0x1A85, 0x5A84, 0x5A85, 0x3184, 0x3185];
    if LP.contains(&id) {
        return IntelClass::Gen9Lp;
    }
    const ULX: [u32; 5] = [0x191E, 0x591C, 0x591E, 0x87C0, 0x87CA];
    if ULX.contains(&id) || (0x4541..=0x4571).contains(&id) || (0x4E51..=0x4E71).contains(&id) || (0x46D0..=0x46D4).contains(&id) {
        return IntelClass::LowPower;
    }
    if (0x22B0..=0x22B3).contains(&id) {
        return IntelClass::Gen8;
    }
    let hi = id >> 8;
    match hi {
        0x16 => IntelClass::Gen8,
        0x19 | 0x59 | 0x3E | 0x9B | 0x87 => IntelClass::Gen9,
        0x00 | 0x01 | 0x04 | 0x0A | 0x0B | 0x0C | 0x0D | 0x0F | 0x25 | 0x27 | 0x29 | 0x2A | 0x2E | 0x33 | 0x35 | 0x7E | 0xA0 => IntelClass::Old,
        _ => IntelClass::Modern,
    }
}

pub fn driver_render(driver: &str) -> Render {
    match driver {
        "i915" | "xe" | "amdgpu" | "radeon" | "nouveau" | "nvidia" | "nvidia-drm" | "nvidia_drm" | "msm" | "panfrost" | "panthor" | "lima" | "v3d" | "etnaviv" | "asahi" | "vmwgfx" | "powervr" | "imagination" => Render::Hardware,
        "simpledrm" | "simple-framebuffer" | "efidrm" | "vesadrm" | "ofdrm" | "bochs-drm" | "bochs" | "cirrus" | "cirrus-qemu" | "qxl" | "hyperv_drm" | "hyperv-drm" | "udl" | "ast" | "mgag200" | "gm12u320" | "gud" | "vkms" | "vboxvideo" | "vc4" | "gma500" => Render::Software,
        _ => Render::Unknown,
    }
}

pub fn classify_renderer(s: &str) -> &'static str {
    let l = s.to_ascii_lowercase();
    const SOFT: [&str; 6] = ["llvmpipe", "softpipe", "swrast", "software rasterizer", "lavapipe", "microsoft basic render"];
    if SOFT.iter().any(|p| l.contains(p)) {
        return "software";
    }
    const LOW: [&str; 36] = [
        "(chv", "(byt", "(bsw", "(bdw", "(hsw", "(ivb", "(snb", "(ilk", "(apl", "(glk", "(bxt", "(vlv", "(jsl", "(ehl", "(aml",
        "cherryview", "baytrail", "bay trail", "ironlake", "sandybridge", "ivybridge",
        "hd graphics 500", "hd graphics 505", "hd graphics 515", "hd graphics 615", "uhd graphics 600", "uhd graphics 605", "uhd graphics 615",
        "mali-4", "mali-t", "mali-g31", "videocore", "adreno (tm) 3", "adreno 3", "adreno (tm) 4", "adreno 4",
    ];
    if LOW.iter().any(|p| l.contains(p)) {
        return "low";
    }
    if l.contains("v3d 4.") || l.contains("gc7000") || l.contains("powervr") {
        return "low";
    }
    "ok"
}
