# 4G LTE & 5G Cellular Support

KwickOS includes first-class 4G LTE and 5G cellular broadband, SIM card management, carrier APN provisioning, SMS messaging, and voice call support for phones, LTE/5G tablets, and WWAN-equipped laptops.

## Supported Hardware

All cellular modem drivers are shipped as loadable kernel modules (`=m`) in `config/kernel/generic.config` so systems without cellular hardware incur zero boot-time or memory overhead, while WWAN devices bind automatically on plug or boot.

### PCIe & M.2 4G/5G Modems (Laptops, Tablets & Phones)
- **Qualcomm Snapdragon X55 / X62 / X65 / X75** (MHI bus, MBIM, WWAN control, QRTR IPC): `CONFIG_WWAN`, `CONFIG_MHI_BUS`, `CONFIG_MHI_BUS_PCI_GENERIC`, `CONFIG_MHI_NET`, `CONFIG_MHI_WWAN_CTRL`, `CONFIG_MHI_WWAN_MBIM`, `CONFIG_QRTR`, `CONFIG_QRTR_MHI`, `CONFIG_QRTR_SMD`, `CONFIG_QRTR_TUN`
- **MediaTek T700 / T7xx 5G** (Fibocom FM350-GL, Foxconn T99W373, etc.): `CONFIG_MTK_T7XX`
- **Intel XMM7360 / XMM7560** (Fibocom L860-GL, etc.): `CONFIG_IOSM`
- **Embedded SoC modems** (RPMSG WWAN control channel): `CONFIG_RPMSG_WWAN_CTRL`

### USB 4G/5G Modems, Dongles & Tethering
- **QMI, MBIM & NCM modems** (Quectel, Sierra Wireless, Fibocom, Telit, Huawei): `CONFIG_USB_NET_QMI_WWAN`, `CONFIG_USB_NET_CDC_MBIM`, `CONFIG_USB_NET_CDC_NCM`, `CONFIG_USB_NET_HUAWEI_CDC_NCM`, `CONFIG_USB_WDM`
- **USB serial AT/QMI/DM ports & ACM**: `CONFIG_USB_SERIAL`, `CONFIG_USB_SERIAL_OPTION`, `CONFIG_USB_SERIAL_QUALCOMM`, `CONFIG_USB_ACM`
- **USB RNDIS modems & phones**: `CONFIG_USB_NET_RNDIS_HOST`
- **Automatic USB mode switching**: `usb-modeswitch` and `usb-modeswitch-data` automatically switch composite USB LTE/5G dongles from virtual CD-ROM mode into modem mode.

## System Services & Network Defaults

- **ModemManager** (`ModemManager.service`) is enabled alongside `NetworkManager.service` via `/usr/lib/kwick/desktop-units`.
- **QMI & MBIM utilities** (`libqmi-utils`, `libmbim-utils`) provide low-level proxy and diagnostic support (`qmicli`, `mbimcli`).
- **Carrier APN database** (`mobile-broadband-provider-info`) provides global carrier APN definitions at `/usr/share/mobile-broadband-provider-info/serviceproviders.xml`.
- **NetworkManager WWAN policy** (`/etc/NetworkManager/conf.d/25-kwick-cellular.conf`):
  - Automatically manages GSM/CDMA broadband devices.
  - Marks mobile broadband connections as metered (`connection.metered=1`) so apps avoid heavy background downloads over cellular data.
  - Assigns a route metric of `700` so Ethernet and Wi-Fi remain preferred whenever connected, falling back automatically to cellular when disconnected.

## Settings & Status Bar UI

- **Settings › Network › Cellular**: Automatically appears when a cellular modem is detected and stays completely hidden on desktop systems without WWAN hardware.
  - Live carrier name, 4-bar signal meter, technology pill (`5G`, `5G NSA`, `LTE`, `4G`, `3G`, `2G`), connection status, and **My Number** display.
  - **Mobile Data** toggle switch with 44px+ touch target.
  - **SIM Card Locked** warning banner with inline PIN unlock field when a SIM PIN is required.
  - **Data Roaming** toggle and **Network Mode** picker (`Automatic`, `5G`, `4G LTE`, `3G`).
  - **Access Point Name (APN)** inline editor with optional username and password.
  - Expandable **Send SMS** composer and **Modem Info** sheet (IMEI, ICCID, IMSI, model, interface, signal percentage).
- **Status Bar & Quick Settings**: Shows a compact 4-bar cellular signal meter with `5G`/`LTE` badge and a **Mobile data** quick toggle whenever a modem is present, with zero background polling when idle or when no modem is attached.

## CLI Reference (`kwick-cellular`)

```sh
kwick-cellular status [--modem ID]
kwick-cellular data on|off
kwick-cellular roaming on|off
kwick-cellular apn <apn> [user] [password]
kwick-cellular pin unlock <pin> [--modem ID]
kwick-cellular mode auto|5g|4g|3g [--modem ID]
kwick-cellular sms list [--modem ID]
kwick-cellular sms send <number> <text> [--modem ID]
kwick-cellular call list [--modem ID]
kwick-cellular call dial <number> [--modem ID]
kwick-cellular call hangup [id] [--modem ID]
kwick-cellular apn-presets [query]
```

### Testing with Fixtures

Set `KWICK_CELLULAR_FIXTURE=/path/to/fixture.json` to inspect or test the Settings UI and status bar against simulated 5G, LTE, or SIM-locked hardware without a physical modem.
