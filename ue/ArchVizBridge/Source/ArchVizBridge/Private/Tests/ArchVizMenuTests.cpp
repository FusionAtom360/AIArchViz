// SPDX-License-Identifier: MIT
// The Esc menu (T-601, mockups 22, 23 and 27): the rows of the event table of
// docs/mockups/ue-overlay-flow.md it builds, its two tabs and the mouse's
// sensitivity; ArchVizMenuProbeTests.cpp pictures it.

#include "ArchVizMenuHelpers.h"
#include "ArchVizSettings.h"

#if WITH_DEV_AUTOMATION_TESTS

#include "Misc/ConfigCacheIni.h"
#include "Widgets/Layout/SScrollBox.h"
#include "Widgets/Input/SSlider.h"

namespace
{
	using namespace ArchViz::Tests::Menu;

	/** Presses Esc while walking: the pawn's own binding. */
	bool EscWalking(AArchVizPawn& Pawn)
	{
		UInputComponent* Input = NewObject<UInputComponent>(&Pawn);
		Pawn.SetupPlayerInputComponent(Input);
		for (FInputKeyBinding& Binding : Input->KeyBindings)
		{
			if (Binding.Chord.Key == EKeys::Escape && Binding.KeyEvent == IE_Pressed)
			{
				Binding.KeyDelegate.Execute(EKeys::Escape);
				return true;
			}
		}
		return false;
	}

	/** The pawn over a fresh MenuScene package. */
	AArchVizPawn* Standing(FAutomationTestBase& Test, const FPlayWorld& World)
	{
		AArchVizViewer* Viewer = World.Viewer();
		if (!Test.TestTrue(TEXT("package"), WritePackage(MenuScene())) || !Open(Test, *Viewer))
		{
			return nullptr;
		}
		AArchVizPawn* Pawn = World.Pawn(Viewer);
		Face(*Pawn, 0);
		return Pawn;
	}
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizMenuEventsTest, "ArchViz.MenuEvents", InteractionFlags)

