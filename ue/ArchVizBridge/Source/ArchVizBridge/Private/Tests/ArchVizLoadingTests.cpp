// SPDX-License-Identifier: MIT
// The loading screen (T-605, mockups 28 to 30): each transition of the loading
// statechart in docs/mockups/ue-overlay-flow.md, and the split load against the
// one-go load. The first state, Unreal's startup, is pictured by
// `ue_loading_probe`.

#if WITH_DEV_AUTOMATION_TESTS

#include "../ArchVizLoadingScreen.h"
#include "ArchVizLoading.h"
#include "ArchVizMenuHelpers.h"
#include "ArchVizModel.h"
#include "Components/LocalLightComponent.h"
#include "Interfaces/IPluginManager.h"

using namespace ArchViz::Tests::Menu;
using ArchViz::EScreen;

namespace
{
	/** Every text of the loading screen, one to a line. */
	FString ScreenTexts(const AArchVizPawn& Pawn)
	{
		FString Out = TEXT("\n");
		if (Pawn.GetScreenWidget())
		{
			Walk(Pawn.GetScreenWidget().ToSharedRef(), [&](const TSharedRef<SWidget>& Widget) {
				if (Widget->GetType() == FName(TEXT("STextBlock")))
				{
					Out += StaticCastSharedRef<STextBlock>(Widget)->GetText().ToString() + TEXT("\n");
				}
			});
		}
		return Out;
	}

	bool OnScreen(const AArchVizPawn& Pawn, const FString& Text)
	{
		return ScreenTexts(Pawn).Contains(TEXT("\n") + Text + TEXT("\n"), ESearchCase::CaseSensitive);
	}

	TSharedPtr<SWidget> Button(const AArchVizPawn& Pawn, const TCHAR* Tag)
	{
		TSharedPtr<SWidget> Out;
		if (Pawn.GetScreenWidget())
		{
			Walk(Pawn.GetScreenWidget().ToSharedRef(), [&](const TSharedRef<SWidget>& Widget) {
				if (Widget->GetTag() == FName(Tag))
				{
					Out = Widget;
				}
			});
		}
		return Out;
	}

	void Click(const TSharedPtr<SWidget>& Found)
	{
		StaticCastSharedPtr<SButton>(Found)->SimulateClick();
	}

	/** Frames of the screen until it leaves `State`; each step line seen is added to `Seen`. */
	bool Leave(AArchVizPawn& Pawn, EScreen State, TArray<FString>* Seen = nullptr)
	{
		for (int32 I = 0; I < 2000 && Pawn.GetScreen().State == State; ++I)
		{
			Pawn.UpdateScreen(0.05f);
			const FString Line = ArchViz::StepText(Pawn.GetScreen());
			if (Seen && !Line.IsEmpty() && (Seen->IsEmpty() || Seen->Last() != Line))
			{
				Seen->Add(Line);
			}
		}
		return Pawn.GetScreen().State != State;
	}

	/** Seconds of screen time the light is waited for, in frames of 0.05 s. */
	float SettleSeconds(AArchVizPawn& Pawn)
	{
		float Seconds = 0;
		for (int32 I = 0; I < 2000 && Pawn.GetScreen().State == EScreen::Settling; ++I)
		{
			Pawn.UpdateScreen(0.05f);
			Seconds += 0.05f;
		}
		return Seconds;
	}

	FString SmallScene()
	{
		return Scene(0, TEXT("m1"), true, TEXT("null"));
	}

	/** The committed package of two benches, above the plugin or the host. */
	FString BenchPackage()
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

	/** What a load placed, one line an element, light and note, in name order. */
	FString Placed(const ArchViz::FLoadResult& Loaded)
	{
		TArray<FString> Lines;
		for (const TPair<FString, USceneComponent*>& Pair : Loaded.Elements)
		{
			const FBox Box = Pair.Value->Bounds.GetBox();
			Lines.Add(FString::Printf(TEXT("element %s %s %s"), *Pair.Key, *Box.Min.ToString(), *Box.Max.ToString()));
		}
		for (const TPair<FString, ULightComponent*>& Pair : Loaded.Lights)
		{
			Lines.Add(FString::Printf(TEXT("light %s %s %f"), *Pair.Key, *Pair.Value->GetComponentLocation().ToString(),
				Pair.Value->Intensity));
		}
		TArray<FString> Keys;
		Loaded.Solids.GetKeys(Keys);
		for (const FString& Key : Keys)
		{
			Lines.Add(TEXT("solid ") + Key);
		}
		for (const FString& Note : Loaded.Proposed)
		{
			Lines.Add(TEXT("proposed ") + Note);
		}
		Lines.Add(FString::Printf(TEXT("glows %d fiducials %d"), Loaded.Glows.Num(), Loaded.Fiducials.Num()));
		Lines.Sort();
		return FString::Join(Lines, TEXT("\n"));
	}
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizLoadingNoPackageTest, "ArchViz.LoadingNoPackage", InteractionFlags)

