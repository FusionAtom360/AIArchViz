// SPDX-License-Identifier: MIT

using UnrealBuildTool;

public class ArchVizBridge : ModuleRules
{
	public ArchVizBridge(ReadOnlyTargetRules Target) : base(Target)
	{
		PCHUsage = PCHUsageMode.UseExplicitOrSharedPCHs;
		PublicDependencyModuleNames.AddRange(new string[] { "Core", "CoreUObject", "Engine", "InputCore" });
		PrivateDependencyModuleNames.AddRange(new string[] { "Json", "ProceduralMeshComponent",
			// PNG decoding, for the package's texture files.
			"ImageWrapper", "ImageCore",
			// Polygon triangulation, for the collision outlines.
			"GeometryCore", "GeometryAlgorithms",
			// Static meshes of the model files, built from mesh descriptions at runtime.
			"MeshDescription", "StaticMeshDescription",
			// The plugin's folder, for the fixture of the model tests.
			"Projects" });
	}
}
