var desktopsArray = desktopsForActivity(currentActivity());
for (var j = 0; j < desktopsArray.length; j++) {
    var d = desktopsArray[j];
    d.wallpaperPlugin = "org.kde.image";
    d.currentConfigGroup = ["Wallpaper", "org.kde.image", "General"];
    d.writeConfig("Image", "file:///usr/share/wallpapers/KwickOS/");
    d.writeConfig("FillMode", "2");
}
panels().forEach(function (p) { p.remove(); });
var hideDock = typeof KWICK_TABLET_HIDE_DOCK !== "undefined" && KWICK_TABLET_HIDE_DOCK;
var launchers = [
    "applications:org.kde.dolphin.desktop", "applications:firefox-esr.desktop",
    "applications:org.kde.konsole.desktop", "applications:org.kde.kate.desktop",
    "applications:kwick-store.desktop", "applications:steam.desktop",
    "applications:kwick-settings.desktop"
].join(",");

var top = new Panel;
top.location = "top";
top.height = 30;
top.floating = false;
top.hiding = "none";
top.opacity = "translucent";

var edgeL = top.addWidget("org.kde.plasma.marginsseparator");
edgeL.currentConfigGroup = ["General"];
edgeL.writeConfig("margin", "12");
var k = top.addWidget("org.kde.plasma.kickoff");
k.currentConfigGroup = ["General"];
k.writeConfig("icon", "kwick-start");
var gapL = top.addWidget("org.kde.plasma.marginsseparator");
gapL.currentConfigGroup = ["General"];
gapL.writeConfig("margin", "10");

top.addWidget("org.kde.plasma.panelspacer");

if (hideDock && knownWidgetTypes.indexOf("org.kwickos.notificationcenter") >= 0) {
    top.addWidget("org.kwickos.notificationcenter");
} else if (hideDock && knownWidgetTypes.indexOf("org.kwickos.clock") >= 0) {
    top.addWidget("org.kwickos.clock");
} else {
    var clk = top.addWidget("org.kde.plasma.digitalclock");
    clk.currentConfigGroup = ["Appearance"];
    clk.writeConfig("showDate", "true");
    clk.writeConfig("dateFormat", "custom");
    clk.writeConfig("customDateFormat", "ddd d MMM");
    clk.writeConfig("dateDisplayFormat", "BesideTime");
    clk.writeConfig("use24hFormat", 0);
    clk.writeConfig("showSeconds", "false");
    clk.writeConfig("fontFamily", "Ubuntu Sans");
    clk.writeConfig("fontWeight", "500");
    clk.writeConfig("fontSize", "9");
    clk.writeConfig("autoFontAndSize", "false");
}

top.addWidget("org.kde.plasma.panelspacer");
var sepT = top.addWidget("org.kde.plasma.marginsseparator");
sepT.currentConfigGroup = ["General"];
sepT.writeConfig("margin", "6");
var tray = top.addWidget("org.kde.plasma.systemtray");
if (hideDock) {
    tray.currentConfigGroup = [];
    var trayInner = desktopById(tray.readConfig("SystrayContainmentId"));
    if (trayInner && (knownWidgetTypes.indexOf("org.kwickos.quicksettings") >= 0 || knownWidgetTypes.indexOf("org.kwickos.controlcenter") >= 0)) {
        trayInner.currentConfigGroup = ["General"];
        trayInner.writeConfig("iconSpacing", "2");
        trayInner.writeConfig("hiddenItems", [
            "org.kde.plasma.volume", "org.kde.plasma.battery", "org.kde.plasma.networkmanagement",
            "org.kde.plasma.bluetooth", "org.kde.plasma.brightness", "org.kde.plasma.notifications",
            "org.kde.plasma.mediacontroller", "org.kde.plasma.clipboard", "org.kwickos.vpn"
        ]);
    }
    if (knownWidgetTypes.indexOf("org.kwickos.quicksettings") >= 0) {
        top.addWidget("org.kwickos.quicksettings");
    } else if (knownWidgetTypes.indexOf("org.kwickos.controlcenter") >= 0) {
        top.addWidget("org.kwickos.controlcenter");
    }
}
var edgeR = top.addWidget("org.kde.plasma.marginsseparator");
edgeR.currentConfigGroup = ["General"];
edgeR.writeConfig("margin", "12");

if (!hideDock) {
    var dock = new Panel;
    dock.location = "left";
    dock.height = 60;
    dock.alignment = "left";
    dock.lengthMode = "fill";
    dock.floating = false;
    dock.hiding = "none";
    dock.opacity = "translucent";
    var dv = dock.addWidget("org.kde.plasma.marginsseparator");
    dv.currentConfigGroup = ["General"];
    dv.writeConfig("margin", "4");
    var t = dock.addWidget("org.kde.plasma.icontasks");
    t.currentConfigGroup = ["General"];
    t.writeConfig("launchers", launchers);
    t.writeConfig("showOnlyCurrentDesktop", "false");
    t.writeConfig("iconSpacing", "2");
    t.writeConfig("maxStripes", "1");
    if (knownWidgetTypes.indexOf("org.kde.plasma.icon") >= 0) {
        var showApps = dock.addWidget("org.kde.plasma.icon");
        showApps.currentConfigGroup = [];
        showApps.writeConfig("url", "file:///usr/share/applications/kwick-apps.desktop");
    }
    var dw = dock.addWidget("org.kde.plasma.marginsseparator");
    dw.currentConfigGroup = ["General"];
    dw.writeConfig("margin", "4");
}
