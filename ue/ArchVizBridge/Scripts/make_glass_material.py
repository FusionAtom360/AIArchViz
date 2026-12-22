# SPDX-License-Identifier: MIT
"""Creates the plugin's glass material (T-557), developer tooling (spec 12.2).

Run from the repository root, after `cargo xtask ue-build` has linked the
plugin into the host project, as `make_master_material.py` is run:

    UnrealEditor-Cmd.exe <root>/ue/ArchVizHost/ArchVizHost.uproject
        -EnablePlugins=PythonScriptPlugin -run=pythonscript
        -script=<root>/ue/ArchVizBridge/Scripts/make_glass_material.py

The material is thin glass: the engine's thin translucent shading model,
which keeps the surface's reflection at full strength however clear the pane
is and tints what is seen through it. A flat pane shifts the view by less
than its own thickness, so there is no screen-space refraction. The index of
refraction `Ior` sets the reflection: ((n - 1) / (n + 1))^2 straight on,
rising toward glancing angles by the engine's Fresnel term.

`Tint` is the light let through, `Roughness` the surface's and `Opacity` the
share of the surface that is haze.
"""

import unreal

FOLDER = "/ArchVizBridge"
NAME = "M_ArchVizGlass"
PATH = f"{FOLDER}/{NAME}"

# The engine reflects 8% of `Specular` straight on.
SPECULAR_CODE = "float R = (Ior - 1) / (Ior + 1); return R * R / 0.08;"


def main():
    library = unreal.MaterialEditingLibrary
    material = unreal.load_asset(PATH)
    if material:
        library.delete_all_material_expressions(material)
    else:
        material = unreal.AssetToolsHelpers.get_asset_tools().create_asset(
            NAME, FOLDER, unreal.Material, unreal.MaterialFactoryNew()
        )
    for name, value in (
        ("blend_mode", unreal.BlendMode.BLEND_TRANSLUCENT),
        ("shading_model", unreal.MaterialShadingModel.MSM_THIN_TRANSLUCENT),
        # Surface forward shading: lit per pixel, and in Lumen's front layer,
        # which traces reflections for it.
        ("translucency_lighting_mode", unreal.TranslucencyLightingMode.TLM_SURFACE_PER_PIXEL_LIGHTING),
        ("two_sided", False),
        ("cast_ray_traced_shadows", False),
        ("screen_space_reflections", True),
    ):
        material.set_editor_property(name, value)

    def node(kind, x, y):
        return library.create_material_expression(material, kind, x, y)

    def scalar(name, default, y):
        parameter = node(unreal.MaterialExpressionScalarParameter, -700, y)
        parameter.set_editor_property("parameter_name", name)
        parameter.set_editor_property("default_value", default)
        return parameter

    tint = node(unreal.MaterialExpressionVectorParameter, -700, 0)
    tint.set_editor_property("parameter_name", "Tint")
    tint.set_editor_property("default_value", unreal.LinearColor(0.83, 0.91, 0.91, 1.0))
    roughness = scalar("Roughness", 0.02, 200)
    opacity = scalar("Opacity", 0.02, 300)
    ior = scalar("Ior", 1.52, 400)

    pin = unreal.CustomInput()
    pin.set_editor_property("input_name", "Ior")
    specular = node(unreal.MaterialExpressionCustom, -400, 400)
    specular.set_editor_property("inputs", [pin])
    specular.set_editor_property("code", SPECULAR_CODE)
    specular.set_editor_property("output_type", unreal.CustomMaterialOutputType.CMOT_FLOAT1)
    if not library.connect_material_expressions(ior, "", specular, "Ior"):
        raise RuntimeError("cannot connect Ior")

    through = node(unreal.MaterialExpressionThinTranslucentMaterialOutput, -200, 600)
    if not library.connect_material_expressions(tint, "", through, "TransmittanceColor"):
        raise RuntimeError("cannot connect TransmittanceColor")

    properties = unreal.MaterialProperty
    for source, prop in (
        (tint, properties.MP_BASE_COLOR),
        (roughness, properties.MP_ROUGHNESS),
        (specular, properties.MP_SPECULAR),
        (opacity, properties.MP_OPACITY),
    ):
        if not library.connect_material_property(source, "", prop):
            raise RuntimeError(f"cannot connect {prop}")

    library.recompile_material(material)
    if not unreal.EditorAssetLibrary.save_asset(PATH, only_if_is_dirty=False):
        raise RuntimeError(f"cannot save {PATH}")
    unreal.log(f"saved {PATH}")


main()
