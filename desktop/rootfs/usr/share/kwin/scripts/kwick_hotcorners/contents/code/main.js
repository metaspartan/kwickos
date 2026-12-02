String(readConfig("Search", "")).split(",").forEach(function (c) {
    var n = parseInt(c, 10);
    if (n >= 0 && n < 9) {
        registerScreenEdge(n, function () {
            callDBus("org.kde.kglobalaccel", "/component/kwick_spotlight", "org.kde.kglobalaccel.Component", "invokeShortcut", "toggle");
        });
    }
});
String(readConfig("Apps", "")).split(",").forEach(function (c) {
    var n = parseInt(c, 10);
    if (n >= 0 && n < 9) {
        registerScreenEdge(n, function () {
            callDBus("org.kwickos.Apps", "/Apps", "org.kwickos.Apps", "Toggle");
        });
    }
});
