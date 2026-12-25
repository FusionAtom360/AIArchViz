// SPDX-License-Identifier: MIT
// R reloads in steps while the scene on screen stays, and shows how far it is
// (T-670, mockup 32).

#if WITH_DEV_AUTOMATION_TESTS

#include "ArchVizInteractionHelpers.h"
#include "ArchVizLoading.h"
#include "ArchVizMenuHelpers.h"
#include "ArchVizAssets.h"
#include "Components/LocalLightComponent.h"
#include "ImageUtils.h"
#include "Interfaces/IPluginManager.h"

using namespace ArchViz::Tests::Menu;

namespace
{
	/** A block from `X` to `X` + 1 m that draws, collides and, the first, shines. */
	FString Block(const TCHAR* Id, int32 X)
	{
		const long long At = static_cast<long long>(X) * 1000000000;
		return Element(Id, X,
			*FString::Printf(TEXT("\"kind\":\"wall\",\"material_slots\":{\"left\":\"m0\"},\"collision\":[{")
							 TEXT("\"outline\":[[%lld,0],[%lld,0],[%lld,1000000000],[%lld,1000000000]],")
							 TEXT("\"z_min\":0,\"z_max\":1000000000}]"),
				At, At + 1000000000, At + 1000000000, At));
	}

	/** Three blocks and a light, the first block `X` meters east. */
	FString Blocks(int32 X)
	{
		return FString::Printf(
			TEXT("{\"schema_version\":1,\"unit\":\"nanometer\",\"coordinate_system\":{\"handedness\":\"right\"},")
			TEXT("\"project\":{\"id\":\"p\",\"name\":\"Test\"},\"fiducials\":[],\"elements\":[%s,%s,%s],")
			TEXT("\"variant_slots\":[%s],")
			TEXT("\"lights\":[{\"id\":\"a\",\"kind\":\"point\",\"lumens\":800,\"kelvin\":3500,")
			TEXT("\"position\":[%lld,0,2000000000]}]}"),
			*Block(TEXT("a"), X), *Block(TEXT("b"), X + 10), *Block(TEXT("c"), X + 20),
			*Slot(TEXT("s1"), TEXT("a"), TEXT("material"), TEXT("\"m1\",\"m2\""), TEXT("m1")),
			static_cast<long long>(X) * 1000000000);
	}

	/** Whether something collides in the meter from `X` east. */
	bool Solid(const FPlayWorld& Test, int32 X)
	{
		FHitResult Hit;
		const FVector From(X * 100.0 + 50, -50, 500);
		return Test.World->LineTraceSingleByObjectType(
			Hit, From, From - FVector(0, 0, 600), FCollisionObjectQueryParams(FCollisionObjectQueryParams::AllObjects));
	}

	/** The elements `Id` that are drawn, and the light of those that are not. */
	int32 Drawn(FAutomationTestBase& Test, const FPlayWorld& World, const TCHAR* Id)
	{
		int32 Out = 0;
		for (TActorIterator<AActor> It(World.World); It; ++It)
		{
			if (!It->ActorHasTag(Id))
			{
				continue;
			}
			Out += It->IsHidden() ? 0 : 1;
			It->ForEachComponent<USceneComponent>(false, [&](USceneComponent* Component) {
				if (It->IsHidden() && Component->IsA<ULocalLightComponent>())
				{
					Test.TestFalse(TEXT("an unseen scene's light is off"), Component->ShouldRender());
				}
			});
		}
		return Out;
	}

	/** The committed package of two benches, which has model files. */
	FString Benches()
	{
		const TSharedPtr<IPlugin> Plugin = IPluginManager::Get().FindPlugin(TEXT("ArchVizBridge"));
		for (const TCHAR* Up : { TEXT("../../fixtures"), TEXT("../../../../fixtures") })
		{
			FString Candidate = FPaths::ConvertRelativePathToFull(
				(Plugin ? Plugin->GetBaseDir() : FString()) / Up / TEXT("models/bench-package"));
			FPaths::CollapseRelativeDirectories(Candidate);
			if (FPaths::FileExists(Candidate / TEXT("scene.json")))
			{
				return Candidate;
			}
		}
		return FString();
	}

	/** Frames of the reload, one step each; the parts seen are added to `Seen`. */
	void Frames(AArchVizPawn& Pawn, TArray<FString>& Seen, TFunctionRef<void()> Each)
	{
		for (int32 I = 0; I < 2000 && Pawn.Reloading(); ++I)
		{
			if (const ArchViz::FScreen* Reload = Pawn.GetReload())
			{
				const FString Part = ArchViz::StepText(*Reload);
				if (Seen.IsEmpty() || Seen.Last() != Part)
				{
					Seen.Add(Part);
				}
				Each();
			}
			Pawn.UpdateReload(0.05f);
		}
	}
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizReloadStepsTest, "ArchViz.ReloadSteps", InteractionFlags)

