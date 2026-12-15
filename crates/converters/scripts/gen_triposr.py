# Fixed script run by the generator's Python in the work directory (spec 10.6,
# T-505). It is never built from user input. Reads input.img (PNG or JPEG) and
# seed.txt, writes output.obj: an ASCII OBJ in millimeters, z up, facing -y,
# with the largest extent 1000 mm. The scale is arbitrary; core scales it to
# the declared length. Environment: ARCHVIZ_MODEL_DIR (TripoSR source) and
# ARCHVIZ_WEIGHTS_DIR (config.yaml, model.ckpt). Runs offline.

import os, sys, time, json
t0 = time.time()
sys.path.insert(0, os.environ["ARCHVIZ_MODEL_DIR"])
import numpy as np, torch
from PIL import Image
from tsr.system import TSR
from tsr.utils import remove_background, resize_foreground

seed = int(open("seed.txt").read().strip())
torch.manual_seed(seed); np.random.seed(seed)
dev = "cuda"
torch.cuda.reset_peak_memory_stats()
t_load = time.time()
model = TSR.from_pretrained(os.environ["ARCHVIZ_WEIGHTS_DIR"], config_name="config.yaml", weight_name="model.ckpt")
model.renderer.set_chunk_size(8192)
model.to(dev)
t_loaded = time.time()
img = Image.open("input.img").convert("RGBA")
arr = np.array(img).astype(np.float32) / 255.0
# foreground (alpha) composited on mid grey, as TripoSR expects
if arr[..., 3].min() < 1.0:
    img = resize_foreground(img, 0.85)
    arr = np.array(img).astype(np.float32) / 255.0
    arr = arr[..., :3] * arr[..., 3:4] + (1 - arr[..., 3:4]) * 0.5
    img = Image.fromarray((arr * 255.0).astype(np.uint8))
else:
    img = img.convert("RGB")
t_pre = time.time()
with torch.no_grad():
    codes = model([img], device=dev)
    t_enc = time.time()
    # The largest marching-cubes grid whose mesh fits the 100,000-triangle budget (10.3).
    for res in (192, 160, 128, 96):
        mesh = model.extract_mesh(codes, False, resolution=res)[0]
        if len(mesh.faces) <= 100000:
            break
t_done = time.time()
v = np.asarray(mesh.vertices, dtype=np.float64); f = np.asarray(mesh.faces)
# TripoSR output is z up and faces +x (checked on the Tormach photo: its pendant arm is on the
# photo's right); this scene is z up and faces -y: (x, y, z) -> (y, -x, z), a rotation.
v = np.stack([v[:, 1], -v[:, 0], v[:, 2]], axis=1)
v = v - v.min(axis=0)
v = v * (1000.0 / v.max())          # largest extent 1000 mm; core scales it
with open("output.obj", "w") as o:
    for p in v: o.write("v %.6f %.6f %.6f\n" % tuple(p))
    for t in f: o.write("f %d %d %d\n" % (t[0] + 1, t[1] + 1, t[2] + 1))
print(json.dumps({"load_s": t_loaded - t_load, "encode_s": t_enc - t_pre, "extract_s": t_done - t_enc,
  "total_s": time.time() - t0, "peak_vram_mb": torch.cuda.max_memory_allocated() / 2**20,
  "mc_resolution": res, "verts": len(v), "faces": len(f), "extent_mm": v.max(axis=0).tolist()}))
