// Umodo probe, a GNOME Shell extension (research, 2026-12-13). Installed by
// hand (gnome-extensions install), never uploaded: what Umodo's GNOME
// adapter would do. It only answers over D-Bus; Umodo keeps all logic and
// drawing, the extension only does what nothing outside the shell may do.

import Clutter from 'gi://Clutter';
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import Meta from 'gi://Meta';
import Shell from 'gi://Shell';
import St from 'gi://St';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';

const IFACE = `<node>
  <interface name="app.umodo.Probe1">
    <method name="GetPointer">
      <arg type="i" direction="out" name="x"/>
      <arg type="i" direction="out" name="y"/>
    </method>
    <method name="GetFocus"><arg type="s" direction="out" name="json"/></method>
    <method name="ListWindows"><arg type="s" direction="out" name="json"/></method>
    <method name="CenterFocused"><arg type="s" direction="out" name="json"/></method>
    <method name="ShowPicture">
      <arg type="s" direction="in" name="path"/>
      <arg type="i" direction="in" name="width"/>
      <arg type="i" direction="in" name="height"/>
      <arg type="b" direction="in" name="grab"/>
    </method>
    <method name="HidePicture"/>
    <method name="TypeText">
      <arg type="s" direction="in" name="text"/>
      <arg type="s" direction="out" name="note"/>
    </method>
    <signal name="FocusChanged"><arg type="s" name="json"/></signal>
    <signal name="PictureKey"><arg type="s" name="key"/></signal>
    <signal name="PictureClick"><arg type="s" name="where"/></signal>
  </interface>
</node>`;

function info(w) {
    if (!w)
        return null;
    const r = w.get_frame_rect();
    const app = Shell.WindowTracker.get_default().get_window_app(w);
    return {
        title: w.get_title(),
        wmClass: w.get_wm_class(),
        app: app ? app.get_id() : null,
        pid: w.get_pid(),
        x: r.x, y: r.y, width: r.width, height: r.height,
    };
}

class Service {
    constructor(ext) {
        this._ext = ext;
    }

    GetPointer() {
        const [x, y] = global.get_pointer();
        return [x, y];
    }

    GetFocus() {
        return JSON.stringify(info(global.display.focus_window));
    }

    ListWindows() {
        const list = global.display.get_tab_list(Meta.TabList.NORMAL_ALL, null);
        return JSON.stringify(list.map(info));
    }

    CenterFocused() {
        const w = global.display.focus_window;
        if (!w)
            return 'null';
        const area = w.get_work_area_current_monitor();
        const r = w.get_frame_rect();
        w.move_frame(true, area.x + Math.round((area.width - r.width) / 2), area.y + Math.round((area.height - r.height) / 2));
        return JSON.stringify(info(w));
    }

    ShowPicture(path, width, height, grab) {
        this._ext.showPicture(path, width, height, grab);
    }

    HidePicture() {
        this._ext.hidePicture();
    }

    TypeText(text) {
        return this._ext.typeText(text);
    }
}

export default class UmodoProbe extends Extension {
    enable() {
        this._dbus = Gio.DBusExportedObject.wrapJSObject(IFACE, new Service(this));
        this._dbus.export(Gio.DBus.session, '/app/umodo/Probe');
        this._ownerId = Gio.bus_own_name_on_connection(Gio.DBus.session, 'app.umodo.Probe', Gio.BusNameOwnerFlags.NONE, null, null);
        this._focusId = global.display.connect('notify::focus-window', () => {
            this._emit('FocusChanged', JSON.stringify(info(global.display.focus_window)));
        });
        this._picture = null;
        this._grab = null;
        this._keyboard = null;
    }

    disable() {
        this.hidePicture();
        if (this._focusId) {
            global.display.disconnect(this._focusId);
            this._focusId = 0;
        }
        if (this._ownerId) {
            Gio.bus_unown_name(this._ownerId);
            this._ownerId = 0;
        }
        if (this._dbus) {
            this._dbus.unexport();
            this._dbus = null;
        }
        this._keyboard = null;
    }

    _emit(name, text) {
        this._dbus?.emit_signal(name, new GLib.Variant('(s)', [text]));
    }

    // A picture at the pointer, above every window, drawn by the shell. With
    // `grab`, the shell takes the keyboard while it is shown, the way its own
    // menus do: the app keeps its focus and gets the keys back afterwards.
    showPicture(path, width, height, grab) {
        this.hidePicture();
        const [px, py] = global.get_pointer();
        const monitor = Main.layoutManager.monitors[global.display.get_current_monitor()];
        const x = Math.max(monitor.x, Math.min(px, monitor.x + monitor.width - width));
        const y = Math.max(monitor.y, Math.min(py, monitor.y + monitor.height - height));
        const uri = GLib.filename_to_uri(path, null);
        this._picture = new St.Widget({
            reactive: true,
            can_focus: true,
            width,
            height,
            style: `background-image: url("${uri}"); background-size: ${width}px ${height}px;`,
        });
        this._picture.set_position(x, y);
        Main.layoutManager.addTopChrome(this._picture);
        this._picture.connect('button-press-event', (_actor, event) => {
            const [ex, ey] = event.get_coords();
            this._emit('PictureClick', `${Math.round(ex - x)},${Math.round(ey - y)}`);
            return Clutter.EVENT_STOP;
        });
        this._picture.connect('key-press-event', (_actor, event) => {
            const sym = event.get_key_symbol();
            this._emit('PictureKey', Clutter.keyval_name(sym) ?? `${sym}`);
            if (sym === Clutter.KEY_Escape)
                this.hidePicture();
            return Clutter.EVENT_STOP;
        });
        if (grab) {
            this._grab = Main.pushModal(this._picture, {actionMode: Shell.ActionMode.POPUP});
            this._picture.grab_key_focus();
        }
    }

    hidePicture() {
        if (this._grab) {
            Main.popModal(this._grab);
            this._grab = null;
        }
        if (this._picture) {
            this._picture.destroy();
            this._picture = null;
        }
    }

    // Types any character: the shell's virtual keyboard sends key symbols,
    // not keys of the user's layout. Whether characters missing from the
    // layout come through is what this probe is for.
    typeText(text) {
        if (!this._keyboard) {
            const seat = Clutter.get_default_backend().get_default_seat();
            this._keyboard = seat.create_virtual_device(Clutter.InputDeviceType.KEYBOARD_DEVICE);
        }
        for (const ch of text) {
            const keyval = ch === '\n' ? Clutter.KEY_Return : Clutter.unicode_to_keysym(ch.codePointAt(0));
            this._keyboard.notify_keyval(GLib.get_monotonic_time(), keyval, Clutter.KeyState.PRESSED);
            this._keyboard.notify_keyval(GLib.get_monotonic_time(), keyval, Clutter.KeyState.RELEASED);
        }
        return 'sent as key symbols; compare the text field with what was asked';
    }
}