bool FArchVizLoadingNoPackageTest::RunTest(const FString&)
{
	FPlayWorld Test;
	AArchVizPawn* Pawn = Test.Pawn(nullptr);
	int32 Quits = 0;
	Pawn->OnQuit = [&Quits]() { ++Quits; };
	ArchViz::FScreen Startup;
	Startup.State = EScreen::Starting;
	TestEqual(TEXT("Unreal's startup says"), ArchViz::StepText(Startup), FString(TEXT("Starting")));
	TestEqual(TEXT("with an empty line"), ArchViz::LineFraction(Startup), 0.0f);

	// Starting to NoPackage.
	Pawn->StartScreen(FString());
	TestEqual(TEXT("no package"), Pawn->GetScreen().State, EScreen::NoPackage);
	TestTrue(TEXT("title"), OnScreen(*Pawn, TEXT("No package")));
	TestTrue(TEXT("how to give one"), OnScreen(*Pawn, TEXT("Start ArchVizHost with a package folder:")));
	TestTrue(TEXT("the argument"), OnScreen(*Pawn, TEXT("-ArchVizPackage=\"C:\\Jobs\\Shop-scene\"")));
	TestFalse(TEXT("nothing to reload"), Button(*Pawn, TEXT("Reload")).IsValid());
	Pawn->ReloadScene();
	Pawn->UpdateScreen(1);
	Pawn->SetMenuOpen(true);
	TestEqual(TEXT("stays"), Pawn->GetScreen().State, EScreen::NoPackage);
	TestFalse(TEXT("no menu"), Pawn->MenuOpen());

	// NoPackage to the end.
	const TSharedPtr<SWidget> Quit = Button(*Pawn, TEXT("Quit"));
	if (TestTrue(TEXT("Quit"), Quit.IsValid()))
	{
		Click(Quit);
	}
	TestEqual(TEXT("quits"), Quits, 1);
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizLoadingSettleTest, "ArchViz.LoadingSettle", InteractionFlags)

