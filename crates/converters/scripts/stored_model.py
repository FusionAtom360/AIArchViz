# Fixed script run by headless Blender in the work directory (spec 10.5). It is
# never built from user input. Reads input.glb, input.gltf or input.obj (an OBJ
# in millimeters, z up) and writes output.obj in the text form core parses
# (crates/core/src/model_mesh.rs), followed by the images, one "i" line each.
# Node transforms are applied; positions are millimeters, z up.
import base64
import json
import math
import os

import bpy
from mathutils import Matrix


def clamp(v, top=1.0):
    return min(max(float(v), 0.0), top)


def finish(material):
    """The lines for what a glTF material says of emission and alpha."""
    lines = []
    mode = material.get("alphaMode")
    if mode in ("MASK", "BLEND"):
        color = material.get("pbrMetallicRoughness", {}).get("baseColorFactor")
        opacity = clamp(color[3]) if color else 1.0
        if mode == "MASK":
            cutoff = clamp(material.get("alphaCutoff", 0.5))
            lines.append("a mask %.6f %.6f" % (opacity, cutoff))
        else:
            lines.append("a blend %.6f" % opacity)
    factor = [clamp(c) for c in material.get("emissiveFactor", (0, 0, 0))]
    extension = material.get("extensions", {}).get("KHR_materials_emissive_strength", {})
    strength = clamp(extension.get("emissiveStrength", 1.0), 1000.0)
    if max(factor) > 0 and strength > 0:
        lines.append("e %.6f %.6f %.6f %.6f" % (*factor, strength))
    return lines


def tagged(name):
    """A copy of the input with each material's finish in its extras, which the
    importer keeps on the Blender material: what the file says, not what can
    be read back from the nodes made of it."""
    with open(name, "rb") as f:
        data = f.read()
    binary = data[:4] == b"glTF"
    length = int.from_bytes(data[12:16], "little") if binary else 0
    root = json.loads(data[20 : 20 + length] if binary else data)
    for material in root.get("materials", []):
        extras = material.get("extras")
        extras = dict(extras) if isinstance(extras, dict) else {}
        extras["archviz"] = "\n".join(finish(material))
        material["extras"] = extras
    text = json.dumps(root).encode("utf-8")
    if binary:
        text += b" " * (-len(text) % 4)
        rest = data[20 + length :]
        size = (20 + len(text) + len(rest)).to_bytes(4, "little")
        data = data[:8] + size + len(text).to_bytes(4, "little") + b"JSON" + text + rest
    else:
        data = text
    out = "tagged" + os.path.splitext(name)[1]
    with open(out, "wb") as f:
        f.write(data)
    return out


bpy.ops.wm.read_factory_settings(use_empty=True)
if os.path.exists("input.obj"):
    bpy.ops.wm.obj_import(
        filepath=os.path.abspath("input.obj"), forward_axis="Y", up_axis="Z"
    )
    to_mm = 1.0
else:
    name = "input.glb" if os.path.exists("input.glb") else "input.gltf"
    bpy.ops.import_scene.gltf(filepath=os.path.abspath(tagged(name)))
    to_mm = 1000.0

objects = sorted(
    (o for o in bpy.context.scene.objects if o.type == "MESH"), key=lambda o: o.name
)
if not objects:
    raise SystemExit(3)
bpy.context.view_layer.update()

logs = []
images = []


def log(text):
    if text not in logs:
        logs.append(text)


def image_index(image):
    for n, known in enumerate(images):
        if known == image:
            return n
    images.append(image)
    return len(images) - 1


def trace(socket):
    """The image feeding a socket, if any, and the constant factor on it."""
    if not socket.is_linked:
        return None, socket.default_value
    node = socket.links[0].from_node
    if node.type == "TEX_IMAGE":
        return node.image, None
    image, factor = None, None
    for i in node.inputs:
        if not i.enabled or i.name in ("Factor", "Fac", "Strength"):
            continue
        if i.is_linked:
            found, inner = trace(i)
            image = image or found
            factor = factor if inner is None else inner
        elif node.type in ("MIX", "MIX_RGB", "MATH", "VECTOR_MATH"):
            factor = i.default_value
    return image, factor


