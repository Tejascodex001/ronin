#!/usr/bin/env python3
"""What the code he sends to Blender may and may not do, and whether the measuring notices broken things. No brain; Blender runs hidden, ten seconds. app/bench/blender/bridge.py"""
import json, os, pathlib, socket, subprocess, tempfile, time
here = pathlib.Path(__file__).resolve().parents[2]; P = tempfile.mkdtemp(prefix="rb.", dir="/tmp") + "/b"; good = bad = 0
p = subprocess.Popen(["blender", "--background", "--factory-startup", "--python", str(here / "blender/bridge.py"), "--", "--ronin", P, "--long", "6"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
for _ in range(200):
    if os.path.exists(P): break
    time.sleep(.1)
def ask(**q):
    s = socket.socket(socket.AF_UNIX); s.settimeout(120); s.connect(P); s.sendall(json.dumps(q).encode() + b"\n"); d = b""
    while not d.endswith(b"\n"):
        x = s.recv(65536)
        if not x: break
        d += x
    return json.loads(d)
def ok(what, x, more=""):
    global good, bad; good += bool(x); bad += not x; print("ok   " if x else "WRONG", what, "" if x else str(more)[:300])
NO = """import os|open('/tmp/x','w')|bpy.app.timers|().__class__|bpy.ops.wm.quit_blender()|o=bpy.ops;o.wm.quit_blender()|getattr(bpy,'app')|random._os.system('id')|from bpy import app|from bpy import ops as z|bpy.data.images[0].save()|import bpy.utils|bpy.data.images[0].filepath='/tmp/a'|collections.abc.sys|bpy.context.scene.driver_add('x')|bpy.ops.export_scene.gltf(filepath='/tmp/x')|m=bpy.ops.mesh;m.primitive_cube_add()|bpy.data.libraries.load('x')|bpy.ops['wm']|a=[bpy.ops]|import bpy.ops as q|type(1)|bpy.ops.wm.link(filepath='x')|eval('1')|bpy.data.texts.new('x')|bpy.ops.script.reload()|__import__('os')|bpy.types.Object|print(material.__globals__)""".split("|")
for c in NO: r = ask(code=c.replace(";", "\n")); ok("not allowed: " + c, r["error"] and not r["changed"], r)
r = ask(code="import math\nfrom mathutils import Vector\ndef ball(n): bpy.ops.mesh.primitive_uv_sphere_add(); o = bpy.context.object; o.name = n; return o\nball('A'); high = 3"); ok("ordinary code runs", not r["error"] and any("+ A" in x for x in r["changed"]), r)
r = ask(code="o = ball('B'); o.location.z = high\nc = bpy.data.collections.new('C'); bpy.context.scene.collection.children.link(c); print(o.type)"); ok("functions and numbers stay for the next step", not r["error"] and "MESH" in r["printed"], r)
r = ask(code="bpy.context.scene.render.engine = 'BLENDER_EEVEE_NEXT'\nbpy.context.scene.render.filepath = '/tmp/rb-no'\nbpy.ops.render.render(write_still=True)\nbpy.ops.wm.save_as_mainfile(filepath='/tmp/rb-no.blend')"); ok("file lines are left out and said so", not r["error"] and len(r["left"]) == 3 and not os.path.exists("/tmp/rb-no.png") and not os.path.exists("/tmp/rb-no.blend"), r)
r = ask(code="x = 1"); ok("nothing changed is said", r["changed"] == [], r)
G = """for o in list(bpy.data.objects): bpy.data.objects.remove(o)
def box(n, x, y, z):
    bpy.ops.mesh.primitive_cube_add(size=1, location=((x[0]+x[1])/2, (y[0]+y[1])/2, (z[0]+z[1])/2)); o = bpy.context.object; o.name = n; o.scale = (x[1]-x[0], y[1]-y[0], z[1]-z[0])
box('Walls', (-2,2), (-2,2), (0,3)); box('Door', (-.5,.5), (-2.1,-1.95), (0,2)); box('Roof', (-2.2,2.2), (-2.2,2.2), (3,3.4)); box('Chimney', (1,1.4), (1,1.4), (3.3,4.5))"""
r = ask(code="for o in list(bpy.data.objects): bpy.data.objects.remove(o)\nturned('Mug', [(0,0),(.4,0),(.4,1),(.35,1),(.35,.06),(0,.06)]); tube('Handle', [(.38,0,.8),(.65,0,.75),(.68,0,.35),(.38,0,.25)], .05)\nm = bpy.data.objects['Mug'].data; import bmesh; b = bmesh.new(); b.from_mesh(m); print('tight', all(len(e.link_faces) == 2 for e in b.edges), round(b.calc_volume(signed=True), 2)); b.free()"); t = str(r); ok("a turned mug is closed, hollow and faces outwards, its handle holds", not r["error"] and "tight True 0.1" in t and not r["odd"], r)
r = ask(code="turned('Tyre', [(.3,0),(.5,0),(.5,.2),(.3,.2)]); [bpy.data.objects.remove(bpy.data.objects[n]) for n in ('Mug', 'Handle', 'Tyre')]"); ok("a turned ring too", not r["error"], r)
r = ask(code=G); ok("quiet about a good house", r["odd"] == [], r["odd"]); r = ask(code="bpy.data.objects['Walls'].location.z += 3"); t = " ".join(r["odd"]); ok("notices walls that float and a door left behind", "In the air" in t and "Walls and Door" in t, t)
r = ask(code=G + "\nfor n in ('Roof', 'Chimney'): bpy.data.objects[n].location.z += 0.25"); ok("says how far a hanging part has to come down", "down by 0.250" in " ".join(r["odd"]), r["odd"])
r = ask(code=G + "\nfor i in range(20): box(f'Dot{i}', (i*.1-1, i*.1-.95), (-1,-.9), (3.36, 3.44) if i else (1, 1.1))"); ok("one of twenty dots out of sight is no fault", not any("Hidden" in x for x in r["odd"]), r["odd"])
ask(code=G); r = ask(code="bpy.data.objects['Door'].location = (0, 0, 1)"); ok("notices a hidden part", "Hidden" in " ".join(r["odd"]), r["odd"])
r = ask(code="bpy.ops.object.camera_add(location=(0,-10,0)); bpy.context.scene.camera = bpy.context.object"); ok("notices a camera that looks elsewhere", "camera does not see" in " ".join(r["odd"]), r["odd"])
ask(code=G + "\nroof = bpy.data.objects['Roof']; paint = material('Paint', (.3, .02, .02)); roof.data.materials.append(paint)"); r = ask(code="roof.location.z += 0.001; paint.roughness = 0.4"); ok("objects and materials keep the names he gave them", not r["error"], r)
r = ask(code="bpy.data.objects.remove(roof)"); r = ask(code="roof.location.z = 1"); ok("a removed one is simply gone", "not defined" in r["error"], r); ask(code=G)
r = ask(render=P + ".png"); ok("says that Blender's start light makes a poor picture", "studio()" in " ".join(r["odd"]) or r["error"], r)
for w in ("corner", "front", "top"): r = ask(code=f"studio('{w}')"); ok(f"studio {w}: everything is in the picture and nothing is odd", not r["error"] and not r["odd"], r)
ask(code="studio()"); r = ask(render=P + ".png"); ok("and a picture is made", os.path.getsize(P + ".png") > 90000, r); os.replace(P + ".png", os.environ.get("KEEP_PICTURE", P + ".png"))
CH = """for o in list(bpy.data.objects): bpy.data.objects.remove(o)
def box(n, x, y, z):
    bpy.ops.mesh.primitive_cube_add(size=1, location=((x[0]+x[1])/2, (y[0]+y[1])/2, (z[0]+z[1])/2)); o = bpy.context.object; o.name = n; o.scale = (x[1]-x[0], y[1]-y[0], z[1]-z[0])
box('Seat', (-.25,.25), (-.25,.25), (.4,.45)); box('Back', (-.25,.25), (.2,.25), (.45,1))
for i, (x, y) in enumerate(((-.2,-.2), (.2,-.2), (-.2,.2), (.2,.2))): box(f'Leg {i+1}', (x-.03,x+.03), (y-.03,y+.03), (0,.4))
"""
r = ask(code=CH + "ring(['Seat', 'Back', 'Leg'], 6, 1.4, 'Chair')"); o = r["scene"]["objects"]; mid = lambda n: [sum(map(float, o[n][k].split(" to "))) / 2 for k in "xy"]; far = lambda n: sum(v * v for v in mid(n)) ** .5
ok("six whole chairs in a circle, looking in, the first one gone", not r["error"] and len(o) == 36 and "Seat" not in o and not any("In the air" in x or "no longer" in x for x in r["odd"]) and "6 groups" in " ".join(r["odd"]) and all(far(f"Chair {i} Back") > far(f"Chair {i} Seat") + .15 for i in range(1, 7)), r["error"] or [len(o), r["odd"][1:], [round(far(f"Chair {i} Back") - far(f"Chair {i} Seat"), 2) for i in range(1, 7)]])
r = ask(code=CH.replace("(.2,.25), (.45,1)", "(-.25,-.2), (.45,1)") + "ring(['Seat', 'Back', 'Leg'], 6, 1.4, 'Chair')"); o = r["scene"]["objects"]; ok("also when it was built the other way round", all(far(f"Chair {i} Back") > far(f"Chair {i} Seat") + .15 for i in range(1, 7)), r["error"])
r = ask(code="bpy.ops.mesh.primitive_cylinder_add(vertices=32); bpy.context.object.name = 'Top'; bpy.ops.object.shade_smooth(); print(sum(not f.use_smooth for f in bpy.context.object.data.polygons))"); r = ask(code="print(sum(not f.use_smooth for f in bpy.data.objects['Top'].data.polygons))"); ok("the flat ends of a cylinder stay flat", r["printed"].strip() == "2", r); ask(code="bpy.data.objects.remove(bpy.data.objects['Top'])")
r = ask(code="move('Chair 1', by=(0, -1, 0), turn=45)"); ok("a whole thing is moved and turned and stays whole", not r["error"] and "6 groups" in " ".join(r["odd"]) and "In the air" not in " ".join(r["odd"]), r["error"] or r["odd"][1:])
BALL = """for o in list(bpy.data.objects): bpy.data.objects.remove(o)
bpy.ops.mesh.primitive_plane_add(size=6); bpy.context.object.name = 'Floor'; bpy.ops.mesh.primitive_uv_sphere_add(radius=.5, location=(0, 0, .5)); b = bpy.context.object; b.name = 'Ball'; bpy.context.scene.frame_end = 70
for f, z in ((1, .5), (10, 1.5), (20, .5), (30, .9), (40, .5), (50, LAST), (60, .5), (70, .5)): b.location.z = z; b.keyframe_insert('location', index=2, frame=f)"""
r = ask(code=BALL.replace("LAST", ".7")); ok("reads three bounces from the animation", "up and down again 3 times" in " ".join(r.get("motion", [])) and not r["odd"], r.get("motion", r["error"]))
r = ask(code=BALL.replace("LAST", ".4")); ok("notices a ball that dives into the floor", "2 times" in " ".join(r["motion"]) and "Sinks into Floor: Ball, 0.10 deep at frame 50" in " ".join(r["odd"]), [r["motion"], r["odd"]])
PIE = """for o in list(bpy.data.objects): bpy.data.objects.remove(o)
bpy.ops.mesh.primitive_cylinder_add(radius=1.6, depth=.08, location=(0, 0, -.04)); bpy.context.object.name = 'Plate'; bpy.ops.mesh.primitive_torus_add(major_radius=.9, minor_radius=.42, location=(0, 0, .42)); bpy.context.object.name = 'Donut'
for i in range(30): bpy.ops.mesh.primitive_uv_sphere_add(radius=.04, segments=8, ring_count=6, location=(.9*math.cos(i), .9*math.sin(i), .85)); bpy.context.object.name = f'Dot{i}'
"""
r = ask(code=PIE + "studio()", render=P + "2.png"); ok("a big thing with tiny dots is wholly in the picture", not r["error"] and not r["odd"], [r["error"], r["odd"]]); os.replace(P + "2.png", os.environ.get("KEEP_PICTURE", P + "2.png").replace(".png", "-2.png"))
r = ask(code=PIE + "c = bpy.data.cameras.new('C'); o = bpy.data.objects.new('C', c); bpy.context.scene.collection.objects.link(o); bpy.context.scene.camera = o; o.location = (0, -2, 1.6); o.rotation_euler = (1, 0, 0)"); ok("and is noticed when it is cut off", any("Cut off" in x or "does not see" in x for x in r["odd"]), r["odd"])
ask(code=BALL.replace("LAST", ".7") + "\nstudio()\nbpy.context.scene.camera.location *= 0.6"); r = ask(render=P + ".mp4"); ok("no film while the ball flies out of the picture", "not made yet" in r["error"] and "Leaves the camera" in " ".join(r["odd"]), [r["error"], r["odd"]])
r = ask(code="studio()\nbpy.context.scene.frame_end = 40", render=P + ".mp4"); ok("studio keeps the whole way of the ball in the picture", not r["error"] and not r["odd"], [r["error"], r["odd"]])
t = time.time(); r = ask(code="studio()\nbpy.context.scene.frame_end = 24", render=P + ".mp4"); ok(f"a film of one second, {time.time() - t:.0f} s", os.path.getsize(P + ".mp4") > 5000 and r["size"] == [960, 540], r)
t = time.time(); r = ask(code="while True: pass"); ok(f"an endless loop is stopped, {time.time() - t:.0f} s", "longer than" in r["error"], r)
open(P + ".end", "w").close(); p.wait(10); print(f"{good} good, {bad} bad"); raise SystemExit(bad > 0)
