# Only the program that started Blender has the other ends of these pipes.
def serve():
    with os.fdopen(os.dup(0), "rb") as incoming, os.fdopen(os.dup(1), "wb") as outgoing:
        for line in incoming:
            if len(line) > 2_000_000: return
            box = queue.Queue()
            jobs.put((json.loads(line), box))
            outgoing.write(b"\nRONIN " + json.dumps(box.get(), default=str).encode() + b"\n")
            outgoing.flush()
    if bpy.app.background: os._exit(0)
