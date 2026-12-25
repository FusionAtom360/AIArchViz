// SPDX-License-Identifier: MIT

using UnrealBuildTool;

public class ArchVizBridge : ModuleRules
{
	public ArchVizBridge(ReadOnlyTargetRules Target) : base(Target)
	{
		PCHUsage = PCHUsageMode.UseExplicitOrSharedPCHs;
		PublicDependencyModuleNames.AddRange(new string[] { "Core", "CoreUObject", "Engine", "InputCore" });
		PrivateDependencyModuleNames.AddRange(new string[] { "Json", "ProceduralMeshComponent",
			// The overlay's text: Roboto at any size, and its width.
			"SlateCore", "Slate",
			// PNG decoding, for the package's texture files.
			"ImageWrapper", "ImageCore",
			// Polygon triangulation, for the collision outlines.
			"GeometryCore", "GeometryAlgorithms",
			// Static meshes of the model files, built from mesh descriptions at runtime.
			"MeshDescription", "StaticMeshDescription",
			// The GPU's time of a frame, for the frame sweep.
			"RHI",
			// The plugin's folder, for the fixture of the model tests.
			"Projects",
			// The loading screen while Unreal starts.
			"PreLoadScreen" });
		// This process's video memory, for the reload probe (T-668).
		if (Target.Platform == UnrealTargetPlatform.Win64)
		{
			PublicSystemLibraries.Add("dxgi.lib");
			// SHA-256, to check the package's files against its manifest (T-642).
			PublicSystemLibraries.Add("bcrypt.lib");
		}
	}
}