bool FArchVizLoadingSettleTest::RunTest(const FString&)
{
	if (!TestTrue(TEXT("package"), WritePackage(SmallScene())))
	{
		return false;
	}
	{
		// Starting to Loading to Settling to Walking, when the light is steady.
		FPlayWorld Test;
		AArchVizViewer* Viewer = Test.Viewer();
		AArchVizPawn* Pawn = Test.Pawn(Viewer);
		Pawn->LightReading = [](double& Luminance, double& Exposure) {
			Luminance = 100;
			Exposure = 0.01;
			return true;
		};
		Pawn->StartScreen(PackageDir());
		TestEqual(TEXT("loading"), Pawn->GetScreen().State, EScreen::Loading);
		TestTrue(TEXT("the folder's name before scene.json is read"),
			OnScreen(*Pawn, TEXT("ArchVizInteractionTest")));
		TestFalse(TEXT("nothing is placed yet"), Viewer->HasScene());
		Pawn->Interact();
		Pawn->SetMenuOpen(true);
		TestFalse(TEXT("no menu while loading"), Pawn->MenuOpen());
		TestEqual(TEXT("no reticle"), Pawn->Waiting(), true);

		TArray<FString> Seen = { ArchViz::StepText(Pawn->GetScreen()) };
		TestTrue(TEXT("leaves loading"), Leave(*Pawn, EScreen::Loading, &Seen));
		TestEqual(TEXT("then settles"), Pawn->GetScreen().State, EScreen::Settling);
		TestEqual(TEXT("steps, with no models to load"), FString::Join(Seen, TEXT(", ")),
			FString(TEXT("Reading the scene, Building the scene, Settling the light")));
		TestTrue(TEXT("placed"), Viewer->HasScene());
		TestTrue(TEXT("the project's name"), OnScreen(*Pawn, TEXT("Test")));
		TestEqual(TEXT("the line is full"), ArchViz::LineFraction(Pawn->GetScreen()), 1.0f);

		const float Seconds = SettleSeconds(*Pawn);
		TestEqual(TEXT("walking"), Pawn->GetScreen().State, EScreen::Walking);
		TestTrue(*FString::Printf(TEXT("no longer than the steadiness asks (%.2f s)"), Seconds),
			Seconds <= ArchViz::FSteadiness::Window + 0.2f);
		TestFalse(TEXT("the screen is gone"), Pawn->GetScreenWidget().IsValid());
		Pawn->SetMenuOpen(true);
		TestTrue(TEXT("the menu works"), Pawn->MenuOpen());
		Pawn->SetMenuOpen(false);
	}
	{
		// A light that never settles: the limit.
		FPlayWorld Test;
		AArchVizPawn* Pawn = Test.Pawn(Test.Viewer());
		int32 Reading = 0;
		Pawn->LightReading = [&Reading](double& Luminance, double& Exposure) {
			Luminance = ++Reading % 2 ? 100 : 120;
			Exposure = 0.01;
			return true;
		};
		Pawn->StartScreen(PackageDir());
		Leave(*Pawn, EScreen::Loading);
		const float Seconds = SettleSeconds(*Pawn);
		TestEqual(TEXT("walking at the limit"), Pawn->GetScreen().State, EScreen::Walking);
		TestEqual(TEXT("after the limit"), Seconds, AArchVizPawn::SettleLimit, 0.2f);
	}
	{
		// No reading at all, as without a renderer: the limit.
		FPlayWorld Test;
		AArchVizPawn* Pawn = Test.Pawn(Test.Viewer());
		Pawn->LightReading = [](double&, double&) { return false; };
		Pawn->StartScreen(PackageDir());
		Leave(*Pawn, EScreen::Loading);
		TestEqual(TEXT("the limit"), SettleSeconds(*Pawn), AArchVizPawn::SettleLimit, 0.2f);
	}
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizLoadingFailedTest, "ArchViz.LoadingFailed", InteractionFlags)

