"""Ronin's hands inside Blender. Ronin starts Blender with this file; it listens on a socket only this user can open, runs what he builds in the open scene, and tells what really changed there.
What he sends is checked first: it can build and look, but it can't reach files, the internet, programs, or Blender's own settings. Saving, exporting and rendering go through Ronin, who asks."""
import ast, builtins, collections, colorsys, contextlib, ctypes, io, itertools, json, math, os, queue, random, re, socket, sys, threading, time, traceback
import bpy, bmesh, mathutils
from bpy_extras.object_utils import world_to_camera_view
from mathutils.bvhtree import BVHTree
from mathutils import Euler, Matrix, Quaternion, Vector

SOCK = sys.argv[sys.argv.index("--ronin") + 1]; LONG = int(sys.argv[sys.argv.index("--long") + 1]) if "--long" in sys.argv else 45
CAN = {"bpy": bpy, "bmesh": bmesh, "math": math, "mathutils": mathutils, "random": random, "colorsys": colorsys, "itertools": itertools, "collections": collections}
NOT = set("eval exec compile open getattr setattr delattr vars globals locals input breakpoint help type memoryview exit quit "
          "app utils path types msgbus wm script console text texts libraries preferences extensions file os sys io subprocess shutil socket builtins importlib handlers timers "
          "driver_add drivers driver_namespace expression register_class load load_new save save_as save_render save_as_mainfile open_mainfile write filepath filepath_raw directory "
          "ptcache fluid export_scene import_scene export_mesh import_mesh export_anim import_anim render_output sound sounds as_module as_string alembic_export alembic_import usd_export usd_import "
          "obj_export obj_import stl_export stl_import ply_export ply_import gltf collada_import collada_export asset assets link append".split())
OPS_NOT = {"render", "image", "outliner", "screen", "workspace", "sequencer", "wm", "script", "text", "console", "file", "preferences", "export_scene", "import_scene", "import_curve", "import_image", "clip", "sound", "cachefile", "paint", "ed", "extensions", "asset", "buttons", "scene_export", "node_export"}
MEMO = {"append", "link", "type"}   # lists, collections and "what kind is it" need them; the ones for files are behind `wm`

class No(Exception): pass
class Tame(ast.NodeTransformer):
    """What this tool does itself is left out of the code instead of refusing all of it, and he is told."""
    def __init__(s): s.notes = []
    def visit_Assign(s, n):
        if any(isinstance(t, ast.Attribute) and t.attr == "filepath" and ast.unparse(t).endswith("render.filepath") for t in n.targets): s.notes.append("the line with render.filepath was left out: the path goes into `render`, not into the code"); return ast.copy_location(ast.Pass(), n)
        return s.generic_visit(n)
    def visit_Expr(s, n):
        if isinstance(n.value, ast.Call) and ast.unparse(n.value.func) in ("bpy.ops.render.render", "bpy.ops.wm.save_as_mainfile", "bpy.ops.wm.save_mainfile"): s.notes.append(f"{ast.unparse(n.value.func)} was left out: use `render` or `save` of this tool"); return ast.copy_location(ast.Pass(), n)
        return s.generic_visit(n)
    def visit_Constant(s, n):
        if n.value == "BLENDER_EEVEE_NEXT": n.value = "BLENDER_EEVEE"
        return n
def check(code):
    t = ast.parse(code); tame = Tame(); t = tame.visit(t)
    for n in ast.walk(t):
        line = getattr(n, "lineno", 0)
        if isinstance(n, (ast.Import, ast.ImportFrom)):
            for a in n.names:
                m = (n.module or "") if isinstance(n, ast.ImportFrom) else a.name
                if m.split(".")[0] not in CAN: raise No(f"line {line}: `{m}` can't be used here. There are {', '.join(sorted(CAN))}.")
                for p in m.split(".")[1:] + ([a.name] if isinstance(n, ast.ImportFrom) else []) + ([a.asname] if a.asname else []):
                    if p.startswith("_") or p in NOT - MEMO or p == "ops": raise No(f"line {line}: `{p}` can't be used here.")
        elif isinstance(n, ast.Attribute):
            if n.attr.startswith("_") or n.attr in NOT - MEMO: raise No(f"line {line}: `.{n.attr}` can't be used here. For files use the `save`, `open`, `export` and `render` of this tool.")
            if n.attr in OPS_NOT and isinstance(n.value, ast.Attribute) and n.value.attr == "ops": raise No(f"line {line}: bpy.ops.{n.attr} can't be used here. For files and pictures use the `save`, `open`, `export` and `render` of this tool.")
            # `ops` only as bpy.ops.<kind>.<name>, so that nobody keeps it under another name.
        elif isinstance(n, ast.Name) and (n.id.startswith("__") or n.id in NOT - {"text", "file", "path", "app", "asset", "assets", "link", "script", "sound", "sounds", "write", "directory", "load", "save", "os", "io"}): raise No(f"line {line}: `{n.id}` can't be used here.")
    good = {id(n.value) for n in ast.walk(t) if isinstance(n, ast.Attribute)}
    for n in ast.walk(t):
        if isinstance(n, ast.Attribute) and n.attr == "ops" and id(n) not in good: raise No(f"line {n.lineno}: write bpy.ops.<kind>.<name>(...) in full.")
        if isinstance(n, ast.Attribute) and isinstance(n.value, ast.Attribute) and n.value.attr == "ops" and id(n) not in good and isinstance(n.value.value, ast.Name) and n.value.value.id == "bpy": raise No(f"line {n.lineno}: write bpy.ops.<kind>.<name>(...) in full.")
    return compile(t, "<ronin>", "exec"), tame.notes

# MARK: what is there
def r3(v): return [round(float(x), 3) for x in v]
def span(o):
    """From where to where it really reaches. `at` is only its handle, which can be anywhere."""
    if o.type in ("LIGHT", "CAMERA", "EMPTY"): return {}
    c = [o.matrix_world @ Vector(p) for p in o.bound_box]; return {k: f"{min(p[i] for p in c):.2f} to {max(p[i] for p in c):.2f}" for i, k in enumerate("xyz")}
