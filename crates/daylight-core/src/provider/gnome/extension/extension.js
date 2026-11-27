import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import { Extension } from 'resource:///org/gnome/shell/extensions/extension.js';

const DBUS_NAME = 'org.daylight.Tracker';
const DBUS_PATH = '/org/daylight/Tracker';
const DBUS_IFACE = 'org.daylight.Tracker';

export default class DaylightBridgeExtension extends Extension {
    constructor(metadata) {
        super(metadata);
        this._focusSignalId = null;
        this._titleSignalId = null;
        this._lastWindow = null;
    }

    _emitWindow(win) {
        if (!win) return;

        const appId = win.get_gtk_application_id() || win.get_wm_class() || '';
        const wmClass = win.get_wm_class() || '';
        const title = win.get_title() || '';
        const pid = win.get_pid() || 0;

        try {
            Gio.DBus.session.call(
                DBUS_NAME,
                DBUS_PATH,
                DBUS_IFACE,
                'WindowChanged',
                new GLib.Variant('(sssi)', [appId, wmClass, title, pid]),
                null,
                Gio.DBusCallFlags.NONE,
                1000,
                null,
                null
            );
        } catch (_e) {
            // Tracker daemon may not be running yet; ignore silently
        }
    }

    _onFocusChanged() {
        if (this._titleSignalId !== null && this._lastWindow) {
            try {
                this._lastWindow.disconnect(this._titleSignalId);
            } catch (_e) {}
            this._titleSignalId = null;
        }

        const win = global.display.get_focus_window();
        this._lastWindow = win;

        if (win) {
            this._emitWindow(win);
            this._titleSignalId = win.connect('notify::title', () => {
                this._emitWindow(win);
            });
        }
    }

    enable() {
        this._focusSignalId = global.display.connect('notify::focus-window', () => {
            this._onFocusChanged();
        });
        this._onFocusChanged();
    }

    disable() {
        if (this._focusSignalId !== null) {
            global.display.disconnect(this._focusSignalId);
            this._focusSignalId = null;
        }
        if (this._titleSignalId !== null && this._lastWindow) {
            try {
                this._lastWindow.disconnect(this._titleSignalId);
            } catch (_e) {}
            this._titleSignalId = null;
        }
        this._lastWindow = null;
    }
}
