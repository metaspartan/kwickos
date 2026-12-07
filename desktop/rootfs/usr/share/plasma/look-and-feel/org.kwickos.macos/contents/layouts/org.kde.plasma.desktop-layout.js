var dockCfg = {
    position: "bottom",
    iconSize: "auto",
    autohide: "off",
    floating: "on",
    hideDock: false,
    pinned: "org.kde.dolphin.desktop,kwick-apps.desktop,firefox-esr.desktop,org.kde.konsole.desktop,org.kde.kate.desktop,kwick-store.desktop,kwick-settings.desktop"
};
if (typeof KWICK_DOCK !== "undefined") {
    for (var key in KWICK_DOCK) { dockCfg[key] = KWICK_DOCK[key]; }
}
var shortScreen = false;
try {
    var firstScreen = screenGeometry(0);
    shortScreen = firstScreen.height > 0 && firstScreen.height <= 800;
} catch (e) {
    shortScreen = false;
}
if (dockCfg.iconSize === "auto") { dockCfg.iconSize = shortScreen ? 36 : 48; }
if (dockCfg.autohide === "auto") { dockCfg.autohide = "off"; }

var desktopsArray = desktopsForActivity(currentActivity());
for (var j = 0; j < desktopsArray.length; j++) {
    var d = desktopsArray[j];
    d.wallpaperPlugin = "org.kde.image";
    d.currentConfigGroup = ["Wallpaper", "org.kde.image", "General"];
    d.writeConfig("Image", "file:///usr/share/wallpapers/KwickGlass/");
    d.writeConfig("FillMode", "2");
}
panels().forEach(function (p) { p.remove(); });

var launchers = dockCfg.pinned.split(",").filter(function (s) { return s.length > 0; })
    .map(function (s) { return "applications:" + s; }).join(",");

var hideDock = dockCfg.hideDock === true || (typeof KWICK_TABLET_HIDE_DOCK !== "undefined" && KWICK_TABLET_HIDE_DOCK);

var top = new Panel(knownWidgetTypes.indexOf("org.kwickos.menubar") >= 0 ? "org.kwickos.menubar" : "org.kde.panel");
top.location = "top";
top.height = 36;
top.floating = false;
top.hiding = "none";
top.opacity = "translucent";
top.alignment = "left";
top.lengthMode = "fill";

var edgeL = top.addWidget("org.kde.plasma.marginsseparator");
edgeL.currentConfigGroup = ["General"];
edgeL.writeConfig("margin", "10");

if (knownWidgetTypes.indexOf("org.kwickos.applemenu") >= 0) {
    top.addWidget("org.kwickos.applemenu");
} else {
    var k = top.addWidget("org.kde.plasma.kickoff");
    k.currentConfigGroup = ["General"];
    k.writeConfig("icon", "kwickos-menubar");
    k.writeConfig("showAppsByName", "true");
}

var gapL = top.addWidget("org.kde.plasma.marginsseparator");
gapL.currentConfigGroup = ["General"];
gapL.writeConfig("margin", "6");

if (knownWidgetTypes.indexOf("org.kwickos.appname") >= 0) {
    top.addWidget("org.kwickos.appname");
}
top.addWidget("org.kde.plasma.appmenu");
top.addWidget("org.kde.plasma.panelspacer");