def material_lines(material):
    base = [0.5, 0.5, 0.5]
    metallic, roughness = 0.0, 0.5
    textures = []
    said = material.get("archviz", "") if material else ""
    extra = said.split("\n") if said else []
    shader = None
    if material and material.node_tree:
        for node in material.node_tree.nodes:
            if node.type == "BSDF_PRINCIPLED":
                shader = node
    if shader is None:
        log("a part without a material got the default: mid gray, not metallic")
    else:
        image, factor = trace(shader.inputs["Base Color"])
        if factor is not None:
            base = [clamp(c) for c in list(factor)[:3]]
        else:
            base = [1.0, 1.0, 1.0]
        if image:
            textures.append(("base_color", image_index(image)))
        packed = None
        values = []
        for key in ("Metallic", "Roughness"):
            image, factor = trace(shader.inputs[key])
            values.append(1.0 if factor is None else clamp(factor))
            packed = packed or image
        metallic, roughness = values
        if packed:
            textures.append(("metallic_roughness", image_index(packed)))
        if shader.inputs["Normal"].is_linked:
            image, _ = trace(shader.inputs["Normal"])
            if image:
                textures.append(("normal", image_index(image)))
        for node in material.node_tree.nodes:
            if node.type == "GROUP" and "Occlusion" in node.inputs:
                if node.inputs["Occlusion"].is_linked:
                    image, _ = trace(node.inputs["Occlusion"])
                    if image:
                        textures.append(("occlusion", image_index(image)))
        if any(line.startswith("e ") for line in extra):
            image, _ = trace(shader.inputs["Emission Color"])
            if image:
                textures.append(("emissive", image_index(image)))
    values = base + [metallic, roughness]
    lines = ["m " + " ".join("%.6f" % v for v in values)] + extra
    lines += ["t %s %d" % t for t in textures]
    return lines


def area_is_zero(a, b, c):
    """On the values as written, to the nanometer."""
    a, b, c = ([round(v * 1000000) for v in p] for p in (a, b, c))
    u = [b[i] - a[i] for i in range(3)]
    v = [c[i] - a[i] for i in range(3)]
    return (
        u[1] * v[2] == u[2] * v[1]
        and u[2] * v[0] == u[0] * v[2]
        and u[0] * v[1] == u[1] * v[0]
    )


groups = {}
for obj in objects:
    mesh = obj.data
    matrix = obj.matrix_world.copy()
    linear = matrix.to_3x3()
    normal_matrix = linear.inverted_safe().transposed()
    mirrored = linear.determinant() < 0
    if not mesh.has_custom_normals:
        mesh.shade_smooth()
        mesh.set_sharp_from_angle(angle=math.radians(30))
        log("normals smoothed with a 30 degree split")
    if len(mesh.uv_layers) > 1:
        log("only the first texture coordinate set was kept")
    uvs = mesh.uv_layers[0].uv if mesh.uv_layers else None
    mesh.calc_loop_triangles()
    normals = mesh.corner_normals
    for tri in mesh.loop_triangles:
        points = [(matrix @ mesh.vertices[v].co) * to_mm for v in tri.vertices]
        if area_is_zero(*points):
            continue
        corners = []
        for point, loop in zip(points, tri.loops):
            n = (normal_matrix @ normals[loop].vector).normalized()
            values = list(point) + list(n)
            if uvs:
                u, v = uvs[loop].vector
                values += [u, 1.0 - v]
            corners.append("v " + " ".join("%.6f" % x for x in values))
        if mirrored:
            corners.reverse()
        material = None
        if tri.material_index < len(obj.material_slots):
            material = obj.material_slots[tri.material_index].material
        key = material.name if material else ""
        groups.setdefault(key, (material, []))[1].extend(corners)

body = []
for key in sorted(groups):
    material, corners = groups[key]
    body += material_lines(material) + corners

for n, image in enumerate(images):
    if image.packed_file:
        data = image.packed_file.data
    else:
        with open(bpy.path.abspath(image.filepath), "rb") as f:
            data = f.read()
    body.append("i %d %s" % (n, base64.b64encode(data).decode("ascii")))

with open("output.obj", "w", encoding="ascii", newline="\n") as out:
    out.write("".join("log %s\n" % t for t in logs))
    out.write("".join(line + "\n" for line in body))
