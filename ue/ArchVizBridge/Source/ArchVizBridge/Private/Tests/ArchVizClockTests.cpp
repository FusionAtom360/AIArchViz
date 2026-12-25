// SPDX-License-Identifier: MIT
// The sun by date and time (T-603, spec 12.4): the solar position against
// NOAA's calculator, the site's clock, the clock mode of T and of the menu,
// and a package without a site.

#if WITH_DEV_AUTOMATION_TESTS

#include "ArchVizMenuHelpers.h"
#include "ArchVizSettings.h"
#include "ArchVizSolar.h"
#include "ArchVizSun.h"
#include "Components/DirectionalLightComponent.h"
#include "Engine/DirectionalLight.h"

using namespace ArchViz;
using namespace ArchViz::Tests::Menu;

namespace
{
	FSite Chicago()
	{
		return { 41.88, -87.63, -360, EDaylightSaving::UsCanada, 0, 6, 21 };
	}

	FSite Sydney()
	{
		return { -33.87, 151.21, 600, EDaylightSaving::None, 0, 6, 21 };
	}

	/** The test scene with a site of Chicago's place, north turned by `North` millionths of a degree. */
	FString SiteScene(int32 North = 0)
	{
		const FString Plain = Scene(0, TEXT("m1"), true, TEXT("null"));
		return FString::Printf(
				   TEXT("{\"site\":{\"latitude\":41880000,\"longitude\":-87630000,\"utc_offset\":-360,")
				   TEXT("\"daylight_saving\":\"us_canada\",\"north_bearing\":%d,")
				   TEXT("\"default_date\":{\"month\":6,\"day\":21}},")
				   TEXT("\"proposed_items\":[{\"collection\":\"site\",\"entity\":\"p\",\"label\":null,")
				   TEXT("\"field\":\"/default_date\",\"proposed_display\":\"June 21\"}],"),
				   North) +
			Plain.RightChop(1);
	}

	FVector Light(const FPlayWorld& Test)
	{
		const ADirectionalLight* Sun = Test.First<ADirectionalLight>();
		return Sun ? Sun->GetLightComponent()->GetForwardVector() : FVector::ZeroVector;
	}

	/** Which way the light of `Sun` travels, by the plan's (x, y) and the world's (x, -y). */
	FVector Travels(const FSun& Sun)
	{
		const double B = FMath::DegreesToRadians(Sun.Bearing);
		const double E = FMath::DegreesToRadians(FMath::Clamp(Sun.Elevation, -18.0, 90.0));
		return -FVector(FMath::Sin(B) * FMath::Cos(E), -FMath::Cos(B) * FMath::Cos(E), FMath::Sin(E));
	}

	void Tap(AArchVizPawn& Pawn, float Held = 0.1f)
	{
		Pawn.SunKeyDown();
		Pawn.SunKeyHeld(Held);
		Pawn.SunKeyUp();
	}
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizSolarTest, "ArchViz.SolarNoaa", InteractionFlags)

bool FArchVizSolarTest::RunTest(const FString&)
{
	// Read from NOAA's solar calculator, https://gml.noaa.gov/grad/solcalc/, on
	// 2026-12-24: its azimuth and elevation for 41.88, -87.63 and for -33.87,
	// 151.21, at the given clock time and UTC offset (-5:00 or -6:00 as daylight
	// saving stands that day, +10:00 in Sydney, all in 2026).
	struct FRow
	{
		bool bSydney;
		int32 Month, Day, Hour, Minute;
		double Azimuth, Elevation;
	};
	const FRow Rows[] = {
		{ false, 3, 20, 9, 0, 111.49, 22.25 },
		{ false, 6, 21, 12, 0, 145.31, 68.58 },
		{ false, 9, 22, 17, 30, 257.59, 13.59 },
		{ false, 12, 21, 15, 10, 225.76, 9.92 },
		{ false, 12, 21, 16, 20, 238.16, 0.12 },
		{ true, 3, 20, 8, 0, 72.87, 24.18 },
		{ true, 6, 21, 16, 0, 305.92, 8.75 },
		{ true, 9, 22, 12, 0, 354.70, 55.67 },
		{ true, 12, 21, 6, 0, 108.92, 14.26 },
	};
	for (const FRow& Row : Rows)
	{
		const FSun At = SunAtClock(Row.bSydney ? Sydney() : Chicago(), DayOfYear(Row.Month, Row.Day),
			Row.Hour * 60 + Row.Minute);
		const FString What = FString::Printf(TEXT("%s %d/%d %d:%02d"), Row.bSydney ? TEXT("Sydney") : TEXT("Chicago"),
			Row.Month, Row.Day, Row.Hour, Row.Minute);
		TestEqual(*(What + TEXT(" azimuth")), At.Bearing, Row.Azimuth, 0.1);
		TestEqual(*(What + TEXT(" elevation")), At.Elevation, Row.Elevation, 0.1);
	}
	// The plan's top 90 degrees east of north: the bearing is 90 less.
	FSite Turned = Chicago();
	Turned.NorthBearing = 90;
	const FSun At = SunAtClock(Turned, DayOfYear(6, 21), 720);
	TestEqual(TEXT("bearing from the top of the plan"), At.Bearing, 55.31, 0.1);
	TestEqual(TEXT("elevation as before"), At.Elevation, 68.58, 0.1);
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizSiteClockTest, "ArchViz.SiteClock", InteractionFlags)

