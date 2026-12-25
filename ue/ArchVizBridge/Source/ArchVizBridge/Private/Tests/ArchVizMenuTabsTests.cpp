// SPDX-License-Identifier: MIT
// The menu's Light and Display tabs (T-602, mockups 22 and 24 to 26).

#include "ArchVizDisplay.h"
#include "ArchVizMenuHelpers.h"

#if WITH_DEV_AUTOMATION_TESTS

#include "ArchVizSun.h"
#include "Camera/CameraComponent.h"
#include "GameFramework/GameUserSettings.h"
#include "Misc/FileHelper.h"
#include "Misc/ConfigCacheIni.h"
#include "Widgets/Input/SSlider.h"

namespace
{
	using namespace ArchViz::Tests::Menu;

	/**
	 * A wall with a material slot and lamps, which E on the wall picks between;
	 * `bSecond` adds another room's lamps, reached through the item beside it.
	 */
	FString LampScene(bool bSecond)
	{
		const FString Elements = Element(TEXT("wall"), 0, TEXT("\"kind\":\"wall\",\"label\":\"W-001\"")) +
			TEXT(",") + Element(TEXT("eq"), 10, TEXT("\"kind\":\"occurrence\",\"label\":\"EQ-001\""));
		const auto Lamps = [](const TCHAR* Id, const TCHAR* Room, const TCHAR* Reach, const TCHAR* Name) {
			return FString::Printf(
				TEXT("{\"id\":\"%s\",\"owner\":\"%s\",\"kind\":\"lighting\",\"options\":[\"p1\",\"p2\"],")
				TEXT("\"selected\":\"p1\",\"reach\":[\"%s\"],\"owner_name\":\"%s\"}"),
				Id, Room, Reach, Name);
		};
		FString Slots = Lamps(TEXT("s1"), TEXT("r1"), TEXT("wall"), TEXT("Office"));
		if (bSecond)
		{
			Slots += TEXT(",") + Lamps(TEXT("s2"), TEXT("r2"), TEXT("eq"), TEXT("Lab"));
		}
		return FString::Printf(
			TEXT("{\"schema_version\":1,\"unit\":\"nanometer\",\"coordinate_system\":{\"handedness\":\"right\"},")
			TEXT("\"project\":{\"id\":\"p\",\"name\":\"L-room\"},\"fiducials\":[],")
			TEXT("\"elements\":[%s],\"variant_slots\":[%s],")
			TEXT("\"lighting_presets\":[{\"id\":\"p1\",\"name\":\"Lamps on\",\"entries\":[]},")
			TEXT("{\"id\":\"p2\",\"name\":\"Lamps off\",\"entries\":[]}]}"),
			*Elements, *Slots);
	}

	/** The pawn over a fresh package, the menu open on `Tab`. */
	AArchVizPawn* Opened(FAutomationTestBase& Test, const FPlayWorld& World, const FString& Scene, const TCHAR* Tab)
	{
		AArchVizViewer* Viewer = World.Viewer();
		if (!Test.TestTrue(TEXT("package"), WritePackage(Scene)) || !Open(Test, *Viewer))
		{
			return nullptr;
		}
		AArchVizPawn* Pawn = World.Pawn(Viewer);
		Face(*Pawn, 0);
		Pawn->SetMenuOpen(true);
		Test.TestTrue(TEXT("the tab"), Click(*Pawn, Tab));
		return Pawn;
	}

	TSharedPtr<SSlider> Slider(FAutomationTestBase& Test, const AArchVizPawn& Pawn, const TCHAR* Tag)
	{
		const TSharedPtr<SWidget> Found = Tagged(Pawn, Tag);
		if (!Test.TestTrue(*FString::Printf(TEXT("a slider %s"), Tag), Found.IsValid()))
		{
			return nullptr;
		}
		Found->SlatePrepass(1);
		return StaticCastSharedPtr<SSlider>(Found);
	}

	/** Presses the slider `At` of the way along its handle's travel; it stays held. */
	void Hold(SSlider& Slider, float At)
	{
		const FGeometry Geometry = FGeometry::MakeRoot(FVector2D(150, 12), FSlateLayoutTransform());
		const FVector2D Point(6 + At * 138, 6);
		Slider.OnMouseButtonDown(Geometry,
			FPointerEvent(0, Point, Point, { EKeys::LeftMouseButton }, EKeys::LeftMouseButton, 0, FModifierKeysState()));
	}