def one(o):
    d = {"type": o.type.lower(), "at": r3(o.matrix_world.translation), **span(o), "turned": [round(math.degrees(a), 1) for a in o.matrix_world.to_euler()], "size": r3(o.dimensions), "hidden": o.hide_get() if o.name in bpy.context.view_layer.objects else True}
    if o.parent: d["parent"] = o.parent.name
    if o.modifiers: d["modifiers"] = [m.type.lower() for m in o.modifiers]
    if o.material_slots: d["materials"] = [colour(s.material) for s in o.material_slots if s.material]
    if o.type == "MESH":
        m = o.data; n = len(m.polygons); d["points"], d["faces"] = len(m.vertices), n
        if n: f = [False] * n; m.polygons.foreach_get("use_smooth", f); f = [x for x, q in zip(f, m.polygons) if len(q.vertices) < 12] or f; d["smooth"] = "yes" if all(f) else "no" if not any(f) else "partly"
        c = [0.0] * (len(m.vertices) * 3); m.vertices.foreach_get("co", c); d["shape"] = hash(tuple(round(x, 4) for x in c)) % 10 ** 9
    if o.animation_data and o.animation_data.action: d["moves"] = r3(o.animation_data.action.frame_range)
    if o.type == "LIGHT": d["light"] = [o.data.type.lower(), round(o.data.energy, 1)]
    if o.type == "CAMERA": d["lens"] = round(o.data.lens, 1)
    if o.type == "FONT": d["text"] = o.data.body[:60]
    return d
def colour(m):
    b = next((n for n in m.node_tree.nodes if n.type == "BSDF_PRINCIPLED"), None) if m.node_tree else None
    if not b: return m.name
    v = b.inputs["Base Color"]; return m.name + (" (from a texture)" if v.is_linked else " rgb " + " ".join(f"{x:.2f}" for x in v.default_value[:3])) + f", rough {b.inputs['Roughness'].default_value:.2f}, metal {b.inputs['Metallic'].default_value:.2f}"
def scene():
    s = bpy.context.scene; bpy.context.view_layer.update()
    w = view(); d = {"objects": {o.name: one(o) for o in s.objects}, "camera": s.camera.name if s.camera else None, "frames": [s.frame_start, s.frame_end, s.frame_current], "engine": s.render.engine, "picture": [s.render.resolution_x, s.render.resolution_y], "mode": bpy.context.mode, "file": bpy.data.filepath, "unsaved": bpy.data.is_dirty}
    if w: d["seen from"], d["shading"] = side(w[3]), w[3].shading.type if False else w[2].shading.type.lower()
    if s.world and s.world.node_tree:
        g = next((n for n in s.world.node_tree.nodes if n.type == "BACKGROUND"), None)
        if g: d["world"] = [round(x, 2) for x in g.inputs[0].default_value[:3]] + [round(g.inputs[1].default_value, 2)]
    return d
def said(a, b):
    """What is different now, in words, straight from Blender."""
    out = []; x, y = a["objects"], b["objects"]
    new = [n for n in y if n not in x]; many = len(new) > 20; out += [f"+ {n}: " + (", ".join(f"{k} {y[n][k]}" for k in "xyz" if k in y[n]) or brief(y[n]) if many else brief(y[n])) for n in new]; out += [f"- {n} is gone" for n in x if n not in y]
    for n in y:
        if n in x and x[n] != y[n]: out.append(f"~ {n}: " + "; ".join("its shape changed" if k == "shape" else f"{k} {x[n].get(k, 'none')} -> {y[n].get(k, 'none')}" for k in {**x[n], **y[n]} if x[n].get(k) != y[n].get(k)))
    out += [f"~ {k}: {a.get(k)} -> {b.get(k)}" for k in b if k not in ("objects", "unsaved") and a.get(k) != b.get(k)]
    return out
def brief(o): return ", ".join(f"{k} {v}" for k, v in o.items() if k not in ("shape", "hidden") or v is True)

# MARK: does it hold together
def solid():
    """The meshes as they show, with everything applied, in one space: name -> (points, tree, low corner, high corner)."""
    g = bpy.context.evaluated_depsgraph_get(); out = {}; n = 0
    for o in bpy.context.scene.objects:
        if o.type not in ("MESH", "CURVE", "FONT", "SURFACE", "META") or o.hide_get() or o.hide_render or o.name == FLOOR: continue
        e = o.evaluated_get(g)
        try: m = e.to_mesh()
        except RuntimeError: continue
        if m and m.polygons and n + len(m.polygons) < 400_000 and len(out) < 250:
            n += len(m.polygons); w = o.matrix_world; p = [w @ v.co for v in m.vertices]; f = [tuple(x.vertices) for x in m.polygons]
            out[o.name] = (p, BVHTree.FromPolygons(p, f), Vector([min(q[i] for q in p) for i in range(3)]), Vector([max(q[i] for q in p) for i in range(3)]), f)
        e.to_mesh_clear()
    return out
def touching(l):
    """Which parts touch or cut into each other; a hair's breadth counts as touching."""
    names = list(l); pairs = set()
    if not names: return pairs
    big = max(max(l[n][3][i] for n in names) - min(l[n][2][i] for n in names) for i in range(3)); d = max(big * 0.004, 1e-4)
    for i, a in enumerate(names):
        for b in names[i + 1:]:
            A, B = l[a], l[b]
            if any(A[2][k] - d > B[3][k] or B[2][k] - d > A[3][k] for k in range(3)): continue
            if A[1].overlap(B[1]) or near(A, B, d) or near(B, A, d) or all(A[2][k] >= B[2][k] and A[3][k] <= B[3][k] for k in range(3)) or all(B[2][k] >= A[2][k] and B[3][k] <= A[3][k] for k in range(3)): pairs.add((a, b))
    return pairs