bool FArchVizMenuEventsTest::RunTest(const FString&)
{
	FPlayWorld Test;
	AArchVizPawn* Pawn = Standing(*this, Test);
	if (!Pawn)
	{
		return false;
	}
	TestFalse(TEXT("walking at first"), Pawn->MenuOpen());
	TestFalse(TEXT("no menu on the walking view"), Pawn->GetMenu().IsValid());

	// Walking, Esc: paused, on Project, the reticle hidden.
	if (!TestTrue(TEXT("Esc is bound"), EscWalking(*Pawn)) || !TestTrue(TEXT("paused"), Pawn->MenuOpen()))
	{
		return false;
	}
	TestTrue(TEXT("Project first"), Shows(*Pawn, TEXT("Loaded")));
	TestTrue(TEXT("no ring"), Pawn->Reticle() == ArchViz::EReticle::Hidden);
	TestTrue(TEXT("the four tabs"),
		Tagged(*Pawn, TEXT("TabProject")) && Tagged(*Pawn, TEXT("TabControls")) &&
			Tagged(*Pawn, TEXT("TabLight")) && Tagged(*Pawn, TEXT("TabDisplay")));

	// Walking, looking and E stop.
	Pawn->Interact();
	Pawn->NextSlot();
	TestEqual(TEXT("E and Q do nothing"), Selections(), FString());
	TestEqual(TEXT("and say nothing"), Pawn->GetStatus(), FString());

	// Paused, Esc: walking.
	Press(*Pawn, EKeys::Escape);
	TestFalse(TEXT("Esc closes"), Pawn->MenuOpen());
	TestFalse(TEXT("and takes the menu away"), Pawn->GetMenu().IsValid());

	// Resume.
	EscWalking(*Pawn);
	TestTrue(TEXT("Resume is there"), Click(*Pawn, TEXT("Resume")));
	TestFalse(TEXT("Resume closes"), Pawn->MenuOpen());

	// The tab last used comes back.
	EscWalking(*Pawn);
	Click(*Pawn, TEXT("TabControls"));
	TestTrue(TEXT("Controls"), Shows(*Pawn, TEXT("Sensitivity")));
	Press(*Pawn, EKeys::Escape);
	EscWalking(*Pawn);
	TestTrue(TEXT("on Controls again"), Shows(*Pawn, TEXT("Sensitivity")));
	Click(*Pawn, TEXT("TabProject"));

	// R and Reload stay paused, and the result shows in Loaded.
	Press(*Pawn, EKeys::R);
	Finish(*Pawn);
	TestTrue(TEXT("still paused after R"), Pawn->MenuOpen());
	TestTrue(TEXT("R: reloaded"), Shows(*Pawn, TEXT("reloaded")));
	Press(*Pawn, EKeys::Escape);
	EscWalking(*Pawn);
	TestFalse(TEXT("an old result is not kept"), Shows(*Pawn, TEXT("reloaded")));
	TestTrue(TEXT("the button"), Click(*Pawn, TEXT("Reload")));
	Finish(*Pawn);
	TestTrue(TEXT("Reload: reloaded"), Pawn->MenuOpen() && Shows(*Pawn, TEXT("reloaded")));

	// A viewpoint by click, then by number: there, and the menu closed. By
	// name they are Entry, then North arm.
	TestTrue(TEXT("viewpoint 2"), Click(*Pawn, TEXT("Go2")));
	TestFalse(TEXT("a click closes"), Pawn->MenuOpen());
	TestEqual(TEXT("at North arm"), Pawn->EyeLocation(), FVector(500, -600, 160), 1.0f);
	EscWalking(*Pawn);
	Press(*Pawn, EKeys::Nine);
	TestTrue(TEXT("a number without a viewpoint stays"), Pawn->MenuOpen());
	Press(*Pawn, EKeys::One);
	TestFalse(TEXT("a number closes"), Pawn->MenuOpen());
	TestEqual(TEXT("at Entry"), Pawn->EyeLocation(), FVector(100, -200, 160), 1.0f);

	// SunHeld, Esc: paused, and the sun's line gone.
	Pawn->UpdateSunLine(true, 0.1f);
	EscWalking(*Pawn);
	TestTrue(TEXT("paused from T"), Pawn->MenuOpen());
	TestEqual(TEXT("no sun line"), Pawn->GetSunLine(), FString());
	Press(*Pawn, EKeys::Escape);

	// A choice made with E just before Quit is written; Quit asks nothing.
	Face(*Pawn, 0);
	Pawn->Interact();
	int32 Quits = 0;
	FString AtQuit;
	Pawn->OnQuit = [&]() {
		++Quits;
		AtQuit = Selections();
	};
	EscWalking(*Pawn);
	TestTrue(TEXT("Quit is there"), Click(*Pawn, TEXT("Quit")));
	TestEqual(TEXT("quits once"), Quits, 1);
	TestTrue(TEXT("the choice is in selections.json"), AtQuit.Contains(TEXT("{\"slot\":\"s1\",\"selected\":\"m2\",")));
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizMenuProjectTest, "ArchViz.MenuProject", InteractionFlags)

