// SPDX-License-Identifier: MIT

using UnrealBuildTool;

public class ArchVizHost : ModuleRules
{
	public ArchVizHost(ReadOnlyTargetRules Target) : base(Target)
	{
		PCHUsage = PCHUsageMode.UseExplicitOrSharedPCHs;
		PublicDependencyModuleNames.AddRange(new string[] { "Core", "CoreUObject", "Engine" });
		PrivateDependencyModuleNames.AddRange(new string[] { "ArchVizBridge", "Json", "RHI" });
	}
}