bool FArchVizLoadingFailedTest::RunTest(const FString&)
{
	AddExpectedError(TEXT("cannot read"), EAutomationExpectedErrorFlags::Contains, 0);
	AddExpectedError(TEXT("manifest.sha256 is missing"), EAutomationExpectedErrorFlags::Contains, 0);
	const FString Asset = PackageDir() / TEXT("assets/e1.glb");
	const auto Broken = [&]() {
		return WritePackage(SmallScene()) && IFileManager::Get().Delete(*Asset);
	};
	const auto Fixed = [&]() {
		return FFileHelper::SaveArrayToFile(ArchViz::Tests::TetrahedronGlb(), *Asset);
	};
	// Loading to Failed, then Failed to Loading by the button, by R and by the pawn's R.
	for (const int32 Way : { 0, 1, 2 })
	{
		if (!TestTrue(TEXT("package"), Broken()))
		{
			return false;
		}
		FPlayWorld Test;
		AArchVizViewer* Viewer = Test.Viewer();
		AArchVizPawn* Pawn = Test.Pawn(Viewer);
		Pawn->LightReading = [](double&, double&) { return false; };
		Pawn->StartScreen(PackageDir());
		TestTrue(TEXT("leaves loading"), Leave(*Pawn, EScreen::Loading));
		TestEqual(TEXT("failed"), Pawn->GetScreen().State, EScreen::Failed);
		TestEqual(TEXT("the loader's reason"), Pawn->GetScreen().Error, FString(TEXT("cannot read assets/e1.glb")));
		TestTrue(TEXT("shown"), OnScreen(*Pawn, TEXT("Not loaded: cannot read assets/e1.glb")));
		TestTrue(TEXT("with the project's name"), OnScreen(*Pawn, TEXT("Test")));
		TestTrue(TEXT("and the folder"), OnScreen(*Pawn, Pawn->GetScreen().Folder));
		TestFalse(TEXT("no scene"), Viewer->HasScene());
		TestEqual(TEXT("nothing left of it"), Test.Tagged(TEXT("wall")), 0);

		TestTrue(TEXT("fixed"), Fixed());
		if (Way == 0)
		{
			const TSharedPtr<SWidget> Reload = Button(*Pawn, TEXT("Reload"));
			if (!TestTrue(TEXT("Reload"), Reload.IsValid()))
			{
				return false;
			}
			Click(Reload);
		}
		else if (Way == 1)
		{
			Pawn->GetScreenWidget()->OnKeyDown(FGeometry(), FKeyEvent(EKeys::R, FModifierKeysState(), 0, false, 0, 0));
		}
		else
		{
			Pawn->ReloadScene();
		}
		TestEqual(TEXT("loading again"), Pawn->GetScreen().State, EScreen::Loading);
		Leave(*Pawn, EScreen::Loading);
		TestEqual(TEXT("loaded"), Pawn->GetScreen().State, EScreen::Settling);
		TestTrue(TEXT("placed"), Viewer->HasScene());
		TestEqual(TEXT("one wall"), Test.Tagged(TEXT("wall")), 1);
		SettleSeconds(*Pawn);
		TestEqual(TEXT("walking"), Pawn->GetScreen().State, EScreen::Walking);
	}

	// R on a package still being written waits for it, as walking does.
	{
		TestTrue(TEXT("package"), Broken());
		FPlayWorld Test;
		AArchVizPawn* Pawn = Test.Pawn(Test.Viewer());
		int32 Quits = 0;
		Pawn->OnQuit = [&Quits]() { ++Quits; };
		Pawn->StartScreen(PackageDir());
		Leave(*Pawn, EScreen::Loading);
		TestTrue(TEXT("unfinished"), Fixed() && IFileManager::Get().Delete(*(PackageDir() / TEXT("manifest.sha256"))));
		Pawn->ReloadScene();
		for (int32 I = 0; I < 20; ++I)
		{
			Pawn->UpdateScreen(0.05f);
		}
		TestEqual(TEXT("waits"), Pawn->GetScreen().State, EScreen::Loading);
		Leave(*Pawn, EScreen::Loading);
		TestEqual(TEXT("gives up"), Pawn->GetScreen().State, EScreen::Failed);
		TestEqual(TEXT("and says why"), Pawn->GetScreen().Error,
			FString(TEXT("manifest.sha256 is missing")));

		// Failed to the end.
		const TSharedPtr<SWidget> Quit = Button(*Pawn, TEXT("Quit"));
		if (TestTrue(TEXT("Quit"), Quit.IsValid()))
		{
			Click(Quit);
		}
		TestEqual(TEXT("quits"), Quits, 1);
	}
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizLoadingSplitTest, "ArchViz.LoadingSplit", InteractionFlags)

bool FArchVizLoadingSplitTest::RunTest(const FString&)
{
	AddExpectedError(TEXT("cannot read"), EAutomationExpectedErrorFlags::Contains, 0);
	AddExpectedError(TEXT("e1.glb"), EAutomationExpectedErrorFlags::Contains, 0);
	AddExpectedError(TEXT("scene.json"), EAutomationExpectedErrorFlags::Contains, 0);
	// The same scene, with and without model files.
	const FString Bench = BenchPackage();
	if (!TestFalse(TEXT("the bench package"), Bench.IsEmpty()) || !TestTrue(TEXT("package"), WritePackage(SmallScene())))
	{
		return false;
	}
	for (const FString& Dir : { PackageDir(), Bench })
	{
		FPlayWorld Whole, Split;
		AArchVizViewer* Once = Whole.Viewer();
		FString Error;
		if (!TestTrue(*FString::Printf(TEXT("opens: %s"), *Error), Once->Open(Dir, Error)))
		{
			return false;
		}
		AArchVizViewer* Stepped = Split.Viewer();
		AArchVizPawn* Pawn = Split.Pawn(Stepped);
		Pawn->LightReading = [](double&, double&) { return false; };
		Pawn->StartScreen(Dir);
		TArray<FString> Seen;
		Leave(*Pawn, EScreen::Loading, &Seen);
		TestTrue(TEXT("placed"), Stepped->HasScene());
		TestEqual(TEXT("the same scene"), Placed(Stepped->Loaded()), Placed(Once->Loaded()));
		TestEqual(TEXT("models shown only when there are some"), Seen.Contains(TEXT("Loading models")),
			Dir == Bench);
	}

	// The same errors, wherever the load fails.
	const FString Json = PackageDir() / TEXT("scene.json");
	const FString Asset = PackageDir() / TEXT("assets/e1.glb");
	const TPair<const TCHAR*, TFunction<bool()>> Breaks[] = {
		{ TEXT("no scene.json"), [&]() { return IFileManager::Get().Delete(*Json); } },
		{ TEXT("not JSON"), [&]() { return FFileHelper::SaveStringToFile(TEXT("{"), *Json) && ArchViz::Tests::Seal(PackageDir()); } },
		{ TEXT("no mesh"), [&]() { return IFileManager::Get().Delete(*Asset); } },
		{ TEXT("not a GLB"), [&]() { return FFileHelper::SaveStringToFile(TEXT("no"), *Asset) && ArchViz::Tests::Seal(PackageDir()); } },
	};
	for (const auto& Break : Breaks)
	{
		if (!TestTrue(Break.Key, WritePackage(SmallScene()) && Break.Value()))
		{
			return false;
		}
		FPlayWorld Test;
		FString Once;
		TestFalse(Break.Key, Test.Viewer()->Open(PackageDir(), Once));
		AArchVizPawn* Pawn = Test.Pawn(Test.Viewer());
		Pawn->StartScreen(PackageDir());
		Leave(*Pawn, EScreen::Loading);
		TestEqual(Break.Key, Pawn->GetScreen().State, EScreen::Failed);
		TestEqual(Break.Key, Pawn->GetScreen().Error, Once);
	}
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizLoadingTextTest, "ArchViz.LoadingText", InteractionFlags)