bool FArchVizReloadStepsTest::RunTest(const FString&)
{
	FPlayWorld Test;
	AArchVizViewer* Viewer = Test.Viewer();
	if (!TestTrue(TEXT("package"), WritePackage(Blocks(10))) || !Open(*this, *Viewer))
	{
		return false;
	}
	AArchVizPawn* Pawn = Test.Pawn(Viewer);
	Pawn->ReloadStepSeconds = 0;
	TestTrue(TEXT("collides"), Solid(Test, 10));
	TestTrue(TEXT("written"), WriteScene(Blocks(50)));
	const AActor* Old = Viewer->Loaded().Actors.FindRef(TEXT("a"));

	Pawn->ReloadScene();
	TestTrue(TEXT("under way"), Pawn->Reloading());
	if (!TestNotNull(TEXT("drawn from the start"), Pawn->GetReload()))
	{
		return false;
	}
	TestEqual(TEXT("no count yet"), ArchViz::CountText(*Pawn->GetReload()), FString());
	TestEqual(TEXT("no line in its place"), Pawn->Line().Text, FString());
	// The frame R was pressed in draws the first part before any of it is done.
	Pawn->UpdateReload(0.05f);
	TestEqual(TEXT("nothing made yet"), Test.Tagged(TEXT("a")), 1);

	// The menu, opened meanwhile, shows it, and R does nothing.
	Pawn->SetMenuOpen(true);
	TestTrue(TEXT("in the menu"), Shows(*Pawn, TEXT("Reloading")) && Shows(*Pawn, TEXT("Reading the scene")));

	bool bMade = false, bCounted = false;
	TArray<FString> Seen;
	Frames(*Pawn, Seen, [&]() {
		TestTrue(TEXT("the old scene stays on screen"),
			Viewer->Loaded().Actors.FindRef(TEXT("a")) == Old && IsValid(Old) && !Old->IsHidden());
		TestEqual(TEXT("and only it is drawn"), Drawn(*this, Test, TEXT("a")), 1);
		TestTrue(TEXT("and collides"), Solid(Test, 10) && !Solid(Test, 50));
		bMade |= Test.Tagged(TEXT("a")) == 2;
		const ArchViz::FScreen& Reload = *Pawn->GetReload();
		if (Reload.Progress.Step == ArchViz::ELoadStep::Building && Reload.Progress.Done == 2)
		{
			bCounted = true;
			TestEqual(TEXT("the count"), ArchViz::CountText(Reload), FString(TEXT("2 of 3")));
			// R again begins nothing over.
			Pawn->ReloadScene();
			TestEqual(TEXT("still where it was"), Pawn->GetReload()->Progress.Done, 2);
		}
	});
	TestTrue(TEXT("the new one was made beside it"), bMade && bCounted);
	TestEqual(TEXT("parts"), FString::Join(Seen, TEXT(", ")), FString(TEXT("Reading the scene, Building the scene")));

	TestFalse(TEXT("over"), Pawn->Reloading());
	TestNull(TEXT("no more progress"), Pawn->GetReload());
	TestEqual(TEXT("says so"), Pawn->GetStatus(), FString(TEXT("reloaded")));
	TestTrue(TEXT("in the menu too"), Shows(*Pawn, TEXT("reloaded")) && !Shows(*Pawn, TEXT("Reloading")));
	TestEqual(TEXT("one of each"), Test.Tagged(TEXT("a")), 1);
	TestEqual(TEXT("drawn"), Drawn(*this, Test, TEXT("a")), 1);
	TestTrue(TEXT("the new one collides"), Solid(Test, 50) && Solid(Test, 70) && !Solid(Test, 10));

	// A choice made with E while it reloads is kept.
	Pawn->SetMenuOpen(false);
	Pawn->ReloadScene();
	Pawn->UpdateReload(0.05f);
	Pawn->UpdateReload(0.05f);
	TestTrue(TEXT("mid-reload"), Pawn->Reloading());
	FString Status;
	TestTrue(TEXT("chosen"), Viewer->Cycle(TEXT("s1"), Status));
	Finish(*Pawn);
	TestTrue(TEXT("kept"), Colored(*Viewer, TEXT("a"), TEXT("m2")));

	// With model files their part is shown, with a count.
	const FString Bench = Benches();
	FString Error;
	if (!TestFalse(TEXT("the bench package"), Bench.IsEmpty()) || !TestTrue(TEXT("opens"), Viewer->Open(Bench, Error)))
	{
		return false;
	}
	Pawn->ReloadScene();
	Seen.Reset();
	bool bModels = false;
	Frames(*Pawn, Seen, [&]() {
		const ArchViz::FScreen& Reload = *Pawn->GetReload();
		bModels |= Reload.Progress.Step == ArchViz::ELoadStep::Models && !ArchViz::CountText(Reload).IsEmpty();
	});
	TestEqual(TEXT("all parts"), FString::Join(Seen, TEXT(", ")),
		FString(TEXT("Reading the scene, Loading models, Building the scene")));
	TestTrue(TEXT("models counted"), bModels);
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizReloadStepsFailTest, "ArchViz.ReloadStepsFail", InteractionFlags)

