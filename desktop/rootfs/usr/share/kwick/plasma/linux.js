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

if (!hideDock) {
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

    top.addWidget("org.kde.plasma.panelspacer");
    var sepT = top.addWidget("org.kde.plasma.marginsseparator");
    sepT.currentConfigGroup = ["General"];
    sepT.writeConfig("margin", "6");
    var tray = top.addWidget("org.kde.plasma.systemtray");
    tray.currentConfigGroup = [];
    var trayInner = desktopById(tray.readConfig("SystrayContainmentId"));
    if (trayInner) {
        var asList = function (v) {
            if (!v) { return []; }
            if (typeof v === "string") { return v.split(",").filter(function (s) { return s.length > 0; }); }
            return Array.prototype.slice.call(v);
        };
        var hideTray = ["org.kde.plasma.networkmanagement", "org.kde.plasma.bluetooth"];
        trayInner.currentConfigGroup = ["General"];
        var known = asList(trayInner.readConfig("knownItems", []));
        hideTray.forEach(function (s) { if (known.indexOf(s) < 0) { known.push(s); } });
        trayInner.writeConfig("knownItems", known);
        trayInner.writeConfig("extraItems", asList(trayInner.readConfig("extraItems", [])).filter(function (s) { return hideTray.indexOf(s) < 0; }));
        trayInner.writeConfig("hiddenItems", hideTray);
    }
    var edgeR = top.addWidget("org.kde.plasma.marginsseparator");
    edgeR.currentConfigGroup = ["General"];
    edgeR.writeConfig("margin", "12");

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
} else {
    var phoneScreen = false;
    try {
        var firstScreen = screenGeometry(0);
        phoneScreen = firstScreen.width > 0 && firstScreen.width < 600;
    } catch (e) {
        phoneScreen = false;
    }
    var top = new Panel;
    top.location = "top";
    top.height = 36;
    top.floating = false;
    top.hiding = "none";
    top.opacity = "translucent";

    var edgeL = top.addWidget("org.kde.plasma.marginsseparator");
    edgeL.currentConfigGroup = ["General"];
    edgeL.writeConfig("margin", "10");

    if (knownWidgetTypes.indexOf("org.kwickos.notificationcenter") >= 0) {
        top.addWidget("org.kwickos.notificationcenter");
    } else if (knownWidgetTypes.indexOf("org.kwickos.clock") >= 0) {
        top.addWidget("org.kwickos.clock");
    } else {
        var clk = top.addWidget("org.kde.plasma.digitalclock");
        clk.currentConfigGroup = ["Appearance"];
        clk.writeConfig("showDate", phoneScreen ? "false" : "true");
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

    if (!phoneScreen) {
        var tray = top.addWidget("org.kde.plasma.systemtray");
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
    }

    if (knownWidgetTypes.indexOf("org.kwickos.quicksettings") >= 0) {
        top.addWidget("org.kwickos.quicksettings");
    } else if (knownWidgetTypes.indexOf("org.kwickos.controlcenter") >= 0) {
        top.addWidget("org.kwickos.controlcenter");
    }

    if (knownWidgetTypes.indexOf("org.kwickos.battery") >= 0) {
        top.addWidget("org.kwickos.battery");
    }

    var edgeR = top.addWidget("org.kde.plasma.marginsseparator");
    edgeR.currentConfigGroup = ["General"];
    edgeR.writeConfig("margin", "10");
}
