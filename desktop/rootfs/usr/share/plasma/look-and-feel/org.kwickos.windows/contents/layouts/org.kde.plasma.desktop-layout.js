var desktopsArray = desktopsForActivity(currentActivity());
for (var j = 0; j < desktopsArray.length; j++) {
    var d = desktopsArray[j];
    d.wallpaperPlugin = "org.kde.image";
    d.currentConfigGroup = ["Wallpaper", "org.kde.image", "General"];
    d.writeConfig("Image", "file:///usr/share/wallpapers/KwickFluent/");
    d.writeConfig("FillMode", "2");
}
panels().forEach(function (p) { p.remove(); });
var hideDock = typeof KWICK_TABLET_HIDE_DOCK !== "undefined" && KWICK_TABLET_HIDE_DOCK;
if (!hideDock) {
    var launchers = [
        "applications:org.kde.dolphin.desktop", "applications:firefox-esr.desktop",
        "applications:org.kde.konsole.desktop", "applications:org.kde.kate.desktop",
        "applications:kwick-store.desktop", "applications:steam.desktop",
        "applications:kwick-settings.desktop"
    ].join(",");
    var fluent = knownWidgetTypes.indexOf("org.kwickos.start") >= 0;

    var p = new Panel;
    p.location = "bottom";
    p.height = 48;
    p.floating = false;
    p.hiding = "none";
    p.opacity = "translucent";

    var gap = function (px) {
        var g = p.addWidget("org.kde.plasma.marginsseparator");
        g.currentConfigGroup = ["General"];
        g.writeConfig("margin", String(px));
    };

    var button = function (icon, title, command) {
        var b = p.addWidget("org.kwickos.taskbutton");
        b.currentConfigGroup = ["General"];
        b.writeConfig("icon", icon);
        b.writeConfig("title", title);
        b.writeConfig("command", command);
    };

    var lead = p.addWidget("org.kde.plasma.panelspacer");
    lead.currentConfigGroup = ["General"];
    lead.writeConfig("expanding", "false");
    lead.writeConfig("length", fluent ? "176" : "260");
    p.addWidget("org.kde.plasma.panelspacer");

    if (fluent) {
        var start = p.addWidget("org.kwickos.start");
        start.globalShortcut = "Alt+F1";
        button("kwick-search-taskbar-symbolic", "Search","kwick-search");
        button("kwick-taskview", "Overview", "qdbus6 org.kde.kglobalaccel /component/kwin org.kde.kglobalaccel.Component.invokeShortcut Overview");
    } else {
        var k = p.addWidget("org.kde.plasma.kickoff");
        k.currentConfigGroup = ["General"];
        k.writeConfig("icon", "kwick-start-fluent");
        gap(4);
        ["kwick-search", "kwick-taskview"].forEach(function (name) {
            var w = p.addWidget("org.kde.plasma.icon");
            w.currentConfigGroup = ["General"];
            w.writeConfig("url", "file:///usr/share/applications/" + name + ".desktop");
        });
        gap(4);
    }

    var t = p.addWidget("org.kde.plasma.icontasks");
    t.currentConfigGroup = ["General"];
    t.writeConfig("launchers", launchers);
    t.writeConfig("showOnlyCurrentDesktop", "false");
    t.writeConfig("iconSpacing", "0");
    t.writeConfig("maxStripes", "1");

    p.addWidget("org.kde.plasma.panelspacer");

    var tray = p.addWidget("org.kde.plasma.systemtray");
    tray.currentConfigGroup = [];
    var trayInner = desktopById(tray.readConfig("SystrayContainmentId"));
    if (trayInner) {
        var asList = function (v) {
            if (!v) { return []; }
            if (typeof v === "string") { return v.split(",").filter(function (s) { return s.length > 0; }); }
            return Array.prototype.slice.call(v);
        };
        var outOfTray = ["org.kde.plasma.networkmanagement", "org.kde.plasma.bluetooth"];
        trayInner.currentConfigGroup = ["General"];
        var known = asList(trayInner.readConfig("knownItems", []));
        outOfTray.forEach(function (s) { if (known.indexOf(s) < 0) { known.push(s); } });
        trayInner.writeConfig("knownItems", known);
        trayInner.writeConfig("extraItems", asList(trayInner.readConfig("extraItems", [])).filter(function (s) { return outOfTray.indexOf(s) < 0; }));
    }

    if (fluent) {
        if (trayInner) {
            trayInner.currentConfigGroup = ["General"];
            trayInner.writeConfig("iconSpacing", "1");
            trayInner.writeConfig("hiddenItems", [
                "org.kde.plasma.volume", "org.kde.plasma.battery", "org.kde.plasma.networkmanagement",
                "org.kde.plasma.bluetooth", "org.kde.plasma.brightness", "org.kde.plasma.notifications",
                "org.kde.plasma.mediacontroller", "org.kde.plasma.clipboard", "org.kwickos.vpn"
            ]);
        }
        p.addWidget("org.kwickos.quicksettings");
        p.addWidget("org.kwickos.notificationcenter");
    } else {
        if (trayInner) {
            trayInner.currentConfigGroup = ["General"];
            trayInner.writeConfig("hiddenItems", ["org.kde.plasma.networkmanagement", "org.kde.plasma.bluetooth"]);
        }
        gap(8);
        var c = p.addWidget("org.kde.plasma.digitalclock");
        c.currentConfigGroup = ["Appearance"];
        c.writeConfig("showDate", "true");
        c.writeConfig("dateFormat", "custom");
        c.writeConfig("customDateFormat", "M/d/yyyy");
        c.writeConfig("dateDisplayFormat", "BelowTime");
        c.writeConfig("use24hFormat", 0);
        c.writeConfig("showSeconds", "false");
        c.writeConfig("fontFamily", "Selawik");
        c.writeConfig("fontWeight", "400");
        c.writeConfig("fontSize", "9");
        c.writeConfig("autoFontAndSize", "false");
        gap(8);
    }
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

    var topEdgeL = top.addWidget("org.kde.plasma.marginsseparator");
    topEdgeL.currentConfigGroup = ["General"];
    topEdgeL.writeConfig("margin", "10");

    if (knownWidgetTypes.indexOf("org.kwickos.notificationcenter") >= 0) {
        top.addWidget("org.kwickos.notificationcenter");
    } else if (knownWidgetTypes.indexOf("org.kwickos.clock") >= 0) {
        top.addWidget("org.kwickos.clock");
    } else {
        var topClk = top.addWidget("org.kde.plasma.digitalclock");
        topClk.currentConfigGroup = ["Appearance"];
        topClk.writeConfig("showDate", phoneScreen ? "false" : "true");
        topClk.writeConfig("dateFormat", "custom");
        topClk.writeConfig("customDateFormat", "ddd MMM d");
        topClk.writeConfig("dateDisplayFormat", "BesideTime");
        topClk.writeConfig("use24hFormat", 0);
        topClk.writeConfig("showSeconds", "false");
        topClk.writeConfig("fontFamily", "Selawik");
        topClk.writeConfig("fontWeight", "500");
        topClk.writeConfig("fontSize", "9");
        topClk.writeConfig("autoFontAndSize", "false");
    }

    top.addWidget("org.kde.plasma.panelspacer");

    if (!phoneScreen) {
        var topTray = top.addWidget("org.kde.plasma.systemtray");
        topTray.currentConfigGroup = [];
        var topTrayInner = desktopById(topTray.readConfig("SystrayContainmentId"));
        if (topTrayInner && (knownWidgetTypes.indexOf("org.kwickos.quicksettings") >= 0 || knownWidgetTypes.indexOf("org.kwickos.controlcenter") >= 0)) {
            topTrayInner.currentConfigGroup = ["General"];
            topTrayInner.writeConfig("iconSpacing", "2");
            topTrayInner.writeConfig("hiddenItems", [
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

    var topEdgeR = top.addWidget("org.kde.plasma.marginsseparator");
    topEdgeR.currentConfigGroup = ["General"];
    topEdgeR.writeConfig("margin", "10");
}
