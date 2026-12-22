// SPDX-License-Identifier: MIT
// Light fixtures in the viewer (T-561; spec 12.3, 12.4): the light's kind,
// size, lumens and Kelvin, a lens or tube that glows with it and goes dark
// with it, and no shadow from the fixture.
//
// It reads the room of `-ArchVizFixtureRoom=<dir>`, which
// `cargo test -p archviz-xtask -- --ignored ue_automation` writes with the
// fixtures the table below lists. Without it the test does nothing.

#if WITH_DEV_AUTOMATION_TESTS

#include "ArchVizInteractionHelpers.h"
#include "Components/RectLightComponent.h"
#include "Components/SpotLightComponent.h"
#include "Engine/PostProcessVolume.h"
#include "Misc/CommandLine.h"
#include "Misc/Parse.h"

using namespace ArchViz::Tests::Interaction;

namespace
{
	constexpr double CmPerInch = 2.54;

	struct FExpected
	{
		const TCHAR* Label;
		bool bSpot;
		double Lumens;
		double Kelvin;
		/** A rect light's extent along world X and Y, in inches. */
		double AlongX;
		double AlongY;
		/** The tubes' diameter times length, in square meters; 0 for a can. */
		double TubePlan;
	};

	constexpr double SquareMetersPerSquareInch = 0.0254 * 0.0254;

	const FExpected Table[] = {
		{ TEXT("EQ-101"), true, 800, 3000, 0, 0, 0 },
		{ TEXT("EQ-102"), true, 700, 3000, 0, 0, 0 },
		{ TEXT("EQ-103"), true, 600, 3000, 0, 0, 0 },
		{ TEXT("EQ-104"), false, 5000, 4000, 47, 3, 2 * 47 * SquareMetersPerSquareInch },
		// Turned a quarter.
		{ TEXT("EQ-105"), false, 5000, 4000, 7, 23, 4 * 23 * SquareMetersPerSquareInch },
		{ TEXT("EQ-106"), false, 5000, 4000, 95, 1, 95 * SquareMetersPerSquareInch },
	};

	FString IdOf(const ArchViz::FScene& Scene, const TCHAR* Label)
	{
		const ArchViz::FElement* Found =
			Scene.Elements.FindByPredicate([&](const ArchViz::FElement& E) { return E.Label == Label; });
		return Found ? Found->Id : FString();
	}

	float Luminance(const ArchViz::FGlow& Glow)
	{
		float Value = -1;
		if (!Glow.Materials.IsEmpty())
		{
			Glow.Materials[0]->GetScalarParameterValue(FName(TEXT("Luminance")), Value);
		}
		return Value;
	}
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizFixturesTest, "ArchViz.Fixtures", InteractionFlags)