bool FArchVizReloadStepsFailTest::RunTest(const FString&)
{
	FPlayWorld Test;
	AArchVizViewer* Viewer = Test.Viewer();
	if (!TestTrue(TEXT("package"), WritePackage(Blocks(10))) || !Open(*this, *Viewer))
	{
		return false;
	}
	AArchVizPawn* Pawn = Test.Pawn(Viewer);
	Pawn->ReloadStepSeconds = 0;
	TArray<FString> Seen;

	TestTrue(TEXT("written"), WriteScene(Blocks(50).Replace(TEXT("assets/e1.glb"), TEXT("assets/gone.glb"))));
	Pawn->ReloadScene();
	Frames(*Pawn, Seen, []() {});
	TestEqual(TEXT("says why"), Pawn->GetStatus(), FString(TEXT("not reloaded: cannot read assets/gone.glb")));
	TestTrue(TEXT("in red"), Pawn->Line().bError);
	TestNull(TEXT("no progress"), Pawn->GetReload());
	TestEqual(TEXT("only the old scene"), Test.Tagged(TEXT("a")), 1);
	TestTrue(TEXT("as it was"), Drawn(*this, Test, TEXT("a")) == 1 && Solid(Test, 10) && !Solid(Test, 50));

	// A package written while it is read: waited for, then taken whole.
	TestTrue(TEXT("fixed"), WritePackage(Blocks(50)));
	int32 Reads = 0;
	Viewer->AfterRead = [&Reads]() {
		if (++Reads == 1)
		{
			ArchViz::Tests::Seal(PackageDir(), TEXT("\n"));
		}
	};
	Pawn->ReloadScene();
	Frames(*Pawn, Seen, []() {});
	TestEqual(TEXT("waits"), Pawn->GetStatus(), FString(TEXT("the package is being written, trying again")));
	TestNull(TEXT("no progress while waiting"), Pawn->GetReload());
	TestTrue(TEXT("kept"), Solid(Test, 10) && !Solid(Test, 50));
	TestEqual(TEXT("nothing left of the try"), Test.Tagged(TEXT("a")), 1);
	// The next try draws its progress once it gets going.
	Pawn->UpdateReload(0.3f);
	TestNotNull(TEXT("drawn again"), Pawn->GetReload());
	TestEqual(TEXT("in the line's place"), Pawn->Line().Text, FString());
	Frames(*Pawn, Seen, []() {});
	TestEqual(TEXT("taken"), Pawn->GetStatus(), FString(TEXT("reloaded")));
	TestTrue(TEXT("new"), Solid(Test, 50) && !Solid(Test, 10));
	Viewer->AfterRead = nullptr;
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizLoadTexturesTest, "ArchViz.LoadTexturesStepped", InteractionFlags)

bool FArchVizLoadTexturesTest::RunTest(const FString&)
{
	const FString Scene = Blocks(10).Replace(TEXT("\"lights\""),
		TEXT("\"materials\":[{\"id\":\"m0\",\"name\":\"Wood\",\"fidelity\":\"sampled\",\"base_color\":[1,2,3],")
		TEXT("\"roughness\":500,\"metallic\":0,\"textures\":{\"base_color\":\"a.png\",\"normal\":\"b.png\",")
		TEXT("\"roughness\":\"c.png\"}}],\"lights\""));
	TArray<FColor> Pixels;
	Pixels.Init(FColor(200, 100, 50), 4);
	TArray64<uint8> Png;
	FImageUtils::PNGCompressImageArray(2, 2, Pixels, Png);
	bool bWritten = WritePackage(Scene);
	for (const TCHAR* File : { TEXT("a.png"), TEXT("b.png"), TEXT("c.png") })
	{
		bWritten &= FFileHelper::SaveArrayToFile(Png, *(PackageDir() / File));
	}
	if (!TestTrue(TEXT("package"), bWritten && ArchViz::Tests::Seal(PackageDir())))
	{
		return false;
	}
	FPlayWorld Test;
	AActor* Owner = Test.World->SpawnActor<AActor>();
	ArchViz::FLoadResult Result;
	const TUniquePtr<ArchViz::ISceneLoader> Loader = ArchViz::MakeBufferLoader();
	const TUniquePtr<ArchViz::ISceneLoad> Load = Loader->Begin(PackageDir(), *Owner, Result);
	int32 Read = 0, Most = 0;
	FString Error;
	while (!Load->Done())
	{
		if (!TestTrue(*FString::Printf(TEXT("steps: %s"), *Error), Load->Step(Error)))
		{
			return false;
		}
		const int32 Now = Result.Assets ? Result.Assets->Read().Num() : 0;
		Most = FMath::Max(Most, Now - Read);
		Read = Now;
	}
	TestEqual(TEXT("every file read"), Read, 4);
	TestEqual(TEXT("one a step, so the screen is drawn between them"), Most, 1);
	return true;
}

#endif
