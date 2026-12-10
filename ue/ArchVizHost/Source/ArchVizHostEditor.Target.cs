// SPDX-License-Identifier: MIT

using UnrealBuildTool;

public class ArchVizHostEditorTarget : TargetRules
{
	public ArchVizHostEditorTarget(TargetInfo Target) : base(Target)
	{
		Type = TargetType.Editor;
		DefaultBuildSettings = BuildSettingsVersion.Latest;
		IncludeOrderVersion = EngineIncludeOrderVersion.Latest;
		// DEC-39: MSVC 14.50, even with a newer toolset installed.
		WindowsPlatform.CompilerVersion = "14.50.35717";
		ExtraModuleNames.Add("ArchVizHost");
	}
}
