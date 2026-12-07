use super::*;
use crate::scale::{edid_mode, fmt, recommend};

fn cpu(model: &str, threads: usize, mhz: u32) -> Cpu {
    Cpu { model: model.into(), threads, max_mhz: mhz }
}

fn intel(device: u32) -> Option<Gpu> {
    Some(Gpu { driver: "i915".into(), vendor: 0x8086, device, render: Render::Hardware })
}

#[test]
fn gpd_pocket_is_efficient() {
    let p = Probe { cpu: cpu("Intel(R) Atom(TM) x7-Z8700  CPU @ 1.60GHz", 4, 2400), ram_mb: 7855, gpu: intel(0x22B0) };
    let v = verdict(&p);
    assert!(v.efficient);
    assert_eq!(v.reasons, vec!["gpu", "cpu"]);

    let p2_7y = Probe { cpu: cpu("Intel(R) Core(TM) m3-7Y30 CPU @ 1.00GHz", 4, 2600), ram_mb: 8000, gpu: intel(0x591E) };
    assert_eq!(verdict(&p2_7y).reasons, vec!["gpu", "cpu"]);

    let p2_8100y = Probe { cpu: cpu("Intel(R) Core(TM) m3-8100Y CPU @ 1.10GHz", 4, 3400), ram_mb: 8000, gpu: intel(0x591C) };
    assert_eq!(verdict(&p2_8100y).reasons, vec!["gpu", "cpu"]);

    let p3 = Probe { cpu: cpu("Intel(R) Pentium(R) Silver N6000 @ 1.10GHz", 4, 3300), ram_mb: 8000, gpu: intel(0x4E71) };
    assert_eq!(verdict(&p3).reasons, vec!["gpu", "cpu"]);

    let n100 = Probe { cpu: cpu("Intel(R) N100", 4, 3400), ram_mb: 8000, gpu: intel(0x46D1) };
    assert_eq!(verdict(&n100).reasons, vec!["gpu", "cpu"]);
}

#[test]
fn modern_laptop_is_standard() {
    let p = Probe { cpu: cpu("12th Gen Intel(R) Core(TM) i7-1260P", 16, 4700), ram_mb: 16000, gpu: intel(0x46A6) };
    assert!(!verdict(&p).efficient);
}

#[test]
fn skylake_core_is_standard_but_apollo_lake_is_not() {
    let p = Probe { cpu: cpu("Intel(R) Core(TM) i5-6200U CPU @ 2.30GHz", 4, 2800), ram_mb: 8000, gpu: intel(0x1916) };
    assert!(!verdict(&p).efficient);
    let p = Probe { cpu: cpu("Intel(R) Celeron(R) CPU N3450 @ 1.10GHz", 4, 2200), ram_mb: 4000, gpu: intel(0x5A85) };
    assert_eq!(verdict(&p).reasons, vec!["gpu", "cpu"]);
}

#[test]
fn software_rendering_and_low_ram() {
    let p = Probe {
        cpu: cpu("AMD Ryzen 7 5800X", 16, 4800),
        ram_mb: 2048,
        gpu: Some(Gpu { driver: "virtio_gpu".into(), vendor: 0x1af4, device: 0x1050, render: Render::Software }),
    };
    assert_eq!(verdict(&p).reasons, vec!["software", "ram"]);
    let p = Probe { cpu: cpu("AMD Ryzen 7 5800X", 16, 4800), ram_mb: 16000, gpu: None };
    assert_eq!(verdict(&p).reasons, vec!["software"]);
}

#[test]
fn renderer_strings() {
    assert_eq!(classify_renderer("Mesa Intel(R) HD Graphics (CHV)"), "low");
    assert_eq!(classify_renderer("Mesa Intel(R) HD Graphics 500 (APL 2)"), "low");
    assert_eq!(classify_renderer("Mesa Intel(R) HD Graphics 615 (KBL GT2)"), "low");
    assert_eq!(classify_renderer("Mesa Intel(R) UHD Graphics (JSL)"), "low");
    assert_eq!(classify_renderer("Mesa Intel(R) HD Graphics 520 (SKL GT2)"), "ok");
    assert_eq!(classify_renderer("llvmpipe (LLVM 19.1.7, 256 bits)"), "software");
    assert_eq!(classify_renderer("AMD Radeon Graphics (radeonsi, renoir, LLVM 19.1.7, DRM 3.61, 6.12.0)"), "ok");
}

#[test]
fn cpuinfo_and_meminfo() {
    let (m, n) = parse_cpuinfo("processor\t: 0\nmodel name\t: Intel(R) Atom(TM) x7-Z8700  CPU @ 1.60GHz\nprocessor\t: 1\nmodel name\t: x\n");
    assert_eq!(n, 2);
    assert!(m.contains("Atom"));
    assert_eq!(parse_meminfo("MemTotal:        8043520 kB\nMemFree: 1 kB\n"), 7855);
}

