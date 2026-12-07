use std::fs;
use std::os::unix::fs::symlink;
use std::path::PathBuf;

use crate::devices::{glob, Aliases};
use crate::fwmap::{optional, package_for, version_stem};
use crate::kmsg;
use crate::report::{self, Env};
use crate::secureboot;
use crate::ucode;
use crate::wifi;

const LAPTOP: &str = include_str!("../tests/fixtures/dmesg-laptop.log");
const JOURNAL: &str = include_str!("../tests/fixtures/journal-kernel.log");

struct Tree(PathBuf);

impl Tree {
    fn new(name: &str) -> Tree {
        let p = std::env::temp_dir().join(format!("kwick-hwcheck-{}-{}", name, std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        Tree(p)
    }

    fn path(&self, rel: &str) -> PathBuf {
        self.0.join(rel)
    }

    fn file(&self, rel: &str, content: &[u8]) -> &Tree {
        let p = self.path(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, content).unwrap();
        self
    }

    fn dir(&self, rel: &str) -> &Tree {
        fs::create_dir_all(self.path(rel)).unwrap();
        self
    }

    fn link(&self, rel: &str, target: &str) -> &Tree {
        let p = self.path(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        symlink(self.path(target), p).unwrap();
        self
    }

    fn env(&self) -> Env {
        Env {
            root: self.0.clone(),
            live: false,
            krel: "7.3.4-generic-kwick".into(),
            log_file: Some(self.path("dmesg.log")),
            renderer: Some(String::new()),
            modinfo_dir: Some(self.path("modinfo")),
            nm_dir: Some(self.path("nm")),
            iw_dir: Some(self.path("iw")),
        }
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn pci(t: &Tree, slot: &str, class: &str, vendor: &str, device: &str, driver: Option<&str>) {
    let d = format!("sys/bus/pci/devices/{}", slot);
    t.file(&format!("{}/class", d), format!("{}\n", class).as_bytes());
    t.file(&format!("{}/vendor", d), format!("0x{}\n", vendor).as_bytes());
    t.file(&format!("{}/device", d), format!("0x{}\n", device).as_bytes());
    let modalias = format!("pci:v0000{}d0000{}sv00001234sd00005678bc{}sc{}i{}\n", vendor.to_uppercase(), device.to_uppercase(), &class[2..4].to_uppercase(), &class[4..6].to_uppercase(), &class[6..8].to_uppercase());
    t.file(&format!("{}/modalias", d), modalias.as_bytes());
    if let Some(drv) = driver {
        t.dir(&format!("sys/module/{}", drv));
        t.dir(&format!("sys/bus/pci/drivers/{}", drv));
        if !t.path(&format!("sys/bus/pci/drivers/{}/module", drv)).exists() {
            t.link(&format!("sys/bus/pci/drivers/{}/module", drv), &format!("sys/module/{}", drv));
        }
        t.link(&format!("{}/driver", d), &format!("sys/bus/pci/drivers/{}", drv));
    }
}

fn intel_update(sig: u32, rev: u32) -> Vec<u8> {
    let mut b = vec![0u8; 2048];
    let w = |b: &mut Vec<u8>, o: usize, v: u32| b[o..o + 4].copy_from_slice(&v.to_le_bytes());
    w(&mut b, 0, 1);
    w(&mut b, 4, rev);
    w(&mut b, 12, sig);
    w(&mut b, 28, 2000);
    w(&mut b, 32, 2048);
    b
}

fn amd_container(sig: u32, equiv: u16, rev: u32) -> Vec<u8> {
    let mut b = Vec::new();
    b.extend_from_slice(&0x0041_4d44u32.to_le_bytes());
    b.extend_from_slice(&0u32.to_le_bytes());
    b.extend_from_slice(&32u32.to_le_bytes());
    b.extend_from_slice(&sig.to_le_bytes());
    b.extend_from_slice(&[0u8; 8]);
    b.extend_from_slice(&equiv.to_le_bytes());
    b.extend_from_slice(&[0u8; 2]);
    b.extend_from_slice(&[0u8; 16]);
    b.extend_from_slice(&1u32.to_le_bytes());
    b.extend_from_slice(&64u32.to_le_bytes());
    let mut p = vec![0u8; 64];
    p[4..8].copy_from_slice(&rev.to_le_bytes());
    p[24..26].copy_from_slice(&equiv.to_le_bytes());
    b.extend_from_slice(&p);
    b
}

#[test]
fn parses_firmware_failures_from_dmesg() {
    let f = kmsg::parse(LAPTOP);
    let files: Vec<&str> = f.iter().map(|x| x.file.as_str()).collect();
    assert_eq!(
        files,
        vec![
            "iwlwifi-so-a0-gf-a0-89.ucode",
            "iwlwifi-so-a0-gf-a0-88.ucode",
            "rtw89/rtw8852b_fw-1.bin",
            "rtw89/rtw8852b_fw.bin",
            "intel/sof/sof-adl.ri",
            "rtl_bt/rtl8852bu_fw.bin",
            "qca/rampatch_usb_00130201.bin",
            "brcm/brcmfmac43455-sdio.raspberrypi,4-model-b.txt",
            "regulatory.db",
            "amdgpu/psp_13_0_4_toc.bin",
            "mediatek/WIFI_MT7922_patch_mcu_1_1_hdr.bin",
            "cirrus/cs35l41-dsp1-spk-prot-17aa22f1.wmfw",
            "ath11k/WCN6855/hw2.1/amss.bin",
            "intel/ibt-0040-0041.sfi",
            "xe/lnl_guc_70.bin",
            "rtl_nic/rtl8168h-2.fw",
        ]
    );
    let rtw = &f[2];
    assert_eq!((rtw.driver.as_str(), rtw.device.as_str(), rtw.error), ("rtw89_8852be", "0000:02:00.0", -2));
    assert_eq!(f[5].driver, "bluetooth");
    assert_eq!(f[5].device, "hci0");
    let early = kmsg::microcode(LAPTOP);
    assert!(early.early);
    assert_eq!(early.revision, Some(0x4e));
}

#[test]
fn parses_journal_and_debian_messages() {
    let f = kmsg::parse(JOURNAL);
    let files: Vec<&str> = f.iter().map(|x| x.file.as_str()).collect();
    assert_eq!(files, vec!["amdgpu/gc_11_5_0_mes_2.bin", "iwlwifi-bz-b0-fm-c0-98.ucode"]);
    assert_eq!(f[0].driver, "amdgpu");
    let m = kmsg::microcode(JOURNAL);
    assert!(!m.early);
    assert_eq!(m.revision, Some(0x0a50000c));
    assert!(kmsg::wanted(JOURNAL.lines().last().unwrap()));
    assert!(!kmsg::wanted("[    5.400000] usb 1-4: new high-speed USB device number 3 using xhci_hcd"));
}

#[test]
fn maps_firmware_families_to_debian_packages() {
    let cases = [
        ("iwlwifi-so-a0-gf-a0-89.ucode", "firmware-iwlwifi"),
        ("intel/ibt-0040-0041.sfi", "firmware-iwlwifi"),
        ("rtw88/rtw8822c_fw.bin", "firmware-realtek"),
        ("rtw89/rtw8852b_fw-1.bin", "firmware-realtek"),
        ("rtl_bt/rtl8852bu_fw.bin", "firmware-realtek"),
        ("rtl_nic/rtl8168h-2.fw", "firmware-realtek"),
        ("ath10k/QCA6174/hw3.0/firmware-6.bin", "firmware-atheros"),
        ("ath11k/WCN6855/hw2.1/amss.bin", "firmware-atheros"),
        ("ath12k/WCN7850/hw2.0/amss.bin", "firmware-atheros"),
        ("qca/rampatch_usb_00130201.bin", "firmware-atheros"),
        ("mediatek/WIFI_MT7922_patch_mcu_1_1_hdr.bin", "firmware-mediatek"),
        ("mediatek/mt7925/WIFI_RAM_CODE_MT7925_1_1.bin", "firmware-mediatek"),
        ("mt7601u.bin", "firmware-mediatek"),
        ("brcm/brcmfmac43455-sdio.bin", "firmware-brcm80211"),
        ("brcm/BCM4345C0.hcd", "bluez-firmware"),
        ("amdgpu/psp_13_0_4_toc.bin", "firmware-amd-graphics"),
        ("radeon/R600_rlc.bin", "firmware-amd-graphics"),
        ("i915/adlp_guc_70.bin", "firmware-intel-graphics"),
        ("i915/tgl_huc.bin", "firmware-intel-graphics"),
        ("i915/adlp_dmc.bin", "firmware-intel-graphics"),
        ("xe/lnl_guc_70.bin", "firmware-intel-graphics"),
        ("intel/sof/sof-adl.ri", "firmware-sof-signed"),
        ("intel/sof-ipc4/mtl/sof-mtl.ri", "firmware-sof-signed"),
        ("intel/avs/skl/dsp_basefw.bin", "firmware-intel-sound"),
        ("cirrus/cs35l41-dsp1-spk-prot-17aa22f1.wmfw", "firmware-cirrus"),
        ("ti-connectivity/wl18xx-fw-4.bin", "firmware-ti-connectivity"),
        ("libertas/usb8388_v9.bin", "firmware-libertas"),
        ("qcom/x1e80100/gen70500_zap.mbn", "firmware-qcom-soc"),
        ("nvidia/ad102/gsp/booter_load-535.113.01.bin", "firmware-nvidia-graphics"),
        ("regulatory.db", "wireless-regdb"),
        ("bnx2x/bnx2x-e2-7.13.21.0.fw", "firmware-bnx2x"),
        ("/lib/firmware/rtw89/rtw8852c_fw.bin", "firmware-realtek"),
    ];
    for (file, pkg) in cases {
        assert_eq!(package_for(file), Some(pkg), "{}", file);
    }
    assert_eq!(package_for("vendor/strange.bin"), None);
}

#[test]
fn version_alternatives_only_for_known_families() {
    assert_eq!(version_stem("iwlwifi-so-a0-gf-a0-89.ucode").as_deref(), Some("iwlwifi-so-a0-gf-a0-"));
    assert_eq!(version_stem("rtw89/rtw8852b_fw-1.bin").as_deref(), Some("rtw89/rtw8852b_fw-"));
    assert_eq!(version_stem("i915/adlp_guc_70.bin").as_deref(), Some("i915/adlp_guc_"));
    assert_eq!(version_stem("ath10k/QCA6174/hw3.0/firmware-6.bin").as_deref(), Some("ath10k/QCA6174/hw3.0/firmware-"));
    assert_eq!(version_stem("intel/ibt-0040-0041.sfi"), None);
    assert_eq!(version_stem("amdgpu/vcn_4_0_2.bin"), None);
    assert_eq!(version_stem("rtw89/rtw8852b_fw.bin"), None);
    assert!(optional("brcm/brcmfmac43455-sdio.raspberrypi,4-model-b.txt"));
    assert!(optional("brcm/brcmfmac43455-sdio.clm_blob"));
    assert!(!optional("brcm/brcmfmac43455-sdio.bin"));
    assert!(!optional("regulatory.db"));
}

#[test]
fn modalias_globs() {
    assert!(glob(b"pci:v000010ECd0000B852sv*sd*bc*sc*i*", b"pci:v000010ECd0000B852sv000010ECsd0000B852bc02sc80i00"));
    assert!(!glob(b"pci:v000010ECd0000B852sv*sd*bc*sc*i*", b"pci:v000010ECd0000C852sv000010ECsd0000B852bc02sc80i00"));
    assert!(glob(b"usb:v0BDAp8771d*dc*dsc*dp*ic*isc*ip*in*", b"usb:v0BDAp8771d0200dcE0dsc01dp01icE0isc01ip01in00"));
    assert!(glob(b"usb:v0A5Cp21E8d[0-1]*dc*", b"usb:v0A5Cp21E8d0112dcFF"));
    assert!(!glob(b"usb:v0A5Cp21E8d[0-1]*dc*", b"usb:v0A5Cp21E8d2212dcFF"));
    assert!(glob(b"usb:v*p*d*dc*dsc*dp*icE0isc01ip01in*", b"usb:v8087p0033d0000dcE0dsc01dp01icE0isc01ip01in00"));
    assert!(glob(b"of:N*T*Cbrcm,bcm4329-fmac", b"of:NwifiT(null)Cbrcm,bcm4329-fmac"));
    assert!(glob(b"acpi*:CSC3551:*", b"acpi:CSC3551:"));
    assert!(glob(b"x[!a]y", b"xby"));
    assert!(!glob(b"x[!a]y", b"xay"));
    let mut a = Aliases::default();
    a.add("pci:v000010ECd0000B852sv*sd*bc*sc*i*", "rtw89_8852be");
    a.add("pci:v000010DEd*sv*sd*bc03sc*i*", "nouveau");
    assert_eq!(a.matches("pci:v000010DEd00002684sv00001043sd000088E2bc03sc00i00"), vec!["nouveau"]);
    assert!(a.matches("usb:v0BDAp8771d0200dc00").is_empty());
}

#[test]
fn intel_and_amd_microcode_parsers() {
    let c = ucode::parse_cpuinfo("processor\t: 0\nvendor_id\t: GenuineIntel\ncpu family\t: 6\nmodel\t\t: 154\nstepping\t: 3\nmicrocode\t: 0x430\nflags\t\t: fpu sse\n\nprocessor\t: 1\n").unwrap();
    assert_eq!(ucode::signature(&c), 0x906a3);
    assert_eq!(ucode::intel_file(&c), "06-9a-03");
    assert_eq!(c.revision, Some(0x430));
    let mut blob = intel_update(0x906a3, 0x436);
    blob.extend(intel_update(0x906a4, 0x999));
    assert_eq!(ucode::intel_revisions(&blob, 0x906a3), vec![0x436]);
    let a = ucode::parse_cpuinfo("vendor_id\t: AuthenticAMD\ncpu family\t: 25\nmodel\t\t: 80\nstepping\t: 0\nmicrocode\t: 0xa50000c\nflags\t: fpu hypervisor\n").unwrap();
    assert_eq!(ucode::signature(&a), 0x00a50f00);
    assert!(a.hypervisor);
    let box_ = amd_container(0x00a50f00, 0xa500, 0x0a50000d);
    assert_eq!(ucode::amd_revisions(&box_, 0x00a50f00), vec![0x0a50000d]);
    assert!(ucode::amd_revisions(&box_, 0x00a60f00).is_empty());
}

#[test]
fn amd_microcode_status_on_bare_metal() {
    let t = Tree::new("amd");
    t.file("proc/cpuinfo", b"vendor_id\t: AuthenticAMD\ncpu family\t: 25\nmodel\t\t: 80\nstepping\t: 0\nmicrocode\t: 0xa50000c\nflags\t: fpu\n");
    let root = t.0.clone();
    let cpu = fs::read_to_string(root.join("proc/cpuinfo")).unwrap();
    assert_eq!(ucode::check(&root, &cpu, false, None).status, "missing-package");
    t.file("usr/lib/firmware/amd-ucode/microcode_amd_fam19h.bin", &amd_container(0x00a50f00, 0xa500, 0x0a50000d));
    let m = ucode::check(&root, &cpu, false, None);
    assert_eq!((m.status, m.available, m.running), ("not-loaded", Some(0x0a50000d), Some(0x0a50000c)));
    t.file("sys/devices/system/cpu/cpu0/microcode/version", b"0xa50000d\n");
    assert_eq!(ucode::check(&root, &cpu, true, None).status, "current");
}

#[test]
fn microcode_picks_highest_revision_across_firmware_dirs() {
    let t = Tree::new("ucode-max");
    t.file(
        "proc/cpuinfo",
        b"processor\t: 0\nvendor_id\t: GenuineIntel\ncpu family\t: 6\nmodel\t\t: 154\nstepping\t: 3\nmicrocode\t: 0x432\nflags\t\t: fpu sse\n\n",
    );
    t.file("usr/lib/firmware/intel-ucode/06-9a-03", &intel_update(0x906a3, 0x430));
    t.file("usr/lib/firmware/updates/intel-ucode/06-9a-03", &intel_update(0x906a3, 0x436));
    let cpu = fs::read_to_string(t.path("proc/cpuinfo")).unwrap();
    let m = ucode::check(&t.0, &cpu, false, None);
    assert_eq!(m.available, Some(0x436));
    assert_eq!(m.status, "not-loaded");
}

#[test]
fn secure_boot_states() {
    let t = Tree::new("sb");
    assert_eq!(secureboot::check(&t.0).state, "legacy-bios");
    t.dir("sys/firmware/efi/efivars");
    assert_eq!(secureboot::check(&t.0).state, "unsupported");
    t.file(&format!("sys/firmware/efi/efivars/SecureBoot-{}", secureboot::GLOBAL), &[6, 0, 0, 0, 0]);
    t.file(&format!("sys/firmware/efi/efivars/SetupMode-{}", secureboot::GLOBAL), &[6, 0, 0, 0, 1]);
    assert_eq!(secureboot::check(&t.0).state, "setup-mode");
    t.file(&format!("sys/firmware/efi/efivars/SetupMode-{}", secureboot::GLOBAL), &[6, 0, 0, 0, 0]);
    assert_eq!(secureboot::check(&t.0).state, "off");
    t.file(&format!("sys/firmware/efi/efivars/SecureBoot-{}", secureboot::GLOBAL), &[6, 0, 0, 0, 1]);
    t.file(&format!("sys/firmware/efi/efivars/MokListRT-{}", secureboot::SHIM), &[6, 0, 0, 0, 1, 2, 3]);
    t.file("sys/kernel/security/lockdown", b"none [integrity] confidentiality\n");
    let s = secureboot::check(&t.0);
    assert_eq!((s.state, s.shim, s.shim_validation, s.lockdown.as_str()), ("on", true, true, "integrity"));
    assert!(secureboot::guidance().contains("Secure Boot to Disabled"));
}

#[test]
fn enables_non_free_firmware_once() {
    let text = "Types: deb\nURIs: http://deb.debian.org/debian\nSuites: trixie trixie-updates\nComponents: main\nSigned-By: /usr/share/keyrings/debian-archive-keyring.gpg\n\nTypes: deb\nURIs: https://example.org/repo\nSuites: stable\nComponents: main\n";
    let new = crate::enable_nonfree_firmware(text).unwrap();
    assert!(new.contains("URIs: http://deb.debian.org/debian\nSuites: trixie trixie-updates\nComponents: main non-free-firmware\n"));
    assert!(new.ends_with("URIs: https://example.org/repo\nSuites: stable\nComponents: main\n"));
    assert_eq!(crate::enable_nonfree_firmware(&new), None);
}

fn laptop(t: &Tree) {
    t.file("proc/sys/kernel/osrelease", b"7.3.4-generic-kwick\n");
    t.file(
        "proc/cpuinfo",
        b"processor\t: 0\nvendor_id\t: GenuineIntel\ncpu family\t: 6\nmodel\t\t: 154\nstepping\t: 3\nmicrocode\t: 0x430\nflags\t\t: fpu sse\n\n",
    );
    t.file("usr/lib/firmware/intel-ucode/06-9a-03", &intel_update(0x906a3, 0x436));
    t.file("usr/lib/firmware/iwlwifi-so-a0-gf-a0-86.ucode", b"x");
    t.file("usr/lib/firmware/regulatory.db.zst", b"x");
    t.dir("usr/lib/firmware/rtw89");
    t.file(
        "usr/lib/modules/7.3.4-generic-kwick/modules.alias",
        b"alias pci:v000010ECd0000B852sv*sd*bc*sc*i* rtw89_8852be\nalias pci:v000010DEd*sv*sd*bc03sc*i* nouveau\nalias usb:v0BDAp8771d*dc*dsc*dp*ic*isc*ip*in* btusb\n",
    );
    t.file("usr/lib/modules/7.3.4-generic-kwick/modules.builtin.modinfo", b"xhci_pci.alias=pci:v*d*sv*sd*bc0Csc03i30\0xhci_pci.license=GPL\0");
    pci(t, "0000:00:00.0", "0x060000", "8086", "4621", None);
    pci(t, "0000:00:02.0", "0x030000", "8086", "46a6", Some("i915"));
    pci(t, "0000:00:14.3", "0x028000", "8086", "51f0", Some("iwlwifi"));
    pci(t, "0000:00:1f.4", "0x0c0500", "8086", "51a3", None);
    pci(t, "0000:01:00.0", "0x030000", "10de", "2684", Some("nouveau"));
    pci(t, "0000:02:00.0", "0x028000", "10ec", "b852", None);
    t.file("sys/bus/pci/devices/0000:00:02.0/boot_vga", b"1\n");
    t.link("sys/class/drm/card0/device", "sys/bus/pci/devices/0000:00:02.0");
    t.link("sys/class/drm/card1/device", "sys/bus/pci/devices/0000:01:00.0");
    t.dir("sys/class/drm/card0-eDP-1");
    t.file("sys/bus/usb/devices/1-4/idVendor", b"0bda\n");
    t.file("sys/bus/usb/devices/1-4/idProduct", b"8771\n");
    t.file("sys/bus/usb/devices/1-4/product", b"Bluetooth Radio\n");
    t.file("sys/bus/usb/devices/1-4:1.0/bInterfaceClass", b"e0\n");
    t.file("sys/bus/usb/devices/1-4:1.0/modalias", b"usb:v0BDAp8771d0200dcE0dsc01dp01icE0isc01ip01in00\n");
    t.file("sys/bus/usb/devices/1-5:1.0/bInterfaceClass", b"ff\n");
    t.file("sys/bus/usb/devices/1-5:1.0/modalias", b"usb:v1234p5678d0100dcFFdscFFdpFFicFFiscFFipFFin00\n");
    t.file(
        "usr/share/misc/pci.ids",
        b"# test\n10de  NVIDIA Corporation\n\t2684  AD102 [GeForce RTX 4090]\n10ec  Realtek Semiconductor Co., Ltd.\n\tb852  RTL8852BE PCIe 802.11ax Wireless Network Controller\n\t\t10ec b852  sub\nC 00  Unclassified device\n",
    );
    t.file(
        "var/lib/dpkg/status",
        b"Package: firmware-iwlwifi\nStatus: install ok installed\nVersion: 1\n\nPackage: firmware-sof-signed\nStatus: install ok installed\n\nPackage: firmware-realtek\nStatus: deinstall ok config-files\n\nPackage: intel-microcode\nStatus: install ok installed\n",
    );
    t.dir("sys/firmware/efi/efivars");
    t.file(&format!("sys/firmware/efi/efivars/SecureBoot-{}", secureboot::GLOBAL), &[6, 0, 0, 0, 0]);
    t.file("modinfo/iwlwifi", b"iwlwifi-so-a0-gf-a0-86.ucode\niwlwifi-so-a0-gf-a0-89.ucode\n");
    t.file("modinfo/nouveau", b"nvidia/ad102/gsp/booter_load-535.113.01.bin\nnvidia/ad102/gsp/gsp-535.113.01.bin\n");
    t.file("modinfo/rtw89_8852be", b"rtw89/rtw8852b_fw-1.bin\n");
    t.file(
        "dmesg.log",
        b"[    0.000000] microcode: Current revision: 0x00000430\n[    1.904211] iwlwifi 0000:00:14.3: Direct firmware load for iwlwifi-so-a0-gf-a0-89.ucode failed with error -2\n[    2.301777] rtw89_8852be 0000:02:00.0: Direct firmware load for rtw89/rtw8852b_fw-1.bin failed with error -2\n[    2.710440] sof-audio-pci-intel-tgl 0000:00:1f.3: Direct firmware load for intel/sof/sof-adl.ri failed with error -2\n[    4.100200] platform regulatory.0: Direct firmware load for regulatory.db failed with error -2\n[    5.100000] brcmfmac mmc1:0001:1: Direct firmware load for brcm/brcmfmac43455-sdio.raspberrypi,4-model-b.txt failed with error -2\n",
    );
}

#[test]
fn full_report_on_a_fixture_laptop() {
    let t = Tree::new("laptop");
    laptop(&t);
    let r = report::build(&t.env());
    assert_eq!(r.log_source, "file");
    assert_eq!(r.packages, vec!["firmware-nvidia-graphics", "firmware-realtek"]);
    let files: Vec<&str> = r.missing.iter().map(|m| m.file.as_str()).collect();
    assert!(!files.contains(&"iwlwifi-so-a0-gf-a0-89.ucode"), "{:?}", files);
    assert!(files.contains(&"rtw89/rtw8852b_fw-1.bin"));
    assert!(files.contains(&"nvidia/ad102/gsp/booter_load-535.113.01.bin"));
    let regdb = r.missing.iter().find(|m| m.file == "regulatory.db").unwrap();
    assert!(regdb.present);
    let sof = r.missing.iter().find(|m| m.file == "intel/sof/sof-adl.ri").unwrap();
    assert!(sof.package_installed);
    let slots: Vec<&str> = r.unbound.iter().map(|d| d.slot.as_str()).collect();
    assert_eq!(slots, vec!["0000:00:1f.4", "0000:02:00.0", "1-4:1.0", "1-5:1.0"]);
    let rtw = r.unbound.iter().find(|d| d.slot == "0000:02:00.0").unwrap();
    assert_eq!(rtw.candidates, vec!["rtw89_8852be"]);
    assert_eq!(rtw.name, "Realtek Semiconductor Co., Ltd. RTL8852BE PCIe 802.11ax Wireless Network Controller");
    let bt = r.unbound.iter().find(|d| d.slot == "1-4:1.0").unwrap();
    assert_eq!((bt.name.as_str(), bt.candidates.clone()), ("Bluetooth Radio", vec!["btusb".to_string()]));
    assert_eq!(r.microcode.status, "not-loaded");
    assert_eq!(r.microcode.available, Some(0x436));
    assert_eq!(r.secure_boot.state, "off");
    assert_eq!(r.gpu.cards.len(), 2);
    assert_eq!(r.gpu.accelerated, Some(true));
    let ids: Vec<&str> = r.issues.iter().map(|i| i.id.as_str()).collect();
    assert!(ids.contains(&"firmware:firmware-realtek"), "{:?}", ids);
    assert!(ids.contains(&"firmware-unpackaged:intel/sof/sof-adl.ri"));
    assert!(ids.contains(&"firmware-restart:regulatory.db"));
    assert!(ids.contains(&"nvidia:0000:01:00.0"));
    assert!(ids.contains(&"driver:pci:0000:02:00.0"));
    assert!(ids.contains(&"driver:usb:1-4:1.0"));
    assert!(!ids.contains(&"driver:usb:1-5:1.0"));
    assert!(!ids.contains(&"driver:pci:0000:00:1f.4"));
    assert!(ids.contains(&"microcode:early"));
    let nv = r.issues.iter().find(|i| i.id.starts_with("nvidia:")).unwrap();
    assert_eq!(nv.fix, "NVIDIA GPU: install the driver with kwick-gpu");
    assert!(nv.text.contains("AD102 [GeForce RTX 4090]"));
    let fw = r.issues.iter().find(|i| i.id == "firmware:firmware-realtek").unwrap();
    assert!(r.headless);
    assert_eq!(fw.fix, "install firmware-realtek once a network is up, or use the headless drivers edition (kwickos-<arch>-headless-drivers.iso)");
    assert_eq!(report::wireless_packages(&r), vec!["firmware-realtek"]);
    let hint = report::hint(&r);
    assert!(hint.starts_with("Wi-Fi or Bluetooth hardware here needs firmware that is not installed (firmware-realtek)."), "{}", hint);
    assert!(hint.contains("sudo kwick-hwcheck install --from <folder>"));
    assert!(hint.contains("headless-drivers.iso"));
    t.file("etc/kwick-edition", b"KwickOS Desktop\n");
    let d = report::build(&t.env());
    assert!(!d.headless);
    let fw = d.issues.iter().find(|i| i.id == "firmware:firmware-realtek").unwrap();
    assert_eq!(fw.fix, "install firmware-realtek");
    let json = report::to_json(&r);
    assert!(json.contains("\"headless\":true,\"wireless_packages\":[\"firmware-realtek\"]"), "{}", json);
    assert!(json.contains("\"packages\":[\"firmware-nvidia-graphics\",\"firmware-realtek\"]"), "{}", json);
    assert!(json.contains("\"secure_boot\":{\"state\":\"off\""));
    assert!(json.contains("\"status\":\"not-loaded\""));
    assert!(json.starts_with("{\"version\":1,"));
    let text = report::summary(&r);
    assert!(text.contains("Install everything missing with: sudo kwick-hwcheck install"));
    assert!(text.contains("Secure Boot  off"));
}

#[test]
fn renderer_decides_acceleration() {
    let t = Tree::new("vm");
    pci(&t, "0000:00:01.0", "0x030000", "1af4", "1050", Some("virtio-pci"));
    t.link("sys/class/drm/card0/device", "sys/bus/pci/devices/0000:00:01.0");
    t.file("proc/cpuinfo", b"vendor_id\t: AuthenticAMD\ncpu family\t: 25\nmodel\t\t: 80\nstepping\t: 0\nflags\t: fpu hypervisor\n");
    t.file("dmesg.log", b"");
    let mut env = t.env();
    env.renderer = Some("llvmpipe (LLVM 19.1.7, 256 bits)".into());
    let r = report::build(&env);
    assert_eq!(r.gpu.accelerated, Some(false));
    assert_eq!(r.microcode.status, "virtual-machine");
    let g = r.issues.iter().find(|i| i.id == "graphics:software").unwrap();
    assert!(g.fix.contains("virtual machine"));
    assert!(r.packages.is_empty());
    assert_eq!(r.secure_boot.state, "legacy-bios");
}

#[test]
fn unreadable_log_and_empty_tree() {
    let t = Tree::new("empty");
    let mut env = t.env();
    env.log_file = None;
    let r = report::build(&env);
    assert_eq!(r.log_source, "unreadable");
    assert!(r.issues.iter().any(|i| i.id == "log:unreadable"));
    assert!(report::summary(&r).contains("not checked"));
    t.file(report::SAVED_LOG, b"[ 1.0] rtw88_8822ce 0000:03:00.0: Direct firmware load for rtw88/rtw8822c_fw.bin failed with error -2\n");
    let r = report::build(&env);
    assert_eq!(r.log_source, "saved");
    assert_eq!(r.packages, vec!["firmware-realtek"]);
}

#[test]
fn wired_ethernet_firmware_is_not_wireless() {
    assert!(!report::wireless("firmware-realtek", "rtl_nic/rtl8168h-2.fw"));
    assert!(report::wireless("firmware-realtek", "rtw89/rtw8852b_fw-1.bin"));
    assert!(report::wireless("firmware-realtek", "rtl_bt/rtl8852bu_fw.bin"));
    assert!(report::wireless("firmware-iwlwifi", "iwlwifi-so-a0-gf-a0-89.ucode"));
    assert!(!report::wireless("firmware-bnx2x", "bnx2x/bnx2x-e2-7.13.21.0.fw"));
    let t = Tree::new("eth");
    t.file("dmesg.log", b"[ 2.0] r8169 0000:03:00.0 eth0: unable to load firmware patch rtl_nic/rtl8168h-2.fw (-2)\n");
    let r = report::build(&t.env());
    assert_eq!(r.packages, vec!["firmware-realtek"]);
    assert!(report::hint(&r).is_empty());
    let fw = r.issues.iter().find(|i| i.id == "firmware:firmware-realtek").unwrap();
    assert_eq!(fw.fix, "install firmware-realtek");
}

#[test]
fn finds_local_debs_in_a_pool_or_folder() {
    let t = Tree::new("debs");
    t.file("usb/firmware-iwlwifi_20250410-2_all.deb", b"x");
    t.file("usb/pool/non-free-firmware/f/firmware-nonfree/firmware-realtek_20250410-2_all.deb", b"x");
    t.file("usb/pool/main/f/firmware-free/firmware-linux-free_20241210-2_all.deb", b"x");
    t.file("usb/notes.txt", b"x");
    let wanted = vec!["firmware-iwlwifi".to_string(), "firmware-realtek".to_string(), "firmware-atheros".to_string()];
    let found: Vec<String> = crate::local_debs(&t.path("usb"), &wanted).iter().map(|p| p.file_name().unwrap().to_string_lossy().to_string()).collect();
    assert_eq!(found, vec!["firmware-iwlwifi_20250410-2_all.deb", "firmware-realtek_20250410-2_all.deb"]);
    assert!(crate::local_debs(&t.path("missing"), &wanted).is_empty());
}

fn wifi_radio(t: &Tree, iface: &str, phy: &str, slot: &str, driver: &str) {
    t.dir("sys/bus/pci");
    t.dir(&format!("sys/bus/pci/drivers/{}", driver));
    t.dir(&format!("sys/module/{}", driver));
    if !t.path(&format!("sys/bus/pci/drivers/{}/module", driver)).exists() {
        t.link(&format!("sys/bus/pci/drivers/{}/module", driver), &format!("sys/module/{}", driver));
    }
    t.link(&format!("sys/devices/{}/driver", slot), &format!("sys/bus/pci/drivers/{}", driver));
    t.link(&format!("sys/devices/{}/subsystem", slot), "sys/bus/pci");
    t.dir(&format!("sys/class/ieee80211/{}", phy));
    t.dir(&format!("sys/devices/{}/net/{}/wireless", slot, iface));
    t.link(&format!("sys/class/net/{}", iface), &format!("sys/devices/{}/net/{}", slot, iface));
    t.link(&format!("sys/devices/{}/net/{}/device", slot, iface), &format!("sys/devices/{}", slot));
    t.link(&format!("sys/devices/{}/net/{}/phy80211", slot, iface), &format!("sys/class/ieee80211/{}", phy));
}

const KWICK_WIFI_CONF: &str = "[device-kwick-brcmfmac]\nmatch-device=driver:brcmfmac\nwifi.scan-rand-mac-address=no\n\n[connection-kwick-powersave-off]\nmatch-device=driver:brcmfmac,driver:rtw88_8821ce;driver:mt7921e/1.0\nwifi.powersave=2\n";

#[test]
fn wifi_parsers() {
    let nm = "GENERAL.DEVICE:wlan0\nGENERAL.TYPE:wifi\nGENERAL.STATE:30 (disconnected)\nGENERAL.REASON:11 (802.1X supplicant took too long to authenticate)\nGENERAL.FIRMWARE-VERSION:01-6b0ba1d1\\:7\nGENERAL.CON-UUID:\n\nGENERAL.DEVICE:lo\nGENERAL.TYPE:loopback\nGENERAL.STATE:100 (connected (externally))\nGENERAL.REASON:0 (No reason given)\n";
    let d = wifi::parse_nmcli(nm);
    assert_eq!(d.len(), 2);
    assert_eq!((d[0].device.as_str(), d[0].kind.as_str(), d[0].state.as_str(), d[0].reason), ("wlan0", "wifi", "disconnected", 11));
    assert_eq!(d[0].firmware, "01-6b0ba1d1:7");
    assert_eq!(d[1].state, "connected (externally)");
    let reg = wifi::parse_reg("global\ncountry 00: DFS-UNSET\n\t(2402 - 2472 @ 40), (6, 20), (N/A)\n\nphy#0 (self-managed)\ncountry US: DFS-FCC\n\t(2402 - 2472 @ 40), (N/A, 22), (N/A)\n");
    assert_eq!(reg.country, "00");
    assert_eq!(reg.self_managed, vec!["US"]);
    assert_eq!(wifi::parse_reg("global\ncountry DE: DFS-ETSI\n").country, "DE");
    assert_eq!(wifi::parse_power_save("Power save: on\n"), Some(true));
    assert_eq!(wifi::parse_power_save("Power save: off\n"), Some(false));
    assert_eq!(wifi::parse_power_save("command failed: Operation not supported (-95)\n"), None);
    assert_eq!(wifi::generic_nvram("brcm/brcmfmac43430a0-sdio.jumper-ezpad-mini3.txt").as_deref(), Some("brcm/brcmfmac43430a0-sdio.txt"));
    assert_eq!(wifi::generic_nvram("brcm/brcmfmac43430a0-sdio.txt"), None);
    assert_eq!(wifi::reason_text(7).unwrap().0, "wrong-password");
    assert_eq!(wifi::reason_text(11).unwrap().0, "auth-timeout");
    assert_eq!(wifi::reason_text(17).unwrap().0, "no-dhcp");
    assert_eq!(wifi::reason_text(53).unwrap().0, "out-of-range");
    assert!(wifi::reason_text(0).is_none());
}

#[test]
fn wifi_powersave_drivers_follow_networkmanager_config() {
    let t = Tree::new("nmconf");
    t.file("etc/NetworkManager/conf.d/20-kwick-wifi.conf", KWICK_WIFI_CONF.as_bytes());
    let off = wifi::powersave_off_drivers(&t.0);
    assert_eq!(off.into_iter().collect::<Vec<_>>(), vec!["brcmfmac", "mt7921e", "rtw88_8821ce"]);
    t.file("etc/NetworkManager/conf.d/90-mine.conf", b"[connection-mine]\nmatch-device=driver:brcmfmac\nwifi.powersave=3\n");
    let off = wifi::powersave_off_drivers(&t.0);
    assert!(!off.contains("brcmfmac"));
    assert!(off.contains("rtw88_8821ce"));
    let shipped = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../desktop/rootfs/etc/NetworkManager/conf.d/20-kwick-wifi.conf");
    if let Ok(text) = fs::read_to_string(&shipped) {
        let s = Tree::new("nmconf-shipped");
        s.file("etc/NetworkManager/conf.d/20-kwick-wifi.conf", text.as_bytes());
        let off = wifi::powersave_off_drivers(&s.0);
        for d in ["brcmfmac", "iwlwifi", "ath10k_pci", "ath11k_pci", "rtw88_8821ce", "rtw88_8822ce", "rtw89_8852be", "mt7921e", "mt7925e", "mwifiex_pcie", "rtl8723bs"] {
            assert!(wifi::powersave_off_for(&off, d), "{} missing from {:?}", d, off);
        }
        s.file("etc/NetworkManager/conf.d/90-mine.conf", b"[connection-mine]\nmatch-device=driver:iwlwifi\nwifi.powersave=3\n");
        let off2 = wifi::powersave_off_drivers(&s.0);
        assert!(!wifi::powersave_off_for(&off2, "iwlwifi"));
        assert!(wifi::powersave_off_for(&off2, "brcmfmac"));
    }
}

#[test]
fn wifi_report_on_a_broadcom_tablet() {
    let t = Tree::new("wifi");
    t.file("etc/NetworkManager/conf.d/20-kwick-wifi.conf", KWICK_WIFI_CONF.as_bytes());
    wifi_radio(&t, "wlan0", "phy0", "0000:01:00.0", "brcmfmac");
    t.file("sys/class/ieee80211/phy0/rfkill0/soft", b"0\n");
    t.file("sys/class/ieee80211/phy0/rfkill0/hard", b"0\n");
    t.file("sys/class/rfkill/rfkill0/type", b"wlan\n");
    t.file("sys/class/rfkill/rfkill0/hard", b"0\n");
    t.file("nm/devices", b"GENERAL.DEVICE:wlan0\nGENERAL.TYPE:wifi\nGENERAL.STATE:100 (connected)\nGENERAL.REASON:0 (No reason given)\nGENERAL.FIRMWARE-VERSION:7.35.180.176\nGENERAL.CON-UUID:3c1c5a1e-0f6c-4a59-9a43-2d0d7b1f5c11\n");
    t.file("iw/wlan0.power_save", b"Power save: on\n");
    t.file("iw/reg", b"global\ncountry 00: DFS-UNSET\n");
    t.link("etc/localtime", "usr/share/zoneinfo/Europe/Berlin");
    t.file("usr/share/zoneinfo/zone.tab", b"# comment\nDE\t+5230+01322\tEurope/Berlin\tmost of Germany\nUS\t+404251-0740023\tAmerica/New_York\tEastern (most areas)\n");
    t.file(
        "dmesg.log",
        b"[ 5.0] brcmfmac mmc1:0001:1: Direct firmware load for brcm/brcmfmac43430a0-sdio.jumper-ezpad-mini3x.txt failed with error -2\n[ 5.1] brcmfmac mmc1:0001:1: Direct firmware load for brcm/brcmfmac43430a0-sdio.txt failed with error -2\n",
    );
    let env = t.env();
    let r = report::build(&env);
    let w = wifi::build(&env, &r, 0);
    assert_eq!(w.radios.len(), 1);
    let x = &w.radios[0];
    assert_eq!((x.iface.as_str(), x.phy.as_str(), x.driver.as_str(), x.module.as_str(), x.bus.as_str()), ("wlan0", "phy0", "brcmfmac", "brcmfmac", "pci"));
    assert_eq!((x.nm_state.as_str(), x.power_save), ("connected", Some(true)));
    assert_eq!(w.regdom.suggested, "DE");
    let ids: Vec<&str> = w.issues.iter().map(|i| i.id.as_str()).collect();
    assert!(ids.contains(&"wifi:powersave:wlan0"), "{:?}", ids);
    assert!(ids.contains(&"wifi:regdom"));
    assert!(ids.contains(&"wifi:nvram"));
    assert!(!ids.iter().any(|i| i.starts_with("wifi:rfkill")));
    let ps = w.issues.iter().find(|i| i.id == "wifi:powersave:wlan0").unwrap();
    assert_eq!(ps.command, "nmcli connection modify uuid 3c1c5a1e-0f6c-4a59-9a43-2d0d7b1f5c11 802-11-wireless.powersave 2 && nmcli connection up uuid 3c1c5a1e-0f6c-4a59-9a43-2d0d7b1f5c11");
    let nv = w.issues.iter().find(|i| i.id == "wifi:nvram").unwrap();
    assert!(nv.text.ends_with("brcm/brcmfmac43430a0-sdio.jumper-ezpad-mini3x.txt"), "{}", nv.text);
    let rg = w.issues.iter().find(|i| i.id == "wifi:regdom").unwrap();
    assert_eq!(rg.command, "pkexec /usr/lib/kwick/wifi-regdom");
    let json = wifi::to_json(&w);
    assert!(json.starts_with("{\"version\":1,\"ok\":false,\"radios\":[{\"iface\":\"wlan0\""), "{}", json);
    assert!(json.contains("\"power_save\":true,\"power_save_fix\":true"));
    assert!(wifi::summary(&w).contains("wlan0        driver brcmfmac, connected, power saving on, firmware 7.35.180.176"));

    t.file("iw/wlan0.power_save", b"Power save: off\n");
    t.file("iw/reg", b"global\ncountry DE: DFS-ETSI\n");
    t.file("sys/class/rfkill/rfkill0/hard", b"1\n");
    t.file("nm/devices", b"GENERAL.DEVICE:wlan0\nGENERAL.TYPE:wifi\nGENERAL.STATE:20 (unavailable)\nGENERAL.REASON:0 (No reason given)\n");
    let w = wifi::build(&env, &r, 7);
    let ids: Vec<&str> = w.issues.iter().map(|i| i.id.as_str()).collect();
    assert!(ids.contains(&"wifi:rfkill-hard"), "{:?}", ids);
    assert!(ids.contains(&"wifi:reason:wrong-password"));
    assert!(!ids.contains(&"wifi:unavailable:wlan0"));
    assert!(!ids.contains(&"wifi:powersave:wlan0"));
    assert!(!ids.contains(&"wifi:regdom"));
    assert!(wifi::to_json(&w).contains("\"last_reason\":7,\"last_reason_id\":\"wrong-password\""));

    t.file("sys/class/rfkill/rfkill0/hard", b"0\n");
    t.file("sys/class/ieee80211/phy0/rfkill0/soft", b"1\n");
    let w = wifi::build(&env, &r, 0);
    let soft = w.issues.iter().find(|i| i.id == "wifi:rfkill-soft").unwrap();
    assert_eq!(soft.command, "nmcli radio wifi on");
    t.file("sys/class/ieee80211/phy0/rfkill0/soft", b"0\n");
    let w = wifi::build(&env, &r, 0);
    assert!(w.issues.iter().any(|i| i.id == "wifi:unavailable:wlan0"));
    t.file("nm/radio", b"disabled\n");
    let w = wifi::build(&env, &r, 0);
    let ids: Vec<&str> = w.issues.iter().map(|i| i.id.as_str()).collect();
    assert!(ids.contains(&"wifi:off"), "{:?}", ids);
    assert!(!ids.contains(&"wifi:unavailable:wlan0"));
}

#[test]
fn wifi_without_a_radio_reports_missing_firmware() {
    let t = Tree::new("wifi-none");
    laptop(&t);
    t.file("etc/kwick-edition", b"KwickOS Desktop\n");
    let env = t.env();
    let r = report::build(&env);
    let w = wifi::build(&env, &r, 0);
    assert!(w.radios.is_empty());
    let ids: Vec<&str> = w.issues.iter().map(|i| i.id.as_str()).collect();
    assert!(ids.contains(&"firmware:firmware-realtek"), "{:?}", ids);
    assert!(ids.contains(&"driver:pci:0000:02:00.0"));
    assert!(!ids.contains(&"nvidia:0000:01:00.0"));
    let fw = w.issues.iter().find(|i| i.id == "firmware:firmware-realtek").unwrap();
    assert_eq!(fw.command, "pkexec kwick-hwcheck install");
    let e = Tree::new("wifi-empty");
    let env = e.env();
    let w = wifi::build(&env, &report::build(&env), 0);
    assert_eq!(w.issues.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(), vec!["wifi:none"]);
}
