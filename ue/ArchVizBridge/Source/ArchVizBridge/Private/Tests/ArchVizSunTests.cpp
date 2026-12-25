// SPDX-License-Identifier: MIT
// The sun the viewer moves (T-565, spec 12.4): bearing and elevation turn the
// T-405b directional light, stay over a reload, and do nothing without a sky.

#if WITH_DEV_AUTOMATION_TESTS

#include "ArchVizInteractionHelpers.h"
#include "ArchVizSun.h"
#include "Components/DirectionalLightComponent.h"
#include "Components/InputComponent.h"
#include "Engine/DirectionalLight.h"
#include "Misc/CommandLine.h"

using namespace ArchViz::Tests::Interaction;

namespace
{
	/** The T-405b sun as an angle: its yaw of 43.73 degrees less 90, its pitch turned over. */
	constexpr double DefaultBearing = 313.731944;
	constexpr double DefaultElevation = 16.285559;

	bool OpenPlain(FAutomationTestBase& Test, AArchVizViewer& Viewer)
	{
		return Test.TestTrue(TEXT("package"), WritePackage(Scene(0, TEXT("m1"), true, TEXT("null")))) &&
			Open(Test, Viewer);
	}

	/**
	 * Which way the light travels for a sun at `Bearing` clockwise from plan +Y
	 * and `Elevation`, by way of the plan's (x, y, z) and the world's (x, -y, z).
	 */
	FVector Travels(double Bearing, double Elevation)
	{
		const double B = FMath::DegreesToRadians(Bearing);
		const double E = FMath::DegreesToRadians(Elevation);
		const FVector TowardSunInPlan(FMath::Sin(B) * FMath::Cos(E), FMath::Cos(B) * FMath::Cos(E), FMath::Sin(E));
		return -FVector(TowardSunInPlan.X, -TowardSunInPlan.Y, TowardSunInPlan.Z);
	}

	/** The one directional light's direction. */
	FVector Light(const FPlayWorld& Test)
	{
		const ADirectionalLight* Sun = Test.First<ADirectionalLight>();
		return Sun ? Sun->GetLightComponent()->GetForwardVector() : FVector::ZeroVector;
	}

	bool Points(FAutomationTestBase& Test, const FString& What, const FPlayWorld& World, double Bearing,
		double Elevation)
	{
		return Test.TestEqual(*What, Light(World), Travels(Bearing, Elevation), 1e-4f);
	}
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizSunTest, "ArchViz.Sun", InteractionFlags)