bool FArchVizSiteClockTest::RunTest(const FString&)
{
	const auto On = [](EDaylightSaving Saving, int32 Month, int32 Day, double Minutes, int32 Offset) {
		return DaylightSavingOn(Saving, ClockYear, Month, Day, Minutes, Offset);
	};
	// 2026: the US changes on March 8 and November 1, the EU on March 29 and October 25.
	const EDaylightSaving Us = EDaylightSaving::UsCanada, Eu = EDaylightSaving::Eu;
	TestFalse(TEXT("US before"), On(Us, 3, 8, 119, -360));
	TestTrue(TEXT("US from 2:00"), On(Us, 3, 8, 120, -360));
	TestTrue(TEXT("US in November"), On(Us, 11, 1, 119, -360));
	TestFalse(TEXT("US over"), On(Us, 11, 1, 120, -360));
	TestFalse(TEXT("EU before, at +1"), On(Eu, 3, 29, 119, 60));
	TestTrue(TEXT("EU from 1:00 UTC, at +1"), On(Eu, 3, 29, 120, 60));
	TestTrue(TEXT("EU in October, at +1"), On(Eu, 10, 25, 179, 60));
	TestFalse(TEXT("EU over, at +1"), On(Eu, 10, 25, 180, 60));
	TestTrue(TEXT("EU at +0"), On(Eu, 3, 29, 60, 0));
	TestFalse(TEXT("no rule"), On(EDaylightSaving::None, 7, 1, 720, 0));

	for (int32 I = 0; I < 365; ++I)
	{
		int32 Month, Day;
		MonthAndDay(I, Month, Day);
		if (!TestEqual(TEXT("a day and back"), DayOfYear(Month, Day), I))
		{
			break;
		}
	}
	TestEqual(TEXT("the HUD's words"), ClockText(DayOfYear(12, 21), 910), FString(TEXT("Dec 21, 3:10 pm")));
	TestEqual(TEXT("midnight"), TimeText(0), FString(TEXT("12:00 am")));
	TestEqual(TEXT("noon"), TimeText(720), FString(TEXT("12:00 pm")));
	TestEqual(TEXT("the site"), SiteText(Chicago()), FString(TEXT("41.88\u00B0 N, 87.63\u00B0 W")));
	TestEqual(TEXT("south and east"), SiteText(Sydney()), FString(TEXT("33.87\u00B0 S, 151.21\u00B0 E")));
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizSunClockTest, "ArchViz.SunClock", InteractionFlags)

