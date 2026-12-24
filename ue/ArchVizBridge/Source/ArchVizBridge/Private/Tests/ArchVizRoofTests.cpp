// SPDX-License-Identifier: MIT
// Fixtures in a room with no ceiling (T-608, DEC-296): each one's top is on
// the roof's underside, its light is below it and on, and it is drawn.
//
// It reads the room of `-ArchVizRoofRoom=<dir>`, which
// `cargo test -p archviz-xtask -- --ignored ue_automation` writes: a flat
// roof at x below 108 in, a sloped one above. Without it the test does nothing.

#if WITH_DEV_AUTOMATION_TESTS

#include "ArchVizInteractionHelpers.h"
#include "Components/LightComponent.h"
#include "Components/StaticMeshComponent.h"
#include "Engine/StaticMesh.h"
#include "Misc/CommandLine.h"
#include "Misc/Parse.h"
#include "ProceduralMeshComponent.h"

using namespace ArchViz::Tests::Interaction;

namespace
{
	/** The lowest point of the drawn roofs straight above or below (x, y). */
	bool Underside(const ArchViz::FLoadResult& Loaded, double X, double Y, double& Out)
	{
		bool bFound = false;
		for (const ArchViz::FElement& Element : Loaded.Scene.Elements)
		{
			UProceduralMeshComponent* Roof = Element.Kind == TEXT("roof")
				? Cast<UProceduralMeshComponent>(Loaded.Elements.FindRef(Element.Id))
				: nullptr;
			for (int32 S = 0; Roof && S < Roof->GetNumSections(); ++S)
			{
				const FProcMeshSection* Section = Roof->GetProcMeshSection(S);
				for (int32 I = 0; Section && I + 2 < Section->ProcIndexBuffer.Num(); I += 3)
				{
					FVector P[3];
					for (int32 K = 0; K < 3; ++K)
					{
						P[K] = Roof->GetComponentTransform().TransformPosition(
							Section->ProcVertexBuffer[Section->ProcIndexBuffer[I + K]].Position);
					}
					const double Area = (P[1].X - P[0].X) * (P[2].Y - P[0].Y) - (P[2].X - P[0].X) * (P[1].Y - P[0].Y);
					if (FMath::Abs(Area) < 1e-6)
					{
						continue;
					}
					const double B = ((X - P[0].X) * (P[2].Y - P[0].Y) - (P[2].X - P[0].X) * (Y - P[0].Y)) / Area;
					const double C = ((P[1].X - P[0].X) * (Y - P[0].Y) - (X - P[0].X) * (P[1].Y - P[0].Y)) / Area;
					if (B >= -1e-6 && C >= -1e-6 && B + C <= 1 + 1e-6)
					{
						const double Z = P[0].Z + B * (P[1].Z - P[0].Z) + C * (P[2].Z - P[0].Z);
						Out = bFound ? FMath::Min(Out, Z) : Z;
						bFound = true;
					}
				}
			}
		}
		return bFound;
	}
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizRoofFixturesTest, "ArchViz.RoofFixtures", InteractionFlags)

bool FArchVizRoofFixturesTest::RunTest(const FString&)
{
	FString Room;
	if (!FParse::Value(FCommandLine::Get(), TEXT("ArchVizRoofRoom="), Room))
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
	TestEqual(TEXT("seven lights"), Loaded.Lights.Num(), 7);

	int32 Fixtures = 0;
	int32 Tilted = 0;
	for (const ArchViz::FElement& Element : Loaded.Scene.Elements)
	{
		if (!Element.bFixture)
		{
			continue;
		}
		++Fixtures;
		const auto What = [&](const TCHAR* Text) { return FString::Printf(TEXT("%s %s"), *Element.Label, Text); };
		UStaticMeshComponent* Mesh = Cast<UStaticMeshComponent>(Loaded.Elements.FindRef(Element.Id));
		ULightComponent* Light = Loaded.Lights.FindRef(Element.Id);
		if (!TestNotNull(*What(TEXT("mesh")), Mesh) || !TestNotNull(*What(TEXT("light")), Light))
		{
			continue;
		}
		TestTrue(*What(TEXT("is drawn")), Mesh->IsVisible() && Mesh->GetStaticMesh() != nullptr);
		TestTrue(*What(TEXT("is lit")), Light->IsVisible() && Light->Intensity > 0);

		const FVector At = Light->GetComponentLocation();
		double Above = 0;
		if (TestTrue(*What(TEXT("is under a roof")), Underside(Loaded, At.X, At.Y, Above)))
		{
			TestTrue(*What(TEXT("light below the roof")), At.Z < Above);
		}

		// The top of the fixture's own box. A hung strip has only its stem up
		// there, at the center; a fixture on the surface lies on the roof.
		const FBox Box = Mesh->GetStaticMesh()->GetBoundingBox();
		const bool bHung = Box.GetSize().Z > 15;
		const bool bPitched = Element.Tilt.IsSet();
		Tilted += bPitched ? 1 : 0;
		const FVector Center = Box.GetCenter();
		const FVector Half = Box.GetExtent() * 0.999;
		for (const FVector2D& Corner : { FVector2D(0, 0), FVector2D(-1, -1), FVector2D(-1, 1), FVector2D(1, -1),
				 FVector2D(1, 1) })
		{
			// At a hung strip's corners there is only its body, 2 1/2 in high.
			const bool bBody = bHung && !Corner.IsZero();
			const FVector Top = Mesh->GetComponentTransform().TransformPosition(FVector(
				Center.X + Corner.X * Half.X, Center.Y + Corner.Y * Half.Y, bBody ? Box.Min.Z + 6.35 : Box.Max.Z));
			double Roof = 0;
			if (!TestTrue(*What(TEXT("top under a roof")), Underside(Loaded, Top.X, Top.Y, Roof)))
			{
				continue;
			}
			TestTrue(*What(TEXT("nothing in the roof")), Top.Z <= Roof + 0.05);
			if (!bBody)
			{
				TestEqual(*What(TEXT("on the underside")), Top.Z, Roof, 0.05);
			}
		}
		if (bPitched)
		{
			// Turned with the roof: no longer straight down.
			TestTrue(*What(TEXT("light turned")), Light->GetForwardVector().Z > -0.999);
		}
	}
	TestEqual(TEXT("seven fixtures"), Fixtures, 7);
	TestEqual(TEXT("three on the slope"), Tilted, 3);
	return true;
}

#endif