bool FArchVizSunTest::RunTest(const FString&)
{
	FPlayWorld Test;
	AArchVizViewer* Viewer = Test.Viewer();
	if (!OpenPlain(*this, *Viewer))
	{
		return false;
	}
	TestTrue(TEXT("there is a sun"), Viewer->HasSun());
	Points(*this, TEXT("the T-405b sun at first"), Test, DefaultBearing, DefaultElevation);

	for (const double Bearing : { 0.0, 90.0, 180.0, 270.0 })
	{
		for (const double Elevation : { -18.0, 30.0, 90.0 })
		{
			Viewer->SetSun(Bearing, Elevation);
			Points(*this, FString::Printf(TEXT("bearing %g elevation %g"), Bearing, Elevation), Test, Bearing,
				Elevation);
		}
	}
	// Plan east is world +X, plan north (the top of the plan) world -Y.
	Viewer->SetSun(90, 0);
	TestEqual(TEXT("a sun in the east sends light west"), Light(Test), FVector(-1, 0, 0), 1e-4f);
	Viewer->SetSun(0, 0);
	TestEqual(TEXT("a sun in the north sends light south"), Light(Test), FVector(0, 1, 0), 1e-4f);

	Viewer->SetSun(100, -40);
	TestEqual(TEXT("clamped low"), Viewer->Sun().Elevation, -18.0);
	Points(*this, TEXT("and shown low"), Test, 100, -18);
	Viewer->SetSun(100, 120);
	TestEqual(TEXT("clamped high"), Viewer->Sun().Elevation, 90.0);
	Viewer->SetSun(-90, 10);
	TestEqual(TEXT("a bearing below 0 wraps"), Viewer->Sun().Bearing, 270.0, 1e-9);
	Viewer->SetSun(370, 10);
	TestEqual(TEXT("a bearing past 360 wraps"), Viewer->Sun().Bearing, 10.0, 1e-9);
	Viewer->SetSun(360, 10);
	TestEqual(TEXT("360 is 0"), Viewer->Sun().Bearing, 0.0, 1e-9);

	// The keys, as the pawn takes them: 0.5 degree a mouse unit.
	AArchVizPawn* Pawn = Test.Pawn(Viewer);
	Viewer->SetSun(100, 20);
	Pawn->SunMouse(10, 4, false);
	TestEqual(TEXT("right turns it clockwise"), Viewer->Sun().Bearing, 105.0, 1e-9);
	TestEqual(TEXT("up lifts it"), Viewer->Sun().Elevation, 22.0, 1e-9);
	Pawn->SunMouse(-10, -10, true);
	TestEqual(TEXT("a fifth of the turn"), Viewer->Sun().Bearing, 104.0, 1e-9);
	TestEqual(TEXT("a fifth of the fall"), Viewer->Sun().Elevation, 21.0, 1e-9);
	Pawn->SunWheel(1);
	TestEqual(TEXT("a click up"), Viewer->Sun().Elevation, 22.0, 1e-9);
	Pawn->SunWheel(-1);
	Pawn->SunWheel(-1);
	TestEqual(TEXT("two clicks down"), Viewer->Sun().Elevation, 20.0, 1e-9);
	Points(*this, TEXT("the light follows the keys"), Test, 104, 20);
	Pawn->SunReset();
	Points(*this, TEXT("Backspace"), Test, DefaultBearing, DefaultElevation);

	// The line stays while T is held and two seconds after.
	TestEqual(TEXT("nothing at first"), Pawn->GetSunLine(), FString());
	Viewer->SetSun(135, 42);
	const FString Line = TEXT("Sun: bearing 135\u00B0, elevation 42\u00B0 (plan-relative)");
	Pawn->UpdateSunLine(true, 0.1f);
	TestEqual(TEXT("held"), Pawn->GetSunLine(), Line);
	Pawn->UpdateSunLine(true, 10);
	TestEqual(TEXT("still held"), Pawn->GetSunLine(), Line);
	Pawn->UpdateSunLine(false, 1.9f);
	TestEqual(TEXT("just let go"), Pawn->GetSunLine(), Line);
	Pawn->UpdateSunLine(false, 0.2f);
	TestEqual(TEXT("two seconds on"), Pawn->GetSunLine(), FString());
	Viewer->SetSun(359.7, -0.2);
	Pawn->UpdateSunLine(true, 0.1f);
	TestEqual(TEXT("rounded"), Pawn->GetSunLine(),
		FString(TEXT("Sun: bearing 0\u00B0, elevation 0\u00B0 (plan-relative)")));

	// A reload keeps the sun, and nothing about it is written.
	Viewer->SetSun(200, -5);
	Pawn->ReloadScene();
	TestEqual(TEXT("reloaded"), Pawn->GetStatus(), FString(TEXT("reloaded")));
	TestEqual(TEXT("bearing kept"), Viewer->Sun().Bearing, 200.0, 1e-9);
	TestEqual(TEXT("elevation kept"), Viewer->Sun().Elevation, -5.0, 1e-9);
	Points(*this, TEXT("and the light"), Test, 200, -5);
	TestEqual(TEXT("no selections.json"), Selections(), FString());
	FString Status;
	Viewer->Cycle(TEXT("s1"), Status);
	TestEqual(TEXT("selections hold no sun"), Selections(),
		Expected(TEXT("m2"), TEXT("l1"), TEXT("m3"), TEXT("v2"), TEXT("m5"), TEXT("m1")));

	UInputComponent* Input = NewObject<UInputComponent>(Pawn);
	Pawn->SetupPlayerInputComponent(Input);
	for (const FKey& Key : { EKeys::MouseScrollUp, EKeys::MouseScrollDown, EKeys::BackSpace })
	{
		TestTrue(*FString::Printf(TEXT("%s is bound"), *Key.ToString()),
			Input->KeyBindings.ContainsByPredicate(
				[&](const FInputKeyBinding& Binding) { return Binding.Chord.Key == Key; }));
	}
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizSunStartTest, "ArchViz.SunStart", InteractionFlags)