bool FArchVizSunClockTest::RunTest(const FString&)
{
	FPlayWorld Test;
	AArchVizViewer* Viewer = Test.Viewer();
	if (!TestTrue(TEXT("package"), WritePackage(Scene(0, TEXT("m1"), true, TEXT("null")))) || !Open(*this, *Viewer))
	{
		return false;
	}
	AArchVizPawn* Pawn = Test.Pawn(Viewer);
	const FSun Default;

	// A package without a site loads as before; the clock says it needs one.
	TestFalse(TEXT("no site"), Viewer->HasSite());
	TestTrue(TEXT("by direction at first"), Viewer->SunMode() == ESunMode::Direction);
	Tap(*Pawn);
	TestTrue(TEXT("a tap changes the mode"), Viewer->SunMode() == ESunMode::Clock);
	TestEqual(TEXT("and says what it needs"), Pawn->GetSunLine(), FString(TEXT("Sun by date and time needs a site")));
	TestEqual(TEXT("the sun as it was"), Viewer->Sun().Bearing, Default.Bearing, 1e-6);
	Pawn->UpdateSunLine(false, 1.9f);
	TestFalse(TEXT("the line stays"), Pawn->GetSunLine().IsEmpty());
	Pawn->UpdateSunLine(false, 0.2f);
	TestTrue(TEXT("two seconds"), Pawn->GetSunLine().IsEmpty());
	Pawn->SunMouse(10, 0, false);
	TestEqual(TEXT("nothing to scrub"), Viewer->Sun().Bearing, Default.Bearing, 1e-6);
	Tap(*Pawn);
	TestTrue(TEXT("and back"), Viewer->SunMode() == ESunMode::Direction);

	// With a site the clock starts at its date, 12:00.
	Tap(*Pawn);
	TestTrue(TEXT("with a site"), WriteScene(SiteScene()));
	Pawn->ReloadScene();
	TestTrue(TEXT("site"), Viewer->HasSite());
	const int32 June21 = DayOfYear(6, 21);
	const auto Stands = [&](const TCHAR* What, int32 Day, double Minutes, double North = 0) {
		FSite Site = Chicago();
		Site.NorthBearing = North;
		const FSun Want = SunAtClock(Site, Day, Minutes);
		TestEqual(*FString::Printf(TEXT("%s: day"), What), Viewer->ClockDay(), Day);
		TestEqual(*FString::Printf(TEXT("%s: time"), What), Viewer->ClockMinutes(), Minutes, 1e-9);
		TestEqual(*FString::Printf(TEXT("%s: light"), What), Light(Test), Travels(Want), 1e-4f);
	};
	Stands(TEXT("the reload that brought the site"), June21, 720);
	TestEqual(TEXT("the Proposed date"), ProposedList(Viewer->Loaded().Scene),
		TArray<FString>{ TEXT("Site default date: June 21") });

	Pawn->UpdateSunLine(true, 0.1f);
	TestEqual(TEXT("the clock's line"), Pawn->GetSunLine(), FString(TEXT("Jun 21, 12:00 pm")));
	Pawn->SunMouse(10, 30, false);
	Stands(TEXT("the mouse scrubs the time"), June21, 740);
	Pawn->SunMouse(-10, 0, true);
	Stands(TEXT("a fifth with Shift"), June21, 736);
	Pawn->SunWheel(1);
	Stands(TEXT("the wheel the date"), June21 + 1, 736);
	Pawn->SunMouse(10000, 0, false);
	Stands(TEXT("stops at midnight"), June21 + 1, 1439);
	Pawn->SunReset();
	Stands(TEXT("Backspace"), June21, 720);
	Viewer->SetClock(0, 720);
	Pawn->SunWheel(-1);
	TestEqual(TEXT("the year goes round"), Viewer->ClockDay(), 364);
	Pawn->UpdateSunLine(false, 10);

	// A reload keeps the date and time and takes the new north.
	Viewer->SetClock(DayOfYear(12, 21), 910);
	TestTrue(TEXT("north turned"), WriteScene(SiteScene(90000000)));
	Pawn->ReloadScene();
	Stands(TEXT("after R"), DayOfYear(12, 21), 910, 90);

	// Going back to the direction leaves the sun; the clock starts over.
	const FVector Kept = Light(Test);
	Tap(*Pawn);
	TestEqual(TEXT("the sun stays"), Light(Test), Kept, 1e-4f);
	Pawn->UpdateSunLine(true, 0.1f);
	TestTrue(TEXT("the direction's line"), Pawn->GetSunLine().StartsWith(TEXT("Sun: bearing ")));
	Pawn->UpdateSunLine(false, 10);
	Tap(*Pawn);
	Stands(TEXT("again"), June21, 720, 90);

	// What is not a tap.
	Tap(*Pawn, 0.5f);
	TestTrue(TEXT("a hold"), Viewer->SunMode() == ESunMode::Clock);
	Pawn->SunKeyDown();
	Pawn->SunMouse(5, 0, false);
	Pawn->SunKeyUp();
	TestTrue(TEXT("a move"), Viewer->SunMode() == ESunMode::Clock);
	Pawn->SunKeyDown();
	Pawn->SunWheel(1);
	Pawn->SunKeyUp();
	TestTrue(TEXT("a wheel click"), Viewer->SunMode() == ESunMode::Clock);
	Pawn->SetMenuOpen(true);
	Tap(*Pawn);
	TestTrue(TEXT("in the menu"), Viewer->SunMode() == ESunMode::Clock);
	Pawn->SetMenuOpen(false);

	UInputComponent* Input = NewObject<UInputComponent>(Pawn);
	Pawn->SetupPlayerInputComponent(Input);
	for (const EInputEvent Event : { IE_Pressed, IE_Released })
	{
		TestTrue(TEXT("T is bound"),
			Input->KeyBindings.ContainsByPredicate([&](const FInputKeyBinding& Binding) {
				return Binding.Chord.Key == EKeys::T && Binding.KeyEvent == Event;
			}));
	}
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizSiteRefusedTest, "ArchViz.SiteRefused", InteractionFlags)

