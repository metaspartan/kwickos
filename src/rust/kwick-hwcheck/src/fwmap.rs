const PREFIXES: &[(&str, &str)] = &[
    ("iwlwifi-", "firmware-iwlwifi"),
    ("intel/ibt-", "firmware-iwlwifi"),
    ("intel/sof", "firmware-sof-signed"),
    ("intel/avs/", "firmware-intel-sound"),
    ("intel/catpt/", "firmware-intel-sound"),
    ("intel/dsp_fw", "firmware-intel-sound"),
    ("intel/fw_sst", "firmware-intel-sound"),
    ("intel/IntcSST", "firmware-intel-sound"),
    ("intel/ipu/", "firmware-intel-graphics"),
    ("intel/vsc/", "firmware-intel-graphics"),
    ("intel/irci", "firmware-intel-graphics"),
    ("intel/ice/", "firmware-intel-misc"),
    ("intel/ish/", "firmware-intel-misc"),
    ("intel/vpu/", "firmware-intel-misc"),
    ("i915/", "firmware-intel-graphics"),
    ("xe/", "firmware-intel-graphics"),
    ("qat_", "firmware-intel-misc"),
    ("e100/", "firmware-intel-misc"),
    ("intel-ucode/", "intel-microcode"),
    ("amd-ucode/", "amd64-microcode"),
    ("amd/amd_sev", "amd64-microcode"),
    ("amdtee/", "amd64-microcode"),
    ("amdgpu/", "firmware-amd-graphics"),
    ("amdnpu/", "firmware-amd-graphics"),
    ("radeon/", "firmware-amd-graphics"),
    ("r128/", "firmware-amd-graphics"),
    ("nvidia/", "firmware-nvidia-graphics"),
    ("rtw88/", "firmware-realtek"),
    ("rtw89/", "firmware-realtek"),
    ("rtlwifi/", "firmware-realtek"),
    ("rtl_nic/", "firmware-realtek"),
    ("rtl_bt/", "firmware-realtek"),
    ("realtek/", "firmware-realtek"),
    ("ath9k_htc/", "firmware-ath9k-htc"),
    ("htc_9271", "firmware-ath9k-htc"),
    ("htc_7010", "firmware-ath9k-htc"),
    ("ath10k/", "firmware-atheros"),
    ("ath11k/", "firmware-atheros"),
    ("ath12k/", "firmware-atheros"),
    ("ath6k/", "firmware-atheros"),
    ("ar3k/", "firmware-atheros"),
    ("ath3k", "firmware-atheros"),
    ("ar5523", "firmware-atheros"),
    ("qca/", "firmware-atheros"),
    ("wil6210", "firmware-atheros"),
    ("carl9170", "firmware-carl9170"),
    ("mediatek/", "firmware-mediatek"),
    ("mt7601u", "firmware-mediatek"),
    ("mt7650", "firmware-mediatek"),
    ("mt7662", "firmware-mediatek"),
    ("rt2561", "firmware-mediatek"),
    ("rt2661", "firmware-mediatek"),
    ("rt2860", "firmware-mediatek"),
    ("rt2870", "firmware-mediatek"),
    ("rt3070", "firmware-mediatek"),
    ("rt3071", "firmware-mediatek"),
    ("rt3090", "firmware-mediatek"),
    ("rt3290", "firmware-mediatek"),
    ("rt73", "firmware-mediatek"),
    ("brcm/BCM43430A", "bluez-firmware"),
    ("brcm/BCM43430B", "bluez-firmware"),
    ("brcm/BCM4345C", "bluez-firmware"),
    ("brcm/bnx2x", "firmware-bnx2x"),
    ("brcm/", "firmware-brcm80211"),
    ("cypress/", "firmware-brcm80211"),
    ("BCM2033", "bluez-firmware"),
    ("STLC2500", "bluez-firmware"),
    ("bnx2x/", "firmware-bnx2x"),
    ("bnx2/", "firmware-bnx2"),
    ("tigon/", "firmware-misc-nonfree"),
    ("qed/", "firmware-qlogic"),
    ("qlogic/", "firmware-qlogic"),
    ("ql2", "firmware-qlogic"),
    ("cbfw", "firmware-qlogic"),
    ("ctfw", "firmware-qlogic"),
    ("ct2fw", "firmware-qlogic"),
    ("phanfw", "firmware-netxen"),
    ("myri10ge", "firmware-myricom"),
    ("cavium/", "firmware-cavium"),
    ("liquidio/", "firmware-cavium"),
    ("netronome/", "firmware-netronome"),
    ("cxgb3/", "firmware-misc-nonfree"),
    ("cxgb4/", "firmware-misc-nonfree"),
    ("libertas/", "firmware-libertas"),
    ("mrvl/prestera", "firmware-marvell-prestera"),
    ("mrvl/", "firmware-libertas"),
    ("mwl8k/", "firmware-libertas"),
    ("lbtf_usb", "firmware-libertas"),
    ("sd8", "firmware-libertas"),
    ("usb8", "firmware-libertas"),
    ("ti-connectivity/", "firmware-ti-connectivity"),
    ("cirrus/", "firmware-cirrus"),
    ("cs42l43", "firmware-cirrus"),
    ("TAS2XXX", "firmware-misc-nonfree"),
    ("TIAS2781", "firmware-misc-nonfree"),
    ("INT8866", "firmware-misc-nonfree"),
    ("qcom/", "firmware-qcom-soc"),
    ("zd1211/", "firmware-zd1211"),
    ("ast_dp501", "firmware-ast"),
    ("regulatory.db", "wireless-regdb"),
    ("ipw2", "firmware-ipw2x00"),
    ("v4l-cx", "firmware-ivtv"),
    ("dvb-", "firmware-misc-nonfree"),
    ("sms1xxx", "firmware-siano"),
    ("s5p-", "firmware-samsung"),
    ("wfx/", "firmware-misc-nonfree"),
    ("nxp/", "firmware-misc-nonfree"),
    ("rockchip/", "firmware-misc-nonfree"),
    ("meson/", "firmware-misc-nonfree"),
    ("imx/", "firmware-misc-nonfree"),
    ("powervr/", "firmware-misc-nonfree"),
    ("arm/", "firmware-misc-nonfree"),
    ("airoha/", "firmware-misc-nonfree"),
    ("matrox/", "firmware-misc-nonfree"),
    ("ti/", "firmware-misc-nonfree"),
    ("3com/", "firmware-misc-nonfree"),
];

