# Fixed script run by headless Blender in the work directory (spec 10.5). It is
# never built from user input. Reads input.obj, writes output.obj. Both are in
# millimeters and the axes are left as they are. Cleanup only removes what has
# no volume (loose vertices and edges, repeated vertices), makes face
# directions consistent and triangulates.
import os
import bpy

bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.wm.obj_import(
    filepath=os.path.abspath("input.obj"), forward_axis="Y", up_axis="Z"
)
meshes = [o for o in bpy.context.scene.objects if o.type == "MESH"]
if not meshes:
    raise SystemExit(3)
bpy.ops.object.select_all(action="DESELECT")
for o in meshes:
    o.select_set(True)
bpy.context.view_layer.objects.active = meshes[0]
bpy.ops.object.join()
bpy.ops.object.mode_set(mode="EDIT")
bpy.ops.mesh.select_all(action="SELECT")
bpy.ops.mesh.remove_doubles(threshold=0.0)
bpy.ops.mesh.delete_loose(use_verts=True, use_edges=True, use_faces=False)
bpy.ops.mesh.normals_make_consistent(inside=False)
bpy.ops.mesh.quads_convert_to_tris(quad_method="BEAUTY", ngon_method="BEAUTY")
bpy.ops.object.mode_set(mode="OBJECT")
bpy.ops.wm.obj_export(
    filepath=os.path.abspath("output.obj"),
    forward_axis="Y",
    up_axis="Z",
    global_scale=1.0,
    apply_modifiers=False,
    export_materials=False,
    export_normals=False,
    export_uv=False,
    export_triangulated_mesh=True,
)
