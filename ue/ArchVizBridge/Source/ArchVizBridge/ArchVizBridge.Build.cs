// SPDX-License-Identifier: MIT

using UnrealBuildTool;

public class ArchVizBridge : ModuleRules
{
	public ArchVizBridge(ReadOnlyTargetRules Target) : base(Target)
	{
		PCHUsage = PCHUsageMode.UseExplicitOrSharedPCHs;
		PublicDependencyModuleNames.AddRange(new string[] { "Core", "CoreUObject", "Engine", "InputCore" });
		PrivateDependencyModuleNames.AddRange(new string[] { "Json", "ProceduralMeshComponent",
			// Polygon triangulation, for the collision outlines.
			"GeometryCore", "GeometryAlgorithms" });
	}
}