bool FArchVizSiteRefusedTest::RunTest(const FString&)
{
	for (const TCHAR* Bad : { TEXT("{\"latitude\":1}"), TEXT("null"),
			 TEXT("{\"latitude\":91000000,\"longitude\":0,\"utc_offset\":0,\"daylight_saving\":\"none\",")
			 TEXT("\"north_bearing\":0,\"default_date\":{\"month\":6,\"day\":21}}"),
			 TEXT("{\"latitude\":0,\"longitude\":0,\"utc_offset\":0,\"daylight_saving\":\"mars\",")
			 TEXT("\"north_bearing\":0,\"default_date\":{\"month\":6,\"day\":21}}"),
			 TEXT("{\"latitude\":0,\"longitude\":0,\"utc_offset\":0,\"daylight_saving\":\"none\",")
			 TEXT("\"north_bearing\":0,\"default_date\":{\"month\":2,\"day\":29}}") })
	{
		FPlayWorld Test;
		AArchVizViewer* Viewer = Test.Viewer();
		const FString Json = FString::Printf(TEXT("{\"site\":%s,"), Bad) +
			Scene(0, TEXT("m1"), true, TEXT("null")).RightChop(1);
		FString Error;
		TestTrue(TEXT("package"), WritePackage(Json));
		TestFalse(Bad, Viewer->Open(PackageDir(), Error));
		TestTrue(*Error, Error.Contains(TEXT("site")));
	}
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizMenuClockTest, "ArchViz.MenuClock", InteractionFlags)

bool FArchVizMenuClockTest::RunTest(const FString&)
{
	FPlayWorld Test;
	AArchVizViewer* Viewer = Test.Viewer();
	if (!TestTrue(TEXT("package"), WritePackage(Scene(0, TEXT("m1"), true, TEXT("null")))) || !Open(*this, *Viewer))
	{
		return false;
	}
	AArchVizPawn* Pawn = Test.Pawn(Viewer);
	Pawn->SetMenuTab(EMenuTab::Light);
	Pawn->SetMenuOpen(true);
	TestTrue(TEXT("the direction at first"), Shows(*Pawn, TEXT("Bearing")));
	TestTrue(TEXT("Date and time"), Click(*Pawn, TEXT("SunByDate")));
	TestTrue(TEXT("one mode for T and the menu"), Viewer->SunMode() == ESunMode::Clock);
	TestTrue(TEXT("needs a site"), Shows(*Pawn, TEXT("This project has no site.")));
	TestTrue(TEXT("as mockup 22"),
		Shows(*Pawn, TEXT("Set the location and north in the app, on the Project tab, then export again.")));
	TestFalse(TEXT("no sliders"), Tagged(*Pawn, TEXT("Date")).IsValid() || Tagged(*Pawn, TEXT("Bearing")).IsValid());

	Pawn->SetMenuOpen(false);
	TestTrue(TEXT("with a site"), WriteScene(SiteScene()));
	Pawn->ReloadScene();
	Pawn->SetMenuOpen(true);
	for (const TCHAR* Text : { TEXT("Date"), TEXT("Jun 21"), TEXT("Time"), TEXT("12:00 pm"), TEXT("Site"),
			 TEXT("41.88\u00B0 N, 87.63\u00B0 W"), TEXT("bearing 145\u00B0, elevation 69\u00B0"), TEXT("Default sun") })
	{
		TestTrue(Text, Shows(*Pawn, Text));
	}
	TestTrue(TEXT("the sliders"), Tagged(*Pawn, TEXT("Date")).IsValid() && Tagged(*Pawn, TEXT("Time")).IsValid());

	Pawn->SetClock(DayOfYear(12, 21), 910);
	Pawn->SetMenuOpen(false);
	Pawn->SetMenuOpen(true);
	TestTrue(TEXT("what T set"), Shows(*Pawn, TEXT("Dec 21")) && Shows(*Pawn, TEXT("3:10 pm")));
	TestTrue(TEXT("Default sun"), Click(*Pawn, TEXT("DefaultSun")));
	TestTrue(TEXT("the default date"), Shows(*Pawn, TEXT("Jun 21")) && Shows(*Pawn, TEXT("12:00 pm")));

	TestTrue(TEXT("Direction"), Click(*Pawn, TEXT("SunByDirection")));
	TestTrue(TEXT("its sliders"), Tagged(*Pawn, TEXT("Bearing")).IsValid());
	Pawn->SetMenuOpen(false);
	Tap(*Pawn);
	Pawn->SetMenuOpen(true);
	TestTrue(TEXT("T's mode in the menu"), Tagged(*Pawn, TEXT("Time")).IsValid());

	// The Controls tab names the tap, and words that hold in both modes (Q-438).
	Pawn->SetMenuOpen(false);
	Pawn->SetMenuTab(EMenuTab::Controls);
	Pawn->SetMenuOpen(true);
	for (const TCHAR* Text : { TEXT("Tap: by date and time, or by direction"),
			 TEXT("Hold, move the mouse: move the sun"), TEXT("Raise the sun, or change the date"),
			 TEXT("Default sun") })
	{
		TestTrue(Text, Shows(*Pawn, Text));
	}
	return true;
}

#endif
