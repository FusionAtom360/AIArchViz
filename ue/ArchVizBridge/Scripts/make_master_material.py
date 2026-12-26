# SPDX-License-Identifier: MIT
"""Creates the plugin's master material (T-404, T-513), developer tooling (spec 12.2).

Run from the repository root, after `cargo xtask ue-build` has linked the
plugin into the host project:

    UnrealEditor-Cmd.exe <root>/ue/ArchVizHost/ArchVizHost.uproject
        -EnablePlugins=PythonScriptPlugin -run=pythonscript
        -script=<root>/ue/ArchVizBridge/Scripts/make_master_material.py

The material is world-aligned: its pattern is laid out in world centimeters on
the plane each face is closest to, so it does not depend on mesh UVs.
`TileWidth` and `TileHeight` are the sides of one repeat in centimeters, from
the material's tile size in scene.json, so one repeat spans exactly that
length in the world. Each face is mapped as its viewer sees it, on whichever
side they stand: u runs to their right and v runs down the wall, as an image's
rows do (on a floor, with north up, v runs south).

A material has either maps or values:

* `Checker` 1 draws a square checker of `Color` (a material the scene does not
  describe); 0 draws `Color` flat (a Proxy: its values).
* `Use<Map>Map` 1 takes the map's texture over the value (`Color`, `Roughness`,
  `Metallic`, 1 for occlusion, the face's own normal).

`UseMeshUV` 1 takes the mesh's own texture coordinates instead (a model's
materials, T-517; the mesh's u runs right and v down the image, as in glTF),
and reads the normal map in the frame those coordinates make on the surface.
`MeshUvScaleU` and `MeshUvScaleV` multiply them: a door's coordinates are in
meters, so its texture moves with the leaf and keeps its tile size (T-627).
`UseMetallicRoughnessMap` 1 reads glTF's packed map: roughness in green and
metallic in blue, each times its value.

Three more materials of the same graph draw a model's material that gives off
light or is not opaque (T-630): `M_ArchVizModel`, `M_ArchVizModelMasked` and
`M_ArchVizModelBlend`. Each adds `Emissive` (a linear color, times
`EmissiveTexture` with `UseEmissiveMap` 1) times `Luminance` (cd/m2). The last
two are two sided; their alpha is `Opacity` times the base color map's alpha,
and the masked one draws nothing below `Cutoff`.

The package's normal maps are OpenGL (green up the image), as glTF has them,
and are read in world space on the plane each face is closest to, so the
material needs no tangents from the mesh.
"""

import unreal

FOLDER = "/ArchVizBridge"
NAME = "M_ArchVizWorldAligned"
# The model materials built from the same graph (T-630): a model's material
# that gives off light, is cut out or is see-through.
MODELS = {
    "M_ArchVizModel": unreal.BlendMode.BLEND_OPAQUE,
    "M_ArchVizModelMasked": unreal.BlendMode.BLEND_MASKED,
    "M_ArchVizModelBlend": unreal.BlendMode.BLEND_TRANSLUCENT,
}
# The engine clips a masked surface below this.
CLIP = 0.3333
TILE_SIZE_CM = 30.48

# Defaults for the texture parameters, so the material compiles with no maps:
# the instance overrides each one it has a file for.
WHITE = "/Engine/EngineResources/WhiteSquareTexture"

UV_CODE = """
float3 A = abs(N);
// u runs to the viewer's right on whichever side of the face they stand.
float2 UV = A.z >= A.x && A.z >= A.y ? float2(sign(N.z) * P.x, P.y)
    : (A.x >= A.y ? float2(-sign(N.x) * P.y, -P.z) : float2(sign(N.y) * P.x, -P.z));
return UV / float2(TileWidth, TileHeight);
"""

MESH_UV_CODE = "return UV * float2(U, V);"

CHECKER_CODE = """
int2 Cell = int2(floor(UV));
return Color * ((Checker > 0.5 && ((Cell.x + Cell.y) & 1)) ? 0.7 : 1.0);
"""