	void LetGo(SSlider& Slider)
	{
		Slider.OnMouseCaptureLost(FCaptureLostEvent(0, 0));
	}

	/** Whether the scene behind the menu is blurred and dimmed. */
	bool Blurred(const AArchVizPawn& Pawn)
	{
		const TSharedPtr<SWidget> Blur = Tagged(Pawn, TEXT("Blur"));
		const TSharedPtr<SWidget> Dim = Tagged(Pawn, TEXT("Dim"));
		return Blur && Dim && Blur->GetVisibility().IsVisible() && Dim->GetVisibility().IsVisible();
	}
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizMenuLightSunTest, "ArchViz.MenuLightSun", InteractionFlags)

bool FArchVizMenuLightSunTest::RunTest(const FString&)
{
	FPlayWorld Test;
	AArchVizPawn* Pawn = Opened(*this, Test, LampScene(false), TEXT("TabLight"));
	if (!Pawn)
	{
		return false;
	}
	const AArchVizViewer* Viewer = Pawn->GetViewer();
	for (const TCHAR* Text : { TEXT("Sun"), TEXT("Bearing"), TEXT("Elevation"), TEXT("314\u00B0"), TEXT("16\u00B0"),
			 TEXT("Bearing is clockwise from the top of the plan."), TEXT("Default sun") })
	{
		TestTrue(Text, Shows(*Pawn, Text));
	}
	TestTrue(TEXT("beside Date and time (T-603)"), Shows(*Pawn, TEXT("Date and time")));

	TSharedPtr<SSlider> Bearing = Slider(*this, *Pawn, TEXT("Bearing"));
	TSharedPtr<SSlider> Elevation = Slider(*this, *Pawn, TEXT("Elevation"));
	if (!Bearing || !Elevation)
	{
		return false;
	}
	TestTrue(TEXT("blurred at first"), Blurred(*Pawn));
	Hold(*Bearing, 0.75f);
	TestFalse(TEXT("clear while held"), Blurred(*Pawn));
	TestEqual(TEXT("bearing as it moves"), Viewer->Sun().Bearing, 270.0, 0.001);
	TestTrue(TEXT("its value"), Shows(*Pawn, TEXT("270\u00B0")));
	LetGo(*Bearing);
	TestTrue(TEXT("blurred again"), Blurred(*Pawn));
	Hold(*Elevation, (3 + 18) / 108.0f);
	LetGo(*Elevation);
	TestEqual(TEXT("elevation"), Viewer->Sun().Elevation, 3.0, 0.001);

	// One sun: T turns it on from where the slider left it, and the slider follows.
	Pawn->SunMouse(20, 8, false);
	TestEqual(TEXT("T turns the slider's sun"), Viewer->Sun().Bearing, 280.0, 0.001);
	TestEqual(TEXT("and raises it"), Viewer->Sun().Elevation, 7.0, 0.001);
	Bearing->SlatePrepass(1);
	Elevation->SlatePrepass(1);
	TestEqual(TEXT("the slider follows"), Bearing->GetValue(), 280 / 360.0f, 0.001f);
	TestEqual(TEXT("both"), Elevation->GetValue(), 25 / 108.0f, 0.001f);

	// The far end of the bearing does not wrap back to its start.
	Hold(*Bearing, 1);
	LetGo(*Bearing);
	TestEqual(TEXT("the right end"), Viewer->Sun().Bearing, 359.0, 0.001);

	TestTrue(TEXT("Default sun"), Click(*Pawn, TEXT("DefaultSun")));
	const ArchViz::FSun Default;
	TestEqual(TEXT("its bearing"), Viewer->Sun().Bearing, Default.Bearing, 0.001);
	TestEqual(TEXT("its elevation"), Viewer->Sun().Elevation, Default.Elevation, 0.001);
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizMenuLightLampsTest, "ArchViz.MenuLightLamps", InteractionFlags)