def near(a, b, d): return any(b[1].find_nearest(p, d)[0] is not None for p in a[0][::max(1, len(a[0]) // 400)])
def groups(names, pairs):
    boss = {n: n for n in names}
    def top(n):
        while boss[n] != n: n = boss[n]
        return n
    for a, b in pairs: boss[top(a)] = top(b)
    g = {}
    for n in names: g.setdefault(top(n), []).append(n)
    return sorted(g.values(), key=len, reverse=True)
WAYS = [Vector(v).normalized() for v in itertools.product((-1, 0, 1), repeat=3) if any(v) and v[2] >= 0]   # nobody looks from under the floor
def unseen(l):
    """Parts nobody can see from anywhere, because they are inside others."""
    out = []
    for n, (p, t, lo, hi, f) in l.items():
        if not any(m != n and all(l[m][2][k] <= lo[k] + 1e-4 and l[m][3][k] >= hi[k] - 1e-4 for k in range(3)) for m in l): continue
        far = (hi - lo).length * 0.002 + 1e-4; free = False
        for x in f[::max(1, len(f) // 40)]:
            c = sum((p[i] for i in x), Vector()) / len(x)
            for w in WAYS:
                if not any(l[m][1].ray_cast(c + w * far, w)[0] is not None for m in l): free = True; break
            if free: break
        if not free: out.append(n)
    return out
def short(l, n=8): return ", ".join(l[:n]) + (f" and {len(l) - n} more" if len(l) > n else "")
def drop(l, q):
    """How far a hanging group would have to go down until it lies on something."""
    best = None; rest = [m for m in l if m not in q][:200]
    # From the hanging parts down, and from what is below up: a roof wider than its walls has no corner above them.
    for some, other, way in ((q[:60], rest, Vector((0, 0, -1))), (rest, q[:60], Vector((0, 0, 1)))):
        for n in some:
            for p in l[n][0][::max(1, len(l[n][0]) // 200)]:
                for m in other:
                    h = l[m][1].ray_cast(p, way)
                    if h[0] is not None and (best is None or h[3] < best[0]): best = (h[3], m if way.z < 0 else n)
    return f" ({'they lie' if len(q) > 1 else 'it lies'} on {best[1]} when {'all of them go' if len(q) > 1 else 'it goes'} down by {best[0]:.3f})" if best else ""
def family(n): return n.rstrip("0123456789._- ")
def odd(l, pairs, before):
    """What a careful person would notice, measured."""
    out = []; names = list(l)
    if len(names) > 1:
        g = groups(names, pairs)
        if len(g) > 1:
            t = lambda q: f"[{short(q)}: z {min(l[n][2][2] for n in q):.2f} to {max(l[n][3][2] for n in q):.2f}]"
            out.append(f"The parts are in {len(g)} groups that do NOT touch each other: " + " | ".join(t(q) for q in g[:7]) + (" ..." if len(g) > 7 else "") + ". Right only if these are meant to be separate things.")
        base = min(l[n][2][2] for n in names); high = max(l[n][3][2] for n in names); air = [q for q in g if min(l[n][2][2] for n in q) > base + 0.02 * max(high - base, 1e-3)]
        if air: out.append("In the air, resting on nothing: " + "; ".join(short(q) + drop(l, q) for q in air[:6]) + ".")
    lost = [(a, b) for a, b in before if a in l and b in l and (a, b) not in pairs and (b, a) not in pairs]
    if lost: out.append("These touched before this step and no longer do: " + short([f"{a} and {b}" for a, b in lost]) + ".")
    u = unseen(l) if len(names) <= 80 else []
    many = {}
    for n in names: many.setdefault(family(n), []).append(n)
    u = [n for n in u if len(many[family(n)]) < 8 or sum(m in u for m in many[family(n)]) > 0.2 * len(many[family(n)])]   # two of forty sprinkles in the icing are no fault
    if u: out.append("Hidden inside other parts, so nobody can see them: " + short(u) + ".")
    return out
def ground(l):
    """The floors: flat, and far wider than everything else together. Only they may go beyond the edge of a picture."""
    out = set()
    for n, x in l.items():
        d = x[3] - x[2]; rest = [y for m, y in l.items() if m != n]
        if rest and min(d) < 0.03 * max(d) and max(d) > 1.6 * max(max(y[3][i] for y in rest) - min(y[2][i] for y in rest) for i in range(3)): out.add(n)
    return out
def travel(count=48):
    """Corners of everything that moves, at moments all through the animation: frame -> name -> points."""
    s = bpy.context.scene; now = s.frame_current; out = {}
    if not bpy.data.actions or s.frame_end <= s.frame_start: return out
    l = [o for o in s.objects if o.type not in ("LIGHT", "CAMERA", "EMPTY") and not o.hide_render and o.name != FLOOR][:150]; first = {}
    try:
        for f in range(s.frame_start, s.frame_end + 1, max(1, (s.frame_end - s.frame_start) // count)):
            s.frame_set(f); g = bpy.context.evaluated_depsgraph_get()
            for o in l:
                e = o.evaluated_get(g); c = [e.matrix_world @ Vector(q) for q in e.bound_box]; first.setdefault(o.name, c)
                if max((a - b).length for a, b in zip(c, first[o.name])) > 1e-3: out.setdefault(f, {})[o.name] = c
    finally: s.frame_set(now)
    return out
def leaves():
    """What flies out of the camera's picture, and when."""
    s = bpy.context.scene; c = s.camera; gone = {}; now = s.frame_current
    if not c: return []
    t = travel(); 
    try:
        for f, w in t.items():
            s.frame_set(f)
            for n, p in w.items():
                v = [world_to_camera_view(s, c, q) for q in p]
                if not all(-0.01 <= q.x <= 1.01 and -0.01 <= q.y <= 1.01 and q.z > 0 for q in v): gone.setdefault(n, []).append(f)
    finally: s.frame_set(now)
    return [f"Leaves the camera's picture during the film: {n}, from frame {l[0]}, for {len(l) * 100 // len(t)} % of its way." for n, l in gone.items()]
def motion():
    """What really moves over time, read frame by frame: the way of each moving thing, and where it sinks into the floor."""
    s = bpy.context.scene; now = s.frame_current; a, b = s.frame_start, s.frame_end; l = [o for o in s.objects if o.type not in ("LIGHT", "CAMERA") and not o.hide_render and o.name != FLOOR]
    if not bpy.data.actions or b <= a or b - a > 3000 or len(l) > 150: return [], []
    step = max(1, (b - a) // 240); fs = list(range(a, b + 1, step)); way = {o.name: [] for o in l}
    try:
        for f in fs:
            s.frame_set(f); g = bpy.context.evaluated_depsgraph_get()
            for o in l:
                e = o.evaluated_get(g); c = [e.matrix_world @ Vector(q) for q in e.bound_box] if o.type != "EMPTY" else [e.matrix_world.translation]; r = e.matrix_world.to_euler()
                way[o.name].append((sum(p.x for p in c) / len(c), sum(p.y for p in c) / len(c), min(p.z for p in c), max(p.z for p in c), *(math.degrees(x) for x in r), min(p.x for p in c), max(p.x for p in c), min(p.y for p in c), max(p.y for p in c)))
    finally: s.frame_set(now)
    said, bad = [], []; go = {n: w for n, w in way.items() if any(max(x[i] for x in w) - min(x[i] for x in w) > (1e-3 if i < 3 else 0.5) for i in (0, 1, 2, 4, 5, 6))}; still = {n: w[0] for n, w in way.items() if n not in go}
    floor = max(still, key=lambda n: (still[n][8] - still[n][7]) * (still[n][10] - still[n][9]), default=None); top = still[floor][3] if floor else None
    for n, w in list(go.items())[:12]:
        t = []
        for i, k in ((2, "lowest point z"), (0, "x"), (1, "y"), (6, "turn")):
            v = [x[i] for x in w]; big = max(v) - min(v)
            if big <= (1e-3 if i < 3 else 0.5): continue
            at = [0]   # where it turns round or stands still; a small tremble doesn't count
            for j in range(1, len(v) - 1):
                if (v[j] - v[j - 1]) * (v[j + 1] - v[j]) < 0 or (abs(v[j] - v[j - 1]) < 1e-5) != (abs(v[j + 1] - v[j]) < 1e-5): at.append(j)
            at.append(len(v) - 1); at = [j for q, j in enumerate(at) if q in (0, len(at) - 1) or abs(v[j] - v[at[q - 1]]) > 0.01 * big or abs(v[j] - v[at[q + 1]]) > 0.01 * big]
            up = sum(1 for p, j, q in zip(at, at[1:], at[2:]) if v[j] > v[p] and v[j] > v[q] and min(v[j] - v[p], v[j] - v[q]) > 0.01 * big); t.append(f"{k} " + ", ".join(f"{v[j]:.2f} at frame {fs[j]}" for j in at[:16]) + (f" (goes up and down again {up} times)" if i == 2 else ""))
        said.append(f"{n} over time: " + "; ".join(t))
        if top is not None and n != floor:
            low = min(range(len(w)), key=lambda j: w[j][2]); q = still[floor]
            if w[low][2] < top - 0.02 * max(w[low][3] - w[low][2], 1e-3) and min(x[2] for x in w[:1]) >= top - 0.02 and q[7] < w[low][0] < q[8] and q[9] < w[low][1] < q[10]: bad.append(f"Sinks into {floor}: {n}, {top - w[low][2]:.2f} deep at frame {fs[low]}.")
    return said, bad
def framed(l):
    """What the scene's camera has in its picture."""
    s = bpy.context.scene; c = s.camera
    if not c or not l: return []
    cut, gone, floors = [], [], ground(l)
    for n, (p, *_) in l.items():
        if n in floors: continue
        v = [world_to_camera_view(s, c, q) for q in p[::max(1, len(p) // 200)]]; i = sum(0 <= q.x <= 1 and 0 <= q.y <= 1 and q.z > 0 for q in v)
        if i == 0: gone.append(n)
        elif i < 0.93 * len(v): cut.append(n)
    return ([f"The camera does not see at all: {short(gone)}."] if gone else []) + ([f"Cut off at the edge of the camera's picture: {short(cut)}."] if cut else [])

# MARK: the window
def view():
    w = bpy.context.window_manager.windows[0] if bpy.context.window_manager.windows else None
    if not w: return None
    l = [a for a in w.screen.areas if a.type == "VIEW_3D"]
    if not l: return None
    a = max(l, key=lambda a: a.width * a.height); return w, a, a.spaces.active, a.spaces.active.region_3d, next(r for r in a.regions if r.type == "WINDOW")
SIDES = {"top": (0, 0, 0), "bottom": (math.pi, 0, 0), "front": (math.pi / 2, 0, 0), "back": (math.pi / 2, 0, math.pi), "right": (math.pi / 2, 0, math.pi / 2), "left": (math.pi / 2, 0, -math.pi / 2), "corner": (math.radians(63), 0, math.radians(40))}
def side(r):
    if r.view_perspective == "CAMERA": return "camera"
    q = r.view_rotation
    for n, e in SIDES.items():
        if n != "corner" and q.rotation_difference(Euler(e).to_quaternion()).angle % (2 * math.pi) < 0.01: return n
    return "an angle"
def look_from(where="corner"):
    """top, bottom, front, back, left, right, corner or camera."""
    v = view(); where = str(where).lower()
    if where not in SIDES and where != "camera": raise ValueError("look_from takes " + ", ".join([*SIDES, "camera"]))
    if not v: return
    r = v[3]
    if where == "camera": r.view_perspective = "CAMERA"; return
    r.view_perspective = "PERSP" if where == "corner" else "ORTHO"; r.view_rotation = Euler(SIDES[where]).to_quaternion(); frame()
def frame(*names):
    """Bring everything, or only the named objects, into view."""
    v = view(); m = middle(names)
    if v and m and v[3].view_perspective != "CAMERA": v[3].view_location = m[0]; v[3].view_distance = m[1] * 1.5
def stand():
    v = view(); return (tuple(v[3].view_location), v[3].view_distance, tuple(v[3].view_rotation), v[3].view_perspective, v[2].shading.type) if v else None
OWN = [(0.7159, 0.4392, 0.3177, 0.4415)]   # how Blender starts, or how the view was turned here last: anything else is the user's own look at it
def best_side(q):
    """The view turned around the upright just far enough that what sticks out, a handle or a wing, is seen from the side and doesn't point at the user."""
    if not any(abs(abs(sum(a * b for a, b in zip(q, o))) - 1) < 1e-3 for o in OWN): return q
    g = bpy.context.evaluated_depsgraph_get(); p = []
    for o in built():
        e = o.evaluated_get(g)
        with contextlib.suppress(RuntimeError):   # curves and letters have a shape too, lights and the like have none
            v = e.to_mesh().vertices; p += [e.matrix_world @ v[i].co for i in range(0, len(v), len(v) // 400 + 1)]; e.to_mesh_clear()
    if len(p) < 4: return q
    def wide(a): x = Quaternion((0, 0, 1), a) @ q @ Vector((1, 0, 0)); l = [x.dot(c) for c in p]; return max(l) - min(l)
    l = [(math.radians(a), wide(math.radians(a))) for a in range(-90, 91, 5)]; top = max(w for _, w in l)
    if wide(0) > 0.92 * top: return q
    return Quaternion((0, 0, 1), min((a for a, w in l if w >= 0.96 * top), key=abs)) @ q
def turn_to(was, d):
    """The user sees what he built: the view glides there when the work is tiny, cut off or out of sight, and shows real materials once there are any. A view that is good, or that was just set, stays."""
    v = view(); m = middle()
    if not v or not m or not d or bpy.context.mode != "OBJECT": return
    r = v[3]; now = stand(); far = m[1] * 1.6
    if now[4] == was[4] == "SOLID" and any(o.type == "MESH" and o.name != FLOOR and any(o.data.materials) for o in bpy.context.scene.objects): paint(); v[2].shading.type = "MATERIAL"
    if now[:4] != was[:4] or r.view_perspective == "CAMERA": return
    if 0.6 * far < r.view_distance < 1.7 * far and (r.view_location - m[0]).length < 0.35 * m[1]: return
    a, b, n = r.view_location.copy(), r.view_distance, [0]; q = r.view_rotation.copy(); z = best_side(q); OWN[1:] = [tuple(z)]
    def step(last=[None]):
        with contextlib.suppress(Exception):
            if last[0] and (tuple(r.view_location), r.view_distance, tuple(r.view_rotation)) != last[0]: return None   # the user turned it meanwhile
            n[0] += 1; t = 1 if bpy.app.background else min(1, n[0] / 24); t = t * t * (3 - 2 * t); r.view_location = a.lerp(m[0], t); r.view_distance = b * (far / b) ** t; r.view_rotation = q.slerp(z, t); last[0] = tuple(r.view_location), r.view_distance, tuple(r.view_rotation); v[1].tag_redraw()
            return 0.02 if t < 1 else None
    if step(): bpy.app.timers.register(step)
def built(names=()):
    bpy.context.view_layer.update(); l = [o for o in bpy.context.scene.objects if (o.name in names if names else o.type not in ("LIGHT", "CAMERA", "EMPTY", "LIGHT_PROBE") and o.name != FLOOR and not o.hide_get() and not o.hide_render)]
    if not names:   # a big floor or wall would make everything else tiny
        far = sorted(max(o.dimensions) for o in l); l = [o for o in l if not (min(o.dimensions) < 0.02 * max(o.dimensions) and max(o.dimensions) > 2.5 * far[len(far) // 2] )] or l
    return l
def middle(names=()):
    l = built(names)
    if not l: return None
    c = [o.matrix_world @ Vector(p) for o in l for p in (o.bound_box if o.type != "EMPTY" else [(0, 0, 0)])]; lo = Vector([min(p[i] for p in c) for i in range(3)]); hi = Vector([max(p[i] for p in c) for i in range(3)])
    return (lo + hi) / 2, max((hi - lo).length, 0.2)
def paint():
    """The plain view knows only a material's simple colour: it is set to the real one."""
    for m in bpy.data.materials:
        b = next((n for n in m.node_tree.nodes if n.type == "BSDF_PRINCIPLED"), None) if m.node_tree else None
        if b and not b.inputs["Base Color"].is_linked: m.diffuse_color = b.inputs["Base Color"].default_value
def sheet(path):
    """Four plain pictures of what is there: front, right, top and from a corner. The scene is the same afterwards."""
    s = bpy.context.scene; m = middle(); r = s.render; d = s.display.shading
    if not m or bpy.context.mode != "OBJECT": return []
    paint(); was = r.engine, r.filepath, r.resolution_x, r.resolution_y, r.resolution_percentage, s.camera, r.image_settings.file_format, d.color_type, d.light, d.show_cavity, bpy.data.is_dirty; cam = bpy.data.objects.new("ronin eye", bpy.data.cameras.new("ronin eye")); s.collection.objects.link(cam); out = []
    try:
        r.engine = "BLENDER_WORKBENCH"; r.resolution_x, r.resolution_y, r.resolution_percentage = 550, 440, 100; s.camera = cam; r.image_settings.file_format = "PNG"; d.color_type = "MATERIAL"; d.light = "STUDIO"; d.show_cavity = True
        cam.data.clip_end = m[1] * 20 + 100; cam.data.clip_start = m[1] / 1000
        for n in ("front", "right", "top", "corner"):
            q = Euler(SIDES[n]).to_quaternion(); cam.rotation_mode = "QUATERNION"; cam.rotation_quaternion = q; cam.data.type = "PERSP" if n == "corner" else "ORTHO"; cam.data.ortho_scale = m[1] * 1.15; cam.location = m[0] + q @ Vector((0, 0, m[1] * (1.75 if n == "corner" else 3)))
            r.filepath = f"{path}-{n}.png"; bpy.ops.render.render(write_still=True); out.append(r.filepath)
    finally:
        r.engine, r.filepath, r.resolution_x, r.resolution_y, r.resolution_percentage, s.camera, r.image_settings.file_format, d.color_type, d.light, d.show_cavity = was[:-1]; c = cam.data; bpy.data.objects.remove(cam); bpy.data.cameras.remove(c)
    return out
def show_as(kind="material"):
    """solid, material or rendered."""
    v = view()
    if v: v[2].shading.type = str(kind).upper()
def material(name, color=(0.8, 0.8, 0.8), rough=0.5, metal=0.0, glow=0.0):
    """Makes or changes a plain material and gives it back: obj.data.materials.append(material("Gold", (1, .7, .2), .2, 1))."""
    m = bpy.data.materials.get(name) or bpy.data.materials.new(name); m.use_nodes = True; b = next(n for n in m.node_tree.nodes if n.type == "BSDF_PRINCIPLED"); c = (*color[:3], 1)
    b.inputs["Base Color"].default_value = c; b.inputs["Roughness"].default_value = rough; b.inputs["Metallic"].default_value = metal; m.diffuse_color = c
    if glow: b.inputs["Emission Color"].default_value = c; b.inputs["Emission Strength"].default_value = glow
    return m

# MARK: doing
class Timeout(Exception): pass
def parts(names):
    """Names, objects, the name of a collection, or the beginning of names, as a list of objects."""
    out = []
    for n in ([names] if isinstance(names, (str, bpy.types.Object)) else names):
        if isinstance(n, bpy.types.Object): l = [n]
        elif n in bpy.data.objects: l = [bpy.data.objects[n]]
        elif n in bpy.data.collections and bpy.data.collections[n].all_objects: l = list(bpy.data.collections[n].all_objects)
        else: l = [o for o in bpy.context.scene.objects if o.name.startswith(n)]
        if not l: raise ValueError(f"there is no object called {n}")
        out += [o for o in l if o not in out]
    return out
def center(l):
    bpy.context.view_layer.update(); c = [o.matrix_world @ Vector(q) for o in l if o.type not in ("LIGHT", "CAMERA", "EMPTY") for q in o.bound_box] or [o.matrix_world.translation for o in l]
    return Vector((*((min(p[i] for p in c) + max(p[i] for p in c)) / 2 for i in range(2)), min(p[2] for p in c)))
def shift(l, m):
    w = {o: m @ o.matrix_world for o in l}
    for o in sorted(l, key=lambda o: len(o.children_recursive), reverse=True): o.matrix_world = w[o]; bpy.context.view_layer.update()
def move(names, by=(0, 0, 0), turn=0, copy=None):
    """Moves and turns several parts together, as one thing, around their common middle. turn: degrees, seen from above, to the left. copy: a name for a copy that is moved while the first stays."""
    l = parts(names); c = center(l)
    if copy: l = double(l, copy)
    shift(l, Matrix.Translation(c + Vector(by)) @ Matrix.Rotation(math.radians(turn), 4, "Z") @ Matrix.Translation(-c)); return l
def double(l, name):
    bpy.context.view_layer.update(); new = {}; home = bpy.data.collections.get(name) or bpy.data.collections.new(name); home.name in bpy.context.scene.collection.children or bpy.context.scene.collection.children.link(home)
    for o in l: d = o.copy(); d.data = o.data.copy() if o.data else None; d.name = f"{name} {o.name}"; home.objects.link(d); new[o] = d
    for o, d in new.items():
        if o.parent in new: d.parent = new[o.parent]; d.matrix_parent_inverse = o.matrix_parent_inverse.copy()
    bpy.context.view_layer.update(); return list(new.values())
def front(l, c):
    """Where a thing looks: away from its tall side, as with a chair. Without one, to -Y as everything in Blender."""
    p = [o.matrix_world @ Vector(q) for o in l if o.type not in ("LIGHT", "CAMERA", "EMPTY") for q in o.bound_box]
    if not p: return -math.pi / 2
    top = max(q.z for q in p); low = min(q.z for q in p); high = [q for q in p if q.z > low + 0.8 * (top - low)]; d = sum((q - c for q in high), Vector()) / len(high); size = max(max(q[i] for q in p) - min(q[i] for q in p) for i in (0, 1))
    if math.hypot(d.x, d.y) < 0.12 * size: return -math.pi / 2
    return round((math.atan2(d.y, d.x) + math.pi) / (math.pi / 2)) * math.pi / 2
def turned(name, outline, soft=None):
    """A round body, as if turned on a wheel: cup, vase, bottle, bowl, wheel. outline: (radius, height) points from the middle of the bottom up the outside and, when it is hollow, back down the inside to the middle. Corners come out a little round; soft says how much."""
    l = [Vector((max(0, float(r)), float(z))) for r, z in outline]
    if len(l) < 2: raise ValueError("turned takes at least two (radius, height) points")
    shut = l[0].x > 1e-6 and l[-1].x > 1e-6 and len(l) > 2
    if shut and (l[0] - l[-1]).length < 1e-6: l.pop()
    big = max(max(q.x for q in l) * 2, max(q.y for q in l) - min(q.y for q in l)); soft = 0.015 * big if soft is None else soft; n = len(l); line = []
    for i, q in enumerate(l):
        u, v = l[i - 1] - q, l[(i + 1) % n] - q; k = min(soft, 0.45 * u.length, 0.45 * v.length)
        if k < 1e-6 or q.x < 1e-6 or not shut and i in (0, n - 1): line.append(q); continue
        a, c = q + u.normalized() * k, q + v.normalized() * k; line += [a.lerp(q, t).lerp(q.lerp(c, t), t) for t in (0, .25, .5, .75, 1)]
    b = bmesh.new(); N = 96; rings = []
    for q in line: rings.append([b.verts.new((0, 0, q.y))] * N if q.x < 1e-6 else [b.verts.new((q.x * math.cos(2 * math.pi * i / N), q.x * math.sin(2 * math.pi * i / N), q.y)) for i in range(N)])
    for x, y in list(zip(rings, rings[1:])) + ([(rings[-1], rings[0])] if shut else []):
        for i in range(N):
            f = list(dict.fromkeys((x[i], x[(i + 1) % N], y[(i + 1) % N], y[i])))
            if len(f) > 2: b.faces.new(f)
    bmesh.ops.recalc_face_normals(b, faces=b.faces); m = bpy.data.meshes.new(name); b.to_mesh(m); b.free(); m.shade_smooth(); m.set_sharp_from_angle(angle=math.radians(40))
    o = bpy.data.objects.new(name, m); bpy.context.collection.objects.link(o); return o
def tube(name, points, thick=0.05):
    """A smooth bent bar through the points, thick is its radius: handle, pipe, cable, rail."""
    c = bpy.data.curves.new(name, "CURVE"); c.dimensions = "3D"; c.resolution_u = 24; c.bevel_depth = thick; c.bevel_resolution = 8; c.use_fill_caps = True; s = c.splines.new("BEZIER"); s.bezier_points.add(len(points) - 1)
    for q, p in zip(s.bezier_points, points): q.co = p; q.handle_left_type = q.handle_right_type = "AUTO"
    o = bpy.data.objects.new(name, c); bpy.context.collection.objects.link(o); return o
def ring(names, count, radius, name="Part", around=(0, 0), start=-90, look_in=True):
    """The same thing several times in a circle, each a whole copy: ring(["Seat", "Leg 1"...], 6, 1.4, "Chair") gives "Chair 1 Seat" and so on, and takes the first one away. They look to the middle, with the tall side (a chair's back) outside."""
    l = parts(names); c = center(l); out = []; ahead = front(l, c)
    for i in range(count):
        a = math.radians(start + 360 * i / count); at = Vector((around[0] + radius * math.cos(a), around[1] + radius * math.sin(a), c.z)); new = double(l, f"{name} {i + 1}"); turn = a + math.pi - ahead + (0 if look_in else math.pi)
        shift(new, Matrix.Translation(at) @ Matrix.Rotation(turn, 4, "Z") @ Matrix.Translation(-c)); out.append(new)
    for o in l: bpy.data.objects.remove(o)
    return out
def studio(where="corner", floor=True):
    """Makes the scene ready for a good picture: soft light on the side that is looked at, a plain floor, and the camera so that everything fits with some room around it. where: corner, front, right, left, back, top."""
    ways = {"corner": (0.62, -1, 0.42), "front": (0, -1, 0.22), "back": (0, 1, 0.22), "right": (1, 0, 0.22), "left": (-1, 0, 0.22), "top": (0, -0.35, 1)}; where = str(where).lower()
    if where not in ways: raise ValueError("studio takes " + ", ".join(ways))
    s = bpy.context.scene; old = bpy.data.objects.get(FLOOR); old and bpy.data.objects.remove(old); l = solid()
    if not l: raise ValueError("there is nothing to look at yet")
    skip = ground(l); b = [x for n, x in l.items() if n not in skip] or list(l.values()); way = [q for w in travel().values() for p in w.values() for q in p]
    low = Vector([min([x[2][i] for x in b] + [q[i] for q in way]) for i in range(3)]); up = Vector([max([x[3][i] for x in b] + [q[i] for q in way]) for i in range(3)]); mid = (low + up) / 2; size = max((up - low).length / 2, 1e-3); to = Vector(ways[where]).normalized(); aside = to.cross(Vector((0, 0, 1))).normalized()
    if s.camera is None: s.collection.objects.link(c := bpy.data.objects.new("Camera", bpy.data.cameras.new("Camera"))); s.camera = c
    c = s.camera; c.data.type = "PERSP"; c.data.lens = 50; c.data.clip_end = max(1000, size * 60); c.data.clip_start = min(0.1, size / 50); c.data.shift_x = c.data.shift_y = 0; c.rotation_mode = "XYZ"; c.rotation_euler = (-to).to_track_quat("-Z", "Y").to_euler(); c.location = mid + to * size * 4; bpy.context.view_layer.update()
    pts = [q for x in b for q in x[0][::max(1, len(x[0]) // 300)]] + way   # also where things fly to in an animation
    c.location = c.camera_fit_coords(bpy.context.evaluated_depsgraph_get(), [n for q in pts for n in q])[0]; bpy.context.view_layer.update(); c.location = Vector(c.location) + to * (Vector(c.location) - mid).length * 0.16
    for o in [o for o in s.objects if o.type == "LIGHT" and (o.name.startswith("Studio ") or o.name == "Light")]: bpy.data.objects.remove(o)
    for n, at, power, wide in (("Studio key", to * 2.2 + aside * 1.5 + Vector((0, 0, 2.3)), 95, 2.2), ("Studio fill", to * 2.4 - aside * 2.6 + Vector((0, 0, 0.9)), 38, 3), ("Studio rim", -to * 2.4 - aside * 1.2 + Vector((0, 0, 2.6)), 70, 1.6)):
        d = bpy.data.lights.new(n, "AREA"); d.energy = power * size * size; d.size = wide * size; o = bpy.data.objects.new(n, d); o.location = mid + at * size; o.rotation_euler = (-at).to_track_quat("-Z", "Y").to_euler(); s.collection.objects.link(o)
    if s.world is None: s.world = bpy.data.worlds.new("World")
    w = s.world; w.use_nodes = True
    for n in w.node_tree.nodes:
        if n.type == "BACKGROUND": n.inputs["Color"].default_value = (0.75, 0.8, 0.88, 1); n.inputs["Strength"].default_value = 0.45
    if floor and where != "top" and len(b) == len(l):
        m = bpy.data.meshes.new(FLOOR); k = size * 60; m.from_pydata([(-k, -k, 0), (k, -k, 0), (k, k, 0), (-k, k, 0)], [], [(0, 1, 2, 3)]); o = bpy.data.objects.new(FLOOR, m); o.location = (mid.x, mid.y, low.z - size * 0.001); s.collection.objects.link(o); m.materials.append(material(FLOOR, (0.62, 0.64, 0.67), 0.9))
    for v in ("Khronos PBR Neutral", "Standard"):
        try: s.view_settings.view_transform = v; break
        except TypeError: pass
FLOOR = "Studio floor"
def bring(name, *a):
    if name.split(".")[0] not in CAN: raise ImportError(name)
    return __import__(name, *a)
SAFE = {k: v for k, v in vars(builtins).items() if not k.startswith("_") and k not in NOT} | {"__import__": bring, "__build_class__": builtins.__build_class__, "__name__": "ronin"}
KEEP = {}
THINGS = {}   # names he gave to objects and materials; found again by their name in Blender, never held on to
def ctx():
    v = view(); return bpy.context.temp_override(window=v[0], area=v[1], region=v[4]) if v else contextlib.nullcontext()
def run(q):
    a = scene(); was = stand(); out = io.StringIO(); err = ""; before = touching(solid()) if q.get("code") else set()
    if q.get("open"): bpy.ops.wm.open_mainfile(filepath=q["open"], use_scripts=False); KEEP.clear(); THINGS.clear(); a = scene()
    if q.get("code"):
        c, left = check(q["code"]); g = {"__builtins__": SAFE, **CAN, "Vector": Vector, "Euler": Euler, "Matrix": Matrix, "Quaternion": Quaternion, "look_from": look_from, "frame": frame, "show_as": show_as, "material": material, "studio": studio, "move": move, "ring": ring, "turned": turned, "tube": tube, **{k: x for k, (kind, n) in THINGS.items() if (x := getattr(bpy.data, kind).get(n)) is not None}, **{k: v for k, v in KEEP.items() if k[0] != " "}}; me = threading.get_ident(); over = threading.Event()
        def stop():
            if not over.wait(LONG): ctypes.pythonapi.PyThreadState_SetAsyncExc(ctypes.c_ulong(me), ctypes.py_object(Timeout))
        threading.Thread(target=stop, daemon=True).start()
        try:
            with ctx(), contextlib.redirect_stdout(out): exec(c, g)
        except Timeout: err = f"it took longer than {LONG} seconds and was stopped"
        except Exception as e:
            l = [f.lineno for f in traceback.extract_tb(e.__traceback__) if f.filename == "<ronin>"]; src = q["code"].split("\n"); err = f"{type(e).__name__}{f' in line {l[-1]} ({src[l[-1] - 1].strip()[:120]})' if l and l[-1] <= len(src) else ''}: {str(e).strip()[:500]}"
        finally: over.set()
        for k, v in g.items():
            if k not in CAN and not k.startswith("_") and isinstance(v, (int, float, str, tuple, list, dict)) and not callable(v) or type(v).__name__ == "function" and v.__code__.co_filename == "<ronin>": KEEP[k] = v
        for k, v in g.items():
            with contextlib.suppress(ReferenceError):
                if (kind := next((n for t, n in ((bpy.types.Object, "objects"), (bpy.types.Material, "materials"), (bpy.types.Collection, "collections"), (bpy.types.Mesh, "meshes")) if isinstance(v, t)), None)) and not k.startswith("_"): THINGS[k] = (kind, v.name); KEEP.pop(k, None)
                else: THINGS.pop(k, None)
        for k in [k for k, v in KEEP.items() if not simple(v) and not callable(v)]: KEEP.pop(k)
        with contextlib.suppress(Exception):
            with ctx(): bpy.ops.ed.undo_push(message="Ronin")
        for m in bpy.data.meshes:   # the flat end of a disc or cylinder stays flat, or a table top looks like a dome
            for f in m.polygons:
                if f.use_smooth and len(f.vertices) >= 12: f.use_smooth = False
        for w in bpy.context.window_manager.windows:
            for z in w.screen.areas: z.tag_redraw()
    b = scene(); d = said(a, b)
    if q.get("code") and was:
        with contextlib.suppress(Exception): turn_to(was, d)
    r = {"changed": d, "scene": b, "printed": out.getvalue()[-3000:], "error": err, "left": left if q.get("code") else []}
    try:
        l = solid(); lamps = [o for o in bpy.context.scene.objects if o.type == "LIGHT"]
        r["odd"] = (["The scene has no light but the one Blender starts with, so one side stays dark and the picture looks poor. Call studio() in the code, or set your own lights, and render again."] if q.get("render") and len(lamps) < 2 and all(o.name == "Light" and o.data.type == "POINT" for o in lamps) else []) + odd(l, touching(l), before) + (framed(l) if a["camera"] != b["camera"] or q.get("render") or any("Camera" in x for x in d) else [])
        if q.get("code") or q.get("render", "").endswith(".mp4"):
            moves, sunk = motion(); r["odd"] += sunk
            if moves != KEEP.get(" moves", []): r["motion"] = moves
            KEEP[" moves"] = moves
    except Exception as e: r["odd"] = [f"This could not be measured ({type(e).__name__}: {str(e)[:120]}), so look closely."]
    if q.get("sheet"):
        with contextlib.suppress(Exception): r["sheet"] = sheet(q["sheet"])
    if not err and q.get("render"):
        s = bpy.context.scene; old = s.render.filepath, s.render.image_settings.file_format
        if not s.camera: r["error"] = "There is no camera in the scene, so there is nothing to render. Add one and point it at the objects."
        else:
            film = q["render"].endswith(".mp4"); out_ = leaves() if film else []
            if out_ and KEEP.get(" warned") != out_:   # minutes of work for a film that has to be made again
                KEEP[" warned"] = out_; r["odd"] += out_; r["error"] = "The film was not made yet, because something leaves the picture. Call studio() or move the camera back, then render. If the user wants it so, send the same render once more."; return r
            s.render.filepath = q["render"]
            e = getattr(s, "eevee", None); was = s.render.resolution_percentage, getattr(e, "taa_render_samples", None)
            if film and not q.get("full"):   # hundreds of pictures: half the size and fewer samples, minutes instead of an hour
                s.render.resolution_percentage = min(was[0], max(10, round(96000 / max(s.render.resolution_x, 960))))
                if was[1]: e.taa_render_samples = min(was[1], 16)
            r["size"] = [round(x * s.render.resolution_percentage / 100) for x in (s.render.resolution_x, s.render.resolution_y)]
            try:
                if hasattr(s.render.image_settings, "media_type"): s.render.image_settings.media_type = "VIDEO" if film else "IMAGE"
                s.render.image_settings.file_format = "FFMPEG" if film else "PNG"
                if film: s.render.ffmpeg.format = "MPEG4"; s.render.ffmpeg.codec = "H264"
                bpy.ops.render.render(animation=film, write_still=not film); r["rendered"] = q["render"]
            finally:
                s.render.resolution_percentage = was[0]
                if was[1]: e.taa_render_samples = was[1]
                with contextlib.suppress(Exception):
                    if hasattr(s.render.image_settings, "media_type"): s.render.image_settings.media_type = "IMAGE"
                    s.render.filepath, s.render.image_settings.file_format = old
    if not r["error"] and q.get("export"):
        p = q["export"]; k = p.rsplit(".", 1)[-1].lower(); f = {"stl": lambda: bpy.ops.wm.stl_export(filepath=p), "obj": lambda: bpy.ops.wm.obj_export(filepath=p), "ply": lambda: bpy.ops.wm.ply_export(filepath=p), "usd": lambda: bpy.ops.wm.usd_export(filepath=p), "usdz": lambda: bpy.ops.wm.usd_export(filepath=p), "glb": lambda: bpy.ops.export_scene.gltf(filepath=p, export_format="GLB"), "fbx": lambda: bpy.ops.wm.fbx_export(filepath=p) if hasattr(bpy.types, "WM_OT_fbx_export") else bpy.ops.export_scene.fbx(filepath=p)}.get(k)
        if not f: r["error"] = "Export takes .glb, .stl, .obj, .ply, .fbx, .usd or .usdz."
        else:
            with ctx(): f()
            r["exported"] = p
    if not r["error"] and q.get("save"): bpy.ops.wm.save_as_mainfile(filepath=q["save"]); r["saved"] = q["save"]; r["scene"]["unsaved"] = bpy.data.is_dirty
    return r
def simple(v, deep=0): return isinstance(v, (int, float, str, bool, type(None))) or deep < 4 and (isinstance(v, (list, tuple)) and all(simple(x, deep + 1) for x in v) or isinstance(v, dict) and all(simple(x, deep + 1) and simple(y, deep + 1) for x, y in v.items()))

# MARK: the line to Ronin
jobs = queue.Queue()
def serve():
    with contextlib.suppress(FileNotFoundError): os.unlink(SOCK)
    s = socket.socket(socket.AF_UNIX); old = os.umask(0o177); s.bind(SOCK); os.umask(old); os.chmod(SOCK, 0o600); s.listen(4)
    while True:
        c, _ = s.accept(); threading.Thread(target=talk, args=(c,), daemon=True).start()
def talk(c):
    with c, contextlib.suppress(Exception):
        if int.from_bytes(c.getsockopt(0, 1, 76)[4:8], sys.byteorder) != os.getuid(): return   # LOCAL_PEERCRED: only the same user
        d = b""
        while not d.endswith(b"\n"):
            x = c.recv(65536)
            if not x: return
            d += x
            if len(d) > 2_000_000: return
        box = queue.Queue(); jobs.put((json.loads(d), box)); c.sendall(json.dumps(box.get(), default=str).encode() + b"\n")
def tick():
    with contextlib.suppress(queue.Empty):
        while True:
            q, box = jobs.get_nowait()
            try: r = run(q)
            except No as e: r = {"error": "Nothing was run. " + str(e), "changed": [], "scene": scene()}
            except SyntaxError as e: r = {"error": f"Nothing was run. Line {e.lineno}: {e.msg}", "changed": [], "scene": scene()}
            except Exception as e: r = {"error": f"{type(e).__name__}: {e}", "changed": [], "scene": scene()}
            box.put(r)
    return 0.1
if __name__ == "__main__":
    threading.Thread(target=serve, daemon=True).start()
    if bpy.app.background:
        while not os.path.exists(SOCK + ".end"): tick(); time.sleep(0.02)
    else: bpy.app.timers.register(tick, persistent=True); bpy.context.preferences.view.show_splash = False
