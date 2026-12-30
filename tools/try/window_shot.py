"""Takes a picture of a program's windows without bringing them to the front: window_shot.py <pid or part of a title> <out.png>

With several windows, the others are saved as out-2.png and so on."""
import ctypes, sys
from ctypes import wintypes as w
from PIL import Image

u, g = ctypes.windll.user32, ctypes.windll.gdi32
u.SetProcessDpiAwarenessContext(ctypes.c_void_p(-4))
for f, r, a in [(u.GetWindowDC, w.HDC, [w.HWND]), (g.CreateCompatibleDC, w.HDC, [w.HDC]), (g.CreateCompatibleBitmap, w.HBITMAP, [w.HDC, ctypes.c_int, ctypes.c_int]), (g.SelectObject, w.HGDIOBJ, [w.HDC, w.HGDIOBJ]), (u.PrintWindow, w.BOOL, [w.HWND, w.HDC, w.UINT]), (g.DeleteObject, w.BOOL, [w.HGDIOBJ]), (g.DeleteDC, w.BOOL, [w.HDC]), (u.ReleaseDC, ctypes.c_int, [w.HWND, w.HDC]), (g.GetDIBits, ctypes.c_int, [w.HDC, w.HBITMAP, w.UINT, w.UINT, ctypes.c_void_p, ctypes.c_void_p, w.UINT])]:
    f.restype, f.argtypes = r, a


class Head(ctypes.Structure):
    _fields_ = [("size", w.DWORD), ("w", w.LONG), ("h", w.LONG), ("planes", w.WORD), ("bits", w.WORD), ("c", w.DWORD), ("image", w.DWORD), ("x", w.LONG), ("y", w.LONG), ("used", w.DWORD), ("important", w.DWORD)]


def windows(of):
    out = []

    def each(h, _):
        pid, title = w.DWORD(), ctypes.create_unicode_buffer(300)
        u.GetWindowThreadProcessId(h, ctypes.byref(pid))
        u.GetWindowTextW(h, title, 300)
        if u.IsWindowVisible(h) and (str(pid.value) == of or (not of.isdigit() and of in title.value)):
            out.append((h, title.value))
        return True

    u.EnumWindows(ctypes.WINFUNCTYPE(w.BOOL, w.HWND, w.LPARAM)(each), 0)
    return out


def shot(h):
    r = w.RECT()
    u.GetWindowRect(h, ctypes.byref(r))
    W, H = r.right - r.left, r.bottom - r.top
    if W < 2 or H < 2:
        return None
    dc = u.GetWindowDC(h)
    mem = g.CreateCompatibleDC(dc)
    bmp = g.CreateCompatibleBitmap(dc, W, H)
    g.SelectObject(mem, bmp)
    u.PrintWindow(h, mem, 2)
    head = Head(40, W, -H, 1, 32, 0, 0, 0, 0, 0, 0)
    data = ctypes.create_string_buffer(W * H * 4)
    g.GetDIBits(mem, bmp, 0, H, data, ctypes.byref(head), 0)
    g.DeleteObject(bmp), g.DeleteDC(mem), u.ReleaseDC(h, dc)
    return Image.frombuffer("RGB", (W, H), data, "raw", "BGRX", 0, 1)


if __name__ == "__main__":
    n = 0
    for h, title in windows(sys.argv[1]):
        im = shot(h)
        if im is None:
            continue
        n += 1
        path = sys.argv[2] if n == 1 else sys.argv[2].replace(".png", f"-{n}.png")
        im.save(path)
        print(path, im.size, title)