NORMAL_CODE = """
float3 Face = normalize(N);
float3 Map = normalize(S * 2 - 1);
if (UseMesh > 0.5)
{
    // The model's own texture coordinates: the directions u and v grow in the
    // world, from how position and coordinate change across the pixel.
    float3 E1 = ddx(P);
    float3 E2 = ddy(P);
    float2 D1 = ddx(UV);
    float2 D2 = ddy(UV);
    float Det = D1.x * D2.y - D2.x * D1.y;
    if (abs(Det) < 1e-20) { return Face; }
    float3 Tu = (E1 * D2.y - E2 * D1.y) / Det;
    float3 Tv = (E2 * D1.x - E1 * D2.x) / Det;
    Tu = normalize(Tu - Face * dot(Face, Tu));
    // v runs down the image, and the map's green runs up it.
    float3 Up = normalize(-Tv + Face * dot(Face, Tv));
    return Use > 0.5 ? normalize(Tu * Map.x + Up * Map.y + Face * Map.z) : Face;
}
float3 A = abs(N);
float3 T, B;
// T is the direction u grows, B the way up the image, as in the UV code.
if (A.z >= A.x && A.z >= A.y) { T = float3(sign(N.z), 0, 0); B = float3(0, -1, 0); }
else if (A.x >= A.y) { T = float3(0, -sign(N.x), 0); B = float3(0, 0, 1); }
else { T = float3(sign(N.y), 0, 0); B = float3(0, 0, 1); }
return Use > 0.5 ? normalize(T * Map.x + B * Map.y + Face * Map.z) : Face;
"""

# glTF's packed map: roughness in green and metallic in blue, each times its factor.
GREEN_CODE = "return V * S.g;"
BLUE_CODE = "return V * S.b;"


def main():
    build(NAME, None)
    for name, blend in MODELS.items():
        build(name, blend)


