// Umodo's part inside GNOME Shell. GNOME gives programs no windows above all others, doesn't say which window is in front or
// where the mouse is, and keeps the clipboard for the program in front; the shell has all of that. The logic and the drawing
// stay in Umodo: this only passes things on.

import Clutter from 'gi://Clutter';
import Cogl from 'gi://Cogl';
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import Meta from 'gi://Meta';
import St from 'gi://St';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import {getInputSourceManager} from 'resource:///org/gnome/shell/ui/status/keyboard.js';
import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';

const IFACE = `<node><interface name="app.umodo.Desk2">
  <method name="Look"><arg type="s" direction="out"/></method>
  <method name="Windows"><arg type="s" direction="out"/></method>
  <method name="Act"><arg type="s" direction="in"/><arg type="s" direction="in"/>
    <arg type="i" direction="in"/><arg type="i" direction="in"/><arg type="i" direction="in"/><arg type="i" direction="in"/>
    <arg type="b" direction="out"/></method>
  <method name="Show"><arg type="i" direction="in"/><arg type="s" direction="in"/><arg type="i" direction="in"/><arg type="i" direction="in"/>
    <arg type="i" direction="in"/><arg type="i" direction="in"/><arg type="i" direction="in"/></method>
  <method name="Hide"><arg type="i" direction="in"/></method>
  <method name="Kinds"><arg type="as" direction="out"/></method>
  <method name="Read"><arg type="s" direction="in"/><arg type="s" direction="in"/></method>
  <method name="Copy"><arg type="s" direction="in"/><arg type="s" direction="in"/></method>
  <signal name="Pointer"><arg type="i"/><arg type="s"/><arg type="d"/><arg type="d"/><arg type="i"/></signal>
  <signal name="Front"><arg type="s"/></signal>
  <signal name="Copied"/>
</interface></node>`;

const CLIPBOARD = Meta.SelectionType.SELECTION_CLIPBOARD;

export default class Umodo extends Extension {
    enable() {
        this._pictures = new Map();
        this._dbus = Gio.DBusExportedObject.wrapJSObject(IFACE, this);
        this._dbus.export(Gio.DBus.session, '/app/umodo/Desk');
        this._name = Gio.bus_own_name_on_connection(Gio.DBus.session, 'app.umodo.Desk', Gio.BusNameOwnerFlags.NONE, null, null);
        this._selection = global.display.get_selection();
        this._copied = this._selection.connect('owner-changed', (_, type) => {
            if (type === CLIPBOARD)
                this._dbus.emit_signal('Copied', null);
        });
        this._focus = global.display.connect('notify::focus-window', () => this._follow());
        this._follow();
    }

    disable() {
        for (const id of [...this._pictures.keys()])
            this.Hide(id);
        this._selection.disconnect(this._copied);
        global.display.disconnect(this._focus);
        this._followed?.disconnect(this._title);
        this._followed = null;
        Gio.bus_unown_name(this._name);
        this._dbus.unexport();
        this._dbus = null;
    }

    _of(w) {
        const r = w.get_frame_rect();
        return {id: `${w.get_id()}`, title: w.get_title() ?? '', class: w.get_wm_class() ?? '', pid: w.get_pid(), rect: [r.x, r.y, r.x + r.width, r.y + r.height], minimized: w.minimized};
    }

    // Tells which window is in front, now and whenever its title changes.
    _follow() {
        this._followed?.disconnect(this._title);
        const w = global.display.focus_window;
        this._followed = w;
        if (!w)
            return;
        this._title = w.connect('notify::title', () => this._tell());
        this._tell();
    }

    _tell() {
        const w = global.display.focus_window;
        if (w)
            this._dbus.emit_signal('Front', new GLib.Variant('(s)', [JSON.stringify(this._of(w))]));
    }

    _all() {
        // The one that was used last comes first.
        return global.display.get_tab_list(Meta.TabList.NORMAL_ALL, null);
    }

    // The pointer, what is free on its screen, which keyboard layout is on, and the window in front.
    Look() {
        const [x, y] = global.get_pointer();
        const area = Main.layoutManager.getWorkAreaForMonitor(global.display.get_current_monitor());
        const w = global.display.focus_window;
        return JSON.stringify({
            pointer: [x, y],
            area: [area.x, area.y, area.x + area.width, area.y + area.height],
            layout: getInputSourceManager().currentSource?.index ?? 0,
            window: w ? this._of(w) : null,
        });
    }