bool FArchVizLoadingTextTest::RunTest(const FString&)
{
	ArchViz::FScreen Screen;
	Screen.State = EScreen::Loading;
	TestEqual(TEXT("reading"), ArchViz::StepText(Screen), FString(TEXT("Reading the scene")));
	TestEqual(TEXT("nothing to count"), ArchViz::CountText(Screen), FString());
	const float Reading = ArchViz::LineFraction(Screen);
	Screen.Progress = { ArchViz::ELoadStep::Models, 2, 5 };
	Screen.bModels = true;
	TestEqual(TEXT("models"), ArchViz::StepText(Screen), FString(TEXT("Loading models")));
	TestEqual(TEXT("their count"), ArchViz::CountText(Screen), FString(TEXT("2 of 5")));
	const float Models = ArchViz::LineFraction(Screen);
	Screen.Progress = { ArchViz::ELoadStep::Building, 0, 16 };
	const float Building = ArchViz::LineFraction(Screen);
	Screen.Progress = { ArchViz::ELoadStep::Building, 9, 16 };
	TestEqual(TEXT("building"), ArchViz::CountText(Screen), FString(TEXT("9 of 16")));
	TestTrue(TEXT("the line only grows"), Reading < Models && Models < Building &&
		Building < ArchViz::LineFraction(Screen) && ArchViz::LineFraction(Screen) < 1);

	// The light: steady after a window of one reading, not over a change.
	ArchViz::FSteadiness Light;
	for (int32 I = 0; I <= 24; ++I)
	{
		Light.Add(I * 0.05, 100, 0.01);
	}
	TestTrue(TEXT("steady"), Light.Steady());
	Light.Add(1.3, 110, 0.01);
	TestFalse(TEXT("a change"), Light.Steady());
	Light.Add(1.35, 0, 0);
	Light.Add(1.4, 110, 0.01);
	TestFalse(TEXT("starts over without a reading"), Light.Steady());

	// A hash in a file's name is cut in its middle, as mockup 30 draws it.
	TestEqual(TEXT("shortened"),
		SArchVizLoading::Shortened(TEXT("cannot read assets/4aa76bb0c1d2e3f4a5b6c7d8e9f0c53fee.glb")),
		FString(TEXT("cannot read assets/4aa76...c53fee.glb")));
	TestEqual(TEXT("an asset's id"),
		SArchVizLoading::Shortened(TEXT("cannot read assets/4aa76883-762d-5bc5-88c0-d840afc53fee.glb")),
		FString(TEXT("cannot read assets/4aa76...c53fee.glb")));
	TestEqual(TEXT("short names stay"), SArchVizLoading::Shortened(TEXT("cannot read assets/e1.glb")),
		FString(TEXT("cannot read assets/e1.glb")));
	return true;
}

#endif