bool FArchVizSunStartTest::RunTest(const FString&)
{
	const auto Starts = [&](const TCHAR* Switch, double Bearing, double Elevation) {
		const FString Before = FCommandLine::Get();
		FCommandLine::Append(Switch);
		FPlayWorld Test;
		AArchVizViewer* Viewer = Test.Viewer();
		const bool bOpened = OpenPlain(*this, *Viewer);
		FCommandLine::Set(*Before);
		if (bOpened)
		{
			TestEqual(*FString::Printf(TEXT("bearing of%s"), Switch), Viewer->Sun().Bearing, Bearing, 1e-6);
			TestEqual(*FString::Printf(TEXT("elevation of%s"), Switch), Viewer->Sun().Elevation, Elevation, 1e-6);
			Points(*this, FString::Printf(TEXT("light of%s"), Switch), Test, Bearing, Elevation);
			// Backspace goes back to the default, not to the start value.
			Test.Pawn(Viewer)->SunReset();
			TestEqual(TEXT("reset"), Viewer->Sun().Bearing, DefaultBearing, 1e-6);
		}
	};
	Starts(TEXT(" -ArchVizSun=135,42"), 135, 42);
	Starts(TEXT(" -ArchVizSun=-45.5,-90"), 314.5, -18);
	AddExpectedError(TEXT("ArchVizSun"), EAutomationExpectedErrorFlags::Contains, 2);
	Starts(TEXT(" -ArchVizSun=135"), DefaultBearing, DefaultElevation);
	Starts(TEXT(" -ArchVizSun=east,high"), DefaultBearing, DefaultElevation);
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizSunNoSkyTest, "ArchViz.SunNoSky", InteractionFlags)

bool FArchVizSunNoSkyTest::RunTest(const FString&)
{
	const FString Before = FCommandLine::Get();
	FCommandLine::Append(TEXT(" -ArchVizNoSky -ArchVizSun=135,42"));
	FPlayWorld Test;
	AArchVizViewer* Viewer = Test.Viewer();
	const bool bOpened = OpenPlain(*this, *Viewer);
	AArchVizPawn* Pawn = bOpened ? Test.Pawn(Viewer) : nullptr;
	if (Pawn)
	{
		TestFalse(TEXT("no sun"), Viewer->HasSun());
		Pawn->SunMouse(10, 4, false);
		Pawn->SunWheel(1);
		Pawn->SunReset();
		Viewer->SetSun(10, 10);
		TestEqual(TEXT("no light made"), Test.Count<ADirectionalLight>(), 0);
		TestEqual(TEXT("nothing moved"), Viewer->Sun().Bearing, DefaultBearing, 1e-6);
		TestEqual(TEXT("nothing lifted"), Viewer->Sun().Elevation, DefaultElevation, 1e-6);
		Pawn->UpdateSunLine(true, 0.1f);
		TestEqual(TEXT("says why"), Pawn->GetSunLine(), FString(TEXT("Sun: off, no sky (-ArchVizNoSky)")));
	}
	FCommandLine::Set(*Before);
	return bOpened;
}

#endif