bool FArchVizMenuProjectTest::RunTest(const FString&)
{
	FPlayWorld Test;
	AArchVizPawn* Pawn = Standing(*this, Test);
	if (!Pawn)
	{
		return false;
	}
	Pawn->SetMenuOpen(true);
	for (const TCHAR* Text : { TEXT("L-room"), TEXT("Paused"), TEXT("Ground"),
			 TEXT("2 elements, 1 light, 2 materials"), TEXT("Go to"), TEXT("Entry"), TEXT("North arm"),
			 TEXT("slabs"), TEXT("EQ-002"), TEXT("Made"), TEXT("Gone"), TEXT("clearance, light, model, IES profile") })
	{
		TestTrue(Text, Shows(*Pawn, Text));
	}

	// The file time of scene.json, as the computer's clock reads it.
	TestTrue(TEXT("Written"), Shows(*Pawn, ArchViz::WrittenText(
		IFileManager::Get().GetTimeStamp(*(PackageDir() / TEXT("scene.json"))))));
	TestEqual(TEXT("as the mockup writes it"),
		ArchViz::WrittenText(FDateTime(2026, 1, 15, 12, 0)).Left(13), FString(TEXT("Jan 15, 2026,")));
	FString Folder = PackageDir();
	FPaths::MakePlatformFilename(Folder);
	TestTrue(TEXT("Folder"), Shows(*Pawn, Folder));

	// Every line of the list is reached by opening its group.
	const TArray<FString>& Lines = Pawn->GetViewer()->Loaded().Proposed;
	TestEqual(TEXT("lines"), Lines.Num(), 7);
	TestTrue(TEXT("their number"), Shows(*Pawn, FString::Printf(TEXT("Proposed values  %d"), Lines.Num())));
	const TArray<ArchViz::FProposedGroup> Groups = ArchViz::ProposedGroups(Pawn->GetViewer()->Loaded().ProposedLines);
	TArray<FString> Grouped;
	for (int32 I = 0; I < Groups.Num(); ++I)
	{
		TestTrue(TEXT("a group opens"), Click(*Pawn, FString::Printf(TEXT("Group%d"), I)));
		for (const ArchViz::FProposedLine& Line : Groups[I].Lines)
		{
			TestTrue(*Line.What, Shows(*Pawn, Line.What));
			TestTrue(*Line.Value, Shows(*Pawn, Line.Value));
			Grouped.Add(FString::Printf(TEXT("%s %s: %s"), *Groups[I].Subject, *Line.What, *Line.Value));
		}
		Click(*Pawn, FString::Printf(TEXT("Group%d"), I));
	}
	// Opening a group leaves the list where it was scrolled to.
	const auto List = [&]() {
		return StaticCastSharedPtr<SScrollBox>(Tagged(*Pawn, TEXT("Proposed")));
	};
	if (!TestTrue(TEXT("the list"), List().IsValid()))
	{
		return false;
	}
	List()->SetScrollOffset(30);
	Click(*Pawn, TEXT("Group1"));
	TestEqual(TEXT("still scrolled"), List()->GetScrollOffset(), 30.0f);
	Click(*Pawn, TEXT("Group1"));

	TArray<FString> Sorted = Lines;
	Sorted.Sort();
	Grouped.Sort();
	TestTrue(TEXT("the groups hold the lines and no others"), Sorted == Grouped);
	TestFalse(TEXT("closed again"), Shows(*Pawn, TEXT("clearance back")));
	TestTrue(TEXT("the note"), Shows(*Pawn, TEXT("Guessed by ArchViz. Confirm them in the app,")));

	// A failed reload keeps the scene and says why.
	if (!TestTrue(TEXT("broken"), WriteScene(TEXT("{"))))
	{
		return false;
	}
	Press(*Pawn, EKeys::R);
	Finish(*Pawn);
	TestTrue(TEXT("why it did not reload"), Texts(*Pawn).Contains(TEXT("\nnot reloaded: ")));
	TestTrue(TEXT("the old scene stays"), Shows(*Pawn, TEXT("2 elements, 1 light, 2 materials")));

	// Nothing left to confirm.
	if (!TestTrue(TEXT("confirmed"), WritePackage(TEXT("{\"schema_version\":1,\"unit\":\"nanometer\",")
			TEXT("\"coordinate_system\":{\"handedness\":\"right\"},\"fiducials\":[],\"elements\":[]}"))))
	{
		return false;
	}
	Press(*Pawn, EKeys::R);
	Finish(*Pawn);
	TestTrue(TEXT("none"), Shows(*Pawn, TEXT("None. Every value is confirmed.")));
	TestTrue(TEXT("zero"), Shows(*Pawn, TEXT("Proposed values  0")));
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizMenuFailedLoadTest, "ArchViz.MenuFailedLoad", InteractionFlags)