def build(name, blend):
    """The walls' material, or with `blend` a model's in that blend mode."""
    path = f"{FOLDER}/{name}"
    library = unreal.MaterialEditingLibrary
    # An existing material is emptied and built again in place: an unattended
    # editor cannot replace an asset it has loaded.
    # (The asset registry of a commandlet may not have scanned it yet, so
    # loading it by path is the test, not `does_asset_exist`.)
    material = unreal.load_asset(path)
    if material:
        library.delete_all_material_expressions(material)
    else:
        material = unreal.AssetToolsHelpers.get_asset_tools().create_asset(
            name, FOLDER, unreal.Material, unreal.MaterialFactoryNew()
        )
    # The normal is in world space, not in the tangent space of the mesh.
    material.set_editor_property("tangent_space_normal", False)

    def node(kind, x, y):
        return library.create_material_expression(material, kind, x, y)

    def scalar(name, default, y):
        parameter = node(unreal.MaterialExpressionScalarParameter, -900, y)
        parameter.set_editor_property("parameter_name", name)
        parameter.set_editor_property("default_value", default)
        return parameter

    def texture(name, sampler, y, uv):
        parameter = node(unreal.MaterialExpressionTextureSampleParameter2D, -250, y)
        parameter.set_editor_property("parameter_name", name)
        parameter.set_editor_property("sampler_type", sampler)
        parameter.set_editor_property("texture", unreal.load_asset(WHITE))
        connect(uv, "", parameter, "UVs")
        return parameter

    def connect(source, output, target, pin):
        if not library.connect_material_expressions(source, output, target, pin):
            raise RuntimeError(f"cannot connect {pin}")

    def custom(inputs, code, kind, x, y):
        pins = []
        for name in inputs:
            pin = unreal.CustomInput()
            pin.set_editor_property("input_name", name)
            pins.append(pin)
        expression = node(unreal.MaterialExpressionCustom, x, y)
        expression.set_editor_property("inputs", pins)
        expression.set_editor_property("code", code)
        expression.set_editor_property("output_type", kind)
        for name, source in inputs.items():
            connect(source, "", expression, name)
        return expression

    def lerp(a, a_output, b, b_output, alpha, x, y):
        expression = node(unreal.MaterialExpressionLinearInterpolate, x, y)
        connect(a, a_output, expression, "A")
        connect(b, b_output, expression, "B")
        connect(alpha, "", expression, "Alpha")
        return expression

    position = node(unreal.MaterialExpressionWorldPosition, -900, 0)
    normal = node(unreal.MaterialExpressionVertexNormalWS, -900, 100)
    tile_width = scalar("TileWidth", TILE_SIZE_CM, 200)
    tile_height = scalar("TileHeight", TILE_SIZE_CM, 300)
    checker = scalar("Checker", 1.0, 400)
    use_base = scalar("UseBaseColorMap", 0.0, 500)
    use_normal = scalar("UseNormalMap", 0.0, 600)
    use_roughness = scalar("UseRoughnessMap", 0.0, 700)
    use_metallic = scalar("UseMetallicMap", 0.0, 800)
    use_occlusion = scalar("UseAmbientOcclusionMap", 0.0, 900)
    roughness = scalar("Roughness", 0.8, 1000)
    metallic = scalar("Metallic", 0.0, 1100)
    color = node(unreal.MaterialExpressionVectorParameter, -900, 1200)
    color.set_editor_property("parameter_name", "Color")
    color.set_editor_property("default_value", unreal.LinearColor(0.5, 0.5, 0.5, 1.0))
    one = node(unreal.MaterialExpressionConstant, -900, 1300)
    one.set_editor_property("r", 1.0)

    types = unreal.CustomMaterialOutputType
    world_uv = custom(
        {"P": position, "N": normal, "TileWidth": tile_width, "TileHeight": tile_height},
        UV_CODE,
        types.CMOT_FLOAT2,
        -700,
        100,
    )
    # A model's materials use its own texture coordinates (T-517); walls,
    # floors and ceilings keep the world-aligned ones.
    use_mesh_uv = scalar("UseMeshUV", 0.0, 1400)
    use_packed = scalar("UseMetallicRoughnessMap", 0.0, 1500)
    coordinate = node(unreal.MaterialExpressionTextureCoordinate, -900, 1600)
    mesh_uv = custom(
        {"UV": coordinate, "U": scalar("MeshUvScaleU", 1.0, 1700), "V": scalar("MeshUvScaleV", 1.0, 1800)},
        MESH_UV_CODE,
        types.CMOT_FLOAT2,
        -700,
        200,
    )
    uv = lerp(world_uv, "", mesh_uv, "", use_mesh_uv, -450, 100)
    flat = custom({"UV": uv, "Color": color, "Checker": checker}, CHECKER_CODE, types.CMOT_FLOAT3, -250, 0)

    # Every node says Color, the sampler type its default texture has: the
    # compiler refuses a node whose type disagrees with its default, and the
    # material then draws as the engine's default material. Whether a map is
    # read as sRGB is the texture's own flag, set when the plugin loads it.
    color_type = unreal.MaterialSamplerType.SAMPLERTYPE_COLOR
    base_map = texture("BaseColorTexture", color_type, 100, uv)
    normal_map = texture("NormalTexture", color_type, 400, uv)
    roughness_map = texture("RoughnessTexture", color_type, 700, uv)
    metallic_map = texture("MetallicTexture", color_type, 1000, uv)
    occlusion_map = texture("AmbientOcclusionTexture", color_type, 1300, uv)

    packed_map = texture("MetallicRoughnessTexture", color_type, 1600, uv)
    green = custom({"V": roughness, "S": packed_map}, GREEN_CODE, types.CMOT_FLOAT1, -100, 1600)
    blue = custom({"V": metallic, "S": packed_map}, BLUE_CODE, types.CMOT_FLOAT1, -100, 1700)

    base = lerp(flat, "", base_map, "RGB", use_base, 100, 0)
    plain_rough = lerp(roughness, "", roughness_map, "R", use_roughness, 100, 300)
    rough = lerp(plain_rough, "", green, "", use_packed, 300, 300)
    plain_metal = lerp(metallic, "", metallic_map, "R", use_metallic, 100, 600)
    metal = lerp(plain_metal, "", blue, "", use_packed, 300, 600)
    occlusion = lerp(one, "", occlusion_map, "R", use_occlusion, 100, 900)
    world_normal = custom(
        {"S": normal_map, "N": normal, "Use": use_normal, "P": position, "UV": uv, "UseMesh": use_mesh_uv},
        NORMAL_CODE,
        types.CMOT_FLOAT3,
        100,
        1200,
    )

    properties = unreal.MaterialProperty
    if blend is not None:
        material.set_editor_property("blend_mode", blend)
        emissive = node(unreal.MaterialExpressionVectorParameter, -900, 1900)
        emissive.set_editor_property("parameter_name", "Emissive")
        emissive.set_editor_property("default_value", unreal.LinearColor(0.0, 0.0, 0.0, 1.0))
        emissive_map = texture("EmissiveTexture", color_type, 1900, uv)
        white = node(unreal.MaterialExpressionConstant3Vector, -250, 2100)
        white.set_editor_property("constant", unreal.LinearColor(1.0, 1.0, 1.0, 1.0))
        given = lerp(white, "", emissive_map, "RGB", scalar("UseEmissiveMap", 0.0, 2000), 100, 1900)
        glow = custom(
            {"Map": given, "Color": emissive, "Nits": scalar("Luminance", 0.0, 2100)},
            "return Map * Color * Nits;",
            types.CMOT_FLOAT3,
            300,
            1900,
        )
        if not library.connect_material_property(glow, "", properties.MP_EMISSIVE_COLOR):
            raise RuntimeError("cannot connect the glow")
    if blend in (unreal.BlendMode.BLEND_MASKED, unreal.BlendMode.BLEND_TRANSLUCENT):
        # Both sides are drawn: what is cut out or see-through shows its back.
        material.set_editor_property("two_sided", True)
        side = node(unreal.MaterialExpressionTwoSidedSign, -100, 2300)
        world_normal = custom(
            {"N": world_normal, "Side": side}, "return N * Side;", types.CMOT_FLOAT3, 300, 1200
        )
        alpha = lerp(one, "", base_map, "A", use_base, 100, 2200)
        alpha = custom(
            {"A": alpha, "Opacity": scalar("Opacity", 1.0, 2400)},
            "return A * Opacity;",
            types.CMOT_FLOAT1,
            300,
            2200,
        )
        if blend == unreal.BlendMode.BLEND_MASKED:
            mask = custom(
                {"A": alpha, "Cutoff": scalar("Cutoff", 0.5, 2500)},
                f"return A - Cutoff + {CLIP};",
                types.CMOT_FLOAT1,
                500,
                2200,
            )
            target = properties.MP_OPACITY_MASK
        else:
            material.set_editor_property(
                "translucency_lighting_mode",
                unreal.TranslucencyLightingMode.TLM_SURFACE_PER_PIXEL_LIGHTING,
            )
            material.set_editor_property("screen_space_reflections", True)
            mask, target = alpha, properties.MP_OPACITY
        if not library.connect_material_property(mask, "", target):
            raise RuntimeError("cannot connect the alpha")
    for source, prop in (
        (base, properties.MP_BASE_COLOR),
        (rough, properties.MP_ROUGHNESS),
        (metal, properties.MP_METALLIC),
        (occlusion, properties.MP_AMBIENT_OCCLUSION),
        (world_normal, properties.MP_NORMAL),
    ):
        if not library.connect_material_property(source, "", prop):
            raise RuntimeError(f"cannot connect {prop}")

    library.recompile_material(material)
    if not unreal.EditorAssetLibrary.save_asset(path, only_if_is_dirty=False):
        raise RuntimeError(f"cannot save {path}")
    unreal.log(f"saved {path}")


main()
