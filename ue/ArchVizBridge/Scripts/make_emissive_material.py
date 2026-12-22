# SPDX-License-Identifier: MIT
"""Creates the plugin's emissive material (T-561), developer tooling (spec 12.2).

Run from the repository root, after `cargo xtask ue-build` has linked the
plugin into the host project, as `make_master_material.py` is run:

    UnrealEditor-Cmd.exe <root>/ue/ArchVizHost/ArchVizHost.uproject
        -EnablePlugins=PythonScriptPlugin -run=pythonscript
        -script=<root>/ue/ArchVizBridge/Scripts/make_emissive_material.py

The material is a lamp's lens or tube. It is a lit surface of `Color` and
`Roughness`, so a lamp that is off still looks like glass, and it gives off
`Emissive` (the light's color) times `Luminance` (candelas per square meter).
"""

import unreal

FOLDER = "/ArchVizBridge"
NAME = "M_ArchVizEmissive"
PATH = f"{FOLDER}/{NAME}"


def main():
    library = unreal.MaterialEditingLibrary
    material = unreal.load_asset(PATH)
    if material:
        library.delete_all_material_expressions(material)
    else:
        material = unreal.AssetToolsHelpers.get_asset_tools().create_asset(
            NAME, FOLDER, unreal.Material, unreal.MaterialFactoryNew()
        )

    def node(kind, x, y):
        return library.create_material_expression(material, kind, x, y)

    def scalar(name, default, y):
        parameter = node(unreal.MaterialExpressionScalarParameter, -700, y)
        parameter.set_editor_property("parameter_name", name)
        parameter.set_editor_property("default_value", default)
        return parameter

    def vector(name, default, y):
        parameter = node(unreal.MaterialExpressionVectorParameter, -700, y)
        parameter.set_editor_property("parameter_name", name)
        parameter.set_editor_property("default_value", default)
        return parameter

    color = vector("Color", unreal.LinearColor(0.8, 0.8, 0.8, 1.0), 0)
    roughness = scalar("Roughness", 0.2, 200)
    emissive = vector("Emissive", unreal.LinearColor(1.0, 1.0, 1.0, 1.0), 300)
    luminance = scalar("Luminance", 0.0, 500)
    glow = node(unreal.MaterialExpressionMultiply, -300, 400)
    for source, pin in ((emissive, "A"), (luminance, "B")):
        if not library.connect_material_expressions(source, "", glow, pin):
            raise RuntimeError(f"cannot connect {pin}")

    # A ray that hits the lamp finds no glow: the light component already
    # gives the room those lumens, and indirect light would add them again.
    seen = node(unreal.MaterialExpressionRayTracingQualitySwitch, -100, 400)
    dark = node(unreal.MaterialExpressionConstant, -300, 600)
    for source, pin in ((glow, "Normal"), (dark, "RayTraced")):
        if not library.connect_material_expressions(source, "", seen, pin):
            raise RuntimeError(f"cannot connect {pin}")

    properties = unreal.MaterialProperty
    for source, prop in (
        (color, properties.MP_BASE_COLOR),
        (roughness, properties.MP_ROUGHNESS),
        (seen, properties.MP_EMISSIVE_COLOR),
    ):
        if not library.connect_material_property(source, "", prop):
            raise RuntimeError(f"cannot connect {prop}")

    library.recompile_material(material)
    if not unreal.EditorAssetLibrary.save_asset(PATH, only_if_is_dirty=False):
        raise RuntimeError(f"cannot save {PATH}")
    unreal.log(f"saved {PATH}")


main()
