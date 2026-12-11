// SPDX-License-Identifier: MIT

using UnrealBuildTool;

public class ArchVizBridge : ModuleRules
{
	public ArchVizBridge(ReadOnlyTargetRules Target) : base(Target)
	{
		PCHUsage = PCHUsageMode.UseExplicitOrSharedPCHs;
		PublicDependencyModuleNames.AddRange(new string[] { "Core", "CoreUObject", "Engine" });
		PrivateDependencyModuleNames.AddRange(new string[] { "Json", "ProceduralMeshComponent",
			// Paths A and B of the ingest spike (T-402), and polygon triangulation.
			"DatasmithRuntime", "glTFRuntime", "GeometryCore", "GeometryAlgorithms" });
	}
}