var sep1 = top.addWidget("org.kde.plasma.marginsseparator");
sep1.currentConfigGroup = ["General"];
sep1.writeConfig("margin", "8");
var tray = top.addWidget("org.kde.plasma.systemtray");
tray.currentConfigGroup = [];
var trayInner = desktopById(tray.readConfig("SystrayContainmentId"));
if (trayInner) {
    trayInner.currentConfigGroup = ["General"];
    trayInner.writeConfig("iconSpacing", "3");
}
if (trayInner) {
    var asList = function (v) {
        if (!v) { return []; }
        if (typeof v === "string") { return v.split(",").filter(function (s) { return s.length > 0; }); }
        return Array.prototype.slice.call(v);
    };
    var outOfTray = ["org.kde.plasma.notifications", "org.kde.plasma.networkmanagement", "org.kde.plasma.bluetooth"];
    if (knownWidgetTypes.indexOf("org.kwickos.controlcenter") >= 0) {
        outOfTray.push("org.kde.plasma.volume", "org.kde.plasma.brightness");
    }
    if (knownWidgetTypes.indexOf("org.kwickos.battery") >= 0) {
        outOfTray.push("org.kde.plasma.battery");
    }
    trayInner.currentConfigGroup = ["General"];
    var known = asList(trayInner.readConfig("knownItems", []));
    outOfTray.forEach(function (s) { if (known.indexOf(s) < 0) { known.push(s); } });
    trayInner.writeConfig("knownItems", known);
    trayInner.writeConfig("extraItems", asList(trayInner.readConfig("extraItems", [])).filter(function (s) { return outOfTray.indexOf(s) < 0; }));
    var hidden = asList(trayInner.readConfig("hiddenItems", []));
    ["org.kde.plasma.networkmanagement", "org.kde.plasma.bluetooth"].forEach(function (s) { if (hidden.indexOf(s) < 0) { hidden.push(s); } });
    if (knownWidgetTypes.indexOf("org.kwickos.controlcenter") >= 0) {
        ["org.kde.plasma.volume", "org.kde.plasma.brightness"].forEach(function (s) { if (hidden.indexOf(s) < 0) { hidden.push(s); } });
    }
    trayInner.writeConfig("hiddenItems", hidden);
}
if (!hideDock && knownWidgetTypes.indexOf("org.kwickos.battery") >= 0) {
    top.addWidget("org.kwickos.battery");
}
top.addWidget("org.kde.plasma.notifications");
var sep3 = top.addWidget("org.kde.plasma.marginsseparator");
sep3.currentConfigGroup = ["General"];
sep3.writeConfig("margin", "6");
if (knownWidgetTypes.indexOf("org.kwickos.spotlight") >= 0) {
    top.addWidget("org.kwickos.spotlight");
    var sep5 = top.addWidget("org.kde.plasma.marginsseparator");
    sep5.currentConfigGroup = ["General"];
    sep5.writeConfig("margin", "2");
}
if (knownWidgetTypes.indexOf("org.kwickos.controlcenter") >= 0) {
    top.addWidget("org.kwickos.controlcenter");
    var sep4 = top.addWidget("org.kde.plasma.marginsseparator");
    sep4.currentConfigGroup = ["General"];
    sep4.writeConfig("margin", "6");
}
if (hideDock && knownWidgetTypes.indexOf("org.kwickos.battery") >= 0) {
    top.addWidget("org.kwickos.battery");
    var sepB = top.addWidget("org.kde.plasma.marginsseparator");
    sepB.currentConfigGroup = ["General"];
    sepB.writeConfig("margin", "4");
}

if (knownWidgetTypes.indexOf("org.kwickos.clock") >= 0) {
    top.addWidget("org.kwickos.clock");
} else {
    var clk = top.addWidget("org.kde.plasma.digitalclock");
    clk.currentConfigGroup = ["Appearance"];
    clk.writeConfig("showDate", "true");
    clk.writeConfig("dateFormat", "custom");
    clk.writeConfig("customDateFormat", "ddd MMM d");
    clk.writeConfig("dateDisplayFormat", "BesideTime");
    clk.writeConfig("use24hFormat", 0);
    clk.writeConfig("showSeconds", "false");
    clk.writeConfig("fontFamily", "Inter");
    clk.writeConfig("fontWeight", "500");
    clk.writeConfig("fontSize", "9");
    clk.writeConfig("autoFontAndSize", "false");
}

var sep2 = top.addWidget("org.kde.plasma.marginsseparator");
sep2.currentConfigGroup = ["General"];
sep2.writeConfig("margin", "12");

if (!hideDock) {
    var hasKwickDock = knownWidgetTypes.indexOf("org.kwickos.dock") >= 0;
    var dockGap = hasKwickDock && dockCfg.floating !== "off" ? 8 : 0;
    var dock = new Panel;
    dock.location = dockCfg.position;
    dock.height = parseInt(dockCfg.iconSize, 10) + 24 + dockGap;
    dock.alignment = "center";
    dock.lengthMode = "fit";
    dock.floating = !hasKwickDock && dockCfg.floating !== "off";
    dock.hiding = dockCfg.autohide === "on" ? "autohide" : "none";
    dock.opacity = "translucent";

    if (hasKwickDock) {
        var kd = dock.addWidget("org.kwickos.dock");
        kd.currentConfigGroup = ["General"];
        kd.writeConfig("floatGap", String(dockGap));
        kd.writeConfig("launchers", launchers);
        kd.writeConfig("magnify", dockCfg.magnify === "off" ? "false" : "true");
    } else {
        var t = dock.addWidget("org.kde.plasma.icontasks");
        t.currentConfigGroup = ["General"];
        t.writeConfig("launchers", launchers);
        t.writeConfig("showOnlyCurrentDesktop", "false");
        t.writeConfig("iconSpacing", "2");
        t.writeConfig("indicateAudioStreams", "true");
        t.writeConfig("showToolTips", "true");
        t.writeConfig("groupingStrategy", "0");
        t.writeConfig("middleClickAction", "None");
        t.writeConfig("maxStripes", "1");
        var dm = dock.addWidget("org.kde.plasma.marginsseparator");
        dm.currentConfigGroup = ["General"];
        dm.writeConfig("margin", "8");
        dock.addWidget("org.kde.plasma.trash");
    }
}
