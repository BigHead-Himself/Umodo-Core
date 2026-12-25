// Umodo's part inside GNOME Shell. GNOME has no layer shell, so a program
// can't put a menu above other windows without taking the focus; the shell
// can. All logic and drawing stay in Umodo: this only shows its pictures.

import Clutter from 'gi://Clutter';
import Cogl from 'gi://Cogl';
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import St from 'gi://St';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import {getInputSourceManager} from 'resource:///org/gnome/shell/ui/status/keyboard.js';
import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';

const IFACE = `<node><interface name="app.umodo.Desk1">
  <method name="Look"><arg type="s" direction="out" name="json"/></method>
  <method name="Show">
    <arg type="s" direction="in" name="path"/>
    <arg type="i" direction="in" name="x"/>
    <arg type="i" direction="in" name="y"/>
    <arg type="i" direction="in" name="width"/>
    <arg type="i" direction="in" name="height"/>
  </method>
  <method name="Hide"/>
  <signal name="Pointer"><arg type="s" name="what"/><arg type="i" name="x"/><arg type="i" name="y"/></signal>
</interface></node>`;

export default class Umodo extends Extension {
    enable() {
        this._dbus = Gio.DBusExportedObject.wrapJSObject(IFACE, this);
        this._dbus.export(Gio.DBus.session, '/app/umodo/Desk');
        this._name = Gio.bus_own_name_on_connection(Gio.DBus.session, 'app.umodo.Desk', Gio.BusNameOwnerFlags.NONE, null, null);
    }

    disable() {
        this.Hide();
        Gio.bus_unown_name(this._name);
        this._dbus.unexport();
        this._dbus = null;
    }

    // The pointer, the work area of its screen, which keyboard layout is on, and the active window.
    Look() {
        const [x, y] = global.get_pointer();
        const area = Main.layoutManager.getWorkAreaForMonitor(global.display.get_current_monitor());
        const w = global.display.focus_window, r = w?.get_frame_rect();
        return JSON.stringify({
            pointer: [x, y],
            area: [area.x, area.y, area.x + area.width, area.y + area.height],
            layout: getInputSourceManager().currentSource?.index ?? 0,
            window: w ? {title: w.get_title() ?? '', class: w.get_wm_class() ?? '', pid: w.get_pid(), rect: [r.x, r.y, r.x + r.width, r.y + r.height]} : null,
        });
    }

    // Shows a picture (premultiplied blue, green, red, alpha), and answers once it is on the screen.
    ShowAsync([path, x, y, width, height], invocation) {
        const [, bytes] = GLib.file_get_contents(path);
        const content = St.ImageContent.new_with_preferred_size(width, height);
        content.set_bytes(global.stage.context.get_backend().get_cogl_context(), bytes, Cogl.PixelFormat.BGRA_8888_PRE, width, height, width * 4);
        if (!this._picture) {
            this._picture = new Clutter.Actor({reactive: true});
            for (const [signal, what] of [['motion-event', 'move'], ['button-release-event', 'click'], ['leave-event', 'out']]) {
                this._picture.connect(signal, (actor, event) => {
                    const [ex, ey] = event.get_coords();
                    this._dbus.emit_signal('Pointer', new GLib.Variant('(sii)', [what, Math.round(ex - actor.x), Math.round(ey - actor.y)]));
                    return Clutter.EVENT_STOP;
                });
            }
            Main.layoutManager.addTopChrome(this._picture);
        }
        this._picture.set_position(x, y);
        this._picture.set_size(width, height);
        this._picture.set_content(content);
        const id = global.stage.connect('after-paint', () => {
            global.stage.disconnect(id);
            invocation.return_value(null);
        });
        this._picture.queue_redraw();
    }

    Hide() {
        this._picture?.destroy();
        this._picture = null;
    }
}