bool FArchVizMenuLightLampsTest::RunTest(const FString&)
{
	// What E on the wall writes.
	FString ByKey;
	{
		FPlayWorld Test;
		AArchVizPawn* Pawn = Opened(*this, Test, LampScene(false), TEXT("TabLight"));
		if (!Pawn)
		{
			return false;
		}
		Pawn->SetMenuOpen(false);
		Pawn->Interact();
		ByKey = Selections();
		TestTrue(TEXT("E picks the lamps"), ByKey.Contains(TEXT("{\"slot\":\"s1\",\"selected\":\"p2\",")));
	}
	{
		FPlayWorld Test;
		AArchVizPawn* Pawn = Opened(*this, Test, LampScene(false), TEXT("TabLight"));
		if (!Pawn)
		{
			return false;
		}
		TestTrue(TEXT("Lamps"), Shows(*Pawn, TEXT("Lamps")));
		TestTrue(TEXT("both presets"), Shows(*Pawn, TEXT("Lamps on")) && Shows(*Pawn, TEXT("Lamps off")));
		TestFalse(TEXT("one row needs no name"), Shows(*Pawn, TEXT("Office")));
		TestTrue(TEXT("picked"), Click(*Pawn, TEXT("Lamp0_1")));
		TestEqual(TEXT("as E writes it"), Selections(), ByKey);
		TestTrue(TEXT("still paused"), Pawn->MenuOpen());
		TestEqual(TEXT("the slot shows it"), Pawn->GetViewer()->Loaded().Scene.VariantSlots[0].Selected,
			FString(TEXT("p2")));
	}
	{
		FPlayWorld Test;
		AArchVizPawn* Pawn = Opened(*this, Test, LampScene(true), TEXT("TabLight"));
		if (!Pawn)
		{
			return false;
		}
		TestTrue(TEXT("a row each, named by its room"), Shows(*Pawn, TEXT("Office")) && Shows(*Pawn, TEXT("Lab")));
		TestTrue(TEXT("the second"), Click(*Pawn, TEXT("Lamp1_1")));
		TestTrue(TEXT("only its slot"),
			Selections().Contains(TEXT("{\"slot\":\"s1\",\"selected\":\"p1\",")) &&
				Selections().Contains(TEXT("{\"slot\":\"s2\",\"selected\":\"p2\",")));

		// A choice that cannot be written says why.
		const FString File = PackageDir() / TEXT("selections.json");
		IFileManager::Get().Delete(*File);
		IFileManager::Get().MakeDirectory(*(File / TEXT("in the way")), true);
		AddExpectedError(TEXT("Error moving file"), EAutomationExpectedErrorFlags::Contains, 0);
		Click(*Pawn, TEXT("Lamp0_1"));
		TestTrue(TEXT("why not"), Texts(*Pawn).Contains(TEXT("\ncannot write ")));
		IFileManager::Get().DeleteDirectory(*File, false, true);
	}
	{
		FPlayWorld Test;
		AArchVizPawn* Pawn = Opened(*this, Test, MenuScene(), TEXT("TabLight"));
		if (!Pawn)
		{
			return false;
		}
		TestFalse(TEXT("no lamps, no heading"), Shows(*Pawn, TEXT("Lamps")));
	}
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizMenuDisplayTest, "ArchViz.MenuDisplay", InteractionFlags)

