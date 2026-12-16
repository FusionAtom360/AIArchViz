# Fixed script run by the generator's Python in the work directory (spec 10.6,
# T-515, DEC-52). It is never built from user input. Reads prompt.txt (UTF-8) or
# input.png, and seed.txt; writes basecolor.png, normal.png (OpenGL),
# height.png, roughness.png and metallic.png, square and tileable. Environment:
# ARCHVIZ_MODEL_DIR (the StableMaterials repository; the runner has checked the
# hash of its pipeline.py). Runs offline.

import json, os, sys, time

t0 = time.time()
model = os.environ["ARCHVIZ_MODEL_DIR"]
sys.path.insert(0, model)
import torch
from PIL import Image
from torchvision.transforms.functional import to_pil_image
from pipeline import StableMaterialsPipeline

seed = int(open("seed.txt").read().strip())
if os.path.exists("prompt.txt"):
    prompt = open("prompt.txt", encoding="utf-8").read()
else:
    prompt = Image.open("input.png").convert("RGB")

torch.cuda.reset_peak_memory_stats()
pipe = StableMaterialsPipeline.from_pretrained(
    model, torch_dtype=torch.float16, use_safetensors=True, local_files_only=True
).to("cuda")
pipe.set_progress_bar_config(disable=True)

torch.manual_seed(seed)  # the tileable roll draws from the global generator
made = pipe(
    prompt=prompt,
    guidance_scale=10.0,
    tileable=True,
    num_inference_steps=50,
    generator=torch.Generator("cuda").manual_seed(seed),
).images[0]

for name in ("basecolor", "normal", "height", "roughness", "metallic"):
    image = getattr(made, name)
    if not isinstance(image, Image.Image):
        image = to_pil_image(image)
    image.save(name + ".png")

print(json.dumps({"total_s": time.time() - t0,
                  "peak_vram_mb": torch.cuda.max_memory_allocated() / 2**20}))
