# SPDX-License-Identifier: MIT
"""Creates the plugin's master material (T-404), developer tooling (spec 12.2).

Run from the repository root, after `cargo xtask ue-build` has linked the
plugin into the host project:

    UnrealEditor-Cmd.exe <root>/ue/ArchVizHost/ArchVizHost.uproject
        -EnablePlugins=PythonScriptPlugin -run=pythonscript
        -script=<root>/ue/ArchVizBridge/Scripts/make_master_material.py

The material is world-aligned: its pattern is laid out in world centimeters on
the plane each face is closest to, so it does not depend on mesh UVs, and
`TileSize` is the side of one tile in centimeters. Until materials carry
values (T-510, T-513), a tile is a checker square of `Color`.
"""

import unreal

FOLDER = "/ArchVizBridge"
NAME = "M_ArchVizWorldAligned"
PATH = f"{FOLDER}/{NAME}"
TILE_SIZE_CM = 30.48

CODE = """
float3 A = abs(N);
float2 UV = A.z >= A.x && A.z >= A.y ? P.xy : (A.x >= A.y ? P.yz : P.xz);
int2 Cell = int2(floor(UV / TileSize));
return Color * (((Cell.x + Cell.y) & 1) ? 0.7 : 1.0);
"""


def main():
    library = unreal.MaterialEditingLibrary
    if unreal.EditorAssetLibrary.does_asset_exist(PATH):
        unreal.EditorAssetLibrary.delete_asset(PATH)
    material = unreal.AssetToolsHelpers.get_asset_tools().create_asset(
        NAME, FOLDER, unreal.Material, unreal.MaterialFactoryNew()
    )

    def node(kind, x, y):
        return library.create_material_expression(material, kind, x, y)

    position = node(unreal.MaterialExpressionWorldPosition, -600, 0)
    normal = node(unreal.MaterialExpressionVertexNormalWS, -600, 150)
    tile = node(unreal.MaterialExpressionScalarParameter, -600, 300)
    tile.set_editor_property("parameter_name", "TileSize")
    tile.set_editor_property("default_value", TILE_SIZE_CM)
    color = node(unreal.MaterialExpressionVectorParameter, -600, 400)
    color.set_editor_property("parameter_name", "Color")
    color.set_editor_property("default_value", unreal.LinearColor(0.5, 0.5, 0.5, 1.0))

    sources = {"P": position, "N": normal, "TileSize": tile, "Color": color}
    inputs = []
    for name in sources:
        pin = unreal.CustomInput()
        pin.set_editor_property("input_name", name)
        inputs.append(pin)
    custom = node(unreal.MaterialExpressionCustom, -250, 100)
    custom.set_editor_property("inputs", inputs)
    custom.set_editor_property("code", CODE)
    custom.set_editor_property("output_type", unreal.CustomMaterialOutputType.CMOT_FLOAT3)
    for name, source in sources.items():
        if not library.connect_material_expressions(source, "", custom, name):
            raise RuntimeError(f"cannot connect {name}")

    roughness = node(unreal.MaterialExpressionConstant, -250, 400)
    roughness.set_editor_property("r", 0.8)
    properties = unreal.MaterialProperty
    if not library.connect_material_property(custom, "", properties.MP_BASE_COLOR):
        raise RuntimeError("cannot connect the base color")
    if not library.connect_material_property(roughness, "", properties.MP_ROUGHNESS):
        raise RuntimeError("cannot connect the roughness")

    library.recompile_material(material)
    if not unreal.EditorAssetLibrary.save_asset(PATH, only_if_is_dirty=False):
        raise RuntimeError(f"cannot save {PATH}")
    unreal.log(f"saved {PATH}")


main()
