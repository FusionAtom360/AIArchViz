// SPDX-License-Identifier: MIT
// What a model of many materials costs the renderer (T-611): its shadow is
// drawn as one batch, not one a material, and no ray tracing geometry is
// pinned in memory.

#if WITH_DEV_AUTOMATION_TESTS

#include "../ArchVizLoadCommon.h"
#include "ArchVizModel.h"
#include "Engine/StaticMesh.h"
#include "HAL/IConsoleManager.h"
#include "Interfaces/IPluginManager.h"
#include "Materials/MaterialInterface.h"
#include "Misc/AutomationTest.h"
#include "Misc/Paths.h"
#include "StaticMeshResources.h"

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizModelCostTest, "ArchViz.ModelCost",
	EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter)

bool FArchVizModelCostTest::RunTest(const FString&)
{
	// The committed package of two benches, above the plugin or the host.
	const TSharedPtr<IPlugin> Plugin = IPluginManager::Get().FindPlugin(TEXT("ArchVizBridge"));
	FString Dir;
	for (const TCHAR* Up : { TEXT("../../fixtures"), TEXT("../../../../fixtures") })
	{
		FString Candidate = FPaths::ConvertRelativePathToFull(
			(Plugin ? Plugin->GetBaseDir() : FString()) / Up / TEXT("models/bench-package"));
		FPaths::CollapseRelativeDirectories(Candidate);
		if (FPaths::FileExists(Candidate / TEXT("scene.json")))
		{
			Dir = Candidate;
			break;
		}
	}
	ArchViz::FScene Scene;
	TSharedPtr<ArchViz::FModelSet> Models;
	FString Error;
	if (!TestTrue(*FString::Printf(TEXT("reads the bench package: %s"), *Error),
			ArchViz::ReadScene(Dir, Scene, Error) && ArchViz::FModelSet::Load(Dir, Scene, Models, Error)))
	{
		return false;
	}
	const ArchViz::FModelSet::FEntry* Entry = nullptr;
	for (const ArchViz::FElement& Element : Scene.Elements)
	{
		if (!Entry && Element.Rotation >= 0 && !Element.Mesh.IsEmpty())
		{
			Entry = Models->Find(Element.Mesh);
		}
	}
	if (!TestNotNull(TEXT("a model"), Entry))
	{
		return false;
	}

	// The engine draws one shadow batch for a whole mesh only with a
	// depth-only index buffer, every section casting, and materials that are
	// opaque and one-sided.
	const FStaticMeshLODResources& Lod = Entry->Mesh->GetRenderData()->LODResources[0];
	TestEqual(TEXT("two sections"), Lod.Sections.Num(), 2);
	TestTrue(TEXT("a depth-only index buffer"), Lod.bHasDepthOnlyIndices);
	TestEqual(TEXT("of every triangle"), static_cast<int32>(Lod.DepthOnlyNumTriangles), Lod.GetNumTriangles());
	for (const TStrongObjectPtr<UMaterialInterface>& Material : Entry->Materials)
	{
		TestFalse(TEXT("one-sided"), Material->IsTwoSided());
		TestTrue(TEXT("opaque"), Material->GetBlendMode() == BLEND_Opaque);
	}

	const IConsoleVariable* Pinned = IConsoleManager::Get().FindConsoleVariable(
		TEXT("r.RayTracing.NumAlwaysResidentLODs"));
	TestTrue(TEXT("no ray tracing geometry is always resident"), Pinned && Pinned->GetInt() == 0);
	return true;
}

#endif
