// Daylight Screen Time Tracker - KWin 6.8.3 Wayland Integration Script
(function() {
    var lastWindow = null;
    var currentCaptionHandler = null;

    function sanitize(val) {
        if (val === undefined || val === null) return "";
        return String(val);
    }

    function emitWindow(w) {
        if (!w) return;

        var desktopFile = sanitize(w.desktopFileName);
        var resClass = sanitize(w.resourceClass);
        var caption = sanitize(w.caption);
        var pid = 0;
        try {
            if (w.pid !== undefined && w.pid !== null) {
                pid = parseInt(w.pid, 10) || 0;
            }
        } catch (e) {}

        if (!desktopFile && resClass) {
            desktopFile = resClass;
        }

        callDBus(
            "org.daylight.Tracker",
            "/org/daylight/Tracker",
            "org.daylight.Tracker",
            "WindowChanged",
            desktopFile,
            resClass,
            caption,
            pid,
            function(ack) {}
        );
    }

    function onActiveWindowChanged(w) {
        if (currentCaptionHandler && lastWindow) {
            try {
                lastWindow.captionChanged.disconnect(currentCaptionHandler);
            } catch (e) {}
            currentCaptionHandler = null;
        }

        lastWindow = w;

        if (w) {
            emitWindow(w);
            currentCaptionHandler = function() {
                emitWindow(w);
            };
            try {
                w.captionChanged.connect(currentCaptionHandler);
            } catch (e) {}
        }
    }

    workspace.windowActivated.connect(onActiveWindowChanged);

    if (workspace.activeWindow) {
        onActiveWindowChanged(workspace.activeWindow);
    }
})();
