"""The view turns to what was built, handle to the side. Opens Blender's window for a few seconds, so only when nobody works on the Mac:
/Applications/Blender.app/Contents/MacOS/Blender --factory-startup --python bench/blender/view.py -- --ronin /tmp/ronin-view.sock"""
import bpy, importlib.util, pathlib, traceback
from mathutils import Quaternion, Vector
p = importlib.util.spec_from_file_location("bridge", pathlib.Path(__file__).resolve().parents[2] / "blender/bridge.py"); b = importlib.util.module_from_spec(p); p.loader.exec_module(b)
turn = [0]
def across(): return abs((Quaternion(b.stand()[2]) @ Vector((1, 0, 0))).x)
def go():
    try:
        turn[0] += 1
        if turn[0] == 1:
            [bpy.data.objects.remove(o) for o in list(bpy.data.objects) if o.type == "MESH"]; was = b.stand()
            with bpy.context.temp_override(window=bpy.context.window_manager.windows[0]):
                bpy.ops.mesh.primitive_cylinder_add(radius=.4, depth=1); bpy.context.object.data.materials.append(bpy.data.materials.new("m"))
                bpy.ops.curve.primitive_bezier_circle_add(location=(.45, 0, 0), rotation=(1.5708, 0, 0), radius=.28); bpy.context.object.data.bevel_depth = .05
            b.turn_to(was, {"x": 1}); return 1.5
        if turn[0] == 2:
            n = b.stand(); print("ok   " if across() > .85 and n[1] < 4 and n[4] == "MATERIAL" else "BAD  ", "the view turns to the mug, its handle to the side", n)
            r = b.view()[3]; r.view_rotation = Quaternion((0, 0, 1), 1.2) @ r.view_rotation; r.view_distance = 30; turn.append(tuple(r.view_rotation)); b.turn_to(b.stand(), {"x": 1}); return 1.5
        n = b.stand(); print("ok   " if n[1] < 4 and abs(sum(x * y for x, y in zip(n[2], turn[1]))) > .9999 else "BAD  ", "a view the user turned keeps its side", n)
    except Exception: traceback.print_exc()
    bpy.ops.wm.quit_blender()
bpy.app.timers.register(go, first_interval=1.5)