    Windows() {
        return JSON.stringify(this._all().map(w => this._of(w)));
    }

    Act(id, what, left, top, right, bottom) {
        const w = this._all().find(x => `${x.get_id()}` === id);
        if (!w)
            return false;
        const now = global.get_current_time();
        // GNOME 49 took the directions away, and does both.
        const both = Meta.MaximizeFlags?.BOTH;
        const restore = () => w.get_maximize_flags ? w.unmaximize() : w.unmaximize(both);
        if (what === 'focus')
            w.activate(now);
        else if (what === 'close')
            w.delete(now);
        else if (what === 'minimize')
            w.minimize();
        else if (what === 'maximize')
            w.get_maximize_flags ? w.maximize() : w.maximize(both);
        else if (what === 'restore')
            w.minimized ? w.unminimize() : restore();
        else if (what === 'top')
            w.is_above() ? w.unmake_above() : w.make_above();
        else if (what === 'place') {
            restore();
            w.move_resize_frame(false, left, top, right - left, bottom - top);
        }
        return true;
    }

    // Shows a picture (premultiplied blue, green, red, alpha), and answers once it is on the screen.
    ShowAsync([id, path, x, y, width, height, scale], invocation) {
        const [, bytes] = GLib.file_get_contents(path);
        const content = St.ImageContent.new_with_preferred_size(width, height);
        content.set_bytes(global.stage.context.get_backend().get_cogl_context(), bytes, Cogl.PixelFormat.BGRA_8888_PRE, width, height, width * 4);
        let p = this._pictures.get(id);
        if (!p) {
            p = new Clutter.Actor({reactive: true});
            const tell = (what, n = () => 0) => (actor, event) => {
                const [ex, ey] = event.get_coords();
                this._dbus.emit_signal('Pointer', new GLib.Variant('(isddi)', [id, what, (ex - actor.x) * actor.umodoScale, (ey - actor.y) * actor.umodoScale, n(event)]));
                return Clutter.EVENT_STOP;
            };
            const turned = event => ({[Clutter.ScrollDirection.UP]: 1, [Clutter.ScrollDirection.DOWN]: -1})[event.get_scroll_direction()] ?? 0;
            p.connect('motion-event', tell('move'));
            p.connect('enter-event', tell('move'));
            p.connect('leave-event', tell('leave'));
            p.connect('button-press-event', tell('down', e => e.get_button()));
            p.connect('button-release-event', tell('up', e => e.get_button()));
            p.connect('scroll-event', tell('wheel', turned));
            Main.layoutManager.addTopChrome(p);
            this._pictures.set(id, p);
        }
        p.umodoScale = scale;
        p.set_position(x, y);
        p.set_size(width / scale, height / scale);
        p.set_content(content);
        const after = global.stage.connect('after-paint', () => {
            global.stage.disconnect(after);
            invocation.return_value(null);
        });
        p.queue_redraw();
    }

    Hide(id) {
        this._pictures.get(id)?.destroy();
        this._pictures.delete(id);
    }

    Kinds() {
        return this._selection.get_mimetypes(CLIPBOARD);
    }

    // Writes what is on the clipboard into a file.
    ReadAsync([kind, path], invocation) {
        const file = Gio.File.new_for_path(path).replace(null, false, Gio.FileCreateFlags.PRIVATE, null);
        this._selection.transfer_async(CLIPBOARD, kind, -1, file, null, (s, result) => {
            try {
                s.transfer_finish(result);
                file.close(null);
                invocation.return_value(null);
            } catch (e) {
                invocation.return_dbus_error('app.umodo.Error', `${e}`);
            }
        });
    }

    Copy(kind, path) {
        if (!kind) {
            const own = this._own;
            if (own)
                this._selection.unset_owner(CLIPBOARD, own);
            return;
        }
        const [, bytes] = GLib.file_get_contents(path);
        this._own = Meta.SelectionSourceMemory.new(kind, GLib.Bytes.new(bytes));
        this._selection.set_owner(CLIPBOARD, this._own);
    }
}
