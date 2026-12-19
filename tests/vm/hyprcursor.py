"""hyprcursor.py THEME…: what Hyprland's own library finds in each cursor theme, and how many pictures."""
import ctypes
import sys

lib = ctypes.CDLL("libhyprcursor.so.0")


class Style(ctypes.Structure):
    _fields_ = [("size", ctypes.c_uint)]


class Picture(ctypes.Structure):
    _fields_ = [("surface", ctypes.c_void_p), ("size", ctypes.c_int), ("delay", ctypes.c_int),
                ("x", ctypes.c_int), ("y", ctypes.c_int)]


lib.hyprcursor_manager_create.restype = ctypes.c_void_p
lib.hyprcursor_manager_create.argtypes = [ctypes.c_char_p]
lib.hyprcursor_manager_valid.argtypes = [ctypes.c_void_p]
lib.hyprcursor_load_theme_style.argtypes = [ctypes.c_void_p, Style]
lib.hyprcursor_get_cursor_image_data.restype = ctypes.POINTER(ctypes.POINTER(Picture))
lib.hyprcursor_get_cursor_image_data.argtypes = [ctypes.c_void_p, ctypes.c_char_p, Style, ctypes.POINTER(ctypes.c_int)]


def found(theme):
    manager = lib.hyprcursor_manager_create(theme.encode())
    if not manager or not lib.hyprcursor_manager_valid(manager) or not lib.hyprcursor_load_theme_style(manager, Style(48)):
        return f"{theme}: none"
    said = []
    for shape in ("left_ptr", "default", "wait"):
        count = ctypes.c_int(0)
        if lib.hyprcursor_get_cursor_image_data(manager, shape.encode(), Style(48), ctypes.byref(count)) and count.value:
            said.append(shape if count.value == 1 else f"{shape} {count.value}")
    return ", ".join(said)


print("; ".join(map(found, sys.argv[1:])))