bool FArchVizFixturesTest::RunTest(const FString&)
{
	FString Room;
	if (!FParse::Value(FCommandLine::Get(), TEXT("ArchVizFixtureRoom="), Room))
	{
		AddInfo(TEXT("skipped: no room (see ue_automation)"));
		return true;
	}
	FPlayWorld Test;
	AArchVizViewer* Viewer = Test.Viewer();
	FString Error;
	if (!TestTrue(*FString::Printf(TEXT("opens: %s"), *Error), Viewer->Open(Room, Error)))
	{
		return false;
	}
	const ArchViz::FLoadResult& Loaded = Viewer->Loaded();
	// The engine meters up to 16 candelas per square meter and exposes for no
	// more than 8, far below a room lit in lumens, which would draw white
	// (DEC-100).
	const APostProcessVolume* Exposure = Test.First<APostProcessVolume>();
	if (TestNotNull(TEXT("the exposure volume"), Exposure))
	{
		TestTrue(TEXT("everywhere"), static_cast<bool>(Exposure->bUnbound));
		TestTrue(TEXT("a higher ceiling"), static_cast<bool>(Exposure->Settings.bOverride_AutoExposureMaxBrightness) &&
			Exposure->Settings.AutoExposureMaxBrightness >= 10000);
		TestTrue(TEXT("metered to daylight"), static_cast<bool>(Exposure->Settings.bOverride_HistogramLogMax) &&
			Exposure->Settings.HistogramLogMax >= 20);
		TestTrue(TEXT("twilight is not day"), static_cast<bool>(Exposure->Settings.bOverride_AutoExposureMinBrightness) &&
			FMath::IsNearlyEqual(Exposure->Settings.AutoExposureMinBrightness, 1.0f));
		TestTrue(TEXT("no screen trace finds the lenses"),
			Exposure->Settings.bOverride_LumenFinalGatherScreenTraces &&
				!Exposure->Settings.LumenFinalGatherScreenTraces);
	}
	TestEqual(TEXT("one light for each fixture"), Loaded.Lights.Num(), static_cast<int32>(UE_ARRAY_COUNT(Table)));

	TMap<FString, float> Glowing;
	for (const FExpected& Want : Table)
	{
		const FString Id = IdOf(Loaded.Scene, Want.Label);
		ULightComponent* Light = Loaded.Lights.FindRef(Id);
		UPrimitiveComponent* Mesh = Cast<UPrimitiveComponent>(Loaded.Elements.FindRef(Id));
		const ArchViz::FGlow* Glow = Loaded.Glows.Find(Id);
		const auto What = [&](const TCHAR* Text) { return FString::Printf(TEXT("%s %s"), Want.Label, Text); };
		if (!TestNotNull(*What(TEXT("light")), Light) || !TestNotNull(*What(TEXT("mesh")), Mesh) ||
			!TestNotNull(*What(TEXT("glow")), Glow))
		{
			continue;
		}
		TestEqual(*What(TEXT("lumens")), static_cast<double>(Light->Intensity), Want.Lumens);
		TestEqual(*What(TEXT("kelvin")), static_cast<double>(Light->Temperature), Want.Kelvin);
		TestTrue(*What(TEXT("uses its temperature")), static_cast<bool>(Light->bUseTemperature));
		TestFalse(*What(TEXT("casts no shadow")), static_cast<bool>(Mesh->CastShadow));
		if (Want.bSpot)
		{
			const USpotLightComponent* Spot = Cast<USpotLightComponent>(Light);
			if (TestNotNull(*What(TEXT("is a spot")), Spot))
			{
				// The catalog's 90 degree beam.
				TestEqual(*What(TEXT("half angle")), Spot->OuterConeAngle, 45.f);
				TestTrue(*What(TEXT("units")), Spot->IntensityUnits == ELightUnits::Lumens);
			}
		}
		else
		{
			const URectLightComponent* Rect = Cast<URectLightComponent>(Light);
			if (TestNotNull(*What(TEXT("is a rect")), Rect))
			{
				// Looking down, the source's height is along world X and its width along Y.
				TestEqual(*What(TEXT("along x")), static_cast<double>(Rect->SourceHeight), Want.AlongX * CmPerInch, 0.01);
				TestEqual(*What(TEXT("along y")), static_cast<double>(Rect->SourceWidth), Want.AlongY * CmPerInch, 0.01);
			}
		}

		// The lens, or the tubes, and nothing else.
		if (!TestEqual(*What(TEXT("glowing sections")), Glow->Materials.Num(), 1))
		{
			continue;
		}
		bool bOnMesh = false;
		for (int32 I = 0; I < Mesh->GetNumMaterials(); ++I)
		{
			bOnMesh |= Mesh->GetMaterial(I) == Glow->Materials[0];
		}
		TestTrue(*What(TEXT("shows its glow")), bOnMesh);
		FLinearColor Color;
		Glow->Materials[0]->GetVectorParameterValue(FName(TEXT("Emissive")), Color);
		TestTrue(*What(TEXT("glows in the light's color")),
			Color.Equals(FLinearColor::MakeFromColorTemperature(static_cast<float>(Want.Kelvin)), 1e-3f));
		// A diffuse surface that gives off the light's lumens.
		const double Shown = Luminance(*Glow);
		TestEqual(*What(TEXT("luminance")), Shown, Want.Lumens / (UE_PI * Glow->Area), Shown * 1e-3);
		if (Want.TubePlan > 0)
		{
			// Between the tubes' plan and all of their surface.
			TestTrue(*What(TEXT("tube area")), Glow->Area > Want.TubePlan && Glow->Area < Want.TubePlan * UE_PI);
		}
		Glowing.Add(Id, static_cast<float>(Shown));
	}

	const ArchViz::FVariantSlot* Slot = Loaded.Scene.VariantSlots.FindByPredicate(
		[](const ArchViz::FVariantSlot& S) { return S.Kind == TEXT("lighting"); });
	if (!TestNotNull(TEXT("the lighting slot"), Slot))
	{
		return false;
	}
	const FString SlotId = Slot->Id;
	// All on, then the cans off, then everything off, then all on again.
	for (const int32 Step : { 1, 2, 0 })
	{
		FString Status;
		TestTrue(*FString::Printf(TEXT("cycles: %s"), *Status), Viewer->Cycle(SlotId, Status));
		for (const FExpected& Want : Table)
		{
			const FString Id = IdOf(Loaded.Scene, Want.Label);
			const bool bOn = Step == 0 || (Step == 1 && !Want.bSpot);
			const ArchViz::FGlow* Glow = Loaded.Glows.Find(Id);
			const ULightComponent* Light = Loaded.Lights.FindRef(Id);
			if (Glow && Light)
			{
				const FString What = FString::Printf(TEXT("%s after step %d"), Want.Label, Step);
				TestEqual(*(What + TEXT(" light")), Light->IsVisible(), bOn);
				TestEqual(*(What + TEXT(" glow")), Luminance(*Glow), bOn ? Glowing.FindRef(Id) : 0.f);
			}
		}
	}
	return true;
}

#endif