pub fn package_for(file: &str) -> Option<&'static str> {
    let f = file.trim_start_matches('/');
    let f = f.strip_prefix("lib/firmware/").or_else(|| f.strip_prefix("usr/lib/firmware/")).unwrap_or(f);
    PREFIXES.iter().find(|(p, _)| f.starts_with(p)).map(|(_, pkg)| *pkg)
}

pub fn family(file: &str) -> &'static str {
    match package_for(file) {
        Some("firmware-iwlwifi") => "Intel Wi-Fi and Bluetooth",
        Some("firmware-sof-signed") | Some("firmware-intel-sound") => "Intel audio",
        Some("firmware-intel-graphics") => "Intel graphics",
        Some("firmware-intel-misc") => "Intel devices",
        Some("firmware-amd-graphics") => "AMD graphics",
        Some("firmware-nvidia-graphics") => "NVIDIA graphics",
        Some("firmware-realtek") => "Realtek network and Bluetooth",
        Some("firmware-atheros") | Some("firmware-ath9k-htc") | Some("firmware-carl9170") => "Qualcomm Atheros Wi-Fi and Bluetooth",
        Some("firmware-mediatek") => "MediaTek Wi-Fi and Bluetooth",
        Some("firmware-brcm80211") | Some("bluez-firmware") => "Broadcom Wi-Fi and Bluetooth",
        Some("firmware-bnx2") | Some("firmware-bnx2x") => "Broadcom Ethernet",
        Some("firmware-qlogic") | Some("firmware-netxen") => "QLogic network and storage",
        Some("firmware-libertas") => "Marvell Wi-Fi",
        Some("firmware-ti-connectivity") => "TI Wi-Fi and Bluetooth",
        Some("firmware-cirrus") => "Cirrus Logic audio",
        Some("firmware-qcom-soc") => "Qualcomm SoC",
        Some("wireless-regdb") => "Wi-Fi regulatory database",
        Some("intel-microcode") | Some("amd64-microcode") => "processor microcode",
        _ => "device",
    }
}

const VERSIONED: [&str; 8] = ["guc", "huc", "dmc", "gsc", "firmware", "fw", "ucode", "api"];

pub fn version_stem(file: &str) -> Option<String> {
    let (dir, base) = match file.rfind('/') {
        Some(i) => (&file[..=i], &file[i + 1..]),
        None => ("", file),
    };
    let stem = match base.rfind('.') {
        Some(i) if i > 0 => &base[..i],
        _ => base,
    };
    let digits = stem.len() - stem.trim_end_matches(|c: char| c.is_ascii_digit()).len();
    if digits == 0 || digits > 3 {
        return None;
    }
    let head = &stem[..stem.len() - digits];
    if !head.ends_with('-') && !head.ends_with('_') {
        return None;
    }
    let word = head.trim_end_matches(['-', '_']).to_ascii_lowercase();
    let known = base.starts_with("iwlwifi-") || VERSIONED.iter().any(|v| word.ends_with(v)) || word.contains("_ver");
    known.then(|| format!("{}{}", dir, head))
}

pub fn optional(file: &str) -> bool {
    let base = file.rsplit('/').next().unwrap_or(file);
    if file.starts_with("brcm/") || file.starts_with("cypress/") {
        if base.ends_with(".clm_blob") || base.ends_with(".txcap_blob") {
            return true;
        }
        if base.ends_with(".txt") && base.matches('.').count() >= 2 {
            return true;
        }
        if base.ends_with(".bin") && base.matches('.').count() >= 2 {
            return true;
        }
    }
    base.ends_with(".p7s")
}