bool FArchVizMenuDisplayTest::RunTest(const FString&)
{
	const int32 Quality = ArchViz::Quality();
	const float Scale = GEngine->GetGameUserSettings()->ScalabilityQuality.ResolutionQuality;
	const float View = ArchViz::FieldOfView();
	const bool bFull = ArchViz::FullScreen();
	const bool bVSync = ArchViz::VSync();
	// In the editor, as here, the engine keeps the quality in the editor's own
	// settings, which every project of this computer reads: they are put back.
	const FString GroupsFile = GIsEditor ? GEditorSettingsIni : GGameUserSettingsIni;
	FString Before;
	const bool bHad = FFileHelper::LoadFileToString(Before, *GroupsFile);
	{
		FPlayWorld Test;
		AArchVizPawn* Pawn = Opened(*this, Test, LampScene(false), TEXT("TabDisplay"));
		if (!Pawn)
		{
			return false;
		}
		TestTrue(TEXT("Default display"), Click(*Pawn, TEXT("DefaultDisplay")));
		for (const TCHAR* Text : { TEXT("Picture"), TEXT("Quality"), TEXT("Medium"), TEXT("High"), TEXT("Epic"),
				 TEXT("Cinematic"), TEXT("Render scale"), TEXT("Field of view"), TEXT("90\u00B0"), TEXT("Frame time"),
				 TEXT("Window"), TEXT("Mode"), TEXT("Full screen"), TEXT("V-Sync"), TEXT("On"), TEXT("Off") })
		{
			TestTrue(Text, Shows(*Pawn, Text));
		}
		TestFalse(TEXT("no Low"), Shows(*Pawn, TEXT("Low")));
		TestEqual(TEXT("Epic by default"), ArchViz::Quality(), 3);
		TestEqual(TEXT("the engine's render scale"),
			GEngine->GetGameUserSettings()->ScalabilityQuality.ResolutionQuality, 0.0f);
		TestTrue(TEXT("full screen"), ArchViz::FullScreen());
		TestFalse(TEXT("no V-Sync"), ArchViz::VSync());

		TSharedPtr<SSlider> Field = Slider(*this, *Pawn, TEXT("FieldOfView"));
		TSharedPtr<SSlider> Render = Slider(*this, *Pawn, TEXT("RenderScale"));
		if (!Field || !Render)
		{
			return false;
		}
		TestEqual(TEXT("90 in the middle"), Field->GetValue(), 0.5f, 0.001f);
		const UCameraComponent* Camera = Pawn->FindComponentByClass<UCameraComponent>();
		Hold(*Field, 1);
		TestFalse(TEXT("clear while held"), Blurred(*Pawn));
		TestEqual(TEXT("applies as it moves"), Camera->FieldOfView, 120.0f, 0.001f);
		LetGo(*Field);
		TestTrue(TEXT("blurred again"), Blurred(*Pawn));
		Hold(*Render, 0);
		LetGo(*Render);
		TestEqual(TEXT("render scale"), ArchViz::RenderScale(), 50.0f, 0.001f);
		TestTrue(TEXT("shown"), Shows(*Pawn, TEXT("50%")));

		TestTrue(TEXT("Medium"), Click(*Pawn, TEXT("Quality1")));
		TestEqual(TEXT("set"), ArchViz::Quality(), 1);
		TestEqual(TEXT("the render scale stays"), ArchViz::RenderScale(), 50.0f, 0.001f);
		TestTrue(TEXT("Window"), Click(*Pawn, TEXT("Window")));
		TestFalse(TEXT("windowed"), ArchViz::FullScreen());
		TestTrue(TEXT("V-Sync"), Click(*Pawn, TEXT("VSyncOn")));
		TestTrue(TEXT("on"), ArchViz::VSync());
		Pawn->SetMenuOpen(false);
	}

	// What a restart reads: the files, not what this run holds.
	FConfigFile Saved;
	Saved.Read(FPaths::GeneratedConfigDir() / ANSI_TO_TCHAR(FPlatformProperties::PlatformName()) /
		TEXT("GameUserSettings.ini"));
	float Kept = 0;
	TestTrue(TEXT("field of view kept"), Saved.GetFloat(TEXT("ArchViz"), TEXT("FieldOfView"), Kept));
	TestEqual(TEXT("as set"), Kept, 120.0f, 0.001f);
	bool bKept = false;
	TestTrue(TEXT("V-Sync kept"), Saved.GetBool(TEXT("/Script/Engine.GameUserSettings"), TEXT("bUseVSync"), bKept) && bKept);
	int32 Mode = 0;
	TestTrue(TEXT("window kept"), Saved.GetInt(TEXT("/Script/Engine.GameUserSettings"), TEXT("FullscreenMode"), Mode));
	TestEqual(TEXT("as a window"), Mode, static_cast<int32>(EWindowMode::Windowed));
	// The quality and render scale are the engine's own, which it loads at
	// start; `ue_menu_tabs_probe` restarts the game to read them back.
	float Levels = 0;
	TestTrue(TEXT("quality kept"),
		GConfig->GetInt(TEXT("ScalabilityGroups"), TEXT("sg.GlobalIlluminationQuality"), Mode, GroupsFile));
	TestEqual(TEXT("Medium"), Mode, 1);
	TestTrue(TEXT("scale kept"),
		GConfig->GetFloat(TEXT("ScalabilityGroups"), TEXT("sg.ResolutionQuality"), Levels, GroupsFile));
	TestEqual(TEXT("50"), Levels, 50.0f, 0.001f);

	ArchViz::SetQuality(Quality);
	ArchViz::SetRenderScale(Scale);
	ArchViz::SetFieldOfView(View);
	ArchViz::SetFullScreen(bFull);
	ArchViz::SetVSync(bVSync);
	ArchViz::SaveDisplay();
	if (bHad)
	{
		GConfig->Flush(false, GroupsFile);
		FFileHelper::SaveStringToFile(Before, *GroupsFile);
	}
	TestEqual(TEXT("frame time"), ArchViz::FrameText(0.025), FString(TEXT("25 ms, 40 frames a second")));
	return true;
}

#endif