#[test]
fn scale_choices() {
    assert_eq!(recommend((1200, 1920), (94, 151), true).0, 2.0);
    assert_eq!(recommend((1280, 720), (122, 69), true).0, 1.25);
    assert_eq!(recommend((1280, 800), (155, 97), true).0, 1.25);
    assert_eq!(recommend((1024, 600), (222, 125), true).0, 1.0);
    assert_eq!(recommend((1366, 768), (256, 144), true).0, 1.0);
    assert_eq!(recommend((1920, 1080), (294, 165), true).0, 1.25);
    assert_eq!(recommend((1800, 1200), (217, 145), true).0, 1.75);
    assert_eq!(recommend((2560, 1600), (286, 179), true).0, 1.75);
    assert_eq!(recommend((1920, 1080), (531, 299), false).0, 1.0);
    assert_eq!(recommend((3840, 2160), (597, 336), false).0, 1.75);
    assert_eq!(recommend((1920, 1080), (160, 90), false).0, 1.0);
    assert_eq!(recommend((1920, 1080), (0, 0), true).0, 1.0);
    assert_eq!(fmt(1.25), "1.25");
    assert_eq!(fmt(2.0), "2");
    assert_eq!(fmt(1.5), "1.5");
}

#[test]
fn arm_sbc_and_older_laptops() {
    let (m, n) = parse_cpuinfo("processor\t: 0\nCPU part\t: 0xd03\nprocessor\t: 1\nCPU part\t: 0xd03\nprocessor\t: 2\nCPU part\t: 0xd03\nprocessor\t: 3\nCPU part\t: 0xd03\n");
    assert_eq!(n, 4);
    assert_eq!(m, "Cortex-A53");
    assert!(cpu_low(&cpu(&m, n, 1400)));

    let (m_big, n_big) = parse_cpuinfo("processor\t: 0\nCPU part\t: 0xd05\nprocessor\t: 1\nCPU part\t: 0xd0b\nprocessor\t: 2\nCPU part\t: 0xd0b\nprocessor\t: 3\nCPU part\t: 0xd0b\n");
    assert_eq!(n_big, 4);
    assert!(m_big.is_empty());
    assert!(!cpu_low(&cpu(&m_big, n_big, 2400)));

    let p_a55 = Probe {
        cpu: cpu("Cortex-A55", 4, 2000),
        ram_mb: 4000,
        gpu: Some(Gpu { driver: "panfrost".into(), vendor: 0, device: 0, render: Render::Hardware }),
    };
    assert_eq!(verdict(&p_a55).reasons, vec!["cpu"]);

    let p_core2 = Probe {
        cpu: cpu("Intel(R) Core(TM)2 Quad CPU Q6600 @ 2.40GHz", 4, 2400),
        ram_mb: 4000,
        gpu: Some(Gpu { driver: "nouveau".into(), vendor: 0x10de, device: 0x0640, render: Render::Hardware }),
    };
    assert_eq!(verdict(&p_core2).reasons, vec!["cpu"]);

    assert!(!cpu_low(&cpu("Cortex-A72", 4, 2000)));
    assert!(!cpu_low(&cpu("Cortex-A76", 4, 2400)));
    assert!(!cpu_low(&cpu("Cortex-A510", 4, 2200)));
    assert!(cpu_low(&cpu("ARMv7 Processor rev 5 (Cortex-A7)", 4, 2000)));
    assert!(cpu_low(&cpu("AMD A9-9420 RADEON R5, 5 COMPUTE CORES 2C+3G", 4, 3000)));
    assert!(cpu_low(&cpu("AMD Athlon Gold 3150U with Radeon Graphics", 4, 3300)));
    assert!(!cpu_low(&cpu("AMD Ryzen 5 5500U with Radeon Graphics", 12, 4000)));

    assert_eq!(classify_renderer("Mali-G31 (Panfrost)"), "low");
    assert_eq!(classify_renderer("Adreno (TM) 405"), "low");
}

#[test]
fn edid_detailed_timing() {
    let mut e = vec![0u8; 128];
    e[0..8].copy_from_slice(&[0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x00]);
    e[21] = 9;
    e[22] = 15;
    let d = &mut e[54..72];
    d[0] = 0x10;
    d[1] = 0x27;
    d[2] = (1200 & 0xFF) as u8;
    d[4] = ((1200 >> 8) << 4) as u8;
    d[5] = (1920 & 0xFF) as u8;
    d[7] = ((1920 >> 8) << 4) as u8;
    d[12] = 94;
    d[13] = 151;
    d[14] = 0;
    assert_eq!(edid_mode(&e), Some(((1200, 1920), (94, 151))));
}