bool FArchVizMenuFailedLoadTest::RunTest(const FString&)
{
	FPlayWorld Test;
	AArchVizViewer* Viewer = Test.Viewer();
	if (!TestTrue(TEXT("package"), WritePackage(TEXT("{"))))
	{
		return false;
	}
	FString Error;
	TestFalse(TEXT("does not load"), Viewer->Open(PackageDir(), Error));
	AArchVizPawn* Pawn = Test.Pawn(Viewer);
	Pawn->SetMenuOpen(true);
	TestTrue(TEXT("why"), Shows(*Pawn, TEXT("Not loaded: ") + Error));
	TestTrue(TEXT("Reload"), Tagged(*Pawn, TEXT("Reload")).IsValid());
	TestFalse(TEXT("no viewpoints"), Shows(*Pawn, TEXT("Go to")));
	TestFalse(TEXT("no list"), Texts(*Pawn).Contains(TEXT("Proposed values")));

	// A package that stays unfinished says so.
	IFileManager::Get().Delete(*(PackageDir() / TEXT("manifest.sha256")));
	Press(*Pawn, EKeys::R);
	Finish(*Pawn);
	Pawn->UpdateReload(6);
	TestTrue(TEXT("still being written"), Shows(*Pawn, TEXT("Not loaded: the package is still being written")));

	// Fixed, and loaded from the menu.
	if (!TestTrue(TEXT("fixed"), WriteScene(MenuScene())))
	{
		return false;
	}
	Press(*Pawn, EKeys::R);
	Finish(*Pawn);
	TestFalse(TEXT("no more reason"), Texts(*Pawn).Contains(TEXT("Not loaded")));
	TestTrue(TEXT("loaded"), Shows(*Pawn, TEXT("L-room")));
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizMenuSensitivityTest, "ArchViz.MenuSensitivity", InteractionFlags)

bool FArchVizMenuSensitivityTest::RunTest(const FString&)
{
	const float Before = ArchViz::Sensitivity();
	ArchViz::SetSensitivity(1);
	{
		FPlayWorld Test;
		AArchVizPawn* Pawn = Standing(*this, Test);
		if (!Pawn)
		{
			return false;
		}
		Pawn->SetMenuOpen(true);
		Click(*Pawn, TEXT("TabControls"));
		TestTrue(TEXT("1.0 at first"), Shows(*Pawn, TEXT("1.0")));
		const TSharedPtr<SWidget> Slider = Tagged(*Pawn, TEXT("Sensitivity"));
		if (!TestTrue(TEXT("a slider"), Slider.IsValid()))
		{
			return false;
		}
		// The slider reads its value when it is laid out.
		Slider->SlatePrepass(1);
		TestEqual(TEXT("in its middle"), StaticCastSharedPtr<SSlider>(Slider)->GetValue(), 0.5f, 0.001f);
		TestEqual(TEXT("the right end"), ArchViz::SensitivityAt(1), 5.0f, 0.001f);
		TestEqual(TEXT("the left end"), ArchViz::SensitivityAt(0), 0.2f, 0.001f);
		// A press three quarters along the handle's way, which is the width
		// less the 12 of the handle; then the menu is closed.
		const FGeometry Geometry = FGeometry::MakeRoot(FVector2D(150, 12), FSlateLayoutTransform());
		const FVector2D At(6 + 0.75 * 138, 6);
		Slider->OnMouseButtonDown(Geometry,
			FPointerEvent(0, At, At, { EKeys::LeftMouseButton }, EKeys::LeftMouseButton, 0, FModifierKeysState()));
		TestEqual(TEXT("set"), ArchViz::Sensitivity(), FMath::Sqrt(5.0f), 0.001f);
		TestTrue(TEXT("shown"), Shows(*Pawn, TEXT("2.2")));
		Press(*Pawn, EKeys::Escape);
	}

	// What a restart reads: the file, not what this run holds.
	FConfigFile Saved;
	Saved.Read(FPaths::GeneratedConfigDir() / ANSI_TO_TCHAR(FPlatformProperties::PlatformName()) /
		TEXT("GameUserSettings.ini"));
	float Kept = 0;
	TestTrue(TEXT("in the settings file"), Saved.GetFloat(TEXT("ArchViz"), TEXT("MouseSensitivity"), Kept));
	TestEqual(TEXT("as set"), Kept, FMath::Sqrt(5.0f), 0.001f);

	ArchViz::SetSensitivity(Before);
	ArchViz::SaveSensitivity();
	return true;
}

#endif
